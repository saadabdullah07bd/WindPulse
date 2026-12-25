use std::io::Read;
use std::net::TcpStream;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::adb::{find_binary, pick_ephemeral_port, push_scrcpy_server, remove_adb_forward, setup_adb_forward};
use crate::decoder_mft::{nv12_to_preview_bmp_base64, H264MftDecoder};
use crate::protocol::{CameraConfig, PreviewFramePayload};
use crate::shm_ring::{ShmRingProducer, WPStreamState};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const SCRCPY_FLAG_CONFIG: u64 = 1u64 << 63;

pub fn run_scrcpy_camera_session(
    config: &CameraConfig,
    stop_flag: &AtomicBool,
    shm: &Arc<Mutex<ShmRingProducer>>,
    preview_slot: &Arc<Mutex<Option<PreviewFramePayload>>>,
    preview_requested: &AtomicBool,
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
    let facing_arg = if let Some(id) = &config.camera_id {
        format!("camera_id={id}")
    } else {
        format!("camera_facing={}", config.camera_facing)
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
        "send_codec_meta=true".to_string(),
        "send_frame_meta=true".to_string(),
    ];

    if let Some(orient) = map_capture_orientation(&config.orientation) {
        shell_args.push(format!("capture_orientation={orient}"));
    }

    let mut server_proc = Command::new(&adb.path)
        .args(&shell_args)
        .current_dir(&adb.cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Failed spawning scrcpy-server via adb: {e}"))?;

    let _proc_guard = ChildGuard(&mut server_proc);

    // Connect to the forwarded TCP socket (retry briefly until scrcpy-server listens)
    let addr = format!("127.0.0.1:{port}");
    let mut stream: Option<TcpStream> = None;
    for _ in 0..40 {
        if stop_flag.load(Ordering::Acquire) {
            return Ok(());
        }
        if let Ok(Some(status)) = _proc_guard.0.try_wait() {
            return Err(format!("scrcpy-server exited early with {status}"));
        }
        if let Ok(s) = TcpStream::connect(&addr) {
            let _ = s.set_read_timeout(Some(Duration::from_millis(1000)));
            stream = Some(s);
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }

    let mut sock = stream.ok_or_else(|| "Timed out connecting to scrcpy-server socket".to_string())?;

    // 1. Dummy byte (0x00)
    let mut dummy = [0u8; 1];
    read_exact_with_stop(&mut sock, &mut dummy, stop_flag)?;

    // 2. 64-byte device name
    let mut dev_name_buf = [0u8; 64];
    read_exact_with_stop(&mut sock, &mut dev_name_buf, stop_flag)?;
    let dev_name = String::from_utf8_lossy(&dev_name_buf)
        .trim_end_matches('\0')
        .to_string();

    // 3. 12-byte video codec header: u32 codec_id + u32 width + u32 height
    let mut header_buf = [0u8; 12];
    read_exact_with_stop(&mut sock, &mut header_buf, stop_flag)?;
    let codec_id = u32::from_be_bytes(header_buf[0..4].try_into().unwrap());
    let stream_w = u32::from_be_bytes(header_buf[4..8].try_into().unwrap());
    let stream_h = u32::from_be_bytes(header_buf[8..12].try_into().unwrap());

    // 'h264' = 0x68323634
    if codec_id != 0x6832_3634 {
        return Err(format!("Unexpected codec_id 0x{codec_id:08X} (expected H.264)"));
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

    while !stop_flag.load(Ordering::Acquire) {
        let mut meta = [0u8; 12];
        match read_exact_with_stop(&mut sock, &mut meta, stop_flag) {
            Ok(()) => {}
            Err(e) if e == "stopped" => break,
            Err(e) => return Err(e),
        }

        let pts_and_flags = u64::from_be_bytes(meta[0..8].try_into().unwrap());
        let pkt_size = u32::from_be_bytes(meta[8..12].try_into().unwrap()) as usize;

        if pkt_size == 0 || pkt_size > 16 * 1024 * 1024 {
            return Err(format!("Invalid scrcpy packet size: {pkt_size}"));
        }

        packet_buf.resize(pkt_size, 0);
        read_exact_with_stop(&mut sock, &mut packet_buf, stop_flag)?;

        let is_config = (pts_and_flags & SCRCPY_FLAG_CONFIG) != 0;
        let pts_us = pts_and_flags & ((1u64 << 62) - 1);
        let pts_100ns = pts_us.saturating_mul(10);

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
                    if let Err(_) = guard.write_nv12_frame(frame.width, frame.height, frame.pts_100ns, &frame.nv12) {
                        frames_dropped += 1;
                    } else {
                        frames_decoded += 1;
                    }
                    drop(guard);

                    if preview_requested.load(Ordering::Relaxed) && (frames_decoded % 2 == 0) {
                        if let Some((pw, ph, b64)) = nv12_to_preview_bmp_base64(&frame.nv12, frame.width, frame.height) {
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
