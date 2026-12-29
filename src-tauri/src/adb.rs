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

pub fn kill_server() {
    let _ = run_adb_cmd(&["kill-server"]);
}

fn mdns_connect_cooldown() -> &'static Mutex<HashMap<String, Instant>> {
    static COOLDOWN: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    COOLDOWN.get_or_init(|| Mutex::new(HashMap::new()))
}

fn is_wireless_serial(serial: &str) -> bool {
    serial.contains(':') || serial.contains('.') || serial.starts_with("adb-")
}

/// Extracts hardware serial from ADB mDNS serials like `adb-R5CT12345AB-xyz._adb-tls-connect._tcp`.
fn mdns_service_instance(serial: &str) -> Option<&str> {
    if !serial.starts_with("adb-") {
        return None;
    }
    serial.split('.').next()
}

fn device_state_rank(state: &str) -> u8 {
    match state {
        "device" => 4,
        "authorizing" | "connecting" => 3,
        "unauthorized" => 2,
        "offline" => 1,
        _ => 0,
    }
}

fn ip_host(serial: &str) -> Option<&str> {
    if serial.starts_with("adb-") || !serial.contains(':') {
        return None;
    }
    if let Some(rest) = serial.strip_prefix('[') {
        return rest.split("]:").next();
    }
    let (host, port) = serial.rsplit_once(':')?;
    if host.is_empty() || !port.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(host)
}

fn mdns_hardware_id(serial: &str) -> Option<&str> {
    let instance = mdns_service_instance(serial)?;
    let stripped = instance.strip_prefix("adb-")?;
    stripped.split('-').next().filter(|s| !s.is_empty())
}

fn saved_reconnect_cooldown() -> &'static Mutex<HashMap<String, Instant>> {
    static COOLDOWN: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    COOLDOWN.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Builds a map from mDNS service instance name (e.g. `adb-R5CT50858YV-OlQmsN`) to its resolved
/// socket address (e.g. `192.168.68.51:5555`), preferring IPv4 over IPv6 link-local addresses.
fn parse_mdns_services_map(mdns_out: &str) -> HashMap<String, String> {
    let mut candidates: Vec<(String, String)> = Vec::new();
    for line in mdns_out.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.to_lowercase().starts_with("list of") {
            continue;
        }
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() >= 3 {
            let svc_name = parts[0];
            let service_type = parts[1];
            let address = parts[2];
            if (service_type.contains("_adb-tls-connect") || service_type.contains("_adb._tcp"))
                && !address.is_empty()
            {
                candidates.push((svc_name.to_string(), address.to_string()));
            }
        }
    }
    // IPv4 entries first so `.or_insert` keeps IPv4 when both IPv4 and IPv6 exist.
    candidates.sort_by_key(|(_, addr)| u8::from(addr.starts_with('[')));
    let mut map = HashMap::new();
    for (svc, addr) in candidates {
        map.entry(svc).or_insert(addr);
    }
    map
}

fn resolve_wireless_endpoint<'a>(
    serial: &'a str,
    mdns_map: &'a HashMap<String, String>,
) -> Option<&'a str> {
    if ip_host(serial).is_some() {
        return Some(serial);
    }
    let inst = mdns_service_instance(serial)?;
    mdns_map.get(inst).map(String::as_str)
}

fn should_collapse_wireless(
    existing: &DeviceInfo,
    candidate: &DeviceInfo,
    key_model: Option<&str>,
    mdns_map: &HashMap<String, String>,
) -> bool {
    if existing.serial == candidate.serial {
        return true;
    }
    let host_a = resolve_wireless_endpoint(&existing.serial, mdns_map).and_then(ip_host);
    let host_b = resolve_wireless_endpoint(&candidate.serial, mdns_map).and_then(ip_host);
    if let (Some(ha), Some(hb)) = (host_a, host_b) {
        // Two different IP addresses are always distinct physical phones, even if identical model.
        // Conversely, an mDNS serial whose resolved IP matches a TCP/IP serial is the same phone.
        return ha == hb;
    }
    if let (Some(hw_a), Some(hw_b)) = (mdns_hardware_id(&existing.serial), mdns_hardware_id(&candidate.serial)) {
        if hw_a != hw_b {
            return false;
        }
        return true;
    }
    // Keep USB-activated `:5555` TCP/IP entries separate from unresolved mDNS entries
    // of a second phone sharing the exact same model.
    if (existing.serial.ends_with(":5555") || candidate.serial.ends_with(":5555"))
        && existing.state == "device"
        && candidate.state == "device"
    {
        return false;
    }
    key_model.is_some_and(|m| !existing.model.is_empty() && existing.model == m)
}

/// Collapses duplicate wireless entries representing the same physical phone (e.g. both
/// `adb-<serial>._adb-tls-connect._tcp` / `_adb._tcp` and `192.168.x.x:port` for the same phone,
/// or an active IP alongside a stale `offline` entry at the same IP), while preserving multiple
/// distinct TCP/IP phones even when they share the exact same device model.
fn dedupe_devices_with_mdns(
    devices: Vec<DeviceInfo>,
    mdns_map: &HashMap<String, String>,
) -> Vec<DeviceInfo> {
    let mut usb: Vec<DeviceInfo> = Vec::new();
    let mut wireless: Vec<DeviceInfo> = Vec::new();

    for dev in devices {
        if is_wireless_serial(&dev.serial) {
            let key_model = if !dev.model.is_empty() && dev.model != dev.serial {
                Some(dev.model.clone())
            } else {
                None
            };

            let existing_idx = wireless.iter().position(|w| {
                should_collapse_wireless(w, &dev, key_model.as_deref(), mdns_map)
            });

            if let Some(idx) = existing_idx {
                let current = &wireless[idx];
                let dev_score = (
                    device_state_rank(&dev.state),
                    u8::from(!dev.serial.starts_with("adb-")),
                );
                let cur_score = (
                    device_state_rank(&current.state),
                    u8::from(!current.serial.starts_with("adb-")),
                );
                if dev_score > cur_score {
                    wireless[idx] = dev;
                }
            } else {
                wireless.push(dev);
            }
        } else if !usb.iter().any(|u| u.serial == dev.serial) {
            usb.push(dev);
        }
    }

    usb.extend(wireless);
    usb
}

#[cfg(test)]
fn dedupe_devices(devices: Vec<DeviceInfo>) -> Vec<DeviceInfo> {
    dedupe_devices_with_mdns(devices, &HashMap::new())
}

/// Queries the local ADB daemon directly over TCP 127.0.0.1:5037 using ADB's host protocol,
/// avoiding spawning short-lived `adb.exe` child processes on high-frequency polls.
fn adb_host_query_with_timeout(command: &str, read_timeout_ms: u64) -> Result<String, String> {
    let addr: SocketAddr = ([127, 0, 0, 1], 5037).into();
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(800))
        .map_err(|e| format!("adb tcp connect failed: {}", e))?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(read_timeout_ms)));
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

fn adb_host_query(command: &str) -> Result<String, String> {
    adb_host_query_with_timeout(command, 2000)
}

/// Fast non-blocking TCP reachability pre-check so dead/stale wireless endpoints fail in <=650ms
/// instead of stalling `adb connect` for Windows' 21s SYN timeout.
fn is_tcp_endpoint_reachable(addr_str: &str, timeout_ms: u64) -> bool {
    if let Ok(sock_addr) = addr_str.parse::<SocketAddr>() {
        return TcpStream::connect_timeout(&sock_addr, Duration::from_millis(timeout_ms)).is_ok();
    }
    // Hostname or non-numeric endpoint: let adb connect handle resolution
    true
}

fn parse_devices_lines(raw: &str, skip_header: bool) -> Vec<DeviceInfo> {
    let mut devices = Vec::new();
    let model_regex = Regex::new(r"model:(\S+)").unwrap();
    let device_regex = Regex::new(r"device:(\S+)").unwrap();
    let line_regex =
        Regex::new(r"^(\S+)\s+(device|unauthorized|offline|authorizing|connecting)\s*(.*)")
            .unwrap();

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
    // preferring IPv4 and skipping any phone already connected via mDNS TLS serial or IP.
    let mut mdns_map = HashMap::new();
    let mut attempted_new_connect = false;
    if let Ok(mdns_out) =
        adb_host_query("host:mdns:services").or_else(|_| run_adb_cmd(&["mdns", "services"]))
    {
        mdns_map = parse_mdns_services_map(&mdns_out);
        let mut connect_candidates: Vec<(String, String)> = mdns_map
            .iter()
            .map(|(svc, addr)| (svc.clone(), addr.clone()))
            .collect();
        connect_candidates.sort_by_key(|(_, addr)| u8::from(addr.starts_with('[')));

        let now = Instant::now();
        for (svc_name, address) in connect_candidates {
            let already_connected = devices.iter().any(|d| {
                d.state == "device"
                    && (d.serial == address
                        || mdns_service_instance(&d.serial) == Some(svc_name.as_str()))
            });
            if already_connected {
                continue;
            }

            let should_try = {
                let mut cache = mdns_connect_cooldown().lock().unwrap();
                cache.retain(|_, ts| now.duration_since(*ts) < Duration::from_secs(60));
                match cache.get(&address) {
                    Some(last) if now.duration_since(*last) < Duration::from_secs(5) => false,
                    _ => {
                        cache.insert(address.clone(), now);
                        true
                    }
                }
            };

            if should_try {
                // Pre-check TCP reachability in 600ms so dead/IPv6 mDNS entries never stall UI polling for 21s.
                if !is_tcp_endpoint_reachable(&address, 600) {
                    continue;
                }

                // Disconnect any stale offline entry with the same IP before reconnecting
                let stale_host = address.rsplit_once(':').map(|(h, _)| h).unwrap_or("");
                for stale in devices.iter().filter(|d| {
                    d.state == "offline"
                        && is_wireless_serial(&d.serial)
                        && !stale_host.is_empty()
                        && d.serial.starts_with(stale_host)
                        && d.serial != address
                }) {
                    let _ = adb_host_query(&format!("host:disconnect:{}", stale.serial))
                        .or_else(|_| run_adb_cmd(&["disconnect", &stale.serial]));
                }

                attempted_new_connect = true;
                let _ = adb_host_query_with_timeout(&format!("host:connect:{}", address), 3500);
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

    devices = dedupe_devices_with_mdns(devices, &mdns_map);

    DevicesResponse {
        success: true,
        devices,
        error: None,
    }
}

/// Executes an ADB shell command directly over localhost TCP 127.0.0.1:5037 (`host:transport:<serial>`
/// followed by `shell:<command>`), eliminating ~40-120ms `adb.exe` child process spawn latency.
fn adb_device_shell_tcp(serial: &str, command: &str, read_timeout_ms: u64) -> Result<String, String> {
    let addr: SocketAddr = ([127, 0, 0, 1], 5037).into();
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(600))
        .map_err(|e| format!("adb tcp connect failed: {e}"))?;
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(read_timeout_ms)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(600)));

    let send_and_check = |s: &mut TcpStream, msg: &str| -> Result<(), String> {
        let frame = format!("{:04x}{}", msg.len(), msg);
        s.write_all(frame.as_bytes())
            .map_err(|e| format!("adb tcp write failed: {e}"))?;
        let mut status = [0u8; 4];
        s.read_exact(&mut status)
            .map_err(|e| format!("adb tcp status read failed: {e}"))?;
        if &status == b"OKAY" {
            Ok(())
        } else {
            let mut len_buf = [0u8; 4];
            let _ = s.read_exact(&mut len_buf);
            let len_str = std::str::from_utf8(&len_buf).unwrap_or("0000");
            let plen = usize::from_str_radix(len_str, 16).unwrap_or(0).min(65536);
            let mut err_buf = vec![0u8; plen];
            if plen > 0 {
                let _ = s.read_exact(&mut err_buf);
            }
            Err(String::from_utf8_lossy(&err_buf).trim().to_string())
        }
    };

    send_and_check(&mut stream, &format!("host:transport:{serial}"))?;
    send_and_check(&mut stream, &format!("shell:{command}"))?;

    let mut out = Vec::with_capacity(512);
    let _ = stream.read_to_end(&mut out);
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

pub fn get_device_name(serial: &str) -> DeviceNameResponse {
    // Combine all 3 Android property queries into one zero-spawn ADB TCP shell call.
    const SCRIPT: &str = "settings get global device_name 2>/dev/null; echo __WP__; settings get secure bluetooth_name 2>/dev/null; echo __WP__; getprop ro.product.model 2>/dev/null";
    if let Ok(out) = adb_device_shell_tcp(serial, SCRIPT, 1500)
        .or_else(|_| run_adb_cmd(&["-s", serial, "shell", SCRIPT]))
    {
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
    if !is_tcp_endpoint_reachable(ip, 1500) {
        return AdbResponse {
            success: false,
            message: None,
            error: Some(format!("Target {} is unreachable on the network (timed out)", ip)),
        };
    }

    match adb_host_query_with_timeout(&format!("host:connect:{}", ip), 4000)
        .or_else(|_| run_adb_cmd(&["connect", ip]))
    {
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

fn extract_ipv4_token(token: &str) -> Option<String> {
    let cleaned = token.split('/').next().unwrap_or(token).trim();
    let addr: std::net::Ipv4Addr = cleaned.parse().ok()?;
    let octets = addr.octets();
    // Reject loopback, unspecified, link-local (169.254.x.x), and Android cellular 464XLAT/DS-Lite (192.0.0.0/29, e.g. 192.0.0.4 on v4-rmnet0).
    if addr.is_loopback()
        || addr.is_unspecified()
        || (octets[0] == 169 && octets[1] == 254)
        || (octets[0] == 192 && octets[1] == 0 && octets[2] == 0)
    {
        return None;
    }
    Some(addr.to_string())
}

fn is_wireless_or_hotspot_iface(iface: &str) -> bool {
    let base = iface.split('@').next().unwrap_or(iface).trim().to_ascii_lowercase();
    if base.is_empty()
        || base == "lo"
        || base.starts_with("rmnet")
        || base.starts_with("v4-rmnet")
        || base.starts_with("ccmni")
        || base.starts_with("clat")
        || base.starts_with("seth")
        || base.starts_with("tun")
        || base.starts_with("tap")
        || base.starts_with("ppp")
        || base.starts_with("dummy")
        || base.starts_with("rndis")
        || base.starts_with("usb")
        || base.starts_with("ncm")
        || base.starts_with("p2p")
        || base.starts_with("bt-")
        || base.starts_with("sit")
        || base.starts_with("ip6")
    {
        return false;
    }
    base.starts_with("wlan")
        || base.starts_with("swlan")
        || base == "ap0"
        || base == "ap1"
        || base == "ap2"
        || base.starts_with("ap_")
        || base.starts_with("ap-")
        || base.starts_with("softap")
        || base.starts_with("wifi")
}

pub fn parse_wlan_ipv4_candidates(shell_output: &str) -> Vec<String> {
    let mut candidates: Vec<String> = Vec::new();
    let mut push_unique = |ip: String| {
        if !candidates.iter().any(|x| x == &ip) {
            candidates.push(ip);
        }
    };

    let sections: Vec<&str> = shell_output.split("__IP__").collect();

    // Section 0 (`ip -f inet addr show`): collect IPs on Wi-Fi (`wlan*`) and Hotspot (`swlan*`, `ap*`, `softap*`) interfaces.
    if let Some(addr_section) = sections.first() {
        let mut current_iface_allowed = false;
        let mut saw_iface_header = false;
        for line in addr_section.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            // Match header lines like `28: swlan0: <BROADCAST,...>` or `24: wlan0@NONE: <...>`
            if let Some((prefix, rest)) = trimmed.split_once(": ") {
                if prefix.chars().all(|c| c.is_ascii_digit()) {
                    saw_iface_header = true;
                    let iface = rest.split(':').next().unwrap_or("");
                    current_iface_allowed = is_wireless_or_hotspot_iface(iface);
                    continue;
                }
            }
            if saw_iface_header && !current_iface_allowed {
                continue;
            }
            let mut tokens = trimmed.split_whitespace();
            while let Some(tok) = tokens.next() {
                if tok == "inet" {
                    if let Some(next_tok) = tokens.next() {
                        if let Some(ip) = extract_ipv4_token(next_tok) {
                            push_unique(ip);
                        }
                    }
                }
            }
        }
    }

    // Remaining sections (`ip route get 1.1.1.1` / `getprop dhcp.wlan0.ipaddress`)
    for section in sections.iter().skip(1) {
        for line in section.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            // Skip `ip route` lines whose egress interface is cellular/VPN (`dev rmnet*`, etc.)
            if let Some((_, after_dev)) = trimmed.split_once(" dev ") {
                let dev_name = after_dev.split_whitespace().next().unwrap_or("");
                if !is_wireless_or_hotspot_iface(dev_name) {
                    continue;
                }
            }
            let mut matched_token = false;
            let mut tokens = trimmed.split_whitespace();
            while let Some(tok) = tokens.next() {
                if tok == "inet" || tok == "src" {
                    if let Some(next_tok) = tokens.next() {
                        if let Some(ip) = extract_ipv4_token(next_tok) {
                            push_unique(ip);
                            matched_token = true;
                        }
                    }
                }
            }
            if !matched_token {
                if let Some(ip) = extract_ipv4_token(trimmed) {
                    push_unique(ip);
                }
            }
        }
    }

    candidates
}

pub fn parse_wlan_ipv4(shell_output: &str) -> Option<String> {
    parse_wlan_ipv4_candidates(shell_output).into_iter().next()
}

fn query_usb_wlan_ips(serial: &str) -> Vec<String> {
    const IP_SCRIPT: &str = "ip -f inet addr show 2>/dev/null; echo __IP__; ip route get 1.1.1.1 2>/dev/null; echo __IP__; getprop dhcp.wlan0.ipaddress 2>/dev/null";
    let Ok(out) = adb_device_shell_tcp(serial, IP_SCRIPT, 1500)
        .or_else(|_| run_adb_cmd(&["-s", serial, "shell", IP_SCRIPT]))
    else {
        return Vec::new();
    };
    parse_wlan_ipv4_candidates(&out)
}

fn find_first_reachable_endpoint(candidates: &[String], timeout_ms: u64) -> Option<String> {
    if candidates.is_empty() {
        return None;
    }
    if candidates.len() == 1 {
        let ep = format!("{}:5555", candidates[0]);
        return if is_tcp_endpoint_reachable(&ep, timeout_ms) {
            Some(ep)
        } else {
            None
        };
    }
    std::thread::scope(|scope| {
        let handles: Vec<_> = candidates
            .iter()
            .map(|ip| {
                let ep = format!("{ip}:5555");
                scope.spawn(move || {
                    if is_tcp_endpoint_reachable(&ep, timeout_ms) {
                        Some(ep)
                    } else {
                        None
                    }
                })
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|h| h.join().ok().flatten())
            .next()
    })
}

pub fn tcpip(serial: &str) -> AdbResponse {
    if serial.is_empty()
        || !serial
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '-' | '_'))
    {
        return AdbResponse {
            success: false,
            message: None,
            error: Some("Invalid device serial".to_string()),
        };
    }

    // Verify the phone has at least one active Wi-Fi or Mobile Hotspot IP BEFORE restarting adbd via `adb tcpip 5555`.
    // Phones on Mobile Data only (`v4-rmnet0` 192.0.0.4) with Hotspot off cannot accept wireless TCP/IP connections.
    let ips = query_usb_wlan_ips(serial);
    if ips.is_empty() {
        return AdbResponse {
            success: false,
            message: None,
            error: Some(
                "No active Wi-Fi or Hotspot IP found on this phone. Connect PC & phone to the same Wi-Fi, OR turn on Phone Hotspot and connect your PC to it, then try Switch to Wireless."
                    .to_string(),
            ),
        };
    }

    let already_port_5555 = adb_device_shell_tcp(serial, "getprop service.adb.tcp.port", 1000)
        .or_else(|_| run_adb_cmd(&["-s", serial, "shell", "getprop", "service.adb.tcp.port"]))
        .is_ok_and(|p| p.trim() == "5555");

    let mut active_endpoint = if already_port_5555 {
        find_first_reachable_endpoint(&ips, 400)
    } else {
        None
    };

    if active_endpoint.is_none() {
        if let Err(e) = run_adb_cmd(&["-s", serial, "tcpip", "5555"]) {
            return AdbResponse {
                success: false,
                message: None,
                error: Some(e),
            };
        }

        active_endpoint = find_first_reachable_endpoint(&ips, 400);
        if active_endpoint.is_none() {
            for _ in 0..14 {
                std::thread::sleep(Duration::from_millis(320));
                if let Some(ep) = find_first_reachable_endpoint(&ips, 450) {
                    active_endpoint = Some(ep);
                    break;
                }
            }
        }
    }

    let Some(endpoint) = active_endpoint else {
        let tried = ips.iter().map(|ip| format!("{ip}:5555")).collect::<Vec<_>>().join(", ");
        return AdbResponse {
            success: false,
            message: None,
            error: Some(format!(
                "TCP/IP mode was enabled, but {} could not be reached from this PC. Ensure PC and phone share the same Wi-Fi or Phone Hotspot without client isolation.",
                tried
            )),
        };
    };

    match adb_host_query_with_timeout(&format!("host:connect:{}", endpoint), 4000)
        .or_else(|_| run_adb_cmd(&["connect", &endpoint]))
    {
        Ok(out) => {
            let low = out.to_lowercase();
            let connected = (low.contains("connected to") || low.contains("already connected"))
                && !low.contains("cannot")
                && !low.contains("failed")
                && !low.contains("unable");
            AdbResponse {
                success: connected,
                message: if connected { Some(endpoint) } else { None },
                error: if connected { None } else { Some(out) },
            }
        }
        Err(e) => AdbResponse {
            success: false,
            message: None,
            error: Some(e),
        },
    }
}

pub fn reconnect_saved(ips: Vec<String>, force: bool) -> DevicesResponse {
    let mut clean_ips: Vec<String> = Vec::new();
    for raw in ips {
        let trimmed = raw.trim();
        if let Some((h, p)) = trimmed.rsplit_once(':') {
            if !h.is_empty()
                && h.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '[' | ']'))
                && !p.is_empty()
                && p.chars().all(|c| c.is_ascii_digit())
                && !clean_ips.iter().any(|x| x == trimmed)
            {
                clean_ips.push(trimmed.to_string());
            }
        }
    }

    if clean_ips.is_empty() {
        return list_devices();
    }

    let current = adb_host_query("host:devices-l")
        .map(|raw| parse_devices_lines(&raw, false))
        .unwrap_or_default();
    let mdns_map = adb_host_query("host:mdns:services")
        .or_else(|_| run_adb_cmd(&["mdns", "services"]))
        .map(|raw| parse_mdns_services_map(&raw))
        .unwrap_or_default();

    let now = Instant::now();
    let mut targets: Vec<(String, bool)> = Vec::new();
    for ep in clean_ips {
        let ep_host = ip_host(&ep);
        // Do not spawn a duplicate `adb connect <ip:port>` when the phone is already live via mDNS `_adb._tcp` at the same IP.
        let already_live = current.iter().any(|d| {
            d.state == "device"
                && (d.serial == ep
                    || (resolve_wireless_endpoint(&d.serial, &mdns_map) == Some(ep.as_str()))
                    || (ep_host.is_some()
                        && resolve_wireless_endpoint(&d.serial, &mdns_map).and_then(ip_host) == ep_host))
        });
        if already_live {
            continue;
        }
        let has_offline = current.iter().any(|d| d.serial == ep && d.state == "offline");
        if !force {
            let mut cache = saved_reconnect_cooldown().lock().unwrap();
            cache.retain(|_, ts| now.duration_since(*ts) < Duration::from_secs(60));
            if let Some(last) = cache.get(&ep) {
                if now.duration_since(*last) < Duration::from_secs(6) {
                    continue;
                }
            }
            cache.insert(ep.clone(), now);
        }
        targets.push((ep, has_offline));
    }

    if !targets.is_empty() {
        // Probe all saved TCP/IP phones in parallel so offline devices never block live ones.
        let reachable: Vec<(String, bool)> = std::thread::scope(|scope| {
            let handles: Vec<_> = targets
                .into_iter()
                .map(|(ep, was_offline)| {
                    scope.spawn(move || {
                        let ok = is_tcp_endpoint_reachable(&ep, 450);
                        (ep, was_offline, ok)
                    })
                })
                .collect();
            handles
                .into_iter()
                .filter_map(|h| h.join().ok())
                .filter(|(_, _, ok)| *ok)
                .map(|(ep, was_offline, _)| (ep, was_offline))
                .collect()
        });

        for (ep, was_offline) in reachable {
            if was_offline {
                let _ = adb_host_query(&format!("host:disconnect:{}", ep));
            }
            let _ = adb_host_query_with_timeout(&format!("host:connect:{}", ep), 2500);
        }
    }

    list_devices()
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

pub fn wake_device(serial: &str) -> AdbResponse {
    if serial.is_empty()
        || !serial
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '-' | '_'))
    {
        return AdbResponse {
            success: false,
            message: None,
            error: Some("Invalid device serial".to_string()),
        };
    }
    match adb_device_shell_tcp(serial, "input keyevent KEYCODE_WAKEUP", 1500)
        .or_else(|_| run_adb_cmd(&["-s", serial, "shell", "input", "keyevent", "KEYCODE_WAKEUP"]))
    {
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

pub fn mdns_services() -> MdnsResponse {
    match adb_host_query("host:mdns:services").or_else(|_| run_adb_cmd(&["mdns", "services"])) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dedupe_collapses_duplicate_wireless_transports() {
        let input = vec![
            DeviceInfo {
                serial: "adb-R5CT123-abc._adb-tls-connect._tcp".to_string(),
                state: "device".to_string(),
                model: "SM_S908U1".to_string(),
                name: "b0q".to_string(),
            },
            DeviceInfo {
                serial: "192.168.68.50:39481".to_string(),
                state: "device".to_string(),
                model: "SM_S908U1".to_string(),
                name: "b0q".to_string(),
            },
            DeviceInfo {
                serial: "192.168.68.50:33149".to_string(),
                state: "offline".to_string(),
                model: "SM_S908U1".to_string(),
                name: "b0q".to_string(),
            },
            DeviceInfo {
                serial: "R5CT12345AB".to_string(),
                state: "device".to_string(),
                model: "SM_S908U1".to_string(),
                name: "b0q".to_string(),
            },
        ];

        let out = dedupe_devices(input);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].serial, "R5CT12345AB");
        assert_eq!(out[1].serial, "192.168.68.50:39481");
    }

    #[test]
    fn test_dedupe_preserves_two_wireless_phones_with_same_model() {
        let input = vec![
            DeviceInfo {
                serial: "192.168.1.10:5555".to_string(),
                state: "device".to_string(),
                model: "SM_S908U1".to_string(),
                name: "b0q".to_string(),
            },
            DeviceInfo {
                serial: "192.168.1.25:5555".to_string(),
                state: "device".to_string(),
                model: "SM_S908U1".to_string(),
                name: "b0q".to_string(),
            },
            DeviceInfo {
                serial: "192.168.1.10:5555".to_string(),
                state: "offline".to_string(),
                model: "SM_S908U1".to_string(),
                name: "b0q".to_string(),
            },
        ];

        let out = dedupe_devices(input);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].serial, "192.168.1.10:5555");
        assert_eq!(out[0].state, "device");
        assert_eq!(out[1].serial, "192.168.1.25:5555");
    }

    #[test]
    fn test_parse_wlan_ipv4_extracts_device_lan_ip() {
        let sample = "24: wlan0: <BROADCAST,MULTICAST,UP,LOWER_UP> mtu 1500\n    inet 192.168.68.142/22 brd 192.168.71.255 scope global wlan0\n__IP__\n1.1.1.1 via 192.168.68.1 dev wlan0 src 192.168.68.142 uid 2000\n__IP__\n";
        assert_eq!(parse_wlan_ipv4(sample).as_deref(), Some("192.168.68.142"));
        assert_eq!(parse_wlan_ipv4("__IP__\n__IP__\n10.0.0.55\n").as_deref(), Some("10.0.0.55"));
        assert_eq!(parse_wlan_ipv4("127.0.0.1\n169.254.1.2"), None);
        // Reject Android cellular mobile data (`v4-rmnet0` / `192.0.0.4`) when Wi-Fi is off
        let cellular = "1: lo: <LOOPBACK,UP>\n    inet 127.0.0.1/8 scope host lo\n12: rmnet_data0: <UP>\n    inet 10.120.44.8/30 scope global rmnet_data0\n__IP__\n1.1.1.1 dev v4-rmnet0 table 1075 src 192.0.0.4 uid 2000\n__IP__\n";
        assert_eq!(parse_wlan_ipv4(cellular), None);

        // Samsung Mobile Hotspot (`swlan0`) and Pixel/MediaTek (`ap0`) with cellular active
        let samsung_hotspot = "1: lo: <LOOPBACK,UP>\n    inet 127.0.0.1/8 scope host lo\n12: rmnet_data1: <UP>\n    inet 10.55.12.9/30 scope global rmnet_data1\n28: swlan0: <BROADCAST,MULTICAST,UP,LOWER_UP>\n    inet 192.168.137.129/24 brd 192.168.137.255 scope global swlan0\n__IP__\n1.1.1.1 dev rmnet_data1 src 10.55.12.9\n__IP__\n";
        assert_eq!(parse_wlan_ipv4_candidates(samsung_hotspot), vec!["192.168.137.129".to_string()]);

        let mtk_hotspot = "2: ap0: <BROADCAST,MULTICAST,UP>\n    inet 192.168.43.1/24 scope global ap0\n3: wlan0: <UP>\n    inet 192.168.0.105/24 scope global wlan0\n__IP__\n__IP__\n";
        assert_eq!(
            parse_wlan_ipv4_candidates(mtk_hotspot),
            vec!["192.168.43.1".to_string(), "192.168.0.105".to_string()]
        );
    }

    #[test]
    fn test_dedupe_collapses_adb_tcp_mdns_and_saved_ip_via_mdns_map() {
        let mdns = parse_mdns_services_map(
            "List of discovered mdns services\nadb-R5CT50858YV-OlQmsN\t_adb._tcp\t192.168.68.51:5555\n",
        );
        let input = vec![
            DeviceInfo {
                serial: "adb-R5CT50858YV-OlQmsN._adb._tcp".to_string(),
                state: "device".to_string(),
                model: "SM_S908U1".to_string(),
                name: "b0q".to_string(),
            },
            DeviceInfo {
                serial: "192.168.68.51:5555".to_string(),
                state: "device".to_string(),
                model: "SM_S908U1".to_string(),
                name: "b0q".to_string(),
            },
            DeviceInfo {
                serial: "192.168.68.52:5555".to_string(),
                state: "device".to_string(),
                model: "SM_S908U1".to_string(),
                name: "b0q".to_string(),
            },
        ];

        let out = dedupe_devices_with_mdns(input, &mdns);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].serial, "192.168.68.51:5555");
        assert_eq!(out[1].serial, "192.168.68.52:5555");
    }

    #[test]
    fn test_fast_tcp_probe_rejects_closed_port_quickly() {
        let start = Instant::now();
        // Port 1 on loopback refuses connection immediately; must not hang
        assert!(!is_tcp_endpoint_reachable("127.0.0.1:1", 400));
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
