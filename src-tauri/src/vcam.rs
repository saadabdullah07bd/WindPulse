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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewFramePayload {
    pub width: u32,
    pub height: u32,
    pub format: String,
    pub seq: u64,
    pub data_base64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcamServiceResponse {
    pub ok: bool,
    #[serde(default)]
    pub service_running: bool,
    pub message: Option<String>,
    pub error: Option<String>,
    pub status: Option<VirtualCamStatus>,
    pub preview: Option<PreviewFramePayload>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredCamera {
    pub id: String,
    pub facing: String,
    pub description: String,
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
                            background_mode: true,
                            frames_decoded: 0,
                            frames_dropped: 0,
                            reconnect_attempts: 0,
                            shm_path: String::new(),
                            last_error: None,
                        }),
                        preview: None,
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
        },
        Err(e) => VcamServiceResponse {
            ok: false,
            service_running: false,
            message: None,
            error: Some(format!("Failed to launch elevated regsvr32: {e}")),
            status: None,
            preview: None,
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
        },
        Err(e) => VcamServiceResponse {
            ok: false,
            service_running: st.service_running,
            message: None,
            error: Some(format!("Failed to launch elevated regsvr32: {e}")),
            status: st.status,
            preview: None,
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

    let mut cmd_cams = Command::new(&scrcpy.path);
    cmd_cams
        .args(["--serial", &serial, "--list-cameras"])
        .current_dir(&scrcpy.cwd);
    #[cfg(target_os = "windows")]
    cmd_cams.creation_flags(CREATE_NO_WINDOW);

    let mut cameras = Vec::new();
    if let Ok(out) = cmd_cams.output() {
        let text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        for line in text.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("--camera-id=") {
                let mut parts = rest.splitn(2, ' ');
                let id = parts.next().unwrap_or("").trim().to_string();
                let desc = parts.next().unwrap_or("").trim().to_string();
                let facing = if desc.to_lowercase().contains("front") {
                    "front"
                } else if desc.to_lowercase().contains("external") {
                    "external"
                } else {
                    "back"
                }
                .to_string();
                if !id.is_empty() {
                    cameras.push(DiscoveredCamera {
                        id,
                        facing,
                        description: desc,
                    });
                }
            }
        }
    }

    let mut cmd_sizes = Command::new(&scrcpy.path);
    cmd_sizes
        .args(["--serial", &serial, "--list-camera-sizes"])
        .current_dir(&scrcpy.cwd);
    #[cfg(target_os = "windows")]
    cmd_sizes.creation_flags(CREATE_NO_WINDOW);

    let mut sizes = Vec::new();
    if let Ok(out) = cmd_sizes.output() {
        let text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('-') {
                let token = trimmed.trim_start_matches('-').trim();
                if token.contains('x') && token.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                    let clean = token.split_whitespace().next().unwrap_or(token).to_string();
                    if !sizes.contains(&clean) {
                        sizes.push(clean);
                    }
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

pub fn handle_ui_closing() {
    if let Ok(resp) = send_pipe_request(serde_json::json!({ "cmd": "get_status" })) {
        if let Some(status) = resp.status {
            if !status.background_mode {
                let _ = send_pipe_request(serde_json::json!({ "cmd": "shutdown_service" }));
            }
        }
    }
}
