use std::io::{BufRead, BufReader, Read};
use std::net::TcpStream;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::System::SystemInformation::GetTickCount64;

use crate::adb::{
    find_binary, force_push_scrcpy_server, invalidate_scrcpy_server_cache, pick_ephemeral_port,
    push_scrcpy_server, remove_adb_forward, setup_adb_forward,
};
use crate::decoder_mft::{nv12_to_preview_bmp_base64, H264MftDecoder};
use crate::protocol::{CameraConfig, PreviewFramePayload};
use crate::shm_ring::{ShmRingProducer, WPStreamState};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const SCRCPY_V2_FLAG_CONFIG: u64 = 1u64 << 63;
const SCRCPY_V5_SESSION_MARKER: u32 = 0x8000_0000;
const SCRCPY_V5_FLAG_CONFIG: u64 = 1u64 << 62;
const SCRCPY_V5_FLAG_KEYFRAME: u64 = 1u64 << 61;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrcpyPacketKind {
    SessionMeta { width: u32, height: u32 },
    Packet {
        is_config: bool,
        is_keyframe: bool,
        pts_100ns: u64,
        size: usize,
    },
}

pub fn decode_scrcpy_meta(meta: [u8; 12], proto_v5: bool) -> ScrcpyPacketKind {
    if proto_v5 {
        let hi_word = u32::from_be_bytes([meta[0], meta[1], meta[2], meta[3]]);
        if (hi_word & 0xFFFF_FFFE) == SCRCPY_V5_SESSION_MARKER {
            let width = u32::from_be_bytes([meta[4], meta[5], meta[6], meta[7]]);
            let height = u32::from_be_bytes([meta[8], meta[9], meta[10], meta[11]]);
            return ScrcpyPacketKind::SessionMeta { width, height };
        }
    }

    let pts_and_flags = u64::from_be_bytes(meta[0..8].try_into().unwrap());
    let size = u32::from_be_bytes(meta[8..12].try_into().unwrap()) as usize;

    if proto_v5 {
        let is_config = (pts_and_flags & SCRCPY_V5_FLAG_CONFIG) != 0;
        let is_keyframe = (pts_and_flags & SCRCPY_V5_FLAG_KEYFRAME) != 0;
        let pts_us = pts_and_flags & ((1u64 << 61) - 1);
        ScrcpyPacketKind::Packet {
            is_config,
            is_keyframe,
            pts_100ns: pts_us.saturating_mul(10),
            size,
        }
    } else {
        let is_config = (pts_and_flags & SCRCPY_V2_FLAG_CONFIG) != 0;
        let is_keyframe = (pts_and_flags & (1u64 << 62)) != 0;
        let pts_us = pts_and_flags & ((1u64 << 62) - 1);
        ScrcpyPacketKind::Packet {
            is_config,
            is_keyframe,
            pts_100ns: pts_us.saturating_mul(10),
            size,
        }
    }
}

pub fn run_scrcpy_camera_session(
    config: &CameraConfig,
    stop_flag: &AtomicBool,
    shm: &Arc<Mutex<ShmRingProducer>>,
    preview_slot: &Arc<Mutex<Option<PreviewFramePayload>>>,
    preview_last_req_ms: &AtomicU64,
    on_streaming: &mut dyn FnMut(u32, u32, Option<String>),
    on_frame: &mut dyn FnMut(u64, u64),
) -> Result<(), String> {
    push_scrcpy_server(&config.serial)?;
    let port = pick_ephemeral_port()?;
    let scid: u32 = (std::process::id() ^ 0x5750_0001) & 0x7FFF_FFFF;

    setup_adb_forward(&config.serial, port, scid)?;
    let _fwd_guard = ForwardGuard {
        serial: config.serial.clone(),
        port,
    };

    let adb = find_binary("adb");
    let size_arg = format!("camera_size={}x{}", config.width, config.height);
    let fps_arg = format!("camera_fps={}", config.fps);
    let facing_arg = match config.camera_id.as_deref().map(str::trim) {
        Some(id) if !id.is_empty() => format!("camera_id={id}"),
        _ => format!("camera_facing={}", config.camera_facing),
    };
    let bitrate_arg = format!("video_bit_rate={}", config.bitrate_mbps * 1_000_000);
    let scid_arg = format!("scid={scid:08x}");

    let mut shell_args = vec![
        "-s".to_string(),
        config.serial.clone(),
        "shell".to_string(),
        "CLASSPATH=/data/local/tmp/scrcpy-server.jar".to_string(),
        "app_process".to_string(),
        "/".to_string(),
        "com.genymobile.scrcpy.Server".to_string(),
        "5.0.1".to_string(),
        scid_arg,
        "log_level=info".to_string(),
        "cleanup=false".to_string(),
        "video_source=camera".to_string(),
        facing_arg,
        size_arg,
        fps_arg,
        "video_codec=h264".to_string(),
        bitrate_arg,
        "audio=false".to_string(),
        "control=false".to_string(),
        "tunnel_forward=true".to_string(),
        "send_dummy_byte=true".to_string(),
        "send_device_meta=true".to_string(),
        "send_frame_meta=true".to_string(),
    ];

    if let Some(orient) = map_capture_orientation(&config.orientation) {
        shell_args.push(format!("capture_orientation={orient}"));
    }

    let mut server_proc = Command::new(&adb.path)
        .args(&shell_args)
        .current_dir(&adb.cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Failed spawning scrcpy-server via adb: {e}"))?;

    let server_logs = Arc::new(Mutex::new(String::new()));
    if let Some(stdout) = server_proc.stdout.take() {
        spawn_log_drainer(stdout, Arc::clone(&server_logs));
    }
    if let Some(stderr) = server_proc.stderr.take() {
        spawn_log_drainer(stderr, Arc::clone(&server_logs));
    }

    let proc_guard = ChildGuard(&mut server_proc);

    // Connect to the forwarded TCP socket AND verify dummy byte (0x00).
    // `adb forward` binds the local port immediately before scrcpy-server listens on Android,
    // so an early TcpStream::connect returns immediate EOF on the first read; retry until dummy byte arrives.
    let addr = format!("127.0.0.1:{port}");
    let mut sock_opt: Option<TcpStream> = None;
    for _ in 0..120 {
        if stop_flag.load(Ordering::Acquire) {
            return Ok(());
        }
        if let Ok(Some(status)) = proc_guard.0.try_wait() {
            invalidate_scrcpy_server_cache(&config.serial);
            let _ = force_push_scrcpy_server(&config.serial);
            return Err(format_server_error(
                &format!("scrcpy-server exited early with {status}"),
                &server_logs,
            ));
        }
        if let Ok(mut candidate) = TcpStream::connect(&addr) {
            let _ = candidate.set_read_timeout(Some(Duration::from_millis(200)));
            match wait_dummy_byte(&mut candidate, stop_flag, proc_guard.0) {
                Ok(true) => {
                    let _ = candidate.set_read_timeout(Some(Duration::from_millis(1000)));
                    sock_opt = Some(candidate);
                    break;
                }
                Ok(false) => {
                    // Server hasn't bound localabstract socket yet; adb closed the forwarded connection cleanly.
                }
                Err(e) if e == "stopped" => return Ok(()),
                Err(_) => {}
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    let mut sock = sock_opt.ok_or_else(|| {
        format_server_error("Timed out connecting to scrcpy-server socket", &server_logs)
    })?;

    // 2. 64-byte device name
    let mut dev_name_buf = [0u8; 64];
    read_exact_with_stop(&mut sock, &mut dev_name_buf, stop_flag)
        .map_err(|e| format_server_error(&e, &server_logs))?;
    let dev_name = String::from_utf8_lossy(&dev_name_buf)
        .trim_end_matches('\0')
        .to_string();

    // 3. Video codec + dimensions header:
    // - scrcpy 5.x: 4-byte codec_id + 12-byte session meta [0x80000000, width, height]
    // - scrcpy 2.x/3.x: 4-byte codec_id + 4-byte width + 4-byte height
    let mut codec_buf = [0u8; 4];
    read_exact_with_stop(&mut sock, &mut codec_buf, stop_flag)
        .map_err(|e| format_server_error(&e, &server_logs))?;
    let codec_id = u32::from_be_bytes(codec_buf);

    // 'h264' = 0x68323634
    if codec_id != 0x6832_3634 {
        return Err(format!("Unexpected codec_id 0x{codec_id:08X} (expected H.264)"));
    }

    let mut word1_buf = [0u8; 4];
    read_exact_with_stop(&mut sock, &mut word1_buf, stop_flag)
        .map_err(|e| format_server_error(&e, &server_logs))?;
    let word1 = u32::from_be_bytes(word1_buf);

    let (proto_v5, mut stream_w, mut stream_h) = if (word1 & 0xFFFF_FFFE) == SCRCPY_V5_SESSION_MARKER {
        let mut wh = [0u8; 8];
        read_exact_with_stop(&mut sock, &mut wh, stop_flag)
            .map_err(|e| format_server_error(&e, &server_logs))?;
        (
            true,
            u32::from_be_bytes(wh[0..4].try_into().unwrap()),
            u32::from_be_bytes(wh[4..8].try_into().unwrap()),
        )
    } else {
        let mut h_buf = [0u8; 4];
        read_exact_with_stop(&mut sock, &mut h_buf, stop_flag)
            .map_err(|e| format_server_error(&e, &server_logs))?;
        (false, word1, u32::from_be_bytes(h_buf))
    };

    if stream_w == 0 || stream_h == 0 || stream_w > 8192 || stream_h > 8192 {
        return Err(format_server_error(
            &format!("Invalid scrcpy stream dimensions: {stream_w}x{stream_h}"),
            &server_logs,
        ));
    }

    let mut decoder = H264MftDecoder::new(stream_w.max(config.width), stream_h.max(config.height))?;
    on_streaming(
        stream_w.max(config.width),
        stream_h.max(config.height),
        if dev_name.is_empty() { None } else { Some(dev_name) },
    );

    let mut config_nal: Vec<u8> = Vec::new();
    let mut packet_buf: Vec<u8> = Vec::with_capacity(256 * 1024);
    let mut frames_decoded: u64 = 0;
    let mut frames_dropped: u64 = 0;
    let mut preview_seq: u64 = 0;
    let mut last_preview_gen_ms: u64 = 0;

    while !stop_flag.load(Ordering::Acquire) {
        let mut meta = [0u8; 12];
        match read_exact_with_stop(&mut sock, &mut meta, stop_flag) {
            Ok(()) => {}
            Err(e) if e == "stopped" => break,
            Err(e) => return Err(format_server_error(&e, &server_logs)),
        }

        let (is_config, pts_100ns, pkt_size) = match decode_scrcpy_meta(meta, proto_v5) {
            ScrcpyPacketKind::SessionMeta { width, height } => {
                if width > 0 && height > 0 && width <= 8192 && height <= 8192 {
                    stream_w = width;
                    stream_h = height;
                    on_streaming(stream_w, stream_h, None);
                }
                continue;
            }
            ScrcpyPacketKind::Packet {
                is_config,
                pts_100ns,
                size,
                ..
            } => (is_config, pts_100ns, size),
        };

        if pkt_size == 0 || pkt_size > 16 * 1024 * 1024 {
            return Err(format_server_error(
                &format!("Invalid scrcpy packet size: {pkt_size}"),
                &server_logs,
            ));
        }

        packet_buf.resize(pkt_size, 0);
        if let Err(e) = read_exact_with_stop(&mut sock, &mut packet_buf, stop_flag) {
            if e == "stopped" {
                break;
            }
            return Err(format_server_error(&e, &server_logs));
        }

        if is_config {
            config_nal.clear();
            config_nal.extend_from_slice(&packet_buf);
            continue;
        }

        let decoded = if !config_nal.is_empty() {
            let mut combined = Vec::with_capacity(config_nal.len() + packet_buf.len());
            combined.extend_from_slice(&config_nal);
            combined.extend_from_slice(&packet_buf);
            config_nal.clear();
            decoder.decode_packet(&combined, pts_100ns)
        } else {
            decoder.decode_packet(&packet_buf, pts_100ns)
        };

        match decoded {
            Ok(frames) => {
                for frame in frames {
                    let mut guard = shm.lock().unwrap();
                    if guard
                        .write_nv12_frame(frame.width, frame.height, frame.pts_100ns, &frame.nv12)
                        .is_err()
                    {
                        frames_dropped += 1;
                    } else {
                        frames_decoded += 1;
                    }
                    drop(guard);

                    let last_req = preview_last_req_ms.load(Ordering::Relaxed);
                    let now_ms = unsafe { GetTickCount64() };
                    let preview_active = last_req != 0
                        && now_ms.saturating_sub(last_req) <= 2000
                        && now_ms.saturating_sub(last_preview_gen_ms) >= 50;
                    if preview_active {
                        if let Some((pw, ph, b64)) =
                            nv12_to_preview_bmp_base64(&frame.nv12, frame.width, frame.height)
                        {
                            last_preview_gen_ms = now_ms;
                            preview_seq += 1;
                            *preview_slot.lock().unwrap() = Some(PreviewFramePayload {
                                width: pw,
                                height: ph,
                                format: "bmp".to_string(),
                                seq: preview_seq,
                                data_base64: b64,
                            });
                        }
                    }

                    on_frame(frames_decoded, frames_dropped);
                    decoder.recycle_buffer(frame.nv12);
                }
            }
            Err(_) => {
                frames_dropped += 1;
                on_frame(frames_decoded, frames_dropped);
            }
        }
    }

    decoder.flush();
    let mut guard = shm.lock().unwrap();
    guard.update_state(WPStreamState::Idle, config.width, config.height, config.fps);
    Ok(())
}

fn wait_dummy_byte(
    sock: &mut TcpStream,
    stop_flag: &AtomicBool,
    child: &mut Child,
) -> Result<bool, String> {
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut dummy = [0u8; 1];
    while Instant::now() < deadline {
        if stop_flag.load(Ordering::Acquire) {
            return Err("stopped".to_string());
        }
        if let Ok(Some(_)) = child.try_wait() {
            return Ok(false);
        }
        match sock.read(&mut dummy) {
            Ok(0) => return Ok(false),
            Ok(_) => return Ok(true),
            Err(e)
                if e.kind() == std::io::ErrorKind::TimedOut
                    || e.kind() == std::io::ErrorKind::WouldBlock =>
            {
                continue;
            }
            Err(_) => return Ok(false),
        }
    }
    Ok(false)
}

fn read_exact_with_stop(
    sock: &mut TcpStream,
    buf: &mut [u8],
    stop_flag: &AtomicBool,
) -> Result<(), String> {
    let mut offset = 0usize;
    while offset < buf.len() {
        if stop_flag.load(Ordering::Acquire) {
            return Err("stopped".to_string());
        }
        match sock.read(&mut buf[offset..]) {
            Ok(0) => return Err("scrcpy-server stream closed (device disconnected)".to_string()),
            Ok(n) => offset += n,
            Err(e)
                if e.kind() == std::io::ErrorKind::TimedOut
                    || e.kind() == std::io::ErrorKind::WouldBlock =>
            {
                continue;
            }
            Err(e) => return Err(format!("Socket read error: {e}")),
        }
    }
    Ok(())
}

fn spawn_log_drainer<R: Read + Send + 'static>(reader: R, buf: Arc<Mutex<String>>) {
    std::thread::spawn(move || {
        let mut br = BufReader::new(reader);
        let mut line = String::new();
        while let Ok(n) = br.read_line(&mut line) {
            if n == 0 {
                break;
            }
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                if let Ok(mut guard) = buf.lock() {
                    if guard.len() > 3000 {
                        guard.clear();
                    }
                    if !guard.is_empty() {
                        guard.push_str(" | ");
                    }
                    guard.push_str(trimmed);
                }
            }
            line.clear();
        }
    });
}

fn format_server_error(base: &str, logs: &Arc<Mutex<String>>) -> String {
    if let Ok(guard) = logs.lock() {
        let tail = guard.trim();
        if !tail.is_empty() {
            return format!("{base} — server: {tail}");
        }
    }
    base.to_string()
}

fn map_capture_orientation(orient: &str) -> Option<&'static str> {
    match orient {
        "90° CW" => Some("90"),
        "180°" => Some("180"),
        "270° CW" => Some("270"),
        "Flip" => Some("flip0"),
        _ => None,
    }
}

struct ForwardGuard {
    serial: String,
    port: u16,
}

impl Drop for ForwardGuard {
    fn drop(&mut self) {
        remove_adb_forward(&self.serial, self.port);
    }
}

struct ChildGuard<'a>(&'a mut Child);

impl Drop for ChildGuard<'_> {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
