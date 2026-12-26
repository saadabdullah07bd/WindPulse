use std::path::{Path, PathBuf};
use std::sync::atomic::{fence, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_ALWAYS,
};
use windows::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, FILE_MAP_ALL_ACCESS,
    MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READWRITE,
};
use windows::Win32::System::SystemInformation::GetTickCount64;

use crate::security::{shm_file_sddl, to_wide_null, OwnedSecurityDescriptor};

pub const WP_SHM_MAGIC: u32 = 0x5750_5643; // "WPVC"
pub const WP_SHM_VERSION: u32 = 1;
pub const WP_RING_SLOTS: u32 = 3;
pub const WP_MAX_SLOT_BYTES: usize = 13 * 1024 * 1024;
pub const WP_PIXFMT_NV12: u32 = 1;

#[allow(dead_code)]
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WPStreamState {
    Idle = 0,
    Initializing = 1,
    Streaming = 2,
    Reconnecting = 3,
    Unavailable = 4,
    Error = 5,
    TestPattern = 6,
}

#[repr(C, align(64))]
pub struct WPShmSlot {
    pub seq: u64,
    pub timestamp_100ns: u64,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub data_size: u32,
    pub pixel_format: u32,
    pub flags: u32,
    pub reserved: [u8; 24],
    pub data: [u8; WP_MAX_SLOT_BYTES],
}

#[repr(C, align(64))]
pub struct WPShmHeader {
    pub magic: u32,
    pub version: u32,
    pub slot_count: u32,
    pub slot_stride: u32,
    pub write_counter: u64,
    pub active_slot: u32,
    pub stream_state: u32,
    pub target_width: u32,
    pub target_height: u32,
    pub target_fps_num: u32,
    pub target_fps_den: u32,
    pub producer_heartbeat_ms: u64,
    pub reserved: [u8; 8],
}

#[repr(C)]
pub struct WPShmRegion {
    pub header: WPShmHeader,
    pub slots: [WPShmSlot; WP_RING_SLOTS as usize],
}

const _: () = assert!(std::mem::size_of::<WPShmHeader>() == 64);
const _: () = assert!(std::mem::offset_of!(WPShmSlot, data) == 64);

pub struct ShmRingProducer {
    file: HANDLE,
    mapping: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    path: PathBuf,
}

unsafe impl Send for ShmRingProducer {}
unsafe impl Sync for ShmRingProducer {}

impl ShmRingProducer {
    pub fn open_or_create() -> Result<Self, String> {
        let dir = resolve_shm_dir();
        let file_path = dir.join("frames.bin");

        let sddl = shm_file_sddl()?;
        let sd = OwnedSecurityDescriptor::from_sddl(&sddl)?;
        let mut sa = sd.as_security_attributes(false);

        ensure_dir_with_acl(&dir, &mut sa)?;

        let wide_file = to_wide_null(&file_path.to_string_lossy());
        let file = unsafe {
            CreateFileW(
                PCWSTR(wide_file.as_ptr()),
                0xC000_0000, // GENERIC_READ | GENERIC_WRITE
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                Some(&sa),
                OPEN_ALWAYS,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
        }
        .map_err(|e| format!("CreateFileW({}) failed: {e}", file_path.display()))?;

        if file == INVALID_HANDLE_VALUE {
            return Err("Invalid SHM file handle".to_string());
        }

        let region_size = std::mem::size_of::<WPShmRegion>() as u64;
        let max_high = (region_size >> 32) as u32;
        let max_low = (region_size & 0xFFFF_FFFF) as u32;

        let mapping = unsafe {
            CreateFileMappingW(
                file,
                Some(&sa),
                PAGE_READWRITE,
                max_high,
                max_low,
                None,
            )
        }
        .map_err(|e| {
            unsafe {
                let _ = CloseHandle(file);
            }
            format!("CreateFileMappingW failed: {e}")
        })?;

        let view = unsafe { MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, region_size as usize) };
        if view.Value.is_null() {
            unsafe {
                let _ = CloseHandle(mapping);
                let _ = CloseHandle(file);
            }
            return Err("MapViewOfFile failed".to_string());
        }

        let mut producer = Self {
            file,
            mapping,
            view,
            path: file_path,
        };
        producer.init_header();
        Ok(producer)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn region_mut(&mut self) -> &mut WPShmRegion {
        unsafe { &mut *(self.view.Value as *mut WPShmRegion) }
    }

    fn init_header(&mut self) {
        let now_ms = unsafe { GetTickCount64() };
        let region = self.region_mut();
        region.header.magic = WP_SHM_MAGIC;
        region.header.version = WP_SHM_VERSION;
        region.header.slot_count = WP_RING_SLOTS;
        region.header.slot_stride = std::mem::size_of::<WPShmSlot>() as u32;
        region.header.write_counter = 0;
        region.header.active_slot = 0;
        region.header.stream_state = WPStreamState::Idle as u32;
        region.header.target_width = 1280;
        region.header.target_height = 720;
        region.header.target_fps_num = 30;
        region.header.target_fps_den = 1;
        region.header.producer_heartbeat_ms = now_ms;
        for slot in region.slots.iter_mut() {
            slot.seq = 0;
            slot.flags = 0;
            slot.data_size = 0;
        }
        fence(Ordering::Release);
    }

    pub fn update_state(&mut self, state: WPStreamState, width: u32, height: u32, fps: u32) {
        let now_ms = unsafe { GetTickCount64() };
        let region = self.region_mut();
        region.header.stream_state = state as u32;
        region.header.target_width = width;
        region.header.target_height = height;
        region.header.target_fps_num = fps.max(1);
        region.header.target_fps_den = 1;
        region.header.producer_heartbeat_ms = now_ms;
        fence(Ordering::Release);
    }

    pub fn heartbeat(&mut self) {
        let now_ms = unsafe { GetTickCount64() };
        let region = self.region_mut();
        region.header.producer_heartbeat_ms = now_ms;
        fence(Ordering::Release);
    }

    pub fn write_nv12_frame(
        &mut self,
        width: u32,
        height: u32,
        timestamp_100ns: u64,
        nv12: &[u8],
    ) -> Result<u64, String> {
        let expected = (width as usize) * (height as usize) * 3 / 2;
        if nv12.len() < expected {
            return Err(format!(
                "Invalid NV12 buffer size {} (expected {})",
                nv12.len(),
                expected
            ));
        }
        self.write_nv12_with(width, height, timestamp_100ns, |dst| {
            dst.copy_from_slice(&nv12[..expected]);
            Ok(())
        })
    }

    pub fn write_nv12_with<F>(
        &mut self,
        width: u32,
        height: u32,
        timestamp_100ns: u64,
        writer: F,
    ) -> Result<u64, String>
    where
        F: FnOnce(&mut [u8]) -> Result<(), String>,
    {
        let expected = (width as usize) * (height as usize) * 3 / 2;
        if width == 0 || height == 0 || (width & 1) != 0 || (height & 1) != 0 {
            return Err(format!("Invalid frame dimensions {width}x{height}"));
        }
        if expected > WP_MAX_SLOT_BYTES {
            return Err(format!(
                "Frame size {expected} exceeds SHM slot capacity {WP_MAX_SLOT_BYTES}"
            ));
        }

        let now_ms = unsafe { GetTickCount64() };
        let region = self.region_mut();
        let next_idx = ((region.header.active_slot + 1) % WP_RING_SLOTS) as usize;
        let slot = &mut region.slots[next_idx];

        let prev_even = slot.seq & !1u64;
        slot.seq = prev_even.wrapping_add(1); // Odd = write in progress
        fence(Ordering::Release);

        if let Err(err) = writer(&mut slot.data[..expected]) {
            slot.flags = 0;
            fence(Ordering::Release);
            slot.seq = prev_even.wrapping_add(2);
            return Err(err);
        }

        slot.timestamp_100ns = timestamp_100ns;
        slot.width = width;
        slot.height = height;
        slot.stride = width;
        slot.data_size = expected as u32;
        slot.pixel_format = WP_PIXFMT_NV12;
        slot.flags = 1;

        fence(Ordering::Release);
        slot.seq = prev_even.wrapping_add(2); // Even = stable frame

        region.header.active_slot = next_idx as u32;
        region.header.write_counter = region.header.write_counter.wrapping_add(1);
        region.header.stream_state = WPStreamState::Streaming as u32;
        region.header.target_width = width;
        region.header.target_height = height;
        region.header.producer_heartbeat_ms = now_ms;
        fence(Ordering::Release);

        Ok(region.header.write_counter)
    }

    #[allow(dead_code)]
    pub fn read_active_nv12_for_preview(&mut self) -> Option<(u32, u32, &[u8])> {
        let region = unsafe { &*(self.view.Value as *const WPShmRegion) };
        let idx = (region.header.active_slot % WP_RING_SLOTS) as usize;
        let slot = &region.slots[idx];
        if (slot.seq & 1) != 0 || (slot.flags & 1) == 0 {
            return None;
        }
        let len = slot.data_size as usize;
        if len == 0 || len > WP_MAX_SLOT_BYTES {
            return None;
        }
        Some((slot.width, slot.height, &slot.data[..len]))
    }

    pub fn write_test_pattern_frame(&mut self, width: u32, height: u32, frame_idx: u64) -> Result<u64, String> {
        let mut buf = vec![0u8; (width as usize) * (height as usize) * 3 / 2];
        generate_nv12_test_pattern(width, height, frame_idx, &mut buf);
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64 / 100)
            .unwrap_or(frame_idx * 333_333);
        let res = self.write_nv12_frame(width, height, ts, &buf)?;
        self.region_mut().header.stream_state = WPStreamState::TestPattern as u32;
        fence(Ordering::Release);
        Ok(res)
    }
}

impl Drop for ShmRingProducer {
    fn drop(&mut self) {
        let region = self.region_mut();
        region.header.stream_state = WPStreamState::Idle as u32;
        region.header.producer_heartbeat_ms = 0;
        fence(Ordering::Release);
        unsafe {
            let _ = UnmapViewOfFile(self.view);
            let _ = CloseHandle(self.mapping);
            let _ = CloseHandle(self.file);
        }
    }
}

fn resolve_shm_dir() -> PathBuf {
    if let Ok(prog_data) = std::env::var("ProgramData") {
        let candidate = PathBuf::from(prog_data).join("WindPulse").join("shm");
        if std::fs::create_dir_all(&candidate).is_ok() {
            return candidate;
        }
    }
    let fallback = std::env::temp_dir().join("WindPulse").join("shm");
    let _ = std::fs::create_dir_all(&fallback);
    fallback
}

fn ensure_dir_with_acl(dir: &Path, sa: &mut windows::Win32::Security::SECURITY_ATTRIBUTES) -> Result<(), String> {
    if let Some(parent) = dir.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let wide = to_wide_null(&dir.to_string_lossy());
    unsafe {
        let _ = CreateDirectoryW(PCWSTR(wide.as_ptr()), Some(sa));
    }
    if dir.exists() {
        Ok(())
    } else {
        std::fs::create_dir_all(dir).map_err(|e| format!("Failed creating {}: {e}", dir.display()))
    }
}

fn generate_nv12_test_pattern(width: u32, height: u32, frame_idx: u64, out: &mut [u8]) {
    const BARS: [(u8, u8, u8); 7] = [
        (180, 128, 128),
        (162, 44, 142),
        (131, 156, 44),
        (112, 72, 58),
        (84, 184, 198),
        (65, 100, 212),
        (35, 212, 114),
    ];
    let w = width as usize;
    let h = height as usize;
    let bar_w = (w / 7) & !1;
    for (i, &(y_val, u_val, v_val)) in BARS.iter().enumerate() {
        let x0 = i * bar_w;
        let x1 = if i == 6 { w } else { x0 + bar_w };
        for y in 0..h {
            out[y * w + x0..y * w + x1].fill(y_val);
        }
        let uv_base = w * h;
        for y in 0..(h / 2) {
            let row = uv_base + y * w;
            for x in (x0..x1).step_by(2) {
                out[row + x] = u_val;
                out[row + x + 1] = v_val;
            }
        }
    }
    let box_sz = ((h / 10) & !1).max(32);
    let travel = w.saturating_sub(box_sz).max(1);
    let bx = ((frame_idx as usize * 8) % travel) & !1;
    let by = (h / 2 - box_sz / 2) & !1;
    for y in by..(by + box_sz).min(h) {
        out[y * w + bx..(y * w + bx + box_sz).min(y * w + w)].fill(235);
    }
}
