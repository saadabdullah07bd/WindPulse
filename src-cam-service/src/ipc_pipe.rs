use std::ffi::c_void;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::FromRawHandle;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{
    FlushFileBuffers, PIPE_ACCESS_DUPLEX, FILE_FLAG_FIRST_PIPE_INSTANCE,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};

use crate::protocol::{PipeRequest, PipeResponse};
use crate::security::{
    control_pipe_name, to_wide_null, user_only_pipe_sddl, vcam_pipe_sddl, OwnedSecurityDescriptor,
};
use crate::service::ServiceController;

struct SendHandle(HANDLE);
unsafe impl Send for SendHandle {}

pub const VCAM_HELPER_PIPE_NAME: &str = r"\\.\pipe\WindPulseVCam";

pub fn spawn_pipe_servers(
    controller: Arc<ServiceController>,
    shutdown: Arc<AtomicBool>,
) -> Vec<std::thread::JoinHandle<()>> {
    let ctrl_name = control_pipe_name();
    let ctrl_ctl = controller.clone();
    let ctrl_sd_flag = shutdown.clone();

    let h1 = std::thread::spawn(move || {
        run_control_pipe_loop(&ctrl_name, ctrl_ctl, ctrl_sd_flag);
    });

    let vcam_ctl = controller;
    let vcam_sd_flag = shutdown;
    let h2 = std::thread::spawn(move || {
        run_vcam_helper_pipe_loop(VCAM_HELPER_PIPE_NAME, vcam_ctl, vcam_sd_flag);
    });

    vec![h1, h2]
}

fn create_secure_pipe(
    pipe_name: &str,
    sddl: &str,
    first_instance: bool,
) -> Result<HANDLE, String> {
    let sd = OwnedSecurityDescriptor::from_sddl(sddl)?;
    let sa = sd.as_security_attributes(false);
    let wide = to_wide_null(pipe_name);

    let open_mode = if first_instance {
        PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE
    } else {
        PIPE_ACCESS_DUPLEX
    };

    let pipe = unsafe {
        CreateNamedPipeW(
            PCWSTR(wide.as_ptr()),
            open_mode,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            16,
            65536,
            65536,
            0,
            Some(&sa),
        )
    };

    if pipe == INVALID_HANDLE_VALUE {
        Err(format!("CreateNamedPipeW({pipe_name}) failed: {:?}", unsafe {
            GetLastError()
        }))
    } else {
        Ok(pipe)
    }
}

fn accept_pipe_client(pipe: HANDLE) -> bool {
    let res = unsafe { ConnectNamedPipe(pipe, None) };
    if res.is_ok() {
        return true;
    }
    let err = unsafe { GetLastError() };
    err == ERROR_PIPE_CONNECTED
}

fn run_control_pipe_loop(
    pipe_name: &str,
    controller: Arc<ServiceController>,
    shutdown: Arc<AtomicBool>,
) {
    let sddl = match user_only_pipe_sddl() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Control pipe SDDL error: {e}");
            return;
        }
    };

    let mut first = true;
    while !shutdown.load(Ordering::Acquire) {
        let pipe = match create_secure_pipe(pipe_name, &sddl, first) {
            Ok(p) => {
                first = false;
                p
            }
            Err(e) => {
                eprintln!("Control pipe create error: {e}");
                std::thread::sleep(Duration::from_millis(500));
                continue;
            }
        };

        if !accept_pipe_client(pipe) {
            unsafe {
                let _ = CloseHandle(pipe);
            }
            continue;
        }

        if shutdown.load(Ordering::Acquire) {
            unsafe {
                let _ = DisconnectNamedPipe(pipe);
                let _ = CloseHandle(pipe);
            }
            break;
        }

        let ctl = controller.clone();
        let send_pipe = SendHandle(pipe);
        std::thread::spawn(move || {
            let h = send_pipe;
            handle_control_client(h.0, ctl);
        });
    }
}

fn handle_control_client(pipe: HANDLE, controller: Arc<ServiceController>) {
    // Wrap raw handle into File for buffered line reading; manually detach before DisconnectNamedPipe
    let mut file = unsafe { std::fs::File::from_raw_handle(pipe.0 as *mut c_void as _) };
    let mut reader = BufReader::new(file.try_clone().expect("File clone on pipe"));
    let mut line = String::new();

    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break, // EOF
            Ok(n) if n > 65536 => {
                let resp = PipeResponse::err("IPC message exceeds 64 KiB limit", None);
                if let Ok(json) = serde_json::to_string(&resp) {
                    let _ = file.write_all(json.as_bytes());
                    let _ = file.write_all(b"\n");
                    let _ = file.flush();
                }
                break;
            }
            Ok(_) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let resp = match serde_json::from_str::<PipeRequest>(trimmed) {
                    Ok(req) => controller.handle_request(req),
                    Err(e) => PipeResponse::err(format!("Invalid IPC request: {e}"), None),
                };
                if let Ok(json) = serde_json::to_string(&resp) {
                    if file.write_all(json.as_bytes()).is_err()
                        || file.write_all(b"\n").is_err()
                        || file.flush().is_err()
                    {
                        break;
                    }
                }
            }
            Err(_) => break,
        }
    }

    drop(reader);
    unsafe {
        let _ = FlushFileBuffers(pipe);
        let _ = DisconnectNamedPipe(pipe);
    }
    // `file` drop closes `pipe` handle
    drop(file);
}

fn run_vcam_helper_pipe_loop(
    pipe_name: &str,
    controller: Arc<ServiceController>,
    shutdown: Arc<AtomicBool>,
) {
    let sddl = match vcam_pipe_sddl() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("VCam helper pipe SDDL error: {e}");
            return;
        }
    };

    let mut first = true;
    while !shutdown.load(Ordering::Acquire) {
        let pipe = match create_secure_pipe(pipe_name, &sddl, first) {
            Ok(p) => {
                first = false;
                p
            }
            Err(e) => {
                eprintln!("VCam helper pipe error: {e}");
                std::thread::sleep(Duration::from_millis(500));
                continue;
            }
        };

        if !accept_pipe_client(pipe) {
            unsafe {
                let _ = CloseHandle(pipe);
            }
            continue;
        }

        if shutdown.load(Ordering::Acquire) {
            unsafe {
                let _ = DisconnectNamedPipe(pipe);
                let _ = CloseHandle(pipe);
            }
            break;
        }

        let ctl = controller.clone();
        let send_pipe = SendHandle(pipe);
        std::thread::spawn(move || {
            let h = send_pipe;
            handle_vcam_helper_client(h.0, ctl);
        });
    }
}

fn handle_vcam_helper_client(pipe: HANDLE, controller: Arc<ServiceController>) {
    let mut file = unsafe { std::fs::File::from_raw_handle(pipe.0 as *mut c_void as _) };
    let mut reader = BufReader::new(file.try_clone().expect("File clone on vcam pipe"));
    let mut line = String::new();

    if let Ok(n) = reader.read_line(&mut line) {
        if n > 0 && n <= 2048 {
            let trimmed = line.trim();
            if trimmed == "HELLO" {
                let shm_path = controller.shm_path_string();
                let reply = format!("SHM={shm_path}\n");
                let _ = file.write_all(reply.as_bytes());
                let _ = file.flush();
            } else if let Some(rest) = trimmed.strip_prefix("CONSUMER ") {
                let active = rest.contains("active=1");
                controller.adjust_consumer_count(active);
            }
        }
    }

    drop(reader);
    unsafe {
        let _ = FlushFileBuffers(pipe);
        let _ = DisconnectNamedPipe(pipe);
    }
    drop(file);
}
