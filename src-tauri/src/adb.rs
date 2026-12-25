use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::process::Command;
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use serde::{Deserialize, Serialize};
use regex::Regex;
use crate::binaries::find_binary;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DeviceInfo {
    pub serial: String,
    pub state: String,
    pub model: String,
    pub name: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MdnsService {
    pub name: String,
    pub r#type: String,
    pub address: String,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct AdbResponse {
    pub success: bool,
    pub message: Option<String>,
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct DevicesResponse {
    pub success: bool,
    pub devices: Vec<DeviceInfo>,
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct DeviceNameResponse {
    pub success: bool,
    pub name: String,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct MdnsResponse {
    pub success: bool,
    pub services: Vec<MdnsService>,
    pub error: Option<String>,
}

pub fn run_adb_cmd(args: &[&str]) -> Result<String, String> {
    let adb = find_binary("adb");
    let mut cmd = Command::new(&adb.path);
    cmd.args(args);
    cmd.current_dir(&adb.cwd);
    cmd.env("ADB_MDNS_AUTO_CONNECT", "all");

    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW

    let output = cmd.output().map_err(|e| format!("Failed to execute adb: {}", e))?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if output.status.success() {
        Ok(stdout)
    } else {
        let err_msg = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("Process exited with status {:?}", output.status.code())
        };
        Err(err_msg)
    }
}

pub fn start_server() -> AdbResponse {
    match run_adb_cmd(&["start-server"]) {
        Ok(msg) => AdbResponse {
            success: true,
            message: Some(msg),
            error: None,
        },
        Err(_) => {
            let _ = run_adb_cmd(&["kill-server"]);
            match run_adb_cmd(&["start-server"]) {
                Ok(msg) => AdbResponse {
                    success: true,
                    message: Some(msg),
                    error: None,
                },
                Err(e) => AdbResponse {
                    success: false,
                    message: None,
                    error: Some(e),
                },
            }
        }
    }
}

fn mdns_connect_cooldown() -> &'static Mutex<HashMap<String, Instant>> {
    static COOLDOWN: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    COOLDOWN.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Queries the local ADB daemon directly over TCP 127.0.0.1:5037 using ADB's host protocol,
/// avoiding spawning short-lived `adb.exe` child processes on high-frequency polls.
fn adb_host_query(command: &str) -> Result<String, String> {
    let addr: SocketAddr = ([127, 0, 0, 1], 5037).into();
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(800))
        .map_err(|e| format!("adb tcp connect failed: {}", e))?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(800)));

    let frame = format!("{:04x}{}", command.len(), command);
    stream
        .write_all(frame.as_bytes())
        .map_err(|e| format!("adb tcp write failed: {}", e))?;

    let mut status = [0u8; 4];
    stream
        .read_exact(&mut status)
        .map_err(|e| format!("adb tcp status read failed: {}", e))?;

    let mut len_buf = [0u8; 4];
    stream
        .read_exact(&mut len_buf)
        .map_err(|e| format!("adb tcp length read failed: {}", e))?;
    let len_str = std::str::from_utf8(&len_buf).unwrap_or("0000");
    let payload_len = usize::from_str_radix(len_str, 16)
        .map_err(|e| format!("adb tcp invalid length header '{}': {}", len_str, e))?;

    let mut payload = vec![0u8; payload_len.min(1024 * 1024)];
    if !payload.is_empty() {
        stream
            .read_exact(&mut payload)
            .map_err(|e| format!("adb tcp payload read failed: {}", e))?;
    }
    let text = String::from_utf8_lossy(&payload).to_string();

    if &status == b"OKAY" {
        Ok(text)
    } else {
        Err(text)
    }
}

fn parse_devices_lines(raw: &str, skip_header: bool) -> Vec<DeviceInfo> {
    let mut devices = Vec::new();
    let model_regex = Regex::new(r"model:(\S+)").unwrap();
    let device_regex = Regex::new(r"device:(\S+)").unwrap();
    let line_regex = Regex::new(r"^(\S+)\s+(device|unauthorized|offline)\s*(.*)").unwrap();

    for line in raw.lines().skip(if skip_header { 1 } else { 0 }) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(caps) = line_regex.captures(trimmed) {
            let serial = caps[1].to_string();
            let state = caps[2].to_string();
            let info = caps.get(3).map(|m| m.as_str()).unwrap_or("");

            let model = model_regex
                .captures(info)
                .map(|c| c[1].to_string())
                .unwrap_or_else(|| serial.clone());

            let name = device_regex
                .captures(info)
                .map(|c| c[1].to_string())
                .unwrap_or_else(|| model.clone());

            // Deduplicate by exact serial so both USB and Wireless transports can coexist
            if !devices.iter().any(|d: &DeviceInfo| d.serial == serial) {
                devices.push(DeviceInfo {
                    serial,
                    state,
                    model,
                    name,
                });
            }
        }
    }
    devices
}

pub fn list_devices() -> DevicesResponse {
    // 1. Read connected devices first via zero-spawn localhost TCP query.
    let initial = adb_host_query("host:devices-l")
        .map(|raw| parse_devices_lines(&raw, false))
        .or_else(|_| run_adb_cmd(&["devices", "-l"]).map(|raw| parse_devices_lines(&raw, true)));

    let mut devices = match initial {
        Ok(d) => d,
        Err(e) => {
            return DevicesResponse {
                success: false,
                devices: Vec::new(),
                error: Some(e),
            };
        }
    };

    // 2. Discover mDNS wireless services without spawning processes if daemon answers via TCP,
    // and only try connecting addresses that are not already connected and outside the 15s cooldown.
    let mut attempted_new_connect = false;
    if let Ok(mdns_out) = adb_host_query("host:mdns:services").or_else(|_| run_adb_cmd(&["mdns", "services"])) {
        let now = Instant::now();
        for line in mdns_out.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.to_lowercase().starts_with("list of") {
                continue;
            }
            let parts: Vec<&str> = trimmed.split_whitespace().collect();
            if parts.len() >= 3 {
                let service_type = parts[1];
                let address = parts[2];
                if (service_type.contains("_adb-tls-connect") || service_type.contains("_adb._tcp"))
                    && !address.is_empty()
                {
                    let already_connected = devices
                        .iter()
                        .any(|d| d.serial == address && d.state == "device");
                    if already_connected {
                        continue;
                    }

                    let should_try = {
                        let mut cache = mdns_connect_cooldown().lock().unwrap();
                        cache.retain(|_, ts| now.duration_since(*ts) < Duration::from_secs(60));
                        match cache.get(address) {
                            Some(last) if now.duration_since(*last) < Duration::from_secs(15) => false,
                            _ => {
                                cache.insert(address.to_string(), now);
                                true
                            }
                        }
                    };

                    if should_try {
                        attempted_new_connect = true;
                        let _ = adb_host_query(&format!("host:connect:{}", address))
                            .or_else(|_| run_adb_cmd(&["connect", address]));
                    }
                }
            }
        }
    }

    if attempted_new_connect {
        if let Ok(refreshed) = adb_host_query("host:devices-l")
            .map(|raw| parse_devices_lines(&raw, false))
            .or_else(|_| run_adb_cmd(&["devices", "-l"]).map(|raw| parse_devices_lines(&raw, true)))
        {
            devices = refreshed;
        }
    }

    DevicesResponse {
        success: true,
        devices,
        error: None,
    }
}

pub fn get_device_name(serial: &str) -> DeviceNameResponse {
    // Combine all 3 Android property queries into one ADB shell invocation.
    const SCRIPT: &str = "settings get global device_name 2>/dev/null; echo __WP__; settings get secure bluetooth_name 2>/dev/null; echo __WP__; getprop ro.product.model 2>/dev/null";
    if let Ok(out) = run_adb_cmd(&["-s", serial, "shell", SCRIPT]) {
        let mut sections = out.split("__WP__");
        let global_name = sections.next().unwrap_or("").trim();
        if !global_name.is_empty() && global_name != "null" && !global_name.contains("error") {
            return DeviceNameResponse {
                success: true,
                name: global_name.to_string(),
            };
        }

        let bt_name = sections.next().unwrap_or("").trim();
        if !bt_name.is_empty() && bt_name != "null" && !bt_name.contains("error") {
            return DeviceNameResponse {
                success: true,
                name: bt_name.to_string(),
            };
        }

        let model_name = sections.next().unwrap_or("").trim();
        if !model_name.is_empty() && model_name != "null" {
            return DeviceNameResponse {
                success: true,
                name: model_name.to_string(),
            };
        }
    }

    DeviceNameResponse {
        success: false,
        name: serial.to_string(),
    }
}

pub fn connect(ip: &str) -> AdbResponse {
    match run_adb_cmd(&["connect", ip]) {
        Ok(out) => {
            let out_lower = out.to_lowercase();
            let success = (out_lower.contains("connected to") || out_lower.contains("already connected"))
                && !out_lower.contains("cannot")
                && !out_lower.contains("failed")
                && !out_lower.contains("unable");
            AdbResponse {
                success,
                message: Some(out.clone()),
                error: if success { None } else { Some(out) },
            }
        }
        Err(e) => AdbResponse {
            success: false,
            message: None,
            error: Some(e),
        },
    }
}

pub fn tcpip(serial: &str) -> AdbResponse {
    match run_adb_cmd(&["-s", serial, "tcpip", "5555"]) {
        Ok(out) => AdbResponse {
            success: true,
            message: Some(out),
            error: None,
        },
        Err(e) => AdbResponse {
            success: false,
            message: None,
            error: Some(e),
        },
    }
}

pub fn disconnect(serial: &str) -> AdbResponse {
    match run_adb_cmd(&["disconnect", serial]) {
        Ok(out) => AdbResponse {
            success: true,
            message: Some(out),
            error: None,
        },
        Err(e) => AdbResponse {
            success: false,
            message: None,
            error: Some(e),
        },
    }
}

pub fn pair(address: &str, code: &str) -> AdbResponse {
    // Newer ADB supports direct argument `adb pair <address> <code>`
    match run_adb_cmd(&["pair", address, code]) {
        Ok(out) => {
            let success = out.to_lowercase().contains("successfully");
            AdbResponse {
                success,
                message: Some(out.clone()),
                error: if success { None } else { Some(out) },
            }
        }
        Err(e) => AdbResponse {
            success: false,
            message: None,
            error: Some(e),
        },
    }
}

pub fn mdns_services() -> MdnsResponse {
    match run_adb_cmd(&["mdns", "services"]) {
        Ok(stdout) => {
            let mut services = Vec::new();
            for line in stdout.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.to_lowercase().starts_with("list of") {
                    continue;
                }
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                if parts.len() >= 3 {
                    services.push(MdnsService {
                        name: parts[0].to_string(),
                        r#type: parts[1].to_string(),
                        address: parts[2].to_string(),
                    });
                }
            }
            MdnsResponse {
                success: true,
                services,
                error: None,
            }
        }
        Err(e) => MdnsResponse {
            success: false,
            services: Vec::new(),
            error: Some(e),
        },
    }
}
