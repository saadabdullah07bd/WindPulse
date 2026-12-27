use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::OnceLock;

use windows::core::{s, w, Error, GUID, HRESULT, Interface, PCSTR, PCWSTR};
use windows::Win32::Foundation::{FreeLibrary, BOOL, HMODULE};
use windows::Win32::Media::MediaFoundation::{
    IMFVirtualCamera, MFShutdown, MFStartup, MFVirtualCameraAccess,
    MFVirtualCameraAccess_CurrentUser, MFVirtualCameraLifetime, MFVirtualCameraLifetime_Session,
    MFVirtualCameraType, MFVirtualCameraType_SoftwareCameraSource, MF_VERSION,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ,
    REG_VALUE_TYPE,
};

type FnMFIsVirtualCameraTypeSupported = unsafe extern "system" fn(
    r#type: MFVirtualCameraType,
    supported: *mut BOOL,
) -> HRESULT;

type FnMFCreateVirtualCamera = unsafe extern "system" fn(
    r#type: MFVirtualCameraType,
    lifetime: MFVirtualCameraLifetime,
    access: MFVirtualCameraAccess,
    friendlyname: PCWSTR,
    sourceid: PCWSTR,
    categories: *const GUID,
    categorycount: u32,
    virtualcamera: *mut *mut c_void,
) -> HRESULT;

struct VirtualCameraApi {
    // Keep the loaded module pinned for the lifetime of the service process.
    _module: HMODULE,
    is_supported: Option<FnMFIsVirtualCameraTypeSupported>,
    create_vcam: Option<FnMFCreateVirtualCamera>,
}

// HMODULE and resolved Win32 function pointers are process-wide constants after OnceLock init.
unsafe impl Send for VirtualCameraApi {}
unsafe impl Sync for VirtualCameraApi {}

static VCAM_API: OnceLock<Option<VirtualCameraApi>> = OnceLock::new();

fn load_vcam_api() -> Option<&'static VirtualCameraApi> {
    VCAM_API
        .get_or_init(|| unsafe {
            let module = LoadLibraryW(w!("mfsensorgroup.dll")).ok()?;
            let is_supported = GetProcAddress(
                module,
                PCSTR(s!("MFIsVirtualCameraTypeSupported").as_ptr()),
            )
            .map(|p| std::mem::transmute::<_, FnMFIsVirtualCameraTypeSupported>(p));
            let create_vcam =
                GetProcAddress(module, PCSTR(s!("MFCreateVirtualCamera").as_ptr()))
                    .map(|p| std::mem::transmute::<_, FnMFCreateVirtualCamera>(p));

            if is_supported.is_none() && create_vcam.is_none() {
                let _ = FreeLibrary(module);
                return None;
            }

            Some(VirtualCameraApi {
                _module: module,
                is_supported,
                create_vcam,
            })
        })
        .as_ref()
}

use crate::protocol::{WINDSPULSE_CLSID_STR, WINDSPULSE_DS_CLSID_STR, WINDSPULSE_FRIENDLY_NAME};
use crate::security::to_wide_null;

#[derive(Debug, Clone)]
pub struct DllRegistrationInfo {
    pub registered: bool,
    pub dll_path: Option<String>,
    pub dll_exists: bool,
}

fn check_clsid_dll_registration(clsid_str: &str) -> DllRegistrationInfo {
    let subkey = format!(r"SOFTWARE\Classes\CLSID\{clsid_str}\InprocServer32");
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

pub fn is_mf_virtual_camera_supported() -> bool {
    let Some(api) = load_vcam_api() else {
        return false;
    };
    if let Some(check_fn) = api.is_supported {
        let mut supported = BOOL(0);
        let hr = unsafe { check_fn(MFVirtualCameraType_SoftwareCameraSource, &mut supported) };
        return hr.is_ok() && supported.as_bool();
    }
    // Older Windows 11 builds may export MFCreateVirtualCamera without MFIsVirtualCameraTypeSupported.
    api.create_vcam.is_some()
}

pub fn active_vcam_backend() -> &'static str {
    if is_mf_virtual_camera_supported() {
        "win11_mf"
    } else {
        "win10_directshow"
    }
}

pub fn check_dll_registration() -> DllRegistrationInfo {
    if is_mf_virtual_camera_supported() {
        check_clsid_dll_registration(WINDSPULSE_CLSID_STR)
    } else {
        check_clsid_dll_registration(WINDSPULSE_DS_CLSID_STR)
    }
}

pub fn is_virtual_camera_supported() -> bool {
    // Windows 11 uses Media Foundation MFCreateVirtualCamera; Windows 10 uses DirectShow COM filter.
    true
}

pub struct VirtualCamHost {
    vcam: Option<IMFVirtualCamera>,
    ds_active: bool,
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
                ds_active: false,
                com_inited,
                mf_inited: true,
            })
        }
    }

    pub fn is_registered(&self) -> bool {
        self.vcam.is_some() || self.ds_active
    }

    pub fn ensure_registered(&mut self) -> Result<(), String> {
        if self.vcam.is_some() || self.ds_active {
            return Ok(());
        }

        let dll_info = check_dll_registration();
        if !dll_info.registered {
            if is_mf_virtual_camera_supported() {
                return Err(
                    "Virtual camera COM DLL is not registered in HKLM. Register windpulse_vcam.dll first."
                        .to_string(),
                );
            }
            return Err(
                "Windows 10 DirectShow camera DLL is not registered in HKLM. Click Register Driver first."
                    .to_string(),
            );
        }

        if !is_mf_virtual_camera_supported() {
            // Windows 10 path: DirectShow filter reads frames directly from shared memory ring.
            self.ds_active = true;
            return Ok(());
        }

        let create_fn = load_vcam_api()
            .and_then(|api| api.create_vcam)
            .ok_or_else(|| {
                "Windows Media Foundation Virtual Camera API (mfsensorgroup.dll!MFCreateVirtualCamera) is not available on this Windows version (requires Windows 11 22H2+)."
                    .to_string()
            })?;

        let friendly = to_wide_null(WINDSPULSE_FRIENDLY_NAME);
        let clsid = to_wide_null(WINDSPULSE_CLSID_STR);

        unsafe {
            let mut raw_vcam: *mut c_void = std::ptr::null_mut();
            let hr = create_fn(
                MFVirtualCameraType_SoftwareCameraSource,
                MFVirtualCameraLifetime_Session,
                MFVirtualCameraAccess_CurrentUser,
                PCWSTR(friendly.as_ptr()),
                PCWSTR(clsid.as_ptr()),
                std::ptr::null(),
                0,
                &mut raw_vcam,
            );
            if hr.is_err() || raw_vcam.is_null() {
                let err = Error::from(hr);
                return Err(format!("MFCreateVirtualCamera failed: {err}"));
            }
            let vcam = IMFVirtualCamera::from_raw(raw_vcam);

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
        self.ds_active = false;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_vcam_api_dynamic_probe_no_panic() {
        let supported = is_virtual_camera_supported();
        assert!(supported);
        let mf_supported = is_mf_virtual_camera_supported();
        let backend = active_vcam_backend();
        if mf_supported {
            assert_eq!(backend, "win11_mf");
        } else {
            assert_eq!(backend, "win10_directshow");
        }
        let _ = check_dll_registration();
    }
}
