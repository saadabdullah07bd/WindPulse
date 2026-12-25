use std::io::{BufRead, BufReader, Read};
use std::net::TcpStream;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::System::SystemInformation::GetTickCount64;

use crate::adb::{
    find_binary, force_push_scrcpy_server, invalidate_scrcpy_server_cache, pick_ephemeral_port,
    push_scrcpy_server, remove_adb_forward, setup_adb_forward,
};
use crate::av_sync::AvSyncState;
use crate::decoder_mft::{nv12_to_preview_bmp_base64, H264MftDecoder};
use crate::protocol::{CameraConfig, PreviewFramePayload, VideoEffectsConfig};
use crate::shm_ring::{ShmRingProducer, WPStreamState};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const SCID_CAMERA_PREFIX: u32 = 0x5750_0000;
static NEXT_SCID_SEQ: AtomicU32 = AtomicU32::new(1);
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
    effects: &Arc<Mutex<VideoEffectsConfig>>,
    av_sync: &Arc<Mutex<AvSyncState>>,
    stop_flag: &AtomicBool,
    shm: &Arc<Mutex<ShmRingProducer>>,
    preview_slot: &Arc<Mutex<Option<PreviewFramePayload>>>,
    preview_last_req_ms: &AtomicU64,
    on_streaming: &mut dyn FnMut(u32, u32, Option<String>, bool),
    on_frame: &mut dyn FnMut(u64, u64),
) -> Result<(), String> {
    // Try with low-latency encoder flags first; if a device's MediaCodec rejects them before streaming,
    // immediately fall back cleanly without codec options.
    let res = match run_scrcpy_camera_session_inner(
        config,
        effects,
        av_sync,
        stop_flag,
        shm,
        preview_slot,
        preview_last_req_ms,
        true,
        on_streaming,
        on_frame,
    ) {
        Err(e) if e.contains("scrcpy-server exited early") && !stop_flag.load(Ordering::Acquire) => {
            run_scrcpy_camera_session_inner(
                config,
                effects,
                av_sync,
                stop_flag,
                shm,
                preview_slot,
                preview_last_req_ms,
                false,
                on_streaming,
                on_frame,
            )
        }
        other => other,
    };
    av_sync.lock().unwrap().set_video_streaming(false, config.fps);
    res
}

fn kill_stale_android_camera_servers(serial: &str) {
    let adb = find_binary("adb");
    let _ = Command::new(&adb.path)
        .args([
            "-s",
            serial,
            "shell",
            "pkill -f 'com\\.genymobile\\.scrcpy\\.Server.*scid=5750' >/dev/null 2>&1 || true",
        ])
        .current_dir(&adb.cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output();
}

fn run_scrcpy_camera_session_inner(
    config: &CameraConfig,
    effects: &Arc<Mutex<VideoEffectsConfig>>,
    av_sync: &Arc<Mutex<AvSyncState>>,
    stop_flag: &AtomicBool,
    shm: &Arc<Mutex<ShmRingProducer>>,
    preview_slot: &Arc<Mutex<Option<PreviewFramePayload>>>,
    preview_last_req_ms: &AtomicU64,
    use_low_latency_codec_opts: bool,
    on_streaming: &mut dyn FnMut(u32, u32, Option<String>, bool),
    on_frame: &mut dyn FnMut(u64, u64),
) -> Result<(), String> {
    push_scrcpy_server(&config.serial)?;
    kill_stale_android_camera_servers(&config.serial);
    let port = pick_ephemeral_port()?;
    let seq = NEXT_SCID_SEQ.fetch_add(1, Ordering::Relaxed) & 0xFFFF;
    let scid: u32 = SCID_CAMERA_PREFIX | seq;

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

    if use_low_latency_codec_opts {
        shell_args.push("video_codec_options=low-latency=1,i-frame-interval=1,max-bframes=0".to_string());
    }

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

    let proc_guard = ChildGuard {
        child: &mut server_proc,
        serial: config.serial.clone(),
    };

    // Connect to the forwarded TCP socket AND verify dummy byte (0x00).
    // `adb forward` binds the local port immediately before scrcpy-server listens on Android,
    // so an early TcpStream::connect returns immediate EOF on the first read; retry until dummy byte arrives.
    let addr = format!("127.0.0.1:{port}");
    let mut sock_opt: Option<TcpStream> = None;
    for _ in 0..160 {
        if stop_flag.load(Ordering::Acquire) {
            return Ok(());
        }
        if let Ok(Some(status)) = proc_guard.child.try_wait() {
            invalidate_scrcpy_server_cache(&config.serial);
            let _ = force_push_scrcpy_server(&config.serial);
            return Err(format_server_error(
                &format!("scrcpy-server exited early with {status}"),
                &server_logs,
            ));
        }
        if let Ok(mut candidate) = TcpStream::connect(&addr) {
            let _ = candidate.set_nodelay(true);
            let _ = candidate.set_read_timeout(Some(Duration::from_millis(200)));
            match wait_dummy_byte(&mut candidate, stop_flag, proc_guard.child) {
                Ok(true) => {
                    let _ = candidate.set_read_timeout(Some(Duration::from_millis(2500)));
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

    let mut decoder = H264MftDecoder::new(stream_w, stream_h)?;
    let ai_ready = decoder.is_ai_segmentation_ready();
    on_streaming(
        stream_w,
        stream_h,
        if dev_name.is_empty() { None } else { Some(dev_name) },
        ai_ready,
    );

    let mut config_nal: Vec<u8> = Vec::new();
    let mut packet_buf: Vec<u8> = Vec::with_capacity(256 * 1024);
    let mut combined_buf: Vec<u8> = Vec::with_capacity(256 * 1024);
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
                    on_streaming(stream_w, stream_h, None, ai_ready);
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

        let input_slice: &[u8] = if !config_nal.is_empty() {
            combined_buf.clear();
            combined_buf.reserve(config_nal.len() + packet_buf.len());
            combined_buf.extend_from_slice(&config_nal);
            combined_buf.extend_from_slice(&packet_buf);
            config_nal.clear();
            &combined_buf
        } else {
            &packet_buf
        };

        // Check if another frame header is already buffered in TCP so we can catch up
        // queued bursts without paying GPU staging readback + SHM lock on stale frames.
        let mut peek_hdr = [0u8; 12];
        let has_backlog = sock_has_queued_packet(&sock, &mut peek_hdr);

        let pkt_proc_start = Instant::now();
        let fx_snapshot = effects.lock().unwrap().clone();
        let mut had_frame = false;
        let decode_res = decoder.decode_packet_with_effects(
            input_slice,
            pts_100ns,
            has_backlog,
            Some(&fx_snapshot),
            |fw, fh, fpts, write_fn| {
                had_frame = true;
                let mut guard = shm.lock().unwrap();
                if guard.write_nv12_with(fw, fh, fpts, |dst| write_fn(dst)).is_err() {
                    frames_dropped += 1;
                } else {
                    frames_decoded += 1;
                    let proc_ms = pkt_proc_start.elapsed().as_secs_f32() * 1000.0;
                    av_sync
                        .lock()
                        .unwrap()
                        .record_video_frame(fpts / 10, proc_ms, config.fps);
                    let last_req = preview_last_req_ms.load(Ordering::Relaxed);
                    let now_ms = unsafe { GetTickCount64() };
                    let preview_active = last_req != 0
                        && now_ms.saturating_sub(last_req) <= 2000
                        && now_ms.saturating_sub(last_preview_gen_ms) >= 50;
                    if preview_active {
                        if let Some((pw, ph, nv12)) = guard.read_active_nv12_for_preview() {
                            if let Some((bw, bh, b64)) = nv12_to_preview_bmp_base64(nv12, pw, ph) {
                                last_preview_gen_ms = now_ms;
                                preview_seq += 1;
                                *preview_slot.lock().unwrap() = Some(PreviewFramePayload {
                                    width: bw,
                                    height: bh,
                                    format: "bmp".to_string(),
                                    seq: preview_seq,
                                    data_base64: b64,
                                });
                            }
                        }
                    }
                }
                drop(guard);
                on_frame(frames_decoded, frames_dropped);
                Ok(())
            },
        );

        if decode_res.is_err() && !had_frame {
            frames_dropped += 1;
            on_frame(frames_decoded, frames_dropped);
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

fn sock_has_queued_packet(sock: &TcpStream, peek_buf: &mut [u8; 12]) -> bool {
    if sock.set_nonblocking(true).is_err() {
        return false;
    }
    let has = matches!(sock.peek(peek_buf), Ok(n) if n >= 12);
    let _ = sock.set_nonblocking(false);
    let _ = sock.set_read_timeout(Some(Duration::from_millis(2500)));
    has
}

struct ChildGuard<'a> {
    child: &'a mut Child,
    serial: String,
}

impl Drop for ChildGuard<'_> {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        kill_stale_android_camera_servers(&self.serial);
    }
}
