use std::io::Write;
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Win32::System::SystemInformation::GetTickCount64;

use crate::adb::list_devices_all_transports;
use crate::av_sync::AvSyncState;
use crate::creator_studio::run_creator_studio_session;
use crate::decoder_mft::nv12_to_preview_bmp_base64;
use crate::mic_audio::{list_audio_outputs, run_phone_mic_worker};
use crate::protocol::{
    CameraConfig, CameraState, CreatorPipConfig, CreatorStudioConfig, NativeMirrorConfig,
    NativeMirrorInput, PhoneMicConfig, PhoneMicStatus, PipeRequest, PipeResponse,
    PreviewFramePayload, VideoEffectsConfig, VirtualCamStatus, PROTOCOL_VERSION,
};
use crate::scrcpy_stream::{run_scrcpy_camera_session, run_scrcpy_native_mirror_session};
use crate::shm_ring::{ShmRingProducer, WPStreamState};
use crate::vcam_host::{check_dll_registration, is_virtual_camera_supported, VirtualCamHost};

struct ActiveWorker {
    stop_flag: Arc<AtomicBool>,
    handle: JoinHandle<()>,
}

pub struct ServiceController {
    shm: Arc<Mutex<ShmRingProducer>>,
    vcam: Mutex<VirtualCamHost>,
    status: Arc<Mutex<VirtualCamStatus>>,
    effects: Arc<Mutex<VideoEffectsConfig>>,
    creator_pip: Arc<Mutex<CreatorPipConfig>>,
    mirror_ctrl: Arc<Mutex<Option<TcpStream>>>,
    worker: Mutex<Option<ActiveWorker>>,
    mic_config: Arc<Mutex<PhoneMicConfig>>,
    mic_status: Arc<Mutex<PhoneMicStatus>>,
    mic_worker: Mutex<Option<ActiveWorker>>,
    av_sync: Arc<Mutex<AvSyncState>>,
    vc_cache: Mutex<(bool, Instant)>,
    preview_slot: Arc<Mutex<Option<PreviewFramePayload>>>,
    preview_last_req_ms: Arc<AtomicU64>,
    shutdown_flag: Arc<AtomicBool>,
}

impl ServiceController {
    pub fn new(shutdown_flag: Arc<AtomicBool>) -> Result<Arc<Self>, String> {
        let shm = ShmRingProducer::open_or_create()?;
        let shm_path = shm.path().to_string_lossy().to_string();
        let vcam = VirtualCamHost::new()?;
        let dll = check_dll_registration();
        let supported = is_virtual_camera_supported();

        let initial_status = VirtualCamStatus {
            protocol_version: PROTOCOL_VERSION,
            service_pid: std::process::id(),
            state: CameraState::NotConnected,
            vcam_registered: false,
            dll_registered: dll.registered,
            dll_path: dll.dll_path,
            vcam_supported: supported,
            vcam_backend: crate::vcam_host::active_vcam_backend().to_string(),
            streaming: false,
            test_pattern_active: false,
            consumer_count: 0,
            device_serial: None,
            device_model: None,
            transport: None,
            camera_facing: "back".to_string(),
            camera_id: None,
            width: 1280,
            height: 720,
            fps: 30,
            background_mode: false,
            frames_decoded: 0,
            frames_dropped: 0,
            reconnect_attempts: 0,
            shm_path,
            last_error: None,
            effects: VideoEffectsConfig::default(),
            ai_segmentation_ready: crate::gpu_studio::find_segmentation_model_path().is_some(),
            gpu_effects_active: false,
            creator_mode: false,
            native_mirror_mode: false,
            mic: PhoneMicStatus::default(),
        };

        let ctl = Arc::new(Self {
            shm: Arc::new(Mutex::new(shm)),
            vcam: Mutex::new(vcam),
            status: Arc::new(Mutex::new(initial_status)),
            effects: Arc::new(Mutex::new(VideoEffectsConfig::default())),
            creator_pip: Arc::new(Mutex::new(CreatorPipConfig::default())),
            mirror_ctrl: Arc::new(Mutex::new(None)),
            worker: Mutex::new(None),
            mic_config: Arc::new(Mutex::new(PhoneMicConfig::default())),
            mic_status: Arc::new(Mutex::new(PhoneMicStatus::default())),
            mic_worker: Mutex::new(None),
            av_sync: Arc::new(Mutex::new(AvSyncState::new())),
            vc_cache: Mutex::new((
                list_audio_outputs().iter().any(|o| o.is_virtual_cable),
                Instant::now(),
            )),
            preview_slot: Arc::new(Mutex::new(None)),
            preview_last_req_ms: Arc::new(AtomicU64::new(0)),
            shutdown_flag,
        });

        // Heartbeat thread keeps SHM producer timestamp fresh when virtual cam is active
        let hb_ctl = ctl.clone();
        std::thread::spawn(move || {
            while !hb_ctl.shutdown_flag.load(Ordering::Acquire) {
                if let Ok(mut guard) = hb_ctl.shm.lock() {
                    guard.heartbeat();
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        });

        Ok(ctl)
    }

    pub fn shm_path_string(&self) -> String {
        self.status.lock().unwrap().shm_path.clone()
    }

    pub fn adjust_consumer_count(&self, opened: bool) {
        let mut st = self.status.lock().unwrap();
        if opened {
            st.consumer_count = st.consumer_count.saturating_add(1);
        } else {
            st.consumer_count = st.consumer_count.saturating_sub(1);
        }
        self.av_sync.lock().unwrap().set_consumer_active(st.consumer_count > 0);
    }

    fn is_virtual_cable_cached(&self, force_refresh: bool) -> bool {
        let mut guard = self.vc_cache.lock().unwrap();
        if force_refresh || guard.1.elapsed() >= Duration::from_secs(5) {
            guard.0 = list_audio_outputs().iter().any(|o| o.is_virtual_cable);
            guard.1 = Instant::now();
        }
        guard.0
    }

    pub fn snapshot_status(&self) -> VirtualCamStatus {
        let dll = check_dll_registration();
        let vcam_reg = self.vcam.lock().unwrap().is_registered();
        let mut st = self.status.lock().unwrap().clone();
        st.dll_registered = dll.registered;
        st.dll_path = dll.dll_path;
        st.vcam_registered = vcam_reg;
        st.mic = self.mic_status.lock().unwrap().clone();
        st.mic.virtual_cable_detected = self.is_virtual_cable_cached(false);
        st
    }

    pub fn handle_request(&self, req: PipeRequest) -> PipeResponse {
        match req {
            PipeRequest::Ping => PipeResponse::ok_msg("pong", Some(self.snapshot_status())),
            PipeRequest::GetStatus => PipeResponse::ok_status(self.snapshot_status()),
            PipeRequest::StartCamera { config } => match self.start_camera(config) {
                Ok(()) => PipeResponse::ok_status(self.snapshot_status()),
                Err(e) => PipeResponse::err(e, Some(self.snapshot_status())),
            },
            PipeRequest::UpdateConfig { config } => match self.start_camera(config) {
                Ok(()) => PipeResponse::ok_status(self.snapshot_status()),
                Err(e) => PipeResponse::err(e, Some(self.snapshot_status())),
            },
            PipeRequest::StopCamera => {
                self.stop_worker();
                // Keep IMFVirtualCamera registered while the service stays alive so OBS/Zoom/Teams
                // keep their active session open and immediately resume when restarted.
                let keep_registered = self.vcam.lock().unwrap().is_registered();
                let (w, h, fps) = {
                    let mut st = self.status.lock().unwrap();
                    st.streaming = false;
                    st.test_pattern_active = false;
                    st.creator_mode = false;
                    st.native_mirror_mode = false;
                    st.state = if keep_registered {
                        CameraState::CameraReady
                    } else {
                        CameraState::NotConnected
                    };
                    st.reconnect_attempts = 0;
                    st.last_error = None;
                    (st.width.max(320), st.height.max(240), st.fps.max(1))
                };
                self.shm
                    .lock()
                    .unwrap()
                    .update_state(WPStreamState::Idle, w, h, fps);
                PipeResponse::ok_status(self.snapshot_status())
            }
            PipeRequest::StartCreatorStudio { config } => match self.start_creator_studio(config) {
                Ok(()) => PipeResponse::ok_status(self.snapshot_status()),
                Err(e) => PipeResponse::err(e, Some(self.snapshot_status())),
            },
            PipeRequest::UpdateCreatorPip { pip } => {
                *self.creator_pip.lock().unwrap() = pip.sanitized();
                PipeResponse::ok_status(self.snapshot_status())
            }
            PipeRequest::StopCreatorStudio => {
                self.handle_request(PipeRequest::StopCamera)
            }
            PipeRequest::StartNativeMirror { config } => match self.start_native_mirror(config) {
                Ok(()) => PipeResponse::ok_status(self.snapshot_status()),
                Err(e) => PipeResponse::err(e, Some(self.snapshot_status())),
            },
            PipeRequest::SendMirrorInput { input } => match self.send_mirror_input(&input) {
                Ok(()) => PipeResponse::ok_msg("sent", None),
                Err(e) => PipeResponse::err(e, None),
            },
            PipeRequest::StopNativeMirror => {
                self.handle_request(PipeRequest::StopCamera)
            }
            PipeRequest::SetTestPattern {
                enabled,
                width,
                height,
                fps,
            } => {
                if !enabled {
                    return self.handle_request(PipeRequest::StopCamera);
                }
                let w = width.unwrap_or(1280);
                let h = height.unwrap_or(720);
                let f = fps.unwrap_or(30);
                match self.start_test_pattern(w, h, f) {
                    Ok(()) => PipeResponse::ok_status(self.snapshot_status()),
                    Err(e) => PipeResponse::err(e, Some(self.snapshot_status())),
                }
            }
            PipeRequest::SetBackgroundMode { enabled } => {
                self.status.lock().unwrap().background_mode = enabled;
                PipeResponse::ok_status(self.snapshot_status())
            }
            PipeRequest::SetVideoEffects { effects } => {
                let sanitized = effects.sanitized();
                let gpu_active = !sanitized.is_passthrough();
                *self.effects.lock().unwrap() = sanitized.clone();
                {
                    let mut st = self.status.lock().unwrap();
                    st.effects = sanitized;
                    st.gpu_effects_active = gpu_active;
                }
                PipeResponse::ok_status(self.snapshot_status())
            }
            PipeRequest::StartMic { config } => match self.start_mic(config) {
                Ok(()) => PipeResponse::ok_status(self.snapshot_status()),
                Err(e) => PipeResponse::err(e, Some(self.snapshot_status())),
            },
            PipeRequest::UpdateMicConfig { config } => {
                let sanitized = config.sanitized();
                *self.mic_config.lock().unwrap() = sanitized.clone();
                self.mic_status.lock().unwrap().config = sanitized;
                PipeResponse::ok_status(self.snapshot_status())
            }
            PipeRequest::StopMic => {
                self.stop_mic_worker();
                PipeResponse::ok_status(self.snapshot_status())
            }
            PipeRequest::ListAudioOutputs => {
                let outputs = list_audio_outputs();
                {
                    let mut guard = self.vc_cache.lock().unwrap();
                    guard.0 = outputs.iter().any(|o| o.is_virtual_cable);
                    guard.1 = Instant::now();
                }
                let mut resp = PipeResponse::ok_status(self.snapshot_status());
                resp.audio_outputs = Some(outputs);
                resp
            }
            PipeRequest::GetPreviewFrame => {
                self.preview_last_req_ms
                    .store(unsafe { GetTickCount64() }, Ordering::Relaxed);
                let preview = self.preview_slot.lock().unwrap().take();
                let mut resp = PipeResponse::ok_status(self.snapshot_status());
                resp.preview = preview;
                resp
            }
            PipeRequest::ShutdownService => {
                self.shutdown();
                PipeResponse::ok_msg("shutting_down", None)
            }
        }
    }

    fn stop_worker(&self) {
        self.preview_last_req_ms.store(0, Ordering::Relaxed);
        *self.mirror_ctrl.lock().unwrap() = None;
        let old = self.worker.lock().unwrap().take();
        if let Some(w) = old {
            w.stop_flag.store(true, Ordering::Release);
            let _ = w.handle.join();
        }
        *self.preview_slot.lock().unwrap() = None;
    }

    fn send_mirror_input(&self, input: &NativeMirrorInput) -> Result<(), String> {
        let bytes = input.encode_scrcpy_control_msg();
        let mut guard = self.mirror_ctrl.lock().unwrap();
        let Some(ref mut sock) = *guard else {
            return Err("Native mirror control socket not connected".to_string());
        };
        sock.write_all(&bytes)
            .map_err(|e| format!("Control write failed: {e}"))
    }

    fn stop_mic_worker(&self) {
        let old = self.mic_worker.lock().unwrap().take();
        if let Some(w) = old {
            w.stop_flag.store(true, Ordering::Release);
            let _ = w.handle.join();
        }
        {
            let mut cfg = self.mic_config.lock().unwrap();
            cfg.enabled = false;
        }
        let mut mst = self.mic_status.lock().unwrap();
        mst.running = false;
        mst.streaming = false;
        mst.peak_level = 0.0;
        mst.voice_detected = false;
        mst.config.enabled = false;
    }

    fn start_mic(&self, config: PhoneMicConfig) -> Result<(), String> {
        let mut sanitized = config.sanitized();
        sanitized.enabled = true;
        sanitized.validate()?;
        self.stop_mic_worker();

        *self.mic_config.lock().unwrap() = sanitized.clone();
        {
            let mut mst = self.mic_status.lock().unwrap();
            mst.running = true;
            mst.streaming = false;
            mst.device_serial = Some(sanitized.serial.clone());
            mst.last_error = None;
            mst.config = sanitized;
        }

        let stop_flag = Arc::new(AtomicBool::new(false));
        let worker_stop = stop_flag.clone();
        let cfg_arc = self.mic_config.clone();
        let st_arc = self.mic_status.clone();
        let sync_arc = self.av_sync.clone();
        let shutdown = self.shutdown_flag.clone();

        let handle = std::thread::spawn(move || {
            run_phone_mic_worker(cfg_arc, st_arc, sync_arc, worker_stop, shutdown);
        });
        *self.mic_worker.lock().unwrap() = Some(ActiveWorker { stop_flag, handle });
        Ok(())
    }

    fn start_test_pattern(&self, width: u32, height: u32, fps: u32) -> Result<(), String> {
        if width < 320
            || width > 3840
            || height < 240
            || height > 3840
            || (width as u64) * (height as u64) > 3840 * 2160
            || (width & 1) != 0
            || (height & 1) != 0
        {
            return Err("Invalid test pattern dimensions".to_string());
        }
        self.stop_worker();
        {
            let mut vcam = self.vcam.lock().unwrap();
            vcam.ensure_registered()?;
        }

        {
            let mut st = self.status.lock().unwrap();
            st.state = CameraState::Streaming;
            st.streaming = true;
            st.test_pattern_active = true;
            st.width = width;
            st.height = height;
            st.fps = fps.max(1);
            st.frames_decoded = 0;
            st.frames_dropped = 0;
            st.last_error = None;
        }

        let stop_flag = Arc::new(AtomicBool::new(false));
        let worker_stop = stop_flag.clone();
        let shm = self.shm.clone();
        let status = self.status.clone();
        let preview_slot = self.preview_slot.clone();
        let preview_last_req_ms = self.preview_last_req_ms.clone();
        let shutdown = self.shutdown_flag.clone();

        let handle = std::thread::spawn(move || {
            let mut idx = 0u64;
            let interval = Duration::from_nanos(1_000_000_000 / (fps.max(1) as u64));
            let mut preview_seq = 0u64;

            while !worker_stop.load(Ordering::Acquire) && !shutdown.load(Ordering::Acquire) {
                {
                    let mut guard = shm.lock().unwrap();
                    let _ = guard.write_test_pattern_frame(width, height, idx);
                    guard.update_state(WPStreamState::TestPattern, width, height, fps);
                }

                let last_req = preview_last_req_ms.load(Ordering::Relaxed);
                if last_req != 0 && unsafe { GetTickCount64() }.saturating_sub(last_req) <= 2000 {
                    // Generate small test pattern preview on demand
                    let mut tmp = vec![0u8; (width as usize) * (height as usize) * 3 / 2];
                    let y_len = (width as usize) * (height as usize);
                    tmp[..y_len].fill(((idx * 5) % 200 + 30) as u8);
                    tmp[y_len..].fill(128);
                    if let Some((pw, ph, b64)) = nv12_to_preview_bmp_base64(&tmp, width, height) {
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

                idx += 1;
                status.lock().unwrap().frames_decoded = idx;
                std::thread::sleep(interval);
            }
        });

        *self.worker.lock().unwrap() = Some(ActiveWorker { stop_flag, handle });
        Ok(())
    }

    fn start_camera(&self, config: CameraConfig) -> Result<(), String> {
        config.validate()?;
        self.stop_worker();

        let sanitized_effects = config.effects.clone().sanitized();
        let gpu_active = !sanitized_effects.is_passthrough();
        *self.effects.lock().unwrap() = sanitized_effects.clone();

        let is_portrait_orient = matches!(config.orientation.as_str(), "90° CW" | "270° CW");
        let (eff_w, eff_h) = if is_portrait_orient {
            (config.height, config.width)
        } else {
            (config.width, config.height)
        };

        {
            let mut st = self.status.lock().unwrap();
            st.state = CameraState::Initializing;
            st.test_pattern_active = false;
            st.creator_mode = false;
            st.native_mirror_mode = false;
            st.device_serial = Some(config.serial.clone());
            st.camera_facing = config.camera_facing.clone();
            st.camera_id = config.camera_id.clone();
            st.width = eff_w;
            st.height = eff_h;
            st.fps = config.fps;
            st.background_mode = config.background_mode;
            st.effects = sanitized_effects;
            st.gpu_effects_active = gpu_active;
            st.reconnect_attempts = 0;
            st.last_error = None;
        }

        // Register virtual camera session; it stays alive across temporary phone disconnects
        {
            let mut vcam = self.vcam.lock().unwrap();
            if let Err(e) = vcam.ensure_registered() {
                let mut st = self.status.lock().unwrap();
                st.state = CameraState::Error;
                st.last_error = Some(e.clone());
                return Err(e);
            }
        }

        self.shm
            .lock()
            .unwrap()
            .update_state(WPStreamState::Initializing, eff_w, eff_h, config.fps);

        let stop_flag = Arc::new(AtomicBool::new(false));
        let worker_stop = stop_flag.clone();
        let shm = self.shm.clone();
        let status = self.status.clone();
        let effects = self.effects.clone();
        let av_sync = self.av_sync.clone();
        let preview_slot = self.preview_slot.clone();
        let preview_last_req_ms = self.preview_last_req_ms.clone();
        let shutdown = self.shutdown_flag.clone();

        let handle = std::thread::spawn(move || {
            let mut active_cfg = config;
            let mut remembered_model: Option<String> = None;
            let mut backoff_ms = 1000u64;

            while !worker_stop.load(Ordering::Acquire) && !shutdown.load(Ordering::Acquire) {
                // Verify target device is online, or failover between USB and Wireless ADB for same phone model
                match list_devices_all_transports() {
                    Ok(devices) => {
                        if let Some(exact) = devices
                            .iter()
                            .find(|d| d.serial == active_cfg.serial && d.state == "device")
                        {
                            remembered_model = Some(exact.model.clone());
                            let mut st = status.lock().unwrap();
                            st.device_serial = Some(exact.serial.clone());
                            st.device_model = Some(exact.model.clone());
                            st.transport = Some(exact.transport.clone());
                        } else if let Some(ref model) = remembered_model {
                            if let Some(alt) = devices
                                .iter()
                                .find(|d| &d.model == model && d.state == "device")
                            {
                                active_cfg.serial = alt.serial.clone();
                                let mut st = status.lock().unwrap();
                                st.device_serial = Some(alt.serial.clone());
                                st.transport = Some(alt.transport.clone());
                            } else {
                                mark_reconnecting(&shm, &status, &active_cfg, "Waiting for Android device to reconnect");
                                sleep_interruptible(backoff_ms, &worker_stop, &shutdown);
                                backoff_ms = (backoff_ms + 1000).min(5000);
                                continue;
                            }
                        } else if let Some(unauth) = devices
                            .iter()
                            .find(|d| d.serial == active_cfg.serial && d.state == "unauthorized")
                        {
                            mark_unavailable(
                                &shm,
                                &status,
                                &active_cfg,
                                &format!("Device {} is unauthorized; accept USB debugging on phone", unauth.serial),
                            );
                            sleep_interruptible(2000, &worker_stop, &shutdown);
                            continue;
                        } else {
                            mark_reconnecting(&shm, &status, &active_cfg, "Device disconnected; waiting to reconnect");
                            sleep_interruptible(backoff_ms, &worker_stop, &shutdown);
                            backoff_ms = (backoff_ms + 1000).min(5000);
                            continue;
                        }
                    }
                    Err(e) => {
                        mark_unavailable(&shm, &status, &active_cfg, &e);
                        sleep_interruptible(2000, &worker_stop, &shutdown);
                        continue;
                    }
                }

                let mut on_streaming = |w: u32, h: u32, dev_name: Option<String>, ai_ready: bool| {
                    backoff_ms = 1000;
                    let mut st = status.lock().unwrap();
                    st.state = CameraState::Streaming;
                    st.streaming = true;
                    st.width = w;
                    st.height = h;
                    st.ai_segmentation_ready = ai_ready;
                    if dev_name.is_some() {
                        st.device_model = dev_name;
                    }
                    st.reconnect_attempts = 0;
                    st.last_error = None;
                };

                let mut on_frame = |decoded: u64, dropped: u64| {
                    let mut st = status.lock().unwrap();
                    st.frames_decoded = decoded;
                    st.frames_dropped = dropped;
                };

                let res = run_scrcpy_camera_session(
                    &active_cfg,
                    &effects,
                    &av_sync,
                    &worker_stop,
                    &shm,
                    &preview_slot,
                    &preview_last_req_ms,
                    &mut on_streaming,
                    &mut on_frame,
                );

                if worker_stop.load(Ordering::Acquire) || shutdown.load(Ordering::Acquire) {
                    break;
                }

                if let Err(e) = res {
                    mark_reconnecting(&shm, &status, &active_cfg, &e);
                    sleep_interruptible(backoff_ms, &worker_stop, &shutdown);
                    backoff_ms = (backoff_ms + 1000).min(5000);
                }
            }
        });

        *self.worker.lock().unwrap() = Some(ActiveWorker { stop_flag, handle });
        Ok(())
    }

    fn start_creator_studio(&self, config: CreatorStudioConfig) -> Result<(), String> {
        let cfg = config.sanitized();
        cfg.validate()?;
        self.stop_worker();

        if cfg.expose_to_vcam {
            let mut vcam = self.vcam.lock().unwrap();
            vcam.ensure_registered()?;
        }

        *self.creator_pip.lock().unwrap() = cfg.pip.clone();
        {
            let mut st = self.status.lock().unwrap();
            st.state = CameraState::Initializing;
            st.streaming = false;
            st.test_pattern_active = false;
            st.creator_mode = true;
            st.native_mirror_mode = false;
            st.device_serial = Some(cfg.serial.clone());
            st.camera_facing = cfg.camera_facing.clone();
            st.camera_id = cfg.camera_id.clone();
            st.width = cfg.output_width;
            st.height = cfg.output_height;
            st.fps = cfg.output_fps;
            st.frames_decoded = 0;
            st.frames_dropped = 0;
            st.reconnect_attempts = 0;
            st.last_error = None;
        }

        self.shm.lock().unwrap().update_state(
            WPStreamState::Initializing,
            cfg.output_width,
            cfg.output_height,
            cfg.output_fps,
        );

        let stop_flag = Arc::new(AtomicBool::new(false));
        let worker_stop = stop_flag.clone();
        let pip_arc = self.creator_pip.clone();
        let fx_arc = self.effects.clone();
        let av_sync_arc = self.av_sync.clone();
        let shutdown = self.shutdown_flag.clone();
        let shm = self.shm.clone();
        let status = self.status.clone();
        let preview_slot = self.preview_slot.clone();
        let preview_last_req_ms = self.preview_last_req_ms.clone();

        let handle = std::thread::spawn(move || {
            if let Err(e) = run_creator_studio_session(
                &cfg,
                &pip_arc,
                &fx_arc,
                &av_sync_arc,
                &worker_stop,
                &shutdown,
                &shm,
                &status,
                &preview_slot,
                &preview_last_req_ms,
            ) {
                let mut st = status.lock().unwrap();
                st.state = CameraState::Error;
                st.streaming = false;
                st.creator_mode = false;
                st.last_error = Some(e);
            }
        });

        *self.worker.lock().unwrap() = Some(ActiveWorker { stop_flag, handle });
        Ok(())
    }

    fn start_native_mirror(&self, config: NativeMirrorConfig) -> Result<(), String> {
        let cfg = config.sanitized();
        cfg.validate()?;
        self.stop_worker();

        let init_w = if cfg.max_size == 0 { 1920 } else { cfg.max_size };
        let init_h = (init_w * 9 / 16).max(480);

        {
            let mut st = self.status.lock().unwrap();
            st.state = CameraState::Initializing;
            st.streaming = false;
            st.test_pattern_active = false;
            st.creator_mode = false;
            st.native_mirror_mode = true;
            st.device_serial = Some(cfg.serial.clone());
            st.width = init_w;
            st.height = init_h;
            st.fps = cfg.fps;
            st.frames_decoded = 0;
            st.frames_dropped = 0;
            st.reconnect_attempts = 0;
            st.last_error = None;
        }

        self.shm
            .lock()
            .unwrap()
            .update_state(WPStreamState::Initializing, init_w, init_h, cfg.fps);

        let stop_flag = Arc::new(AtomicBool::new(false));
        let worker_stop = stop_flag.clone();
        let ctrl_slot = self.mirror_ctrl.clone();
        let shm = self.shm.clone();
        let status = self.status.clone();
        let av_sync = self.av_sync.clone();
        let preview_slot = self.preview_slot.clone();
        let preview_last_req_ms = self.preview_last_req_ms.clone();
        let shutdown = self.shutdown_flag.clone();

        let handle = std::thread::spawn(move || {
            let mut on_streaming = |w: u32, h: u32, dev_name: Option<String>, ai_ready: bool| {
                let mut st = status.lock().unwrap();
                st.state = CameraState::Streaming;
                st.streaming = true;
                st.native_mirror_mode = true;
                st.width = w;
                st.height = h;
                st.ai_segmentation_ready = ai_ready;
                if dev_name.is_some() {
                    st.device_model = dev_name;
                }
                st.reconnect_attempts = 0;
                st.last_error = None;
            };
            let mut on_frame = |decoded: u64, dropped: u64| {
                let mut st = status.lock().unwrap();
                st.frames_decoded = decoded;
                st.frames_dropped = dropped;
            };

            if let Err(e) = run_scrcpy_native_mirror_session(
                &cfg,
                &ctrl_slot,
                &av_sync,
                &worker_stop,
                &shm,
                &preview_slot,
                &preview_last_req_ms,
                &mut on_streaming,
                &mut on_frame,
            ) {
                if !worker_stop.load(Ordering::Acquire) && !shutdown.load(Ordering::Acquire) {
                    let mut st = status.lock().unwrap();
                    st.state = CameraState::Error;
                    st.streaming = false;
                    st.native_mirror_mode = false;
                    st.last_error = Some(e);
                }
            }
        });

        *self.worker.lock().unwrap() = Some(ActiveWorker { stop_flag, handle });
        Ok(())
    }

    pub fn shutdown(&self) {
        self.shutdown_flag.store(true, Ordering::Release);
        self.stop_mic_worker();
        self.stop_worker();
        self.vcam.lock().unwrap().stop_and_remove();
        self.shm
            .lock()
            .unwrap()
            .update_state(WPStreamState::Idle, 1280, 720, 30);
    }
}

fn mark_reconnecting(
    shm: &Arc<Mutex<ShmRingProducer>>,
    status: &Arc<Mutex<VirtualCamStatus>>,
    cfg: &CameraConfig,
    reason: &str,
) {
    shm.lock()
        .unwrap()
        .update_state(WPStreamState::Reconnecting, cfg.width, cfg.height, cfg.fps);
    let mut st = status.lock().unwrap();
    st.streaming = false;
    st.state = CameraState::Reconnecting;
    st.reconnect_attempts = st.reconnect_attempts.saturating_add(1);
    st.last_error = Some(reason.to_string());
}

fn mark_unavailable(
    shm: &Arc<Mutex<ShmRingProducer>>,
    status: &Arc<Mutex<VirtualCamStatus>>,
    cfg: &CameraConfig,
    reason: &str,
) {
    shm.lock()
        .unwrap()
        .update_state(WPStreamState::Unavailable, cfg.width, cfg.height, cfg.fps);
    let mut st = status.lock().unwrap();
    st.streaming = false;
    st.state = CameraState::TemporarilyUnavailable;
    st.last_error = Some(reason.to_string());
}

fn sleep_interruptible(ms: u64, stop: &AtomicBool, shutdown: &AtomicBool) {
    let steps = (ms / 100).max(1);
    for _ in 0..steps {
        if stop.load(Ordering::Acquire) || shutdown.load(Ordering::Acquire) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
