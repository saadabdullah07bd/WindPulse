#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adb;
mod av_sync;
mod creator_studio;
mod decoder_mft;
mod gpu_profile;
mod gpu_studio;
mod ipc_pipe;
mod mic_audio;
mod protocol;
mod scrcpy_stream;
mod security;
mod service;
mod shm_ring;
mod vcam_host;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{BOOL, CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Console::{SetConsoleCtrlHandler, CTRL_CLOSE_EVENT, CTRL_LOGOFF_EVENT, CTRL_SHUTDOWN_EVENT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, PostQuitMessage,
    RegisterClassW, TranslateMessage, HWND_MESSAGE, MSG, WINDOW_EX_STYLE, WM_ENDSESSION,
    WM_QUERYENDSESSION, WNDCLASSW, WS_OVERLAPPED,
};

use crate::ipc_pipe::spawn_pipe_servers;
use crate::security::{control_pipe_name, to_wide_null};
use crate::service::ServiceController;
use crate::vcam_host::{check_dll_registration, is_virtual_camera_supported};

static GLOBAL_SHUTDOWN: OnceLock<Arc<AtomicBool>> = OnceLock::new();

unsafe extern "system" fn console_ctrl_handler(ctrl_type: u32) -> BOOL {
    if matches!(ctrl_type, CTRL_CLOSE_EVENT | CTRL_LOGOFF_EVENT | CTRL_SHUTDOWN_EVENT) {
        if let Some(flag) = GLOBAL_SHUTDOWN.get() {
            flag.store(true, Ordering::Release);
        }
        return BOOL(1);
    }
    BOOL(0)
}

unsafe extern "system" fn session_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_QUERYENDSESSION => LRESULT(1),
        WM_ENDSESSION => {
            if wparam.0 != 0 {
                if let Some(flag) = GLOBAL_SHUTDOWN.get() {
                    flag.store(true, Ordering::Release);
                }
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn spawn_session_shutdown_watcher() {
    std::thread::spawn(|| unsafe {
        let class_name = to_wide_null("WindPulseCamServiceSessionWatcher");
        let hinstance = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(session_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(class_name.as_ptr()),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            None,
            hinstance,
            None,
        );
        if hwnd.is_err() {
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--check-vcam") {
        let dll = check_dll_registration();
        let supported = is_virtual_camera_supported();
        let mf_supported = crate::vcam_host::is_mf_virtual_camera_supported();
        let backend = crate::vcam_host::active_vcam_backend();
        let ctrl_pipe = control_pipe_name();
        let report = serde_json::json!({
            "vcam_supported": supported,
            "mf_supported": mf_supported,
            "vcam_backend": backend,
            "dll_registered": dll.registered,
            "dll_path": dll.dll_path,
            "dll_exists": dll.dll_exists,
            "control_pipe": ctrl_pipe,
        });
        println!("{}", serde_json::to_string_pretty(&report).unwrap());
        return;
    }

    // Single-instance per-user mutex
    let mutex_name = to_wide_null(r"Local\WindPulseCamServiceMutex");
    let mutex = unsafe { CreateMutexW(None, true, PCWSTR(mutex_name.as_ptr())) };
    let mutex_handle = match mutex {
        Ok(h) => {
            if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                unsafe {
                    let _ = CloseHandle(h);
                }
                return;
            }
            h
        }
        Err(e) => {
            eprintln!("CreateMutexW failed: {e}");
            return;
        }
    };

    let shutdown_flag = Arc::new(AtomicBool::new(false));
    let _ = GLOBAL_SHUTDOWN.set(shutdown_flag.clone());
    unsafe {
        let _ = SetConsoleCtrlHandler(Some(console_ctrl_handler), true);
    }
    spawn_session_shutdown_watcher();

    let controller = match ServiceController::new(shutdown_flag.clone()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Failed to initialize ServiceController: {e}");
            unsafe {
                let _ = CloseHandle(mutex_handle);
            }
            return;
        }
    };

    let _pipe_threads = spawn_pipe_servers(controller.clone(), shutdown_flag.clone());

    while !shutdown_flag.load(Ordering::Acquire) {
        std::thread::sleep(Duration::from_millis(250));
    }

    controller.shutdown();
    unsafe {
        let _ = CloseHandle(mutex_handle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adb::transport_from_serial;
    use crate::decoder_mft::nv12_to_preview_bmp_base64;
    use crate::protocol::CameraConfig;
    use crate::shm_ring::{ShmRingProducer, WPStreamState, WP_SHM_MAGIC, WP_SHM_VERSION};

    #[test]
    fn test_camera_config_validation() {
        let mut cfg = CameraConfig::default();
        cfg.serial = "R5CT12345AB".to_string();
        assert!(cfg.validate().is_ok());

        cfg.serial = "192.168.1.45:5555".to_string();
        assert!(cfg.validate().is_ok());

        cfg.serial = "bad;rm -rf".to_string();
        assert!(cfg.validate().is_err());

        cfg.serial = "R5CT12345AB".to_string();
        cfg.width = 1281; // odd dimension invalid for NV12
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn test_transport_detection() {
        assert_eq!(transport_from_serial("R5CT12345AB"), "USB");
        assert_eq!(transport_from_serial("192.168.1.10:5555"), "Wireless");
        assert_eq!(transport_from_serial("adb-R5CT12345AB-xyz._adb-tls-connect._tcp"), "Wireless");
    }

    #[test]
    fn test_security_sddl_and_pipe_name() {
        let sid = security::current_user_sid_string().unwrap();
        assert!(sid.starts_with("S-1-5-"));
        let ctrl = control_pipe_name();
        assert!(ctrl.starts_with(r"\\.\pipe\WindPulseCamCtrl_"));
        let sddl1 = security::user_only_pipe_sddl().unwrap();
        let sddl2 = security::vcam_pipe_sddl().unwrap();
        assert!(sddl1.contains(&sid));
        assert!(sddl2.contains("LS"));
    }

    #[test]
    fn test_shm_ring_write_and_header() {
        let mut shm = ShmRingProducer::open_or_create().expect("create shm ring");
        assert!(shm.path().exists());
        let frame = vec![128u8; 640 * 480 * 3 / 2];
        let count = shm.write_nv12_frame(640, 480, 333_333, &frame).unwrap();
        assert_eq!(count, 1);
        shm.update_state(WPStreamState::Reconnecting, 640, 480, 30);
        let bytes = std::fs::read(shm.path()).unwrap();
        assert!(bytes.len() >= 64);
        assert_eq!(u32::from_le_bytes(bytes[0..4].try_into().unwrap()), WP_SHM_MAGIC);
        assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()), WP_SHM_VERSION);
    }

    #[test]
    fn test_nv12_preview_bmp_generation() {
        let nv12 = vec![100u8; 640 * 360 * 3 / 2];
        let (pw, ph, b64) = nv12_to_preview_bmp_base64(&nv12, 640, 360).unwrap();
        assert_eq!(pw, 480);
        assert_eq!(ph, 270);
        assert!(b64.starts_with("Qk")); // "BM" base64 prefix
    }

    #[test]
    fn test_h264_mft_decoder_initialization() {
        use windows::Win32::Media::MediaFoundation::{MFShutdown, MFStartup, MF_VERSION};
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, 0).expect("MFStartup");
        }
        {
            let dec = decoder_mft::H264MftDecoder::new(1280, 720);
            assert!(dec.is_ok(), "H264MftDecoder init failed: {:?}", dec.err());
            println!("H264MftDecoder hw_accelerated={}", dec.unwrap().is_hardware_accelerated());
        }
        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }

    #[test]
    fn test_scrcpy_wire_meta_decoding() {
        use crate::scrcpy_stream::{decode_scrcpy_meta, ScrcpyPacketKind};

        // scrcpy 5.0.1 session meta: [0x80000000, 1280, 720]
        let sess_meta = [0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00, 0x02, 0xd0];
        assert_eq!(
            decode_scrcpy_meta(sess_meta, true),
            ScrcpyPacketKind::SessionMeta {
                width: 1280,
                height: 720
            }
        );

        // scrcpy 5.0.1 config packet: flags=0x4000000000000000, size=38
        let cfg_meta = [0x40, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x26];
        assert_eq!(
            decode_scrcpy_meta(cfg_meta, true),
            ScrcpyPacketKind::Packet {
                is_config: true,
                is_keyframe: false,
                pts_100ns: 0,
                size: 38
            }
        );

        // scrcpy 5.0.1 keyframe packet: flags=0x2000..., pts=0x0022_205a_5a56 us, size=27328
        let kf_meta = [0x20, 0x00, 0x00, 0x22, 0x20, 0x5a, 0x5a, 0x56, 0x00, 0x00, 0x6a, 0xc0];
        assert_eq!(
            decode_scrcpy_meta(kf_meta, true),
            ScrcpyPacketKind::Packet {
                is_config: false,
                is_keyframe: true,
                pts_100ns: 0x0022_205a_5a56u64 * 10,
                size: 27328
            }
        );

        // scrcpy 2.x/3.x config packet: bit 63 set
        let v3_cfg = [0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x20];
        assert_eq!(
            decode_scrcpy_meta(v3_cfg, false),
            ScrcpyPacketKind::Packet {
                is_config: true,
                is_keyframe: false,
                pts_100ns: 0,
                size: 32
            }
        );
    }

    #[test]
    #[ignore = "Requires a live connected Android device via ADB"]
    fn test_live_scrcpy_camera_stream() {
        use std::sync::atomic::{AtomicBool, AtomicU64};
        use std::sync::Mutex;
        use windows::Win32::Media::MediaFoundation::{MFShutdown, MFStartup, MF_VERSION};
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

        let devices = crate::adb::list_devices_all_transports().expect("adb devices");
        let dev = devices
            .into_iter()
            .find(|d| d.state == "device")
            .expect("online adb device");

        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, 0).expect("MFStartup");
        }

        let shm = Arc::new(Mutex::new(ShmRingProducer::open_or_create().unwrap()));
        let preview_slot = Arc::new(Mutex::new(None));
        let preview_last_req_ms = Arc::new(AtomicU64::new(0));

        for (facing, w, h) in [("back", 1920, 1080), ("front", 1280, 720)] {
            let stop_flag = AtomicBool::new(false);
            let mut cfg = CameraConfig::default();
            cfg.serial = dev.serial.clone();
            cfg.camera_facing = facing.to_string();
            cfg.width = w;
            cfg.height = h;
            cfg.fps = 30;
            let fx = Arc::new(Mutex::new(crate::protocol::VideoEffectsConfig::default()));
            let av_sync = Arc::new(Mutex::new(crate::av_sync::AvSyncState::new()));

            let mut streamed_dims = (0u32, 0u32);
            let mut got_frames = 0u64;
            let mut dropped_frames = 0u64;

            let res = crate::scrcpy_stream::run_scrcpy_camera_session(
                &cfg,
                &fx,
                &av_sync,
                &stop_flag,
                &shm,
                &preview_slot,
                &preview_last_req_ms,
                &mut |sw, sh, name, _ai| {
                    streamed_dims = (sw, sh);
                    println!("LIVE STREAMING [{facing}]: {sw}x{sh} dev={name:?}");
                },
                &mut |decoded, dropped| {
                    got_frames = decoded;
                    dropped_frames = dropped;
                    if decoded >= 10 {
                        stop_flag.store(true, Ordering::Release);
                    }
                },
            );

            assert!(res.is_ok(), "live session [{facing}] failed: {:?}", res.err());
            assert_eq!(streamed_dims, (w, h));
            assert!(got_frames >= 10, "[{facing}] decoded={got_frames}, dropped={dropped_frames}");
            println!("LIVE OK [{facing} {w}x{h}]: decoded={got_frames}, dropped={dropped_frames}");
        }

        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }

    #[test]
    fn test_gpu_studio_shaders_and_winml_segmentation() {
        use std::time::Instant;
        use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0};
        use windows::Win32::Graphics::Direct3D11::{
            D3D11CreateDevice, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            D3D11_SDK_VERSION,
        };
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
        use crate::gpu_studio::GpuStudioProcessor;
        use crate::protocol::VideoEffectsConfig;

        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }

        let mut dev = None;
        let mut ctx = None;
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                None,
                D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut dev),
                None,
                Some(&mut ctx),
            )
            .expect("D3D11CreateDevice");
        }
        let dev = dev.unwrap();
        let ctx = ctx.unwrap();
        let profile = unsafe { crate::gpu_profile::profile_from_d3d11_device(&dev) };
        let mut studio = GpuStudioProcessor::new(dev.clone(), ctx, &profile).expect("GpuStudioProcessor init");
        assert!(studio.ensure_ai_loaded(), "WinML selfie_segmentation.onnx should load cleanly");

        let w = 1280u32;
        let h = 720u32;
        let mut src_nv12 = vec![128u8; (w * h * 3 / 2) as usize];
        src_nv12[..(w * h) as usize].fill(110);
        let mut dst_nv12 = vec![0u8; src_nv12.len()];

        let mut fx = VideoEffectsConfig::default();
        fx.enabled = true;
        fx.exposure = 0.25;
        fx.contrast = 1.15;
        fx.temperature = 0.2;
        fx.sharpness = 0.5;
        fx.skin_smooth = 0.4;
        fx.bg_blur_mode = "blur".to_string();
        fx.bg_blur_strength = 0.7;
        fx.auto_frame = true;

        // Warmup + timed run
        studio
            .process_cpu_nv12(&src_nv12, w, h, &fx, &mut dst_nv12)
            .expect("warmup gpu pass");
        let t0 = Instant::now();
        studio
            .process_cpu_nv12(&src_nv12, w, h, &fx, &mut dst_nv12)
            .expect("timed gpu pass");
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        println!("GPU_STUDIO_1280x720_AI_BLUR_MS={elapsed_ms:.2}");
        assert!(dst_nv12[0] >= 16 && dst_nv12[0] <= 235);

        // Verify built-in static Office virtual background + 3D LUT + Ring Light compositing
        fx.bg_blur_mode = "image".to_string();
        fx.bg_preset = "office".to_string();
        fx.bg_blur_strength = 0.25;
        fx.lut_preset = "kodak_warm".to_string();
        fx.lut_intensity = 0.75;
        fx.ring_light_intensity = 0.4;
        studio
            .process_cpu_nv12(&src_nv12, w, h, &fx, &mut dst_nv12)
            .expect("office image + LUT + ring light gpu pass");
        assert!(dst_nv12[0] >= 16 && dst_nv12[0] <= 235);

        drop(studio);
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_cube_lut_parser() {
        use crate::gpu_studio::parse_cube_lut;

        let cube = "# test\nTITLE \"Warm\"\nLUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n";
        let (n, data) = parse_cube_lut(cube).expect("valid 2x2x2 cube");
        assert_eq!(n, 2);
        assert_eq!(data.len(), 8 * 4);
        assert_eq!(data[0], 0.0);
        assert_eq!(data[data.len() - 4], 1.0);
    }

    #[test]
    fn test_scrcpy_raw_audio_codec_ids() {
        use crate::mic_audio::is_scrcpy_raw_codec_id;

        assert!(is_scrcpy_raw_codec_id(0x0072_6177)); // "\0raw" (scrcpy AudioCodec.RAW)
        assert!(is_scrcpy_raw_codec_id(0x7261_7700)); // "raw\0"
        assert!(is_scrcpy_raw_codec_id(0x7261_7720)); // "raw "
        assert!(!is_scrcpy_raw_codec_id(0x6F70_7573)); // "opus"
        assert!(!is_scrcpy_raw_codec_id(0));
        assert!(!is_scrcpy_raw_codec_id(1));
    }

    #[test]
    fn test_phone_mic_rnnoise_dsp_processing() {
        use crate::mic_audio::VoiceDsp;
        use crate::protocol::PhoneMicConfig;

        let mut dsp = VoiceDsp::new();
        let cfg = PhoneMicConfig::default();
        let mut in_mono = [0.0f32; 480];
        for (i, s) in in_mono.iter_mut().enumerate() {
            *s = ((i as f32) * 0.05).sin() * 2500.0;
        }
        let mut out_stereo = [0.0f32; 960];
        let (peak, _vad) = dsp.process_10ms(&in_mono, &cfg, &mut out_stereo);
        assert!(peak > 0.0 && peak <= 1.0);
        // Second frame after RNNoise warmup should also stay bounded
        let (peak2, _vad2) = dsp.process_10ms(&in_mono, &cfg, &mut out_stereo);
        assert!(peak2 >= 0.0 && peak2 <= 1.0);

        // Steady low-level fan/hiss noise without speech should settle to a heavily attenuated noise floor
        let mut quiet_noise = [0.0f32; 480];
        for (i, s) in quiet_noise.iter_mut().enumerate() {
            *s = (((i * 73) % 19) as f32 - 9.0) * 18.0;
        }
        let mut noise_peak = 1.0f32;
        for _ in 0..35 {
            let (p, _v) = dsp.process_10ms(&quiet_noise, &cfg, &mut out_stereo);
            noise_peak = p;
        }
        assert!(noise_peak < 0.05, "noise floor should stay suppressed, got {noise_peak}");
    }

    #[test]
    fn test_audio_sync_delay_line_priming_and_trimming() {
        use crate::mic_audio::AudioSyncDelayLine;

        let mut line = AudioSyncDelayLine::new();
        let frame = [0.25f32; 960];

        // 50ms target hold -> 5 frames (10ms each) buffered before first playback frame releases
        for _ in 0..5 {
            assert!(line.push_and_pop(&frame, 0.25, 50).is_none());
        }
        let first = line.push_and_pop(&frame, 0.25, 50);
        assert!(first.is_some());
        assert_eq!(line.current_hold_ms(), 50);
    }
}
