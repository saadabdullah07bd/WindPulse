use std::io::{BufRead, BufReader, Read};
use std::net::TcpStream;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::System::SystemInformation::GetTickCount64;

use crate::adb::{
    adb_device_shell, find_binary, force_push_scrcpy_server, invalidate_scrcpy_server_cache,
    pick_ephemeral_port, push_scrcpy_server, remove_adb_forward, setup_adb_forward,
};
use crate::av_sync::AvSyncState;
use crate::decoder_mft::{nv12_to_preview_bmp_base64, H264MftDecoder, VideoCodec};
use crate::protocol::{CameraConfig, NativeMirrorConfig, PreviewFramePayload, VideoEffectsConfig};
use crate::shm_ring::{ShmRingProducer, WPStreamState};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const SCID_CAMERA_PREFIX: u32 = 0x5750_0000;
const SCID_DISPLAY_PREFIX: u32 = 0x5752_0000;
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

#[derive(Debug, Clone)]
pub enum VideoStreamTarget {
    Camera {
        serial: String,
        facing: String,
        camera_id: Option<String>,
        width: u32,
        height: u32,
        fps: u32,
        bitrate_mbps: u32,
        orientation: String,
        codec: String,
        scid_prefix: u32,
    },
    Display {
        serial: String,
        max_size: u32,
        fps: u32,
        bitrate_mbps: u32,
        orientation: String,
        codec: String,
        scid_prefix: u32,
    },
}

impl VideoStreamTarget {
    fn serial(&self) -> &str {
        match self {
            Self::Camera { serial, .. } | Self::Display { serial, .. } => serial,
        }
    }

    fn scid_prefix(&self) -> u32 {
        match self {
            Self::Camera { scid_prefix, .. } | Self::Display { scid_prefix, .. } => *scid_prefix,
        }
    }

    fn initial_size(&self) -> (u32, u32, u32) {
        match self {
            Self::Camera { width, height, fps, .. } => (*width, *height, *fps),
            Self::Display { max_size, fps, .. } => {
                let s = if *max_size == 0 { 1920 } else { *max_size };
                (s, (s * 9 / 16).max(480), *fps)
            }
        }
    }
}

/// Runs a scrcpy H.264/H.265 stream (either `video_source=camera` or `video_source=display`),
/// decoding each frame into NV12 and passing its bytes to `on_decoded_frame`.
pub fn run_scrcpy_decoded_stream<F>(
    target: &VideoStreamTarget,
    effects: Option<&Arc<Mutex<VideoEffectsConfig>>>,
    stop_flag: &AtomicBool,
    on_streaming: impl FnMut(u32, u32, Option<String>, bool),
    on_decoded_frame: F,
) -> Result<(), String>
where
    F: FnMut(u32, u32, u64, &mut dyn FnMut(&mut [u8]) -> Result<(), String>) -> Result<(), String>,
{
    run_scrcpy_decoded_stream_with_options(
        target,
        effects,
        stop_flag,
        true,
        None,
        None,
        on_streaming,
        on_decoded_frame,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn run_scrcpy_decoded_stream_with_options<F>(
    target: &VideoStreamTarget,
    effects: Option<&Arc<Mutex<VideoEffectsConfig>>>,
    stop_flag: &AtomicBool,
    allow_low_latency: bool,
    audio_route: Option<&str>,
    ctrl_slot: Option<&Arc<Mutex<Option<TcpStream>>>>,
    mut on_streaming: impl FnMut(u32, u32, Option<String>, bool),
    mut on_decoded_frame: F,
) -> Result<(), String>
where
    F: FnMut(u32, u32, u64, &mut dyn FnMut(&mut [u8]) -> Result<(), String>) -> Result<(), String>,
{
    let prefer_hevc = match target {
        VideoStreamTarget::Camera { codec, .. } | VideoStreamTarget::Display { codec, .. } => {
            codec.eq_ignore_ascii_case("h265") || codec.eq_ignore_ascii_case("hevc")
        }
    } && H264MftDecoder::supports_hevc();

    let res = match run_scrcpy_decoded_stream_inner(
        target,
        effects,
        stop_flag,
        allow_low_latency,
        prefer_hevc,
        audio_route,
        ctrl_slot,
        &mut on_streaming,
        &mut on_decoded_frame,
    ) {
        Err(e)
            if (e.contains("scrcpy-server exited early") || e.contains("Unexpected codec_id"))
                && !stop_flag.load(Ordering::Acquire) =>
        {
            run_scrcpy_decoded_stream_inner(
                target,
                effects,
                stop_flag,
                false,
                false,
                audio_route,
                ctrl_slot,
                &mut on_streaming,
                &mut on_decoded_frame,
            )
        }
        other => other,
    };
    if let Some(slot) = ctrl_slot {
        *slot.lock().unwrap() = None;
    }
    res
}

#[allow(clippy::too_many_arguments)]
fn dispatch_nv12_shm_and_preview(
    target: &VideoStreamTarget,
    effects: Option<&Arc<Mutex<VideoEffectsConfig>>>,
    allow_low_latency: bool,
    audio_route: Option<&str>,
    ctrl_slot: Option<&Arc<Mutex<Option<TcpStream>>>>,
    initial_w: u32,
    initial_h: u32,
    nominal_fps: u32,
    av_sync: &Arc<Mutex<AvSyncState>>,
    stop_flag: &AtomicBool,
    shm: &Arc<Mutex<ShmRingProducer>>,
    preview_slot: &Arc<Mutex<Option<PreviewFramePayload>>>,
    preview_last_req_ms: &AtomicU64,
    on_streaming: &mut dyn FnMut(u32, u32, Option<String>, bool),
    on_frame: &mut dyn FnMut(u64, u64),
) -> Result<(), String> {
    let mut frames_decoded: u64 = 0;
    let mut frames_dropped: u64 = 0;
    let mut preview_seq: u64 = 0;
    let mut last_preview_gen_ms: u64 = 0;

    let res = run_scrcpy_decoded_stream_with_options(
        target,
        effects,
        stop_flag,
        allow_low_latency,
        audio_route,
        ctrl_slot,
        |w, h, dev, ai_ready| on_streaming(w, h, dev, ai_ready),
        |fw, fh, fpts, write_fn| {
            let pkt_start = Instant::now();
            let last_req = preview_last_req_ms.load(Ordering::Relaxed);
            let now_ms = unsafe { GetTickCount64() };
            let preview_active = last_req != 0
                && now_ms.saturating_sub(last_req) <= 2000
                && now_ms.saturating_sub(last_preview_gen_ms) >= 50;

            // Zero intermediate `frame_scratch` allocation/copy: write straight into the SHM slot!
            let write_ok = {
                let mut guard = shm.lock().unwrap();
                guard
                    .write_nv12_with(fw, fh, fpts, |dst| {
                        write_fn(dst)?;
                        if preview_active {
                            if let Some((bw, bh, b64)) = nv12_to_preview_bmp_base64(dst, fw, fh) {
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
                        Ok(())
                    })
                    .is_ok()
            };

            if !write_ok {
                frames_dropped += 1;
            } else {
                frames_decoded += 1;
                let proc_ms = pkt_start.elapsed().as_secs_f32() * 1000.0;
                av_sync
                    .lock()
                    .unwrap()
                    .record_video_frame(fpts / 10, proc_ms, nominal_fps);
            }
            on_frame(frames_decoded, frames_dropped);
            Ok(())
        },
    );

    av_sync.lock().unwrap().set_video_streaming(false, nominal_fps);
    let mut guard = shm.lock().unwrap();
    guard.update_state(WPStreamState::Idle, initial_w, initial_h, nominal_fps);
    res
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
    let target = VideoStreamTarget::Camera {
        serial: config.serial.clone(),
        facing: config.camera_facing.clone(),
        camera_id: config.camera_id.clone(),
        width: config.width,
        height: config.height,
        fps: config.fps,
        bitrate_mbps: config.bitrate_mbps,
        orientation: config.orientation.clone(),
        codec: if config.codec == "auto" && H264MftDecoder::supports_hevc() && config.bitrate_mbps >= 10 {
            "h265".to_string()
        } else {
            config.codec.clone()
        },
        scid_prefix: SCID_CAMERA_PREFIX,
    };

    dispatch_nv12_shm_and_preview(
        &target,
        Some(effects),
        true,
        None,
        None,
        config.width,
        config.height,
        config.fps,
        av_sync,
        stop_flag,
        shm,
        preview_slot,
        preview_last_req_ms,
        on_streaming,
        on_frame,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn run_scrcpy_native_mirror_session(
    config: &NativeMirrorConfig,
    ctrl_slot: &Arc<Mutex<Option<TcpStream>>>,
    av_sync: &Arc<Mutex<AvSyncState>>,
    stop_flag: &AtomicBool,
    shm: &Arc<Mutex<ShmRingProducer>>,
    preview_slot: &Arc<Mutex<Option<PreviewFramePayload>>>,
    preview_last_req_ms: &AtomicU64,
    on_streaming: &mut dyn FnMut(u32, u32, Option<String>, bool),
    on_frame: &mut dyn FnMut(u64, u64),
) -> Result<(), String> {
    let target = VideoStreamTarget::Display {
        serial: config.serial.clone(),
        max_size: config.max_size,
        fps: config.fps,
        bitrate_mbps: config.bitrate_mbps,
        orientation: "Normal".to_string(),
        codec: config.codec.clone(),
        scid_prefix: SCID_DISPLAY_PREFIX,
    };
    let init_w = if config.max_size == 0 { 1920 } else { config.max_size };
    let init_h = (init_w * 9 / 16).max(480);

    dispatch_nv12_shm_and_preview(
        &target,
        None,
        config.low_latency,
        Some(config.audio_route.as_str()),
        if config.enable_control { Some(ctrl_slot) } else { None },
        init_w,
        init_h,
        config.fps,
        av_sync,
        stop_flag,
        shm,
        preview_slot,
        preview_last_req_ms,
        on_streaming,
        on_frame,
    )
}

fn kill_stale_android_scrcpy_servers(serial: &str, scid_prefix: u32) {
    let tag = format!("{:04x}", scid_prefix >> 16);
    let shell_cmd = format!(
        "pkill -f 'com\\.genymobile\\.scrcpy\\.Server.*scid={tag}' >/dev/null 2>&1 || true"
    );
    if adb_device_shell(serial, &shell_cmd).is_ok() {
        return;
    }
    let adb = find_binary("adb");
    let _ = Command::new(&adb.path)
        .args(["-s", serial, "shell", &shell_cmd])
        .current_dir(&adb.cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output();
}

#[allow(clippy::too_many_arguments)]
fn run_scrcpy_decoded_stream_inner<F>(
    target: &VideoStreamTarget,
    effects: Option<&Arc<Mutex<VideoEffectsConfig>>>,
    stop_flag: &AtomicBool,
    use_low_latency_codec_opts: bool,
    use_hevc: bool,
    audio_route: Option<&str>,
    ctrl_slot: Option<&Arc<Mutex<Option<TcpStream>>>>,
    on_streaming: &mut impl FnMut(u32, u32, Option<String>, bool),
    on_decoded_frame: &mut F,
) -> Result<(), String>
where
    F: FnMut(u32, u32, u64, &mut dyn FnMut(&mut [u8]) -> Result<(), String>) -> Result<(), String>,
{
    let serial = target.serial();
    let scid_prefix = target.scid_prefix();
    push_scrcpy_server(serial)?;
    kill_stale_android_scrcpy_servers(serial, scid_prefix);
    let port = pick_ephemeral_port()?;
    let seq = NEXT_SCID_SEQ.fetch_add(1, Ordering::Relaxed) & 0xFFFF;
    let scid: u32 = scid_prefix | seq;

    setup_adb_forward(serial, port, scid)?;
    let _fwd_guard = ForwardGuard {
        serial: serial.to_string(),
        port,
    };

    let adb = find_binary("adb");
    let scid_arg = format!("scid={scid:08x}");

    let mut shell_args = vec![
        "-s".to_string(),
        serial.to_string(),
        "shell".to_string(),
        "CLASSPATH=/data/local/tmp/scrcpy-server.jar".to_string(),
        "app_process".to_string(),
        "/".to_string(),
        "com.genymobile.scrcpy.Server".to_string(),
        "5.2".to_string(),
        scid_arg,
        "log_level=info".to_string(),
        "cleanup=false".to_string(),
    ];

    let codec_arg = if use_hevc { "video_codec=h265" } else { "video_codec=h264" };

    match target {
        VideoStreamTarget::Camera {
            facing,
            camera_id,
            width,
            height,
            fps,
            bitrate_mbps,
            orientation,
            ..
        } => {
            let facing_arg = match camera_id.as_deref().map(str::trim) {
                Some(id) if !id.is_empty() => format!("camera_id={id}"),
                _ => format!("camera_facing={facing}"),
            };
            shell_args.extend([
                "video_source=camera".to_string(),
                facing_arg,
                format!("camera_size={width}x{height}"),
                format!("camera_fps={fps}"),
                codec_arg.to_string(),
                format!("video_bit_rate={}", bitrate_mbps * 1_000_000),
                "audio=false".to_string(),
                "control=false".to_string(),
            ]);
            if let Some(orient) = map_capture_orientation(orientation) {
                shell_args.push(format!("capture_orientation={orient}"));
            }
        }
        VideoStreamTarget::Display {
            max_size,
            fps,
            bitrate_mbps,
            orientation,
            ..
        } => {
            let want_audio = matches!(audio_route, Some("pc") | Some("both"));
            let want_control = ctrl_slot.is_some();
            shell_args.extend([
                "video_source=display".to_string(),
                codec_arg.to_string(),
                format!("max_fps={fps}"),
                format!("video_bit_rate={}", bitrate_mbps * 1_000_000),
                format!("audio={want_audio}"),
                format!("control={want_control}"),
            ]);
            if want_audio {
                shell_args.push("audio_codec=raw".to_string());
                if audio_route == Some("both") {
                    shell_args.push("audio_source=playback".to_string());
                    shell_args.push("audio_dup=true".to_string());
                }
            }
            if *max_size > 0 {
                shell_args.push(format!("max_size={max_size}"));
            }
            if let Some(orient) = map_capture_orientation(orientation) {
                shell_args.push(format!("capture_orientation={orient}"));
            }
        }
    }

    shell_args.extend([
        "tunnel_forward=true".to_string(),
        "send_dummy_byte=true".to_string(),
        "send_device_meta=true".to_string(),
        "send_frame_meta=true".to_string(),
    ]);

    if use_low_latency_codec_opts {
        shell_args.push("video_codec_options=low-latency=1,i-frame-interval=1,max-bframes=0".to_string());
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
        serial: serial.to_string(),
        scid_prefix,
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
            invalidate_scrcpy_server_cache(serial);
            let _ = force_push_scrcpy_server(serial);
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
                Ok(false) => {}
                Err(e) if e == "stopped" => return Ok(()),
                Err(_) => {}
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    let mut sock = sock_opt.ok_or_else(|| {
        format_server_error("Timed out connecting to scrcpy-server socket", &server_logs)
    })?;

    // scrcpy-server accepts sockets strictly in order: Video -> Audio (if enabled) -> Control (if enabled).
    let audio_stop = Arc::new(AtomicBool::new(false));
    let mut audio_thread: Option<std::thread::JoinHandle<()>> = None;
    let want_audio = matches!(target, VideoStreamTarget::Display { .. })
        && matches!(audio_route, Some("pc") | Some("both"));
    if want_audio {
        if let Ok(audio_sock) = TcpStream::connect(&addr) {
            let _ = audio_sock.set_nodelay(true);
            let _ = audio_sock.set_read_timeout(Some(Duration::from_millis(1200)));
            let a_stop = Arc::clone(&audio_stop);
            audio_thread = Some(std::thread::spawn(move || {
                crate::mic_audio::run_mirror_audio_stream(audio_sock, &a_stop, &a_stop);
            }));
        }
    }
    if let Some(slot) = ctrl_slot {
        if let Ok(ctrl_sock) = TcpStream::connect(&addr) {
            let _ = ctrl_sock.set_nodelay(true);
            let _ = ctrl_sock.set_write_timeout(Some(Duration::from_millis(500)));
            *slot.lock().unwrap() = Some(ctrl_sock);
        }
    }

    let mut dev_name_buf = [0u8; 64];
    read_exact_with_stop(&mut sock, &mut dev_name_buf, stop_flag)
        .map_err(|e| format_server_error(&e, &server_logs))?;
    let dev_name = String::from_utf8_lossy(&dev_name_buf)
        .trim_end_matches('\0')
        .to_string();

    let mut codec_buf = [0u8; 4];
    read_exact_with_stop(&mut sock, &mut codec_buf, stop_flag)
        .map_err(|e| format_server_error(&e, &server_logs))?;
    let codec_id = u32::from_be_bytes(codec_buf);

    let video_codec = match codec_id {
        0x6832_3634 => VideoCodec::H264,
        0x6832_3635 => VideoCodec::Hevc,
        _ => return Err(format!("Unexpected codec_id 0x{codec_id:08X} (expected H.264/HEVC)")),
    };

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

    let (init_w, init_h, _) = target.initial_size();
    let mut decoder = H264MftDecoder::new_with_codec(
        video_codec,
        stream_w.max(16).min(init_w.max(stream_w)),
        stream_h.max(16).min(init_h.max(stream_h)),
    )?;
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
    // Avoid cloning VideoEffectsConfig (`String` fields) on every packet: check pointer/TryLock + equality
    let mut cached_fx: Option<VideoEffectsConfig> = effects.map(|e| e.lock().unwrap().clone());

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

        let mut peek_hdr = [0u8; 12];
        let has_backlog = sock_has_queued_packet(&sock, &mut peek_hdr);

        if let Some(fx_arc) = effects {
            if let Ok(guard) = fx_arc.try_lock() {
                if cached_fx.as_ref() != Some(&*guard) {
                    cached_fx = Some(guard.clone());
                }
            }
        }
        let _ = decoder.decode_packet_with_effects(
            input_slice,
            pts_100ns,
            has_backlog,
            cached_fx.as_ref(),
            |fw, fh, fpts, write_fn| on_decoded_frame(fw, fh, fpts, write_fn),
        );
    }

    decoder.flush();
    audio_stop.store(true, Ordering::Release);
    if let Some(slot) = ctrl_slot {
        *slot.lock().unwrap() = None;
    }
    if let Some(h) = audio_thread {
        let _ = h.join();
    }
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
    scid_prefix: u32,
}

impl Drop for ChildGuard<'_> {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        kill_stale_android_scrcpy_servers(&self.serial, self.scid_prefix);
    }
}
