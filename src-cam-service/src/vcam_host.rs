use std::path::PathBuf;

use windows::core::PCWSTR;
use windows::Win32::Media::MediaFoundation::{
    IMFVirtualCamera, MFCreateVirtualCamera, MFIsVirtualCameraTypeSupported,
    MFStartup, MFShutdown, MFVirtualCameraAccess_CurrentUser,
    MFVirtualCameraLifetime_Session, MFVirtualCameraType_SoftwareCameraSource, MF_VERSION,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ,
    REG_VALUE_TYPE,
};

use crate::protocol::{WINDSPULSE_CLSID_STR, WINDSPULSE_FRIENDLY_NAME};
use crate::security::to_wide_null;

#[derive(Debug, Clone)]
pub struct DllRegistrationInfo {
    pub registered: bool,
    pub dll_path: Option<String>,
    pub dll_exists: bool,
}

pub fn check_dll_registration() -> DllRegistrationInfo {
    let subkey = format!(r"SOFTWARE\Classes\CLSID\{WINDSPULSE_CLSID_STR}\InprocServer32");
    let wide_subkey = to_wide_null(&subkey);

    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(wide_subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return DllRegistrationInfo {
                registered: false,
                dll_path: None,
                dll_exists: false,
            };
        }

        let mut reg_type = REG_VALUE_TYPE(0);
        let mut buf = vec![0u16; 512];
        let mut cb_data = (buf.len() * 2) as u32;
        let rc = RegQueryValueExW(
            hkey,
            PCWSTR::null(),
            None,
            Some(&mut reg_type),
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut cb_data),
        );
        let _ = RegCloseKey(hkey);

        if rc.is_err() || reg_type != REG_SZ {
            return DllRegistrationInfo {
                registered: false,
                dll_path: None,
                dll_exists: false,
            };
        }

        let wchar_len = (cb_data as usize) / 2;
        let slice = &buf[..wchar_len.min(buf.len())];
        let path_str = String::from_utf16_lossy(slice)
            .trim_end_matches('\0')
            .to_string();
        let exists = !path_str.is_empty() && PathBuf::from(&path_str).exists();

        DllRegistrationInfo {
            registered: exists,
            dll_path: Some(path_str),
            dll_exists: exists,
        }
    }
}

pub fn is_virtual_camera_supported() -> bool {
    unsafe {
        MFIsVirtualCameraTypeSupported(MFVirtualCameraType_SoftwareCameraSource)
            .map(|b| b.as_bool())
            .unwrap_or(false)
    }
}

pub struct VirtualCamHost {
    vcam: Option<IMFVirtualCamera>,
    com_inited: bool,
    mf_inited: bool,
}

// IMFVirtualCamera is a free-threaded COM object used under COINIT_MULTITHREADED
unsafe impl Send for VirtualCamHost {}
unsafe impl Sync for VirtualCamHost {}

impl VirtualCamHost {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            let com_inited = hr.is_ok();
            MFStartup(MF_VERSION, 0).map_err(|e| format!("MFStartup failed: {e}"))?;
            Ok(Self {
                vcam: None,
                com_inited,
                mf_inited: true,
            })
        }
    }

    pub fn is_registered(&self) -> bool {
        self.vcam.is_some()
    }

    pub fn ensure_registered(&mut self) -> Result<(), String> {
        if self.vcam.is_some() {
            return Ok(());
        }

        let dll_info = check_dll_registration();
        if !dll_info.registered {
            return Err(
                "Virtual camera COM DLL is not registered in HKLM. Register windpulse_vcam.dll first."
                    .to_string(),
            );
        }

        if !is_virtual_camera_supported() {
            return Err("Windows Media Foundation Virtual Camera API is not supported on this OS".to_string());
        }

        let friendly = to_wide_null(WINDSPULSE_FRIENDLY_NAME);
        let clsid = to_wide_null(WINDSPULSE_CLSID_STR);

        unsafe {
            let vcam = MFCreateVirtualCamera(
                MFVirtualCameraType_SoftwareCameraSource,
                MFVirtualCameraLifetime_Session,
                MFVirtualCameraAccess_CurrentUser,
                PCWSTR(friendly.as_ptr()),
                PCWSTR(clsid.as_ptr()),
                None,
            )
            .map_err(|e| format!("MFCreateVirtualCamera failed: {e}"))?;

            vcam.Start(None).map_err(|e| {
                let code = e.code().0 as u32;
                if code == 0x8007_0005 {
                    let exe_path = std::env::current_exe()
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_else(|_| "windpulse-cam-service.exe".to_string());
                    format!(
                        "IMFVirtualCamera::Start failed ({e}): Access Denied (0x80070005). \
Check Windows Camera privacy settings AND Antivirus Webcam Protection (Norton SafeCam silently blocks background service \"{exe_path}\" without a popup even when WindPulse.exe is allowed — allow BOTH windpulse-cam-service.exe and WindPulse.exe)."
                    )
                } else {
                    format!("IMFVirtualCamera::Start failed: {e}")
                }
            })?;

            self.vcam = Some(vcam);
        }
        Ok(())
    }

    pub fn stop_and_remove(&mut self) {
        if let Some(vcam) = self.vcam.take() {
            unsafe {
                let _ = vcam.Stop();
                let _ = vcam.Remove();
                let _ = vcam.Shutdown();
            }
        }
    }
}

impl Drop for VirtualCamHost {
    fn drop(&mut self) {
        self.stop_and_remove();
        unsafe {
            if self.mf_inited {
                let _ = MFShutdown();
                self.mf_inited = false;
            }
            if self.com_inited {
                CoUninitialize();
                self.com_inited = false;
            }
        }
    }
}
