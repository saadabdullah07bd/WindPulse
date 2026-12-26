use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
static PUSHED_SERIALS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

pub struct BinaryLocation {
    pub path: PathBuf,
    pub cwd: PathBuf,
}

pub fn find_binary(name: &str) -> BinaryLocation {
    let exe_name = if name.contains('.') {
        name.to_string()
    } else {
        format!("{name}.exe")
    };

    if let Ok(current_exe) = std::env::current_exe() {
        if let Some(parent) = current_exe.parent() {
            for candidate in [
                parent.join("bin").join(&exe_name),
                parent.join(&exe_name),
                parent.join("..").join("bin").join(&exe_name),
                parent.join("..").join("..").join("bin").join(&exe_name),
                parent.join("resources").join("bin").join(&exe_name),
            ] {
                if candidate.exists() {
                    let cwd = candidate.parent().unwrap_or(parent).to_path_buf();
                    return BinaryLocation { path: candidate, cwd };
                }
            }
        }
    }

    let cwd_bin = Path::new("bin").join(&exe_name);
    if cwd_bin.exists() {
        return BinaryLocation {
            path: cwd_bin,
            cwd: PathBuf::from("bin"),
        };
    }

    if let Ok(found) = which::which(&exe_name) {
        let cwd = found.parent().unwrap_or(Path::new(".")).to_path_buf();
        return BinaryLocation { path: found, cwd };
    }

    BinaryLocation {
        path: PathBuf::from("bin").join(&exe_name),
        cwd: PathBuf::from("bin"),
    }
}

pub fn find_scrcpy_server() -> PathBuf {
    if let Ok(current_exe) = std::env::current_exe() {
        if let Some(parent) = current_exe.parent() {
            for candidate in [
                parent.join("bin").join("scrcpy-server"),
                parent.join("scrcpy-server"),
                parent.join("..").join("bin").join("scrcpy-server"),
                parent.join("..").join("..").join("bin").join("scrcpy-server"),
                parent.join("resources").join("bin").join("scrcpy-server"),
            ] {
                if candidate.exists() {
                    return candidate;
                }
            }
        }
    }
    PathBuf::from("bin").join("scrcpy-server")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdbDevice {
    pub serial: String,
    pub state: String,
    pub model: String,
    pub transport: String,
}

pub fn transport_from_serial(serial: &str) -> String {
    if serial.contains(':') || serial.contains('.') || serial.starts_with("adb-") {
        "Wireless".to_string()
    } else {
        "USB".to_string()
    }
}

pub fn run_adb(args: &[&str]) -> Result<String, String> {
    let adb = find_binary("adb");
    if !adb.path.exists() {
        return Err(format!("adb.exe not found at {}", adb.path.display()));
    }

    let mut cmd = Command::new(&adb.path);
    cmd.args(args)
        .current_dir(&adb.cwd)
        .env("ADB_MDNS_AUTO_CONNECT", "all")
        .creation_flags(CREATE_NO_WINDOW);

    let output = cmd
        .output()
        .map_err(|e| format!("Failed to execute adb: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if output.status.success() {
        Ok(stdout)
    } else if !stderr.is_empty() {
        Err(stderr)
    } else if !stdout.is_empty() {
        Err(stdout)
    } else {
        Err(format!("adb exited with {:?}", output.status.code()))
    }
}

/// Zero-spawn ADB shell command directly over localhost TCP 127.0.0.1:5037.
pub fn adb_device_shell(serial: &str, command: &str) -> Result<String, String> {
    let mut stream = TcpStream::connect("127.0.0.1:5037")
        .map_err(|e| format!("adb daemon TCP connect failed: {e}"))?;
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(800)));

    let send_check = |s: &mut TcpStream, msg: &str| -> Result<(), String> {
        let pkt = format!("{:04x}{}", msg.len(), msg);
        s.write_all(pkt.as_bytes()).map_err(|e| format!("adb write: {e}"))?;
        let mut status = [0u8; 4];
        s.read_exact(&mut status).map_err(|e| format!("adb status: {e}"))?;
        if &status == b"OKAY" {
            Ok(())
        } else {
            let mut len_buf = [0u8; 4];
            let _ = s.read_exact(&mut len_buf);
            let len_str = std::str::from_utf8(&len_buf).unwrap_or("0000");
            let plen = usize::from_str_radix(len_str, 16).unwrap_or(0).min(65536);
            let mut err = vec![0u8; plen];
            if plen > 0 {
                let _ = s.read_exact(&mut err);
            }
            Err(String::from_utf8_lossy(&err).trim().to_string())
        }
    };

    send_check(&mut stream, &format!("host:transport:{serial}"))?;
    send_check(&mut stream, &format!("shell:{command}"))?;
    let mut out = Vec::with_capacity(256);
    let _ = stream.read_to_end(&mut out);
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

/// Fast direct ADB server TCP query on 127.0.0.1:5037 (eliminates CreateProcess(adb.exe) overhead).
fn adb_host_query(cmd: &str) -> Result<String, String> {
    let mut stream = TcpStream::connect("127.0.0.1:5037")
        .map_err(|e| format!("adb daemon TCP connect failed: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(1000)));

    let packet = format!("{:04x}{}", cmd.len(), cmd);
    stream
        .write_all(packet.as_bytes())
        .map_err(|e| format!("adb TCP write failed: {e}"))?;

    let mut status = [0u8; 4];
    stream
        .read_exact(&mut status)
        .map_err(|e| format!("adb TCP status read failed: {e}"))?;

    let mut len_buf = [0u8; 4];
    stream
        .read_exact(&mut len_buf)
        .map_err(|e| format!("adb TCP len read failed: {e}"))?;
    let len_str = std::str::from_utf8(&len_buf).unwrap_or("0000");
    let payload_len = usize::from_str_radix(len_str, 16).unwrap_or(0).min(1024 * 1024);

    let mut payload = vec![0u8; payload_len];
    if payload_len > 0 {
        stream
            .read_exact(&mut payload)
            .map_err(|e| format!("adb TCP payload read failed: {e}"))?;
    }
    let text = String::from_utf8_lossy(&payload).trim().to_string();
    if &status == b"OKAY" {
        Ok(text)
    } else {
        Err(if text.is_empty() { "adb host error".to_string() } else { text })
    }
}

pub fn list_devices_all_transports() -> Result<Vec<AdbDevice>, String> {
    let stdout = match adb_host_query("host:devices-l") {
        Ok(list) => format!("List of devices attached\n{list}"),
        Err(_) => run_adb(&["devices", "-l"])?,
    };
    let mut devices = Vec::new();
    for line in stdout.lines().skip(1) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(serial) = parts.next() else {
            continue;
        };
        let Some(state) = parts.next() else {
            continue;
        };
        let mut model = serial.to_string();
        for tok in parts {
            if let Some(m) = tok.strip_prefix("model:") {
                model = m.to_string();
                break;
            }
        }
        devices.push(AdbDevice {
            serial: serial.to_string(),
            state: state.to_string(),
            model,
            transport: transport_from_serial(serial),
        });
    }
    Ok(devices)
}

pub fn pick_ephemeral_port() -> Result<u16, String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("Failed to allocate ephemeral port: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("local_addr failed: {e}"))?
        .port();
    Ok(port)
}

pub fn push_scrcpy_server(serial: &str) -> Result<(), String> {
    let cache = PUSHED_SERIALS.get_or_init(|| Mutex::new(HashSet::new()));
    if cache.lock().unwrap().contains(serial) {
        return Ok(());
    }
    force_push_scrcpy_server(serial)
}

pub fn force_push_scrcpy_server(serial: &str) -> Result<(), String> {
    let mut server = find_scrcpy_server();
    if !server.exists() {
        let alt = PathBuf::from("..").join("bin").join("scrcpy-server");
        if alt.exists() {
            server = alt;
        } else {
            return Err(format!("scrcpy-server not found at {}", server.display()));
        }
    }
    let abs_server = if server.is_relative() {
        std::env::current_dir()
            .map(|cwd| cwd.join(&server))
            .unwrap_or(server)
    } else {
        server
    };
    let server_str = abs_server.to_string_lossy().to_string();
    run_adb(&["-s", serial, "push", &server_str, "/data/local/tmp/scrcpy-server.jar"])?;
    let cache = PUSHED_SERIALS.get_or_init(|| Mutex::new(HashSet::new()));
    cache.lock().unwrap().insert(serial.to_string());
    Ok(())
}

pub fn invalidate_scrcpy_server_cache(serial: &str) {
    if let Some(cache) = PUSHED_SERIALS.get() {
        cache.lock().unwrap().remove(serial);
    }
}

pub fn setup_adb_forward(serial: &str, local_port: u16, scid: u32) -> Result<(), String> {
    let tcp = format!("tcp:{local_port}");
    let sock = format!("localabstract:scrcpy_{scid:08x}");
    let cmd = format!("host-serial:{serial}:forward:{tcp};{sock}");
    if adb_host_query(&cmd).is_ok() {
        return Ok(());
    }
    run_adb(&["-s", serial, "forward", &tcp, &sock])?;
    Ok(())
}

pub fn remove_adb_forward(serial: &str, local_port: u16) {
    let tcp = format!("tcp:{local_port}");
    let cmd = format!("host-serial:{serial}:killforward:{tcp}");
    if adb_host_query(&cmd).is_err() {
        let _ = run_adb(&["-s", serial, "forward", "--remove", &tcp]);
    }
}
