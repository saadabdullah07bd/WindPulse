use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr::null_mut;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

pub fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

pub fn current_user_sid_string() -> Result<String, String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)
            .map_err(|e| format!("OpenProcessToken failed: {e}"))?;

        let mut needed: u32 = 0;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut needed);
        if needed == 0 {
            let _ = CloseHandle(token);
            return Err("GetTokenInformation returned zero size".to_string());
        }

        let mut buf = vec![0u8; needed as usize];
        let res = GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr() as *mut _),
            needed,
            &mut needed,
        );
        let _ = CloseHandle(token);
        res.map_err(|e| format!("GetTokenInformation failed: {e}"))?;

        let token_user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut sid_str = PWSTR::null();
        ConvertSidToStringSidW(token_user.User.Sid, &mut sid_str)
            .map_err(|e| format!("ConvertSidToStringSidW failed: {e}"))?;

        let mut len = 0usize;
        while *sid_str.0.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(sid_str.0, len);
        let result = String::from_utf16_lossy(slice);
        let _ = LocalFree(HLOCAL(sid_str.0 as *mut _));
        Ok(result)
    }
}

pub struct OwnedSecurityDescriptor {
    raw: PSECURITY_DESCRIPTOR,
}

impl OwnedSecurityDescriptor {
    pub fn from_sddl(sddl: &str) -> Result<Self, String> {
        let wide = to_wide_null(sddl);
        let mut sd = PSECURITY_DESCRIPTOR::default();
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(wide.as_ptr()),
                SDDL_REVISION_1,
                &mut sd,
                None,
            )
            .map_err(|e| format!("ConvertStringSecurityDescriptor failed: {e}"))?;
        }
        Ok(Self { raw: sd })
    }

    pub fn as_security_attributes(&self, inherit: bool) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.raw.0,
            bInheritHandle: inherit.into(),
        }
    }
}

impl Drop for OwnedSecurityDescriptor {
    fn drop(&mut self) {
        if !self.raw.0.is_null() {
            unsafe {
                let _ = LocalFree(HLOCAL(self.raw.0));
            }
            self.raw = PSECURITY_DESCRIPTOR(null_mut());
        }
    }
}

pub fn user_only_pipe_sddl() -> Result<String, String> {
    let sid = current_user_sid_string()?;
    Ok(format!("D:P(A;;GA;;;{sid})(A;;GA;;;SY)(A;;GA;;;BA)"))
}

pub fn vcam_pipe_sddl() -> Result<String, String> {
    let sid = current_user_sid_string()?;
    // User + NT AUTHORITY\LOCAL SERVICE (CameraFrameServer) + SYSTEM + Administrators
    Ok(format!("D:P(A;;GA;;;{sid})(A;;GA;;;LS)(A;;GA;;;SY)(A;;GA;;;BA)"))
}

pub fn shm_file_sddl() -> Result<String, String> {
    let sid = current_user_sid_string()?;
    // User R/W, LOCAL SERVICE Read-only, SYSTEM/Admins full
    Ok(format!("D:P(A;;GA;;;{sid})(A;;GR;;;LS)(A;;GA;;;SY)(A;;GA;;;BA)"))
}

pub fn control_pipe_name() -> String {
    let sid = current_user_sid_string().unwrap_or_else(|_| "default".to_string());
    let clean: String = sid
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' })
        .collect();
    format!(r"\\.\pipe\WindPulseCamCtrl_{clean}")
}
