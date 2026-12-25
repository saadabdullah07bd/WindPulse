#[cfg(all(target_os = "windows", target_env = "msvc"))]
#[link(name = "synchronization")]
extern "system" {
    pub fn WaitOnAddress(
        Address: *const core::ffi::c_void,
        CompareAddress: *const core::ffi::c_void,
        AddressSize: usize,
        dwMilliseconds: u32,
    ) -> i32;
    pub fn WakeByAddressAll(Address: *const core::ffi::c_void);
}
