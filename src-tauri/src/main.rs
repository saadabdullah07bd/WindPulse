#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod binaries;
mod adb;
mod gpu;
mod scrcpy;
mod updater;
mod vcam;
mod vcam_shm;

#[cfg(all(target_os = "windows", target_env = "msvc"))]
#[used]
static _ANCHOR_WAIT_ON_ADDRESS: unsafe extern "system" fn(
    *const core::ffi::c_void,
    *const core::ffi::c_void,
    usize,
    u32,
) -> i32 = win_synch_fix::WaitOnAddress;

#[cfg(all(target_os = "windows", target_env = "msvc"))]
#[used]
static _ANCHOR_WAKE_BY_ADDRESS_ALL: unsafe extern "system" fn(*const core::ffi::c_void) =
    win_synch_fix::WakeByAddressAll;

use tauri::{GlobalShortcutManager, Manager, State, Window};
use serde::{Deserialize, Serialize};
use adb::{AdbResponse, DevicesResponse, DeviceNameResponse, MdnsResponse};
use scrcpy::{ScrcpyManager, ScrcpyStartResponse};
use binaries::find_binary;
use updater::{updater_check, updater_status, updater_download, updater_apply_and_restart, updater_open_installer, UpdaterState};
use vcam_shm::read_preview_binary_packet;
use vcam::{
    vcam_get_preview_frame, vcam_get_status, vcam_install_vb_cable, vcam_list_audio_outputs,
    vcam_list_cameras, vcam_register_dll, vcam_send_mirror_input, vcam_set_background_mode,
    vcam_set_test_pattern, vcam_set_video_effects, vcam_shutdown_service, vcam_start,
    vcam_start_creator_studio, vcam_start_mic, vcam_start_native_mirror, vcam_stop,
    vcam_stop_creator_studio, vcam_stop_mic, vcam_stop_native_mirror, vcam_unregister_dll, vcam_update_config,
    vcam_update_creator_pip, vcam_update_mic_config,
};

#[derive(Serialize, Deserialize)]
pub struct BinariesCheck {
    #[serde(rename = "scrcpyExists")]
    pub scrcpy_exists: bool,
    #[serde(rename = "adbExists")]
    pub adb_exists: bool,
}

#[tauri::command]
async fn adb_start_server() -> AdbResponse {
    tauri::async_runtime::spawn_blocking(adb::start_server)
        .await
        .unwrap_or_else(|e| AdbResponse {
            success: false,
            message: None,
            error: Some(format!("Task error: {e}")),
        })
}

#[tauri::command]
async fn adb_devices() -> DevicesResponse {
    tauri::async_runtime::spawn_blocking(adb::list_devices)
        .await
        .unwrap_or_else(|e| DevicesResponse {
            success: false,
            devices: Vec::new(),
            error: Some(format!("Task error: {e}")),
        })
}

#[tauri::command]
async fn adb_device_name(serial: String) -> DeviceNameResponse {
    tauri::async_runtime::spawn_blocking(move || adb::get_device_name(&serial))
        .await
        .unwrap_or_else(|_| DeviceNameResponse {
            success: false,
            name: String::new(),
        })
}

#[tauri::command]
async fn adb_connect(ip: String) -> AdbResponse {
    tauri::async_runtime::spawn_blocking(move || adb::connect(&ip))
        .await
        .unwrap_or_else(|e| AdbResponse {
            success: false,
            message: None,
            error: Some(format!("Task error: {e}")),
        })
}

#[tauri::command]
async fn adb_tcpip(serial: String) -> AdbResponse {
    tauri::async_runtime::spawn_blocking(move || adb::tcpip(&serial))
        .await
        .unwrap_or_else(|e| AdbResponse {
            success: false,
            message: None,
            error: Some(format!("Task error: {e}")),
        })
}

#[tauri::command]
async fn adb_reconnect_saved(ips: Vec<String>, force: Option<bool>) -> DevicesResponse {
    tauri::async_runtime::spawn_blocking(move || adb::reconnect_saved(ips, force.unwrap_or(false)))
        .await
        .unwrap_or_else(|e| DevicesResponse {
            success: false,
            devices: Vec::new(),
            error: Some(format!("Task error: {e}")),
        })
}

#[tauri::command]
async fn adb_disconnect(serial: String) -> AdbResponse {
    tauri::async_runtime::spawn_blocking(move || adb::disconnect(&serial))
        .await
        .unwrap_or_else(|e| AdbResponse {
            success: false,
            message: None,
            error: Some(format!("Task error: {e}")),
        })
}

#[tauri::command]
async fn adb_pair(address: String, code: String) -> AdbResponse {
    tauri::async_runtime::spawn_blocking(move || adb::pair(&address, &code))
        .await
        .unwrap_or_else(|e| AdbResponse {
            success: false,
            message: None,
            error: Some(format!("Task error: {e}")),
        })
}

#[tauri::command]
async fn adb_wake_up(serial: String) -> AdbResponse {
    tauri::async_runtime::spawn_blocking(move || adb::wake_device(&serial))
        .await
        .unwrap_or_else(|e| AdbResponse {
            success: false,
            message: None,
            error: Some(format!("Task error: {e}")),
        })
}

#[tauri::command]
async fn adb_mdns_services() -> MdnsResponse {
    tauri::async_runtime::spawn_blocking(adb::mdns_services)
        .await
        .unwrap_or_else(|e| MdnsResponse {
            success: false,
            services: Vec::new(),
            error: Some(format!("Task error: {e}")),
        })
}

#[tauri::command]
async fn get_gpu_profile() -> gpu::GpuProfileInfo {
    tauri::async_runtime::spawn_blocking(gpu::detect_gpu_profile)
        .await
        .unwrap_or_default()
}

#[tauri::command]
async fn check_binaries() -> BinariesCheck {
    tauri::async_runtime::spawn_blocking(|| {
        let scrcpy = find_binary("scrcpy");
        let adb = find_binary("adb");
        BinariesCheck {
            scrcpy_exists: scrcpy.path.exists(),
            adb_exists: adb.path.exists(),
        }
    })
    .await
    .unwrap_or(BinariesCheck {
        scrcpy_exists: false,
        adb_exists: false,
    })
}

#[tauri::command]
async fn scrcpy_start(
    args: Vec<String>,
    window: Window,
    manager: State<'_, ScrcpyManager>,
) -> Result<ScrcpyStartResponse, String> {
    let mgr = manager.inner().clone();
    tauri::async_runtime::spawn_blocking(move || mgr.start(args, window))
        .await
        .map_err(|e| format!("Task error: {e}"))
}

#[tauri::command]
async fn scrcpy_stop(id: u32, manager: State<'_, ScrcpyManager>) -> Result<bool, String> {
    let mgr = manager.inner().clone();
    tauri::async_runtime::spawn_blocking(move || mgr.stop(id))
        .await
        .map_err(|e| format!("Task error: {e}"))
}

#[tauri::command]
async fn scrcpy_stop_all(manager: State<'_, ScrcpyManager>) -> Result<bool, String> {
    let mgr = manager.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        mgr.stop_all();
        true
    })
    .await
    .map_err(|e| format!("Task error: {e}"))
}

#[tauri::command]
fn scrcpy_active_count(manager: State<ScrcpyManager>) -> usize {
    manager.active_count()
}

#[tauri::command]
async fn vcam_open_preview_window(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(existing) = app.get_window("vcam-preview") {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(());
    }
    tauri::WindowBuilder::new(
        &app,
        "vcam-preview",
        tauri::WindowUrl::App("index.html#/preview".into()),
    )
    .title("WindPulse Virtual Camera Preview")
    .inner_size(960.0, 560.0)
    .min_inner_size(420.0, 280.0)
    .resizable(true)
    .decorations(true)
    .build()
    .map(|_| ())
    .map_err(|e| format!("Failed to open preview window: {e}"))
}

#[tauri::command]
async fn vcam_open_mini_window(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(existing) = app.get_window("vcam-mini") {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(());
    }
    tauri::WindowBuilder::new(
        &app,
        "vcam-mini",
        tauri::WindowUrl::App("index.html#/mini".into()),
    )
    .title("WindPulse Mini Studio")
    .inner_size(340.0, 152.0)
    .always_on_top(true)
    .resizable(false)
    .decorations(false)
    .build()
    .map(|_| ())
    .map_err(|e| format!("Failed to open mini controller: {e}"))
}

#[tauri::command]
async fn vcam_toggle_ring_light_window(app: tauri::AppHandle, enabled: bool) -> Result<bool, String> {
    if !enabled {
        if let Some(existing) = app.get_window("vcam-ringlight") {
            let _ = existing.close();
        }
        return Ok(false);
    }
    if let Some(existing) = app.get_window("vcam-ringlight") {
        let _ = existing.show();
        return Ok(true);
    }
    let win = tauri::WindowBuilder::new(
        &app,
        "vcam-ringlight",
        tauri::WindowUrl::App("index.html#/ringlight".into()),
    )
    .title("WindPulse Ring Light")
    .maximized(true)
    .always_on_top(true)
    .decorations(false)
    .transparent(true)
    .skip_taskbar(true)
    .build()
    .map_err(|e| format!("Failed to open ring light overlay: {e}"))?;
    let _ = win.set_ignore_cursor_events(true);
    Ok(true)
}

fn main() {
    let scrcpy_manager = ScrcpyManager::new();
    let updater_state = UpdaterState::new();

    tauri::Builder::default()
        .manage(scrcpy_manager)
        .manage(updater_state)
        .register_uri_scheme_protocol("wpreview", |_app, req| {
            let last_seq = req.uri().split('?').nth(1).and_then(|q| {
                q.split('&')
                    .find_map(|kv| kv.strip_prefix("last_seq=").and_then(|v| v.parse::<u64>().ok()))
            });

            match read_preview_binary_packet(last_seq) {
                Ok(Some(bytes)) => tauri::http::ResponseBuilder::new()
                    .status(200)
                    .header("Content-Type", "application/octet-stream")
                    .header("Access-Control-Allow-Origin", "*")
                    .header("Cache-Control", "no-store")
                    .body(bytes),
                _ => tauri::http::ResponseBuilder::new()
                    .status(204)
                    .header("Access-Control-Allow-Origin", "*")
                    .header("Cache-Control", "no-store")
                    .body(Vec::new()),
            }
        })
        .setup(|app| {
            updater::start_auto_update_worker(app.handle());
            std::thread::spawn(|| {
                let _ = adb::start_server();
            });

            // Global OS-wide hotkeys for instant mute, blur/scene toggle & stream toggle during Zoom/OBS calls
            let mut gsm = app.global_shortcut_manager();
            let app_m = app.handle();
            let _ = gsm.register("Alt+Shift+M", move || {
                let _ = app_m.emit_all("vcam:hotkey", "toggle-mic-mute");
            });
            let app_b = app.handle();
            let _ = gsm.register("Alt+Shift+B", move || {
                let _ = app_b.emit_all("vcam:hotkey", "toggle-blur");
            });
            let app_v = app.handle();
            let _ = gsm.register("Alt+Shift+V", move || {
                let _ = app_v.emit_all("vcam:hotkey", "toggle-stream");
            });

            Ok(())
        })
        .on_window_event(|event| {
            if let tauri::WindowEvent::Destroyed = event.event() {
                if event.window().label() == "main" {
                    let manager = event.window().state::<ScrcpyManager>();
                    manager.stop_all();
                    let kept_vcam_bg = vcam::handle_ui_closing();
                    if !kept_vcam_bg {
                        adb::kill_server();
                    }
                    for label in ["vcam-preview", "vcam-mini", "vcam-ringlight"] {
                        if let Some(sub) = event.window().app_handle().get_window(label) {
                            let _ = sub.close();
                        }
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            adb_start_server,
            adb_devices,
            adb_device_name,
            adb_connect,
            adb_tcpip,
            adb_reconnect_saved,
            adb_disconnect,
            adb_pair,
            adb_wake_up,
            adb_mdns_services,
            get_gpu_profile,
            check_binaries,
            scrcpy_start,
            scrcpy_stop,
            scrcpy_stop_all,
            scrcpy_active_count,
            updater_check,
            updater_status,
            updater_download,
            updater_apply_and_restart,
            updater_open_installer,
            vcam_get_status,
            vcam_start,
            vcam_update_config,
            vcam_stop,
            vcam_set_test_pattern,
            vcam_set_background_mode,
            vcam_set_video_effects,
            vcam_start_creator_studio,
            vcam_update_creator_pip,
            vcam_stop_creator_studio,
            vcam_start_native_mirror,
            vcam_send_mirror_input,
            vcam_stop_native_mirror,
            vcam_start_mic,
            vcam_update_mic_config,
            vcam_stop_mic,
            vcam_list_audio_outputs,
            vcam_install_vb_cable,
            vcam_get_preview_frame,
            vcam_shutdown_service,
            vcam_register_dll,
            vcam_unregister_dll,
            vcam_list_cameras,
            vcam_open_preview_window,
            vcam_open_mini_window,
            vcam_toggle_ring_light_window,
        ])
        .run(tauri::generate_context!())
        .expect("error while running windpulse application");
}
