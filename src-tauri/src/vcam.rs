use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

use serde::{Deserialize, Serialize};

use crate::binaries::find_binary;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

static CACHED_PIPE_NAME: OnceLock<String> = OnceLock::new();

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
    pub mic: PhoneMicStatus,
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

#[derive(Deserialize)]
struct CheckVcamReport {
    vcam_supported: bool,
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

fn find_vcam_dll() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for candidate in [
                dir.join("windpulse_vcam.dll"),
                dir.join("vcam").join("windpulse_vcam.dll"),
                dir.join("resources").join("windpulse_vcam.dll"),
                dir.join("..").join("..").join("..").join("vcam-dll").join("build").join("Release").join("windpulse_vcam.dll"),
            ] {
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }

    for rel in [
        "vcam-dll/build/Release/windpulse_vcam.dll",
        "windpulse_vcam.dll",
        "vcam/windpulse_vcam.dll",
    ] {
        let p = PathBuf::from(rel);
        if p.exists() {
            return Some(p);
        }
    }
    None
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
    if let Some(svc) = find_service_exe() {
        let mut cmd = Command::new(&svc);
        cmd.arg("--check-vcam");
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                if let Ok(rep) = serde_json::from_slice::<CheckVcamReport>(&out.stdout) {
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
                            mic: PhoneMicStatus::default(),
                        }),
                        preview: None,
            audio_outputs: None,
                    };
                }
            }
        }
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

fn vcam_register_dll_blocking() -> VcamServiceResponse {
    let Some(src_dll) = find_vcam_dll() else {
        return VcamServiceResponse {
            ok: false,
            service_running: false,
            message: None,
            error: Some("windpulse_vcam.dll not found in build or install directory".to_string()),
            status: None,
            preview: None,
            audio_outputs: None,
        };
    };

    // Install into Program Files (admin-owned, non-user-writable) so Windows 11
    // CameraFrameServer (LOCAL SERVICE) trusts and loads the COM DLL without E_ACCESSDENIED.
    let prog_files = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
    let target_dir = PathBuf::from(&prog_files).join("WindPulse").join("vcam");
    let target_dll = target_dir.join("windpulse_vcam.dll");

    let src_str = src_dll.to_string_lossy().replace('\'', "''");
    let dir_str = target_dir.to_string_lossy().replace('\'', "''");
    let dll_str = target_dll.to_string_lossy().replace('\'', "''");
    let old_progdata_dll = PathBuf::from(
        std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".to_string()),
    )
    .join("WindPulse")
    .join("vcam")
    .join("windpulse_vcam.dll");
    let old_str = old_progdata_dll.to_string_lossy().replace('\'', "''");

    let elevated_cmd = format!(
        "if (Test-Path '{old_str}') {{ regsvr32.exe /s /u '{old_str}' | Out-Null }}; \
         Stop-Service -Name FrameServer -Force -ErrorAction SilentlyContinue; \
         New-Item -ItemType Directory -Force -Path '{dir_str}' | Out-Null; \
         if ('{src_str}' -ne '{dll_str}') {{ Copy-Item -Path '{src_str}' -Destination '{dll_str}' -Force }}; \
         Unblock-File -Path '{dll_str}' -ErrorAction SilentlyContinue; \
         icacls '{dir_str}' /grant '*S-1-5-19:(OI)(CI)(RX)' /grant '*S-1-15-2-1:(OI)(CI)(RX)' /grant '*S-1-5-32-545:(OI)(CI)(RX)' /Q | Out-Null; \
         $r = Start-Process -FilePath 'regsvr32.exe' -ArgumentList '/s', ('\"' + '{dll_str}' + '\"') -Wait -PassThru; \
         Start-Service -Name FrameServer -ErrorAction SilentlyContinue; \
         exit $r.ExitCode"
    );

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
        .or_else(|| find_vcam_dll().map(|p| p.to_string_lossy().to_string()));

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

    CameraCapabilitiesResponse {
        success: true,
        cameras,
        sizes,
        error: None,
    }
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

pub fn read_preview_binary_packet(last_seq: Option<u64>) -> Result<Option<Vec<u8>>, String> {
    #[cfg(target_os = "windows")]
    {
        shm_reader::read_preview_binary_packet(last_seq)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = last_seq;
        Ok(None)
    }
}

/// Downscales an NV12 plane into `[u32 magic 'WPNV', u32 dst_w, u32 dst_h, u64 seq, Y..., UV...]`
/// capped at 640px width with bilinear resampling for crisp UI GPU preview.
fn pack_downscaled_nv12_packet(
    src: &[u8],
    src_w: u32,
    src_h: u32,
    src_stride: u32,
    seq: u64,
    out: &mut Vec<u8>,
) -> Option<(u32, u32)> {
    if src_w < 2 || src_h < 2 || src_stride < src_w {
        return None;
    }
    let pw = if src_w > 640 { 640 } else { src_w } & !1;
    let ph = (((src_h as u64 * pw as u64) / src_w as u64) as u32 & !1).max(2);
    let y_len = (pw as usize) * (ph as usize);
    let uv_len = y_len / 2;
    let total_len = 20 + y_len + uv_len;

    let required_src = (src_stride as usize) * (src_h as usize * 3 / 2);
    if src.len() < required_src {
        return None;
    }

    out.clear();
    out.reserve(total_len);
    out.extend_from_slice(b"WPNV");
    out.extend_from_slice(&pw.to_le_bytes());
    out.extend_from_slice(&ph.to_le_bytes());
    out.extend_from_slice(&seq.to_le_bytes());

    let sw = src_w as usize;
    let sh = src_h as usize;
    let stride = src_stride as usize;
    let dw = pw as usize;
    let dh = ph as usize;

    // Luma Y plane (fast 8-bit fixed-point bilinear downscale)
    if dw == sw && dh == sh {
        for dy in 0..dh {
            out.extend_from_slice(&src[dy * stride..dy * stride + sw]);
        }
    } else {
        let mut x_idx = Vec::with_capacity(dw);
        let mut x_frac = Vec::with_capacity(dw);
        for dx in 0..dw {
            let fx = (dx * (sw - 1) * 256) / (dw - 1).max(1);
            let ix = fx >> 8;
            x_idx.push(ix.min(sw - 1));
            x_frac.push((fx & 0xff) as u32);
        }

        for dy in 0..dh {
            let fy = (dy * (sh - 1) * 256) / (dh - 1).max(1);
            let y0 = (fy >> 8).min(sh - 1);
            let y1 = (y0 + 1).min(sh - 1);
            let wy = (fy & 0xff) as u32;
            let iwy = 256 - wy;

            let row0 = &src[y0 * stride..y0 * stride + sw];
            let row1 = &src[y1 * stride..y1 * stride + sw];

            for i in 0..dw {
                let x0 = x_idx[i];
                let x1 = (x0 + 1).min(sw - 1);
                let wx = x_frac[i];
                let iwx = 256 - wx;

                let top = (row0[x0] as u32) * iwx + (row0[x1] as u32) * wx;
                let bot = (row1[x0] as u32) * iwx + (row1[x1] as u32) * wx;
                out.push(((top * iwy + bot * wy + 32768) >> 16) as u8);
            }
        }
    }

    // Chroma UV plane (interleaved NV12 pairs with bilinear resampling)
    let uv_base = sh * stride;
    let src_cw = sw / 2;
    let src_ch = sh / 2;
    let dst_cw = dw / 2;
    let dst_ch = dh / 2;

    if dst_cw == src_cw && dst_ch == src_ch {
        for dy in 0..dst_ch {
            out.extend_from_slice(&src[uv_base + dy * stride..uv_base + dy * stride + sw]);
        }
    } else {
        let mut cx_idx = Vec::with_capacity(dst_cw);
        let mut cx_frac = Vec::with_capacity(dst_cw);
        for dx in 0..dst_cw {
            let fx = (dx * (src_cw - 1) * 256) / (dst_cw - 1).max(1);
            let ix = fx >> 8;
            cx_idx.push(ix.min(src_cw - 1));
            cx_frac.push((fx & 0xff) as u32);
        }

        for dy in 0..dst_ch {
            let fy = (dy * (src_ch - 1) * 256) / (dst_ch - 1).max(1);
            let y0 = (fy >> 8).min(src_ch - 1);
            let y1 = (y0 + 1).min(src_ch - 1);
            let wy = (fy & 0xff) as u32;
            let iwy = 256 - wy;

            let row0 = &src[uv_base + y0 * stride..uv_base + y0 * stride + sw];
            let row1 = &src[uv_base + y1 * stride..uv_base + y1 * stride + sw];

            for i in 0..dst_cw {
                let x0 = cx_idx[i] * 2;
                let x1 = ((cx_idx[i] + 1).min(src_cw - 1)) * 2;
                let wx = cx_frac[i];
                let iwx = 256 - wx;

                let top_u = (row0[x0] as u32) * iwx + (row0[x1] as u32) * wx;
                let bot_u = (row1[x0] as u32) * iwx + (row1[x1] as u32) * wx;
                out.push(((top_u * iwy + bot_u * wy + 32768) >> 16) as u8);

                let top_v = (row0[x0 + 1] as u32) * iwx + (row0[x1 + 1] as u32) * wx;
                let bot_v = (row1[x0 + 1] as u32) * iwx + (row1[x1 + 1] as u32) * wx;
                out.push(((top_v * iwy + bot_v * wy + 32768) >> 16) as u8);
            }
        }
    }

    Some((pw, ph))
}

#[cfg(target_os = "windows")]
mod shm_reader {
    use super::pack_downscaled_nv12_packet;
    use std::ffi::c_void;
    use std::path::PathBuf;
    use std::sync::atomic::{fence, Ordering};
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    const WP_SHM_MAGIC: u32 = 0x5750_5643; // "WPVC"
    const WP_SHM_VERSION: u32 = 1;
    const WP_RING_SLOTS: u32 = 3;
    const WP_MAX_SLOT_BYTES: usize = 13 * 1024 * 1024;
    const WP_PIXFMT_NV12: u32 = 1;
    const WP_STREAM_STREAMING: u32 = 2;
    const WP_STREAM_TEST_PATTERN: u32 = 6;

    const GENERIC_READ: u32 = 0x8000_0000;
    const FILE_SHARE_READ: u32 = 0x0000_0001;
    const FILE_SHARE_WRITE: u32 = 0x0000_0002;
    const FILE_SHARE_DELETE: u32 = 0x0000_0004;
    const OPEN_EXISTING: u32 = 3;
    const FILE_ATTRIBUTE_NORMAL: u32 = 0x0000_0080;
    const PAGE_READONLY: u32 = 0x02;
    const FILE_MAP_READ: u32 = 0x0004;
    const INVALID_HANDLE_VALUE: isize = -1;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            lpFileName: *const u16,
            dwDesiredAccess: u32,
            dwShareMode: u32,
            lpSecurityAttributes: *const c_void,
            dwCreationDisposition: u32,
            dwFlagsAndAttributes: u32,
            hTemplateFile: isize,
        ) -> isize;
        fn GetFileSizeEx(hFile: isize, lpFileSize: *mut i64) -> i32;
        fn CreateFileMappingW(
            hFile: isize,
            lpFileMappingAttributes: *const c_void,
            flProtect: u32,
            dwMaximumSizeHigh: u32,
            dwMaximumSizeLow: u32,
            lpName: *const u16,
        ) -> isize;
        fn MapViewOfFile(
            hFileMappingObject: isize,
            dwDesiredAccess: u32,
            dwFileOffsetHigh: u32,
            dwFileOffsetLow: u32,
            dwNumberOfBytesToMap: usize,
        ) -> *const c_void;
        fn UnmapViewOfFile(lpBaseAddress: *const c_void) -> i32;
        fn CloseHandle(hObject: isize) -> i32;
        fn GetTickCount64() -> u64;
    }

    #[repr(C, align(64))]
    struct WPShmHeader {
        magic: u32,
        version: u32,
        slot_count: u32,
        slot_stride: u32,
        write_counter: u64,
        active_slot: u32,
        stream_state: u32,
        target_width: u32,
        target_height: u32,
        target_fps_num: u32,
        target_fps_den: u32,
        producer_heartbeat_ms: u64,
        reserved: [u8; 8],
    }

    #[repr(C, align(64))]
    struct WPShmSlot {
        seq: u64,
        timestamp_100ns: u64,
        width: u32,
        height: u32,
        stride: u32,
        data_size: u32,
        pixel_format: u32,
        flags: u32,
        reserved: [u8; 24],
        data: [u8; WP_MAX_SLOT_BYTES],
    }

    #[repr(C)]
    struct WPShmRegion {
        header: WPShmHeader,
        slots: [WPShmSlot; WP_RING_SLOTS as usize],
    }

    const _: () = assert!(std::mem::size_of::<WPShmHeader>() == 64);
    const _: () = assert!(std::mem::offset_of!(WPShmSlot, data) == 64);

    struct ShmPreviewReader {
        file: isize,
        mapping: isize,
        view: *const WPShmRegion,
        last_open_attempt: Option<Instant>,
    }

    unsafe impl Send for ShmPreviewReader {}

    impl ShmPreviewReader {
        fn new() -> Self {
            Self {
                file: INVALID_HANDLE_VALUE,
                mapping: 0,
                view: std::ptr::null(),
                last_open_attempt: None,
            }
        }

        fn close(&mut self) {
            unsafe {
                if !self.view.is_null() {
                    let _ = UnmapViewOfFile(self.view as *const c_void);
                    self.view = std::ptr::null();
                }
                if self.mapping != 0 {
                    let _ = CloseHandle(self.mapping);
                    self.mapping = 0;
                }
                if self.file != INVALID_HANDLE_VALUE {
                    let _ = CloseHandle(self.file);
                    self.file = INVALID_HANDLE_VALUE;
                }
            }
        }

        fn resolve_shm_candidates() -> Vec<PathBuf> {
            let mut list = Vec::new();
            if let Ok(prog_data) = std::env::var("ProgramData") {
                list.push(PathBuf::from(prog_data).join("WindPulse").join("shm").join("frames.bin"));
            } else {
                list.push(PathBuf::from(r"C:\ProgramData\WindPulse\shm\frames.bin"));
            }
            list.push(std::env::temp_dir().join("WindPulse").join("shm").join("frames.bin"));
            list
        }

        fn ensure_mapped(&mut self) -> bool {
            if !self.view.is_null() {
                return true;
            }
            let now = Instant::now();
            if let Some(prev) = self.last_open_attempt {
                if now.duration_since(prev) < Duration::from_millis(400) {
                    return false;
                }
            }
            self.last_open_attempt = Some(now);

            let region_size = std::mem::size_of::<WPShmRegion>();
            for candidate in Self::resolve_shm_candidates() {
                if !candidate.exists() {
                    continue;
                }
                let mut wide: Vec<u16> = candidate.to_string_lossy().encode_utf16().collect();
                wide.push(0);

                unsafe {
                    let h_file = CreateFileW(
                        wide.as_ptr(),
                        GENERIC_READ,
                        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                        std::ptr::null(),
                        OPEN_EXISTING,
                        FILE_ATTRIBUTE_NORMAL,
                        0,
                    );
                    if h_file == INVALID_HANDLE_VALUE {
                        continue;
                    }

                    let mut file_size: i64 = 0;
                    if GetFileSizeEx(h_file, &mut file_size) == 0
                        || (file_size as usize) < region_size
                    {
                        let _ = CloseHandle(h_file);
                        continue;
                    }

                    let h_map = CreateFileMappingW(
                        h_file,
                        std::ptr::null(),
                        PAGE_READONLY,
                        0,
                        0,
                        std::ptr::null(),
                    );
                    if h_map == 0 {
                        let _ = CloseHandle(h_file);
                        continue;
                    }

                    let view = MapViewOfFile(h_map, FILE_MAP_READ, 0, 0, region_size);
                    if view.is_null() {
                        let _ = CloseHandle(h_map);
                        let _ = CloseHandle(h_file);
                        continue;
                    }

                    self.file = h_file;
                    self.mapping = h_map;
                    self.view = view as *const WPShmRegion;
                    return true;
                }
            }
            false
        }

        fn read_packet(&mut self, last_seq: Option<u64>) -> Result<Option<Vec<u8>>, String> {
            if !self.ensure_mapped() || self.view.is_null() {
                return Ok(None);
            }

            unsafe {
                let region = &*self.view;
                let magic = std::ptr::read_volatile(&region.header.magic);
                let version = std::ptr::read_volatile(&region.header.version);
                let slot_count = std::ptr::read_volatile(&region.header.slot_count);
                if magic != WP_SHM_MAGIC || version != WP_SHM_VERSION || slot_count != WP_RING_SLOTS {
                    self.close();
                    return Ok(None);
                }

                fence(Ordering::Acquire);
                let stream_state = std::ptr::read_volatile(&region.header.stream_state);
                let hb = std::ptr::read_volatile(&region.header.producer_heartbeat_ms);
                let now_ms = GetTickCount64();
                if hb == 0 || now_ms.saturating_sub(hb) > 3000 {
                    self.close();
                    return Ok(None);
                }
                if stream_state != WP_STREAM_STREAMING && stream_state != WP_STREAM_TEST_PATTERN {
                    return Ok(None);
                }

                let active_slot = std::ptr::read_volatile(&region.header.active_slot);
                let start_idx = active_slot % WP_RING_SLOTS;
                let mut packet = Vec::new();

                for attempt in 0..WP_RING_SLOTS {
                    let idx = ((start_idx + WP_RING_SLOTS - attempt) % WP_RING_SLOTS) as usize;
                    let slot = &region.slots[idx];

                    let seq1 = std::ptr::read_volatile(&slot.seq);
                    fence(Ordering::Acquire);
                    let flags = std::ptr::read_volatile(&slot.flags);
                    if (seq1 & 1) != 0 || (flags & 1) == 0 {
                        continue;
                    }
                    if last_seq == Some(seq1) {
                        return Ok(None);
                    }

                    let w = std::ptr::read_volatile(&slot.width);
                    let h = std::ptr::read_volatile(&slot.height);
                    let stride = std::ptr::read_volatile(&slot.stride);
                    let data_size = std::ptr::read_volatile(&slot.data_size);
                    let pixfmt = std::ptr::read_volatile(&slot.pixel_format);

                    if w < 2
                        || h < 2
                        || (w & 1) != 0
                        || (h & 1) != 0
                        || stride < w
                        || pixfmt != WP_PIXFMT_NV12
                        || (data_size as usize) > WP_MAX_SLOT_BYTES
                    {
                        continue;
                    }

                    let src_slice = &slot.data[..(data_size as usize)];
                    if pack_downscaled_nv12_packet(src_slice, w, h, stride, seq1, &mut packet).is_none() {
                        continue;
                    }

                    fence(Ordering::Acquire);
                    let seq2 = std::ptr::read_volatile(&slot.seq);
                    if seq1 == seq2 {
                        return Ok(Some(packet));
                    }
                }
            }

            Ok(None)
        }
    }

    impl Drop for ShmPreviewReader {
        fn drop(&mut self) {
            self.close();
        }
    }

    pub fn read_preview_binary_packet(last_seq: Option<u64>) -> Result<Option<Vec<u8>>, String> {
        static READER: OnceLock<Mutex<ShmPreviewReader>> = OnceLock::new();
        let mutex = READER.get_or_init(|| Mutex::new(ShmPreviewReader::new()));
        let mut guard = mutex
            .lock()
            .map_err(|_| "Shared memory reader mutex poisoned".to_string())?;
        guard.read_packet(last_seq)
    }
}

#[cfg(test)]
mod tests {
    use super::{pack_downscaled_nv12_packet, parse_camera_capabilities};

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

    #[test]
    fn test_pack_downscaled_nv12_packet() {
        let w = 1280u32;
        let h = 720u32;
        let src = vec![42u8; (w * h * 3 / 2) as usize];
        let mut out = Vec::new();
        let (pw, ph) = pack_downscaled_nv12_packet(&src, w, h, w, 98, &mut out).unwrap();
        assert_eq!((pw, ph), (640, 360));
        assert_eq!(&out[0..4], b"WPNV");
        assert_eq!(u32::from_le_bytes(out[4..8].try_into().unwrap()), 640);
        assert_eq!(u32::from_le_bytes(out[8..12].try_into().unwrap()), 360);
        assert_eq!(u64::from_le_bytes(out[12..20].try_into().unwrap()), 98);
        assert_eq!(out.len(), 20 + 640 * 360 * 3 / 2);
        assert!(out[20..].iter().all(|&b| b == 42));
    }
}
