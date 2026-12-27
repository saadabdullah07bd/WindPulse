use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

use serde::{Deserialize, Serialize};

use crate::binaries::find_binary;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

static CACHED_PIPE_NAME: OnceLock<String> = OnceLock::new();
static OFFLINE_PROBE_CACHE: OnceLock<Mutex<Option<(CheckVcamReport, Instant)>>> = OnceLock::new();
static CAMERA_CAPS_CACHE: OnceLock<Mutex<std::collections::HashMap<String, (CameraCapabilitiesResponse, Instant)>>> = OnceLock::new();

fn invalidate_offline_probe_cache() {
    if let Some(m) = OFFLINE_PROBE_CACHE.get() {
        if let Ok(mut guard) = m.lock() {
            *guard = None;
        }
    }
}

fn default_preset() -> String {
    "off".to_string()
}
fn default_one() -> f32 {
    1.0
}
fn default_bg_blur_mode() -> String {
    "off".to_string()
}
fn default_bg_blur_strength() -> f32 {
    0.55
}
fn default_bg_preset() -> String {
    "office".to_string()
}
fn default_lut_preset() -> String {
    "none".to_string()
}
fn default_lut_intensity() -> f32 {
    0.75
}
fn default_ring_warmth() -> f32 {
    0.15
}
fn default_ring_size() -> f32 {
    0.65
}
fn default_mic_source() -> String {
    "mic-unprocessed".to_string()
}
fn default_mic_ns() -> f32 {
    0.85
}
fn default_mic_gain() -> f32 {
    1.25
}
fn default_mic_gate() -> f32 {
    0.25
}
fn default_true_sync() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PhoneMicConfig {
    pub enabled: bool,
    pub serial: String,
    #[serde(default = "default_mic_source")]
    pub source_mode: String,
    pub output_device_id: Option<String>,
    #[serde(default = "default_mic_ns")]
    pub noise_suppression: f32,
    #[serde(default = "default_mic_gain")]
    pub gain: f32,
    #[serde(default = "default_mic_gate")]
    pub noise_gate: f32,
    pub muted: bool,
    #[serde(default = "default_true_sync")]
    pub auto_sync: bool,
    #[serde(default)]
    pub sync_offset_ms: i32,
}

impl Default for PhoneMicConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            serial: String::new(),
            source_mode: default_mic_source(),
            output_device_id: None,
            noise_suppression: default_mic_ns(),
            gain: default_mic_gain(),
            noise_gate: default_mic_gate(),
            muted: false,
            auto_sync: true,
            sync_offset_ms: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioOutputDevice {
    pub id: String,
    pub name: String,
    pub is_virtual_cable: bool,
    pub is_default: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PhoneMicStatus {
    pub running: bool,
    pub streaming: bool,
    pub device_serial: Option<String>,
    pub output_device_name: Option<String>,
    pub is_virtual_cable: bool,
    pub virtual_cable_detected: bool,
    pub peak_level: f32,
    pub voice_detected: bool,
    pub packets_processed: u64,
    #[serde(default)]
    pub measured_video_latency_ms: f32,
    #[serde(default)]
    pub applied_audio_delay_ms: u32,
    #[serde(default)]
    pub pts_sync_locked: bool,
    pub last_error: Option<String>,
    pub config: PhoneMicConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoEffectsConfig {
    pub enabled: bool,
    #[serde(default = "default_preset")]
    pub preset: String,
    pub exposure: f32,
    pub brightness: f32,
    #[serde(default = "default_one")]
    pub contrast: f32,
    pub highlights: f32,
    pub shadows: f32,
    #[serde(default = "default_one")]
    pub gamma: f32,
    pub temperature: f32,
    pub tint: f32,
    #[serde(default = "default_one")]
    pub saturation: f32,
    pub vibrance: f32,
    pub sharpness: f32,
    pub skin_smooth: f32,
    pub vignette: f32,
    pub mirror_horizontal: bool,
    #[serde(default = "default_one")]
    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    #[serde(default = "default_bg_blur_mode")]
    pub bg_blur_mode: String,
    #[serde(default = "default_bg_blur_strength")]
    pub bg_blur_strength: f32,
    #[serde(default = "default_bg_preset")]
    pub bg_preset: String,
    pub bg_image_path: Option<String>,
    pub auto_frame: bool,
    #[serde(default = "default_lut_preset")]
    pub lut_preset: String,
    pub lut_path: Option<String>,
    #[serde(default = "default_lut_intensity")]
    pub lut_intensity: f32,
    #[serde(default)]
    pub ring_light_intensity: f32,
    #[serde(default = "default_ring_warmth")]
    pub ring_light_warmth: f32,
    #[serde(default = "default_ring_size")]
    pub ring_light_size: f32,
}

impl Default for VideoEffectsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: default_preset(),
            exposure: 0.0,
            brightness: 0.0,
            contrast: 1.0,
            highlights: 0.0,
            shadows: 0.0,
            gamma: 1.0,
            temperature: 0.0,
            tint: 0.0,
            saturation: 1.0,
            vibrance: 0.0,
            sharpness: 0.0,
            skin_smooth: 0.0,
            vignette: 0.0,
            mirror_horizontal: false,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            bg_blur_mode: default_bg_blur_mode(),
            bg_blur_strength: default_bg_blur_strength(),
            bg_preset: default_bg_preset(),
            bg_image_path: None,
            auto_frame: false,
            lut_preset: default_lut_preset(),
            lut_path: None,
            lut_intensity: default_lut_intensity(),
            ring_light_intensity: 0.0,
            ring_light_warmth: default_ring_warmth(),
            ring_light_size: default_ring_size(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VirtualCamConfig {
    pub serial: String,
    pub camera_facing: String,
    pub camera_id: Option<String>,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub orientation: String,
    pub torch: bool,
    pub bitrate_mbps: u32,
    pub background_mode: bool,
    #[serde(default)]
    pub effects: VideoEffectsConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VirtualCamStatus {
    pub protocol_version: u32,
    pub service_pid: u32,
    pub state: String,
    pub vcam_registered: bool,
    pub dll_registered: bool,
    pub dll_path: Option<String>,
    pub vcam_supported: bool,
    #[serde(default)]
    pub vcam_backend: String,
    pub streaming: bool,
    pub test_pattern_active: bool,
    pub consumer_count: u32,
    pub device_serial: Option<String>,
    pub device_model: Option<String>,
    pub transport: Option<String>,
    pub camera_facing: String,
    pub camera_id: Option<String>,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub background_mode: bool,
    pub frames_decoded: u64,
    pub frames_dropped: u64,
    pub reconnect_attempts: u32,
    pub shm_path: String,
    pub last_error: Option<String>,
    #[serde(default)]
    pub effects: VideoEffectsConfig,
    #[serde(default)]
    pub ai_segmentation_ready: bool,
    #[serde(default)]
    pub gpu_effects_active: bool,
    #[serde(default)]
    pub creator_mode: bool,
    #[serde(default)]
    pub native_mirror_mode: bool,
    #[serde(default)]
    pub mic: PhoneMicStatus,
}

fn default_audio_route_mirror() -> String {
    "pc".to_string()
}

fn default_true_ctrl() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NativeMirrorConfig {
    pub serial: String,
    pub max_size: u32,
    pub fps: u32,
    pub bitrate_mbps: u32,
    pub codec: String,
    pub low_latency: bool,
    #[serde(default = "default_audio_route_mirror")]
    pub audio_route: String,
    #[serde(default = "default_true_ctrl")]
    pub enable_control: bool,
}

impl Default for NativeMirrorConfig {
    fn default() -> Self {
        Self {
            serial: String::new(),
            max_size: 0,
            fps: 120,
            bitrate_mbps: 16,
            codec: "h265".to_string(),
            low_latency: true,
            audio_route: default_audio_route_mirror(),
            enable_control: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NativeMirrorInput {
    Touch {
        action: u8,
        x: i32,
        y: i32,
        width: u16,
        height: u16,
    },
    Scroll {
        x: i32,
        y: i32,
        width: u16,
        height: u16,
        hscroll: i16,
        vscroll: i16,
    },
    Keycode {
        action: u8,
        keycode: u32,
    },
    BackOrScreenOn {
        action: u8,
    },
    Text {
        text: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CreatorPipConfig {
    pub shape: String,
    pub pos_x: f32,
    pub pos_y: f32,
    pub scale: f32,
    pub cam_zoom: f32,
    pub cam_rotation_deg: f32,
    pub cam_flip_h: bool,
    pub border_width: f32,
    pub border_color: String,
    pub shadow_strength: f32,
    pub bg_color: String,
    pub screen_margin: f32,
    pub screen_radius: f32,
}

impl Default for CreatorPipConfig {
    fn default() -> Self {
        Self {
            shape: "circle".to_string(),
            pos_x: 0.84,
            pos_y: 0.78,
            scale: 0.26,
            cam_zoom: 1.0,
            cam_rotation_deg: 0.0,
            cam_flip_h: true,
            border_width: 3.5,
            border_color: "#00B4D8".to_string(),
            shadow_strength: 0.65,
            bg_color: "#0B0E14".to_string(),
            screen_margin: 0.025,
            screen_radius: 18.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CreatorStudioConfig {
    pub serial: String,
    pub screen_max_size: u32,
    pub screen_fps: u32,
    pub screen_bitrate_mbps: u32,
    pub screen_orientation: String,
    pub camera_facing: String,
    pub camera_id: Option<String>,
    pub camera_width: u32,
    pub camera_height: u32,
    pub camera_fps: u32,
    pub output_width: u32,
    pub output_height: u32,
    pub output_fps: u32,
    pub expose_to_vcam: bool,
    pub apply_cam_studio_fx: bool,
    pub pip: CreatorPipConfig,
}

impl Default for CreatorStudioConfig {
    fn default() -> Self {
        Self {
            serial: String::new(),
            screen_max_size: 1920,
            screen_fps: 30,
            screen_bitrate_mbps: 12,
            screen_orientation: "Normal".to_string(),
            camera_facing: "front".to_string(),
            camera_id: None,
            camera_width: 1280,
            camera_height: 720,
            camera_fps: 30,
            output_width: 1920,
            output_height: 1080,
            output_fps: 30,
            expose_to_vcam: true,
            apply_cam_studio_fx: false,
            pip: CreatorPipConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewFramePayload {
    pub width: u32,
    pub height: u32,
    pub format: String,
    pub seq: u64,
    pub data_base64: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VcamServiceResponse {
    pub ok: bool,
    #[serde(default)]
    pub service_running: bool,
    pub message: Option<String>,
    pub error: Option<String>,
    pub status: Option<VirtualCamStatus>,
    pub preview: Option<PreviewFramePayload>,
    #[serde(default)]
    pub audio_outputs: Option<Vec<AudioOutputDevice>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredCamera {
    pub id: String,
    pub facing: String,
    pub description: String,
    #[serde(default)]
    pub sizes: Vec<String>,
    #[serde(default)]
    pub fps_list: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CameraCapabilitiesResponse {
    pub success: bool,
    pub cameras: Vec<DiscoveredCamera>,
    pub sizes: Vec<String>,
    pub error: Option<String>,
}

#[derive(Clone, Deserialize)]
struct CheckVcamReport {
    vcam_supported: bool,
    #[serde(default)]
    mf_supported: Option<bool>,
    #[serde(default)]
    vcam_backend: Option<String>,
    dll_registered: bool,
    dll_path: Option<String>,
    control_pipe: String,
}

fn find_service_exe() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for candidate in [
                dir.join("windpulse-cam-service.exe"),
                dir.join("bin").join("windpulse-cam-service.exe"),
                dir.join("resources").join("windpulse-cam-service.exe"),
                dir.join("..").join("..").join("..").join("src-cam-service").join("target").join("release").join("windpulse-cam-service.exe"),
                dir.join("..").join("..").join("..").join("src-cam-service").join("target").join("debug").join("windpulse-cam-service.exe"),
            ] {
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }

    for rel in [
        "src-cam-service/target/release/windpulse-cam-service.exe",
        "src-cam-service/target/debug/windpulse-cam-service.exe",
        "bin/windpulse-cam-service.exe",
        "windpulse-cam-service.exe",
    ] {
        let p = PathBuf::from(rel);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

fn find_vcam_dll_named(filename: &str) -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for candidate in [
                dir.join(filename),
                dir.join("vcam").join(filename),
                dir.join("resources").join(filename),
                dir.join("..").join("..").join("..").join("vcam-dll").join("build").join("Release").join(filename),
            ] {
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }

    for rel in [
        format!("vcam-dll/build/Release/{filename}"),
        filename.to_string(),
        format!("vcam/{filename}"),
    ] {
        let p = PathBuf::from(&rel);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

fn find_vcam_dll() -> Option<PathBuf> {
    find_vcam_dll_named("windpulse_vcam.dll")
}

fn find_vcam_ds_dll() -> Option<PathBuf> {
    find_vcam_dll_named("windpulse_vcam_ds.dll")
}

fn get_control_pipe_name() -> String {
    if let Some(cached) = CACHED_PIPE_NAME.get() {
        return cached.clone();
    }

    // Prefer exact name from service --check-vcam if available
    if let Some(svc) = find_service_exe() {
        let mut cmd = Command::new(&svc);
        cmd.arg("--check-vcam");
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                if let Ok(rep) = serde_json::from_slice::<CheckVcamReport>(&out.stdout) {
                    let _ = CACHED_PIPE_NAME.set(rep.control_pipe.clone());
                    return rep.control_pipe;
                }
            }
        }
    }

    let mut cmd = Command::new("whoami");
    cmd.args(["/user", "/fo", "csv", "/nh"]);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    if let Ok(out) = cmd.output() {
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(last_comma) = text.trim().rfind(',') {
            let sid = text.trim()[last_comma + 1..].trim().trim_matches('"');
            if !sid.is_empty() {
                let clean: String = sid
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' })
                    .collect();
                let pipe = format!(r"\\.\pipe\WindPulseCamCtrl_{clean}");
                let _ = CACHED_PIPE_NAME.set(pipe.clone());
                return pipe;
            }
        }
    }

    r"\\.\pipe\WindPulseCamCtrl_default".to_string()
}

fn send_pipe_request(payload: serde_json::Value) -> Result<VcamServiceResponse, String> {
    let pipe_name = get_control_pipe_name();
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&pipe_name)
        .map_err(|e| format!("Service pipe unavailable: {e}"))?;

    let mut req_str = payload.to_string();
    req_str.push('\n');
    file.write_all(req_str.as_bytes())
        .map_err(|e| format!("Pipe write failed: {e}"))?;
    file.flush().map_err(|e| format!("Pipe flush failed: {e}"))?;

    let mut reader = BufReader::new(file);
    let mut resp_line = String::new();
    reader
        .read_line(&mut resp_line)
        .map_err(|e| format!("Pipe read failed: {e}"))?;

    let mut parsed: VcamServiceResponse =
        serde_json::from_str(resp_line.trim()).map_err(|e| format!("Invalid pipe response: {e}"))?;
    parsed.service_running = true;
    Ok(parsed)
}

fn probe_offline_status() -> VcamServiceResponse {
    let cache = OFFLINE_PROBE_CACHE.get_or_init(|| Mutex::new(None));
    let cached_report = {
        let guard = cache.lock().ok();
        guard.and_then(|g| {
            g.as_ref().and_then(|(rep, ts)| {
                if ts.elapsed() < Duration::from_secs(60) {
                    Some(rep.clone())
                } else {
                    None
                }
            })
        })
    };

    let rep_opt = if let Some(rep) = cached_report {
        Some(rep)
    } else if let Some(svc) = find_service_exe() {
        let mut cmd = Command::new(&svc);
        cmd.arg("--check-vcam");
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                if let Ok(rep) = serde_json::from_slice::<CheckVcamReport>(&out.stdout) {
                    let _ = CACHED_PIPE_NAME.set(rep.control_pipe.clone());
                    if let Ok(mut guard) = cache.lock() {
                        *guard = Some((rep.clone(), Instant::now()));
                    }
                    Some(rep)
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    if let Some(rep) = rep_opt {
        let _ = CACHED_PIPE_NAME.set(rep.control_pipe);
        return VcamServiceResponse {
            ok: true,
            service_running: false,
            message: Some("Background camera service stopped".to_string()),
            error: None,
            status: Some(VirtualCamStatus {
                protocol_version: 1,
                service_pid: 0,
                state: "not_connected".to_string(),
                vcam_registered: false,
                dll_registered: rep.dll_registered,
                dll_path: rep.dll_path,
                vcam_supported: rep.vcam_supported,
                vcam_backend: rep.vcam_backend.unwrap_or_else(|| {
                    if rep.mf_supported.unwrap_or(true) {
                        "win11_mf".to_string()
                    } else {
                        "win10_directshow".to_string()
                    }
                }),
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
                shm_path: String::new(),
                last_error: None,
                effects: VideoEffectsConfig::default(),
                ai_segmentation_ready: false,
                gpu_effects_active: false,
                creator_mode: false,
                native_mirror_mode: false,
                mic: PhoneMicStatus::default(),
            }),
            preview: None,
            audio_outputs: None,
        };
    }

    VcamServiceResponse {
        ok: false,
        service_running: false,
        message: None,
        error: Some("windpulse-cam-service.exe not found".to_string()),
        status: None,
        preview: None,
            audio_outputs: None,
    }
}

fn ensure_service_running() -> Result<(), String> {
    if send_pipe_request(serde_json::json!({ "cmd": "ping" })).is_ok() {
        return Ok(());
    }

    let svc = find_service_exe()
        .ok_or_else(|| "windpulse-cam-service.exe not found".to_string())?;

    let mut cmd = Command::new(&svc);
    if let Some(parent) = svc.parent() {
        cmd.current_dir(parent);
    }
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);

    cmd.spawn()
        .map_err(|e| format!("Failed to start windpulse-cam-service.exe: {e}"))?;

    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(100));
        if send_pipe_request(serde_json::json!({ "cmd": "ping" })).is_ok() {
            return Ok(());
        }
    }

    Err("Background camera service started but did not respond on Named Pipe".to_string())
}

#[tauri::command]
pub async fn vcam_get_status() -> VcamServiceResponse {
    tauri::async_runtime::spawn_blocking(|| {
        match send_pipe_request(serde_json::json!({ "cmd": "get_status" })) {
            Ok(resp) => resp,
            Err(_) => probe_offline_status(),
        }
    })
    .await
    .unwrap_or_else(|e| VcamServiceResponse {
        ok: false,
        service_running: false,
        message: None,
        error: Some(format!("Task error: {e}")),
        status: None,
        preview: None,
            audio_outputs: None,
    })
}

#[tauri::command]
pub async fn vcam_start(config: VirtualCamConfig) -> VcamServiceResponse {
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(e) = ensure_service_running() {
            return VcamServiceResponse {
                ok: false,
                service_running: false,
                message: None,
                error: Some(e),
                status: None,
                preview: None,
            audio_outputs: None,
            };
        }

        match send_pipe_request(serde_json::json!({ "cmd": "start_camera", "config": config })) {
            Ok(resp) => resp,
            Err(e) => VcamServiceResponse {
                ok: false,
                service_running: true,
                message: None,
                error: Some(e),
                status: None,
                preview: None,
            audio_outputs: None,
            },
        }
    })
    .await
    .unwrap_or_else(|e| VcamServiceResponse {
        ok: false,
        service_running: false,
        message: None,
        error: Some(format!("Task error: {e}")),
        status: None,
        preview: None,
            audio_outputs: None,
    })
}

#[tauri::command]
pub async fn vcam_update_config(config: VirtualCamConfig) -> VcamServiceResponse {
    tauri::async_runtime::spawn_blocking(move || {
        match send_pipe_request(serde_json::json!({ "cmd": "update_config", "config": config })) {
            Ok(resp) => resp,
            Err(e) => VcamServiceResponse {
                ok: false,
                service_running: false,
                message: None,
                error: Some(e),
                status: None,
                preview: None,
            audio_outputs: None,
            },
        }
    })
    .await
    .unwrap_or_else(|e| VcamServiceResponse {
        ok: false,
        service_running: false,
        message: None,
        error: Some(format!("Task error: {e}")),
        status: None,
        preview: None,
            audio_outputs: None,
    })
}

#[tauri::command]
pub async fn vcam_stop() -> VcamServiceResponse {
    tauri::async_runtime::spawn_blocking(|| {
        match send_pipe_request(serde_json::json!({ "cmd": "stop_camera" })) {
            Ok(resp) => resp,
            Err(_) => probe_offline_status(),
        }
    })
    .await
    .unwrap_or_else(|e| VcamServiceResponse {
        ok: false,
        service_running: false,
        message: None,
        error: Some(format!("Task error: {e}")),
        status: None,
        preview: None,
            audio_outputs: None,
    })
}

#[tauri::command]
pub async fn vcam_set_test_pattern(enabled: bool, width: u32, height: u32, fps: u32) -> VcamServiceResponse {
    tauri::async_runtime::spawn_blocking(move || {
        if enabled {
            if let Err(e) = ensure_service_running() {
                return VcamServiceResponse {
                    ok: false,
                    service_running: false,
                    message: None,
                    error: Some(e),
                    status: None,
                    preview: None,
            audio_outputs: None,
                };
            }
        }
        match send_pipe_request(serde_json::json!({
            "cmd": "set_test_pattern",
            "enabled": enabled,
            "width": width,
            "height": height,
            "fps": fps
        })) {
            Ok(resp) => resp,
            Err(e) => VcamServiceResponse {
                ok: false,
                service_running: false,
                message: None,
                error: Some(e),
                status: None,
                preview: None,
            audio_outputs: None,
            },
        }
    })
    .await
    .unwrap_or_else(|e| VcamServiceResponse {
        ok: false,
        service_running: false,
        message: None,
        error: Some(format!("Task error: {e}")),
        status: None,
        preview: None,
            audio_outputs: None,
    })
}

#[tauri::command]
pub async fn vcam_set_background_mode(enabled: bool) -> VcamServiceResponse {
    tauri::async_runtime::spawn_blocking(move || {
        match send_pipe_request(serde_json::json!({
            "cmd": "set_background_mode",
            "enabled": enabled
        })) {
            Ok(resp) => resp,
            Err(_) => probe_offline_status(),
        }
    })
    .await
    .unwrap_or_else(|e| VcamServiceResponse {
        ok: false,
        service_running: false,
        message: None,
        error: Some(format!("Task error: {e}")),
        status: None,
        preview: None,
            audio_outputs: None,
    })
}

#[tauri::command]
pub async fn vcam_set_video_effects(effects: VideoEffectsConfig) -> VcamServiceResponse {
    tauri::async_runtime::spawn_blocking(move || {
        match send_pipe_request(serde_json::json!({
            "cmd": "set_video_effects",
            "effects": effects
        })) {
            Ok(resp) => resp,
            Err(_) => probe_offline_status(),
        }
    })
    .await
    .unwrap_or_else(|e| VcamServiceResponse {
        error: Some(format!("Task error: {e}")),
        ..Default::default()
    })
}

#[tauri::command]
pub async fn vcam_start_creator_studio(config: CreatorStudioConfig) -> VcamServiceResponse {
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(e) = ensure_service_running() {
            return VcamServiceResponse {
                error: Some(e),
                ..Default::default()
            };
        }
        match send_pipe_request(serde_json::json!({
            "cmd": "start_creator_studio",
            "config": config
        })) {
            Ok(resp) => resp,
            Err(e) => VcamServiceResponse {
                service_running: true,
                error: Some(e),
                ..Default::default()
            },
        }
    })
    .await
    .unwrap_or_else(|e| VcamServiceResponse {
        error: Some(format!("Task error: {e}")),
        ..Default::default()
    })
}

#[tauri::command]
pub async fn vcam_update_creator_pip(pip: CreatorPipConfig) -> VcamServiceResponse {
    tauri::async_runtime::spawn_blocking(move || {
        match send_pipe_request(serde_json::json!({
            "cmd": "update_creator_pip",
            "pip": pip
        })) {
            Ok(resp) => resp,
            Err(_) => probe_offline_status(),
        }
    })
    .await
    .unwrap_or_else(|e| VcamServiceResponse {
        error: Some(format!("Task error: {e}")),
        ..Default::default()
    })
}

#[tauri::command]
pub async fn vcam_stop_creator_studio() -> VcamServiceResponse {
    tauri::async_runtime::spawn_blocking(|| {
        match send_pipe_request(serde_json::json!({ "cmd": "stop_creator_studio" })) {
            Ok(resp) => resp,
            Err(_) => probe_offline_status(),
        }
    })
    .await
    .unwrap_or_else(|e| VcamServiceResponse {
        error: Some(format!("Task error: {e}")),
        ..Default::default()
    })
}

#[tauri::command]
pub async fn vcam_start_native_mirror(config: NativeMirrorConfig) -> VcamServiceResponse {
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(e) = ensure_service_running() {
            return VcamServiceResponse {
                error: Some(e),
                ..Default::default()
            };
        }
        match send_pipe_request(serde_json::json!({
            "cmd": "start_native_mirror",
            "config": config
        })) {
            Ok(resp) => resp,
            Err(e) => VcamServiceResponse {
                service_running: true,
                error: Some(e),
                ..Default::default()
            },
        }
    })
    .await
    .unwrap_or_else(|e| VcamServiceResponse {
        error: Some(format!("Task error: {e}")),
        ..Default::default()
    })
}

#[tauri::command]
pub async fn vcam_stop_native_mirror() -> VcamServiceResponse {
    tauri::async_runtime::spawn_blocking(|| {
        match send_pipe_request(serde_json::json!({ "cmd": "stop_native_mirror" })) {
            Ok(resp) => resp,
            Err(_) => probe_offline_status(),
        }
    })
    .await
    .unwrap_or_else(|e| VcamServiceResponse {
        error: Some(format!("Task error: {e}")),
        ..Default::default()
    })
}

#[tauri::command]
pub async fn vcam_send_mirror_input(input: NativeMirrorInput) -> VcamServiceResponse {
    tauri::async_runtime::spawn_blocking(move || {
        match send_pipe_request(serde_json::json!({
            "cmd": "send_mirror_input",
            "input": input
        })) {
            Ok(resp) => resp,
            Err(e) => VcamServiceResponse {
                error: Some(e),
                ..Default::default()
            },
        }
    })
    .await
    .unwrap_or_else(|e| VcamServiceResponse {
        error: Some(format!("Task error: {e}")),
        ..Default::default()
    })
}

#[tauri::command]
pub async fn vcam_start_mic(config: PhoneMicConfig) -> VcamServiceResponse {
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(e) = ensure_service_running() {
            return VcamServiceResponse {
                error: Some(e),
                ..Default::default()
            };
        }
        match send_pipe_request(serde_json::json!({ "cmd": "start_mic", "config": config })) {
            Ok(resp) => resp,
            Err(e) => VcamServiceResponse {
                service_running: true,
                error: Some(e),
                ..Default::default()
            },
        }
    })
    .await
    .unwrap_or_else(|e| VcamServiceResponse {
        error: Some(format!("Task error: {e}")),
        ..Default::default()
    })
}

#[tauri::command]
pub async fn vcam_update_mic_config(config: PhoneMicConfig) -> VcamServiceResponse {
    tauri::async_runtime::spawn_blocking(move || {
        match send_pipe_request(serde_json::json!({ "cmd": "update_mic_config", "config": config })) {
            Ok(resp) => resp,
            Err(_) => probe_offline_status(),
        }
    })
    .await
    .unwrap_or_else(|e| VcamServiceResponse {
        error: Some(format!("Task error: {e}")),
        ..Default::default()
    })
}

#[tauri::command]
pub async fn vcam_stop_mic() -> VcamServiceResponse {
    tauri::async_runtime::spawn_blocking(|| {
        match send_pipe_request(serde_json::json!({ "cmd": "stop_mic" })) {
            Ok(resp) => resp,
            Err(_) => probe_offline_status(),
        }
    })
    .await
    .unwrap_or_else(|e| VcamServiceResponse {
        error: Some(format!("Task error: {e}")),
        ..Default::default()
    })
}

#[tauri::command]
pub async fn vcam_list_audio_outputs() -> VcamServiceResponse {
    tauri::async_runtime::spawn_blocking(|| {
        if let Err(e) = ensure_service_running() {
            return VcamServiceResponse {
                error: Some(e),
                ..Default::default()
            };
        }
        match send_pipe_request(serde_json::json!({ "cmd": "list_audio_outputs" })) {
            Ok(resp) => resp,
            Err(e) => VcamServiceResponse {
                error: Some(e),
                ..Default::default()
            },
        }
    })
    .await
    .unwrap_or_else(|e| VcamServiceResponse {
        error: Some(format!("Task error: {e}")),
        ..Default::default()
    })
}

#[tauri::command]
pub async fn vcam_install_vb_cable() -> VcamServiceResponse {
    tauri::async_runtime::spawn_blocking(|| {
        // Run winget elevated (VB-Audio Cable driver requires admin UAC to install kernel endpoints)
        let ps = "$p = Start-Process -FilePath 'winget' -ArgumentList 'install','-e','--id','VB-Audio.Cable','--accept-package-agreements','--accept-source-agreements' -Verb RunAs -Wait -PassThru; exit $p.ExitCode";
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", ps]);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);
        match cmd.output() {
            Ok(out) if out.status.success() => {
                let mut st = vcam_get_status_sync();
                st.message = Some("VB-Audio Virtual Cable installed! Choose CABLE Output in Zoom/Meet/OBS (a Windows restart may be needed on first install).".to_string());
                st
            }
            Ok(out) => {
                let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                VcamServiceResponse {
                    error: Some(format!("VB-Cable installation was cancelled or failed ({}). You can also download free from https://vb-audio.com/Cable/", if stderr.is_empty() { format!("code {:?}", out.status.code()) } else { stderr })),
                    ..Default::default()
                }
            }
            Err(e) => VcamServiceResponse {
                error: Some(format!("Installer launch failed ({e}). Download manually from https://vb-audio.com/Cable/")),
                ..Default::default()
            },
        }
    })
    .await
    .unwrap_or_else(|e| VcamServiceResponse {
        error: Some(format!("Task error: {e}")),
        ..Default::default()
    })
}

#[tauri::command]
pub async fn vcam_get_preview_frame() -> VcamServiceResponse {
    tauri::async_runtime::spawn_blocking(|| {
        match send_pipe_request(serde_json::json!({ "cmd": "get_preview_frame" })) {
            Ok(resp) => resp,
            Err(_) => probe_offline_status(),
        }
    })
    .await
    .unwrap_or_else(|e| VcamServiceResponse {
        ok: false,
        service_running: false,
        message: None,
        error: Some(format!("Task error: {e}")),
        status: None,
        preview: None,
            audio_outputs: None,
    })
}

#[tauri::command]
pub async fn vcam_shutdown_service() -> VcamServiceResponse {
    tauri::async_runtime::spawn_blocking(|| {
        match send_pipe_request(serde_json::json!({ "cmd": "shutdown_service" })) {
            Ok(_) => probe_offline_status(),
            Err(_) => probe_offline_status(),
        }
    })
    .await
    .unwrap_or_else(|e| VcamServiceResponse {
        ok: false,
        service_running: false,
        message: None,
        error: Some(format!("Task error: {e}")),
        status: None,
        preview: None,
            audio_outputs: None,
    })
}

#[tauri::command]
pub async fn vcam_register_dll() -> VcamServiceResponse {
    tauri::async_runtime::spawn_blocking(vcam_register_dll_blocking)
        .await
        .unwrap_or_else(|e| VcamServiceResponse {
            ok: false,
            service_running: false,
            message: None,
            error: Some(format!("Task error: {e}")),
            status: None,
            preview: None,
            audio_outputs: None,
        })
}

fn detect_mf_virtual_camera_support() -> bool {
    if let Some(svc) = find_service_exe() {
        let mut cmd = Command::new(&svc);
        cmd.arg("--check-vcam");
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                if let Ok(rep) = serde_json::from_slice::<CheckVcamReport>(&out.stdout) {
                    return rep.mf_supported.unwrap_or(true);
                }
            }
        }
    }
    true
}

fn vcam_register_dll_blocking() -> VcamServiceResponse {
    let use_win11_mf = detect_mf_virtual_camera_support();
    let (src_dll, target_filename, sibling_filename) = if use_win11_mf {
        (find_vcam_dll(), "windpulse_vcam.dll", "windpulse_vcam_ds.dll")
    } else {
        (find_vcam_ds_dll(), "windpulse_vcam_ds.dll", "windpulse_vcam.dll")
    };

    let Some(src_dll) = src_dll else {
        return VcamServiceResponse {
            ok: false,
            service_running: false,
            message: None,
            error: Some(format!("{target_filename} not found in build or install directory")),
            status: None,
            preview: None,
            audio_outputs: None,
        };
    };

    // Install into Program Files (admin-owned, non-user-writable) so Windows 11
    // CameraFrameServer (LOCAL SERVICE) trusts and loads the COM DLL without E_ACCESSDENIED,
    // and Windows 10 DirectShow filters load cleanly across all desktop apps.
    let prog_files = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
    let target_dir = PathBuf::from(&prog_files).join("WindPulse").join("vcam");
    let target_dll = target_dir.join(target_filename);
    let sibling_dll = target_dir.join(sibling_filename);

    let src_str = src_dll.to_string_lossy().replace('\'', "''");
    let dir_str = target_dir.to_string_lossy().replace('\'', "''");
    let dll_str = target_dll.to_string_lossy().replace('\'', "''");
    let sibling_str = sibling_dll.to_string_lossy().replace('\'', "''");
    let old_progdata_dll = PathBuf::from(
        std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".to_string()),
    )
    .join("WindPulse")
    .join("vcam")
    .join("windpulse_vcam.dll");
    let old_str = old_progdata_dll.to_string_lossy().replace('\'', "''");

    let elevated_cmd = if use_win11_mf {
        format!(
            "if (Test-Path '{old_str}') {{ regsvr32.exe /s /u '{old_str}' | Out-Null }}; \
             if (Test-Path '{sibling_str}') {{ regsvr32.exe /s /u '{sibling_str}' | Out-Null }}; \
             Stop-Service -Name FrameServer -Force -ErrorAction SilentlyContinue; \
             New-Item -ItemType Directory -Force -Path '{dir_str}' | Out-Null; \
             if ('{src_str}' -ne '{dll_str}') {{ Copy-Item -Path '{src_str}' -Destination '{dll_str}' -Force }}; \
             Unblock-File -Path '{dll_str}' -ErrorAction SilentlyContinue; \
             icacls '{dir_str}' /grant '*S-1-5-19:(OI)(CI)(RX)' /grant '*S-1-15-2-1:(OI)(CI)(RX)' /grant '*S-1-5-32-545:(OI)(CI)(RX)' /Q | Out-Null; \
             $r = Start-Process -FilePath 'regsvr32.exe' -ArgumentList '/s', ('\"' + '{dll_str}' + '\"') -Wait -PassThru; \
             Start-Service -Name FrameServer -ErrorAction SilentlyContinue; \
             exit $r.ExitCode"
        )
    } else {
        format!(
            "if (Test-Path '{sibling_str}') {{ regsvr32.exe /s /u '{sibling_str}' | Out-Null }}; \
             New-Item -ItemType Directory -Force -Path '{dir_str}' | Out-Null; \
             if ('{src_str}' -ne '{dll_str}') {{ Copy-Item -Path '{src_str}' -Destination '{dll_str}' -Force }}; \
             Unblock-File -Path '{dll_str}' -ErrorAction SilentlyContinue; \
             icacls '{dir_str}' /grant '*S-1-5-32-545:(OI)(CI)(RX)' /Q | Out-Null; \
             $r = Start-Process -FilePath 'regsvr32.exe' -ArgumentList '/s', ('\"' + '{dll_str}' + '\"') -Wait -PassThru; \
             exit $r.ExitCode"
        )
    };

    let encoded_bytes: Vec<u8> = elevated_cmd
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    let encoded_cmd = base64_encode_bytes(&encoded_bytes);

    let ps_launcher = format!(
        "$p = Start-Process -FilePath 'powershell.exe' -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-EncodedCommand','{encoded_cmd}' -Verb RunAs -Wait -PassThru; \
         exit $p.ExitCode"
    );

    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_launcher]);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    match cmd.output() {
        Ok(out) if out.status.success() => {
            invalidate_offline_probe_cache();
            let mut st = vcam_get_status_sync();
            st.message = Some("Virtual camera COM DLL registered in Program Files".to_string());
            st
        }
        Ok(out) => VcamServiceResponse {
            ok: false,
            service_running: false,
            message: None,
            error: Some(format!(
                "COM DLL registration failed or cancelled (code {:?}): {}",
                out.status.code(),
                String::from_utf8_lossy(&out.stderr).trim()
            )),
            status: vcam_get_status_sync().status,
            preview: None,
            audio_outputs: None,
        },
        Err(e) => VcamServiceResponse {
            ok: false,
            service_running: false,
            message: None,
            error: Some(format!("Failed to launch elevated regsvr32: {e}")),
            status: None,
            preview: None,
            audio_outputs: None,
        },
    }
}

fn vcam_get_status_sync() -> VcamServiceResponse {
    match send_pipe_request(serde_json::json!({ "cmd": "get_status" })) {
        Ok(resp) => resp,
        Err(_) => probe_offline_status(),
    }
}

fn base64_encode_bytes(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = *chunk.get(1).unwrap_or(&0) as usize;
        let b2 = *chunk.get(2).unwrap_or(&0) as usize;
        out.push(TABLE[b0 >> 2] as char);
        out.push(TABLE[((b0 & 0x03) << 4) | (b1 >> 4)] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((b1 & 0x0f) << 2) | (b2 >> 6)] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[b2 & 0x3f] as char
        } else {
            '='
        });
    }
    out
}

#[tauri::command]
pub async fn vcam_unregister_dll() -> VcamServiceResponse {
    tauri::async_runtime::spawn_blocking(vcam_unregister_dll_blocking)
        .await
        .unwrap_or_else(|e| VcamServiceResponse {
            ok: false,
            service_running: false,
            message: None,
            error: Some(format!("Task error: {e}")),
            status: None,
            preview: None,
            audio_outputs: None,
        })
}

fn vcam_unregister_dll_blocking() -> VcamServiceResponse {
    let st = vcam_get_status_sync();
    let dll_path = st
        .status
        .as_ref()
        .and_then(|s| s.dll_path.clone())
        .or_else(|| {
            if detect_mf_virtual_camera_support() {
                find_vcam_dll()
            } else {
                find_vcam_ds_dll()
            }
            .map(|p| p.to_string_lossy().to_string())
        });

    let Some(dll_str) = dll_path else {
        return VcamServiceResponse {
            ok: false,
            service_running: st.service_running,
            message: None,
            error: Some("No registered windpulse_vcam.dll path found".to_string()),
            status: st.status,
            preview: None,
            audio_outputs: None,
        };
    };

    let escaped = dll_str.replace('\'', "''");
    let ps_script = format!(
        "$p = Start-Process -FilePath 'regsvr32.exe' -ArgumentList '/s', '/u', ('\\\"' + '{escaped}' + '\\\"') -Verb RunAs -Wait -PassThru; exit $p.ExitCode"
    );
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_script]);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    match cmd.output() {
        Ok(out) if out.status.success() => {
            invalidate_offline_probe_cache();
            let mut next = vcam_get_status_sync();
            next.message = Some("Virtual camera COM DLL unregistered".to_string());
            next
        }
        Ok(out) => VcamServiceResponse {
            ok: false,
            service_running: st.service_running,
            message: None,
            error: Some(format!("Unregister failed or cancelled (code {:?})", out.status.code())),
            status: st.status,
            preview: None,
            audio_outputs: None,
        },
        Err(e) => VcamServiceResponse {
            ok: false,
            service_running: st.service_running,
            message: None,
            error: Some(format!("Failed to launch elevated regsvr32: {e}")),
            status: st.status,
            preview: None,
            audio_outputs: None,
        },
    }
}

#[tauri::command]
pub async fn vcam_list_cameras(serial: String) -> CameraCapabilitiesResponse {
    tauri::async_runtime::spawn_blocking(move || vcam_list_cameras_blocking(serial))
        .await
        .unwrap_or_else(|e| CameraCapabilitiesResponse {
            success: false,
            cameras: Vec::new(),
            sizes: Vec::new(),
            error: Some(format!("Task error: {e}")),
        })
}

fn parse_fps_list_from_desc(desc: &str) -> Vec<u32> {
    let mut fps_list = Vec::new();
    if let Some(idx) = desc.find("fps={") {
        let rest = &desc[idx + 5..];
        if let Some(end) = rest.find('}') {
            for part in rest[..end].split(',') {
                if let Ok(v) = part.trim().parse::<u32>() {
                    if (10..=60).contains(&v) && !fps_list.contains(&v) {
                        fps_list.push(v);
                    }
                }
            }
        }
    }
    fps_list.sort_unstable();
    fps_list
}

fn parse_camera_capabilities(text: &str) -> (Vec<DiscoveredCamera>, Vec<String>) {
    let mut cameras: Vec<DiscoveredCamera> = Vec::new();
    let mut all_sizes: Vec<String> = Vec::new();
    let mut in_high_speed = false;

    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("--camera-id=") {
            in_high_speed = false;
            let mut parts = rest.splitn(2, ' ');
            let id = parts.next().unwrap_or("").trim().to_string();
            let desc = parts.next().unwrap_or("").trim().to_string();
            let lower = desc.to_lowercase();
            let facing = if lower.contains("front") {
                "front"
            } else if lower.contains("external") {
                "external"
            } else {
                "back"
            }
            .to_string();
            let fps_list = parse_fps_list_from_desc(&desc);
            if !id.is_empty() {
                cameras.push(DiscoveredCamera {
                    id,
                    facing,
                    description: desc,
                    sizes: Vec::new(),
                    fps_list,
                });
            }
            continue;
        }

        if trimmed.to_lowercase().starts_with("high speed capture") {
            in_high_speed = true;
            continue;
        }

        if !in_high_speed && trimmed.starts_with('-') {
            let token = trimmed.trim_start_matches('-').trim();
            if token.contains('x') && token.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                let clean = token.split_whitespace().next().unwrap_or(token).to_string();
                if let Some(cur) = cameras.last_mut() {
                    if !cur.sizes.contains(&clean) {
                        cur.sizes.push(clean.clone());
                    }
                }
                if !all_sizes.contains(&clean) {
                    all_sizes.push(clean);
                }
            }
        }
    }

    (cameras, all_sizes)
}

fn vcam_list_cameras_blocking(serial: String) -> CameraCapabilitiesResponse {
    if serial.is_empty()
        || !serial
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '-' | '_'))
    {
        return CameraCapabilitiesResponse {
            success: false,
            cameras: Vec::new(),
            sizes: Vec::new(),
            error: Some("Invalid device serial".to_string()),
        };
    }

    let cache = CAMERA_CAPS_CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some((cached, ts)) = guard.get(&serial) {
            if ts.elapsed() < Duration::from_secs(300) && cached.success {
                return cached.clone();
            }
        }
    }

    let scrcpy = find_binary("scrcpy");
    if !scrcpy.path.exists() {
        return CameraCapabilitiesResponse {
            success: false,
            cameras: Vec::new(),
            sizes: Vec::new(),
            error: Some("scrcpy.exe not found".to_string()),
        };
    }

    // `--list-camera-sizes` outputs both `--camera-id=...` descriptors and per-camera sizes in one call.
    let mut cmd_sizes = Command::new(&scrcpy.path);
    cmd_sizes
        .args(["--serial", &serial, "--list-camera-sizes"])
        .current_dir(&scrcpy.cwd);
    #[cfg(target_os = "windows")]
    cmd_sizes.creation_flags(CREATE_NO_WINDOW);

    let (mut cameras, mut sizes) = match cmd_sizes.output() {
        Ok(out) => {
            let text = format!(
                "{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            parse_camera_capabilities(&text)
        }
        Err(e) => {
            return CameraCapabilitiesResponse {
                success: false,
                cameras: Vec::new(),
                sizes: Vec::new(),
                error: Some(format!("Failed querying phone cameras: {e}")),
            };
        }
    };

    if cameras.is_empty() {
        let mut cmd_cams = Command::new(&scrcpy.path);
        cmd_cams
            .args(["--serial", &serial, "--list-cameras"])
            .current_dir(&scrcpy.cwd);
        #[cfg(target_os = "windows")]
        cmd_cams.creation_flags(CREATE_NO_WINDOW);

        if let Ok(out) = cmd_cams.output() {
            let text = format!(
                "{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            let (fallback_cams, _) = parse_camera_capabilities(&text);
            cameras = fallback_cams;
            for cam in &mut cameras {
                if cam.sizes.is_empty() {
                    cam.sizes = sizes.clone();
                }
            }
        }
    }

    if sizes.is_empty() {
        for cam in &cameras {
            for s in &cam.sizes {
                if !sizes.contains(s) {
                    sizes.push(s.clone());
                }
            }
        }
    }

    let res = CameraCapabilitiesResponse {
        success: true,
        cameras,
        sizes,
        error: None,
    };
    if !res.cameras.is_empty() || !res.sizes.is_empty() {
        if let Ok(mut guard) = cache.lock() {
            guard.insert(serial, (res.clone(), Instant::now()));
        }
    }
    res
}

pub fn handle_ui_closing() -> bool {
    if let Ok(resp) = send_pipe_request(serde_json::json!({ "cmd": "get_status" })) {
        if let Some(status) = resp.status {
            if status.background_mode && status.streaming {
                return true;
            }
            let _ = send_pipe_request(serde_json::json!({ "cmd": "shutdown_service" }));
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::parse_camera_capabilities;

    #[test]
    fn test_parse_camera_capabilities_per_camera_sizes_and_fps() {
        let sample = "\
[server] INFO: List of cameras:
    --camera-id=0    (back, 4000x3000, fps={10, 15, 24, 30})
        - 3840x2160
        - 1920x1080
        - 1280x720
      High speed capture (--camera-high-speed):
        - 1920x1080 (fps={120, 240})
    --camera-id=1    (front, 3648x2736, fps={15, 24, 30})
        - 2400x1080
        - 1920x1080
";
        let (cams, sizes) = parse_camera_capabilities(sample);
        assert_eq!(cams.len(), 2);
        assert_eq!(cams[0].id, "0");
        assert_eq!(cams[0].facing, "back");
        assert_eq!(cams[0].sizes, vec!["3840x2160", "1920x1080", "1280x720"]);
        assert_eq!(cams[0].fps_list, vec![10, 15, 24, 30]);
        assert_eq!(cams[1].id, "1");
        assert_eq!(cams[1].facing, "front");
        assert_eq!(cams[1].sizes, vec!["2400x1080", "1920x1080"]);
        assert_eq!(cams[1].fps_list, vec![15, 24, 30]);
        assert_eq!(sizes, vec!["3840x2160", "1920x1080", "1280x720", "2400x1080"]);
    }
}
