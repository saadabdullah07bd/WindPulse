use std::cell::RefCell;

struct PreviewScaleLut {
    sw: usize,
    sh: usize,
    dw: usize,
    dh: usize,
    y_idx: Vec<usize>,
    y_frac: Vec<u32>,
    c_idx: Vec<usize>,
    c_frac: Vec<u32>,
}

thread_local! {
    static PREVIEW_LUT: RefCell<Option<PreviewScaleLut>> = const { RefCell::new(None) };
}

fn with_preview_lut<F: FnOnce(&PreviewScaleLut)>(sw: usize, sh: usize, dw: usize, dh: usize, f: F) {
    PREVIEW_LUT.with(|cell| {
        let mut opt = cell.borrow_mut();
        let needs_rebuild = match opt.as_ref() {
            Some(l) => l.sw == sw && l.sh == sh && l.dw == dw && l.dh == dh,
            None => false,
        };
        if !needs_rebuild {
            let mut y_idx = Vec::with_capacity(dw);
            let mut y_frac = Vec::with_capacity(dw);
            for dx in 0..dw {
                let fx = (dx * (sw - 1) * 256) / (dw - 1).max(1);
                y_idx.push((fx >> 8).min(sw - 1));
                y_frac.push((fx & 0xff) as u32);
            }
            let src_cw = sw / 2;
            let dst_cw = dw / 2;
            let mut c_idx = Vec::with_capacity(dst_cw);
            let mut c_frac = Vec::with_capacity(dst_cw);
            for dx in 0..dst_cw {
                let fx = (dx * (src_cw - 1) * 256) / (dst_cw - 1).max(1);
                c_idx.push((fx >> 8).min(src_cw - 1));
                c_frac.push((fx & 0xff) as u32);
            }
            *opt = Some(PreviewScaleLut {
                sw,
                sh,
                dw,
                dh,
                y_idx,
                y_frac,
                c_idx,
                c_frac,
            });
        }
        f(opt.as_ref().unwrap());
    });
}

/// Lock-free shared-memory ring consumer & downscaled NV12 packet builder for UI WebGL preview.
pub fn pack_downscaled_nv12_packet(
    src: &[u8],
    src_w: u32,
    src_h: u32,
    src_stride: u32,
    seq: u64,
    out: &mut Vec<u8>,
) -> Option<(u32, u32)> {
    if src_w < 2 || src_h < 2 || src_stride < src_w {
        return None;
    }
    let pw = if src_w > 640 { 640 } else { src_w } & !1;
    let ph = (((src_h as u64 * pw as u64) / src_w as u64) as u32 & !1).max(2);
    let y_len = (pw as usize) * (ph as usize);
    let uv_len = y_len / 2;
    let total_len = 20 + y_len + uv_len;

    let required_src = (src_stride as usize) * (src_h as usize * 3 / 2);
    if src.len() < required_src {
        return None;
    }

    out.clear();
    out.resize(total_len, 0);
    out[0..4].copy_from_slice(b"WPNV");
    out[4..8].copy_from_slice(&pw.to_le_bytes());
    out[8..12].copy_from_slice(&ph.to_le_bytes());
    out[12..20].copy_from_slice(&seq.to_le_bytes());

    let sw = src_w as usize;
    let sh = src_h as usize;
    let stride = src_stride as usize;
    let dw = pw as usize;
    let dh = ph as usize;

    // Luma Y plane
    if dw == sw && dh == sh {
        let mut off = 20usize;
        for dy in 0..dh {
            out[off..off + sw].copy_from_slice(&src[dy * stride..dy * stride + sw]);
            off += sw;
        }
        let uv_base = sh * stride;
        let dst_ch = dh / 2;
        for dy in 0..dst_ch {
            out[off..off + sw].copy_from_slice(&src[uv_base + dy * stride..uv_base + dy * stride + sw]);
            off += sw;
        }
        return Some((pw, ph));
    }

    with_preview_lut(sw, sh, dw, dh, |lut| {
        let (hdr_y, uv_out) = out[20..total_len].split_at_mut(y_len);
        for dy in 0..dh {
            let fy = (dy * (sh - 1) * 256) / (dh - 1).max(1);
            let y0 = (fy >> 8).min(sh - 1);
            let y1 = (y0 + 1).min(sh - 1);
            let wy = (fy & 0xff) as u32;
            let iwy = 256 - wy;

            let row0 = &src[y0 * stride..y0 * stride + sw];
            let row1 = &src[y1 * stride..y1 * stride + sw];
            let dst_row = &mut hdr_y[dy * dw..(dy + 1) * dw];

            for i in 0..dw {
                // Safety: `lut.y_idx[i] < sw` and `row0`/`row1` have length `sw`
                unsafe {
                    let x0 = *lut.y_idx.get_unchecked(i);
                    let x1 = (x0 + 1).min(sw - 1);
                    let wx = *lut.y_frac.get_unchecked(i);
                    let iwx = 256 - wx;
                    let top = (*row0.get_unchecked(x0) as u32) * iwx + (*row0.get_unchecked(x1) as u32) * wx;
                    let bot = (*row1.get_unchecked(x0) as u32) * iwx + (*row1.get_unchecked(x1) as u32) * wx;
                    *dst_row.get_unchecked_mut(i) = ((top * iwy + bot * wy + 32768) >> 16) as u8;
                }
            }
        }

        let uv_base = sh * stride;
        let src_cw = sw / 2;
        let src_ch = sh / 2;
        let dst_cw = dw / 2;
        let dst_ch = dh / 2;

        for dy in 0..dst_ch {
            let fy = (dy * (src_ch - 1) * 256) / (dst_ch - 1).max(1);
            let y0 = (fy >> 8).min(src_ch - 1);
            let y1 = (y0 + 1).min(src_ch - 1);
            let wy = (fy & 0xff) as u32;
            let iwy = 256 - wy;

            let row0 = &src[uv_base + y0 * stride..uv_base + y0 * stride + sw];
            let row1 = &src[uv_base + y1 * stride..uv_base + y1 * stride + sw];
            let dst_row = &mut uv_out[dy * dw..(dy + 1) * dw];

            for i in 0..dst_cw {
                unsafe {
                    let cx0 = *lut.c_idx.get_unchecked(i);
                    let x0 = cx0 * 2;
                    let x1 = ((cx0 + 1).min(src_cw - 1)) * 2;
                    let wx = *lut.c_frac.get_unchecked(i);
                    let iwx = 256 - wx;

                    let top_u = (*row0.get_unchecked(x0) as u32) * iwx + (*row0.get_unchecked(x1) as u32) * wx;
                    let bot_u = (*row1.get_unchecked(x0) as u32) * iwx + (*row1.get_unchecked(x1) as u32) * wx;
                    *dst_row.get_unchecked_mut(i * 2) = ((top_u * iwy + bot_u * wy + 32768) >> 16) as u8;

                    let top_v = (*row0.get_unchecked(x0 + 1) as u32) * iwx + (*row0.get_unchecked(x1 + 1) as u32) * wx;
                    let bot_v = (*row1.get_unchecked(x0 + 1) as u32) * iwx + (*row1.get_unchecked(x1 + 1) as u32) * wx;
                    *dst_row.get_unchecked_mut(i * 2 + 1) = ((top_v * iwy + bot_v * wy + 32768) >> 16) as u8;
                }
            }
        }
    });

    Some((pw, ph))
}

#[cfg(target_os = "windows")]
mod shm_reader {
    use super::pack_downscaled_nv12_packet;
    use std::ffi::c_void;
    use std::path::PathBuf;
    use std::sync::atomic::{fence, Ordering};
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    const WP_SHM_MAGIC: u32 = 0x5750_5643; // "WPVC"
    const WP_SHM_VERSION: u32 = 1;
    const WP_RING_SLOTS: u32 = 3;
    const WP_MAX_SLOT_BYTES: usize = 13 * 1024 * 1024;
    const WP_PIXFMT_NV12: u32 = 1;
    const WP_STREAM_STREAMING: u32 = 2;
    const WP_STREAM_TEST_PATTERN: u32 = 6;

    const GENERIC_READ: u32 = 0x8000_0000;
    const FILE_SHARE_READ: u32 = 0x0000_0001;
    const FILE_SHARE_WRITE: u32 = 0x0000_0002;
    const FILE_SHARE_DELETE: u32 = 0x0000_0004;
    const OPEN_EXISTING: u32 = 3;
    const FILE_ATTRIBUTE_NORMAL: u32 = 0x0000_0080;
    const PAGE_READONLY: u32 = 0x02;
    const FILE_MAP_READ: u32 = 0x0004;
    const INVALID_HANDLE_VALUE: isize = -1;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            lpFileName: *const u16,
            dwDesiredAccess: u32,
            dwShareMode: u32,
            lpSecurityAttributes: *const c_void,
            dwCreationDisposition: u32,
            dwFlagsAndAttributes: u32,
            hTemplateFile: isize,
        ) -> isize;
        fn GetFileSizeEx(hFile: isize, lpFileSize: *mut i64) -> i32;
        fn CreateFileMappingW(
            hFile: isize,
            lpFileMappingAttributes: *const c_void,
            flProtect: u32,
            dwMaximumSizeHigh: u32,
            dwMaximumSizeLow: u32,
            lpName: *const u16,
        ) -> isize;
        fn MapViewOfFile(
            hFileMappingObject: isize,
            dwDesiredAccess: u32,
            dwFileOffsetHigh: u32,
            dwFileOffsetLow: u32,
            dwNumberOfBytesToMap: usize,
        ) -> *const c_void;
        fn UnmapViewOfFile(lpBaseAddress: *const c_void) -> i32;
        fn CloseHandle(hObject: isize) -> i32;
        fn GetTickCount64() -> u64;
    }

    #[repr(C, align(64))]
    struct WPShmHeader {
        magic: u32,
        version: u32,
        slot_count: u32,
        slot_stride: u32,
        write_counter: u64,
        active_slot: u32,
        stream_state: u32,
        target_width: u32,
        target_height: u32,
        target_fps_num: u32,
        target_fps_den: u32,
        producer_heartbeat_ms: u64,
        reserved: [u8; 8],
    }

    #[repr(C, align(64))]
    struct WPShmSlot {
        seq: u64,
        timestamp_100ns: u64,
        width: u32,
        height: u32,
        stride: u32,
        data_size: u32,
        pixel_format: u32,
        flags: u32,
        reserved: [u8; 24],
        data: [u8; WP_MAX_SLOT_BYTES],
    }

    #[repr(C)]
    struct WPShmRegion {
        header: WPShmHeader,
        slots: [WPShmSlot; WP_RING_SLOTS as usize],
    }

    const _: () = assert!(std::mem::size_of::<WPShmHeader>() == 64);
    const _: () = assert!(std::mem::offset_of!(WPShmSlot, data) == 64);

    struct ShmPreviewReader {
        file: isize,
        mapping: isize,
        view: *const WPShmRegion,
        last_open_attempt: Option<Instant>,
    }

    unsafe impl Send for ShmPreviewReader {}

    impl ShmPreviewReader {
        fn new() -> Self {
            Self {
                file: INVALID_HANDLE_VALUE,
                mapping: 0,
                view: std::ptr::null(),
                last_open_attempt: None,
            }
        }

        fn close(&mut self) {
            unsafe {
                if !self.view.is_null() {
                    let _ = UnmapViewOfFile(self.view as *const c_void);
                    self.view = std::ptr::null();
                }
                if self.mapping != 0 {
                    let _ = CloseHandle(self.mapping);
                    self.mapping = 0;
                }
                if self.file != INVALID_HANDLE_VALUE {
                    let _ = CloseHandle(self.file);
                    self.file = INVALID_HANDLE_VALUE;
                }
            }
        }

        fn resolve_shm_candidates() -> Vec<PathBuf> {
            let mut list = Vec::new();
            if let Ok(prog_data) = std::env::var("ProgramData") {
                list.push(PathBuf::from(prog_data).join("WindPulse").join("shm").join("frames.bin"));
            } else {
                list.push(PathBuf::from(r"C:\ProgramData\WindPulse\shm\frames.bin"));
            }
            list.push(std::env::temp_dir().join("WindPulse").join("shm").join("frames.bin"));
            list
        }

        fn ensure_mapped(&mut self) -> bool {
            if !self.view.is_null() {
                return true;
            }
            let now = Instant::now();
            if let Some(prev) = self.last_open_attempt {
                if now.duration_since(prev) < Duration::from_millis(400) {
                    return false;
                }
            }
            self.last_open_attempt = Some(now);

            let region_size = std::mem::size_of::<WPShmRegion>();
            for candidate in Self::resolve_shm_candidates() {
                if !candidate.exists() {
                    continue;
                }
                let mut wide: Vec<u16> = candidate.to_string_lossy().encode_utf16().collect();
                wide.push(0);

                unsafe {
                    let h_file = CreateFileW(
                        wide.as_ptr(),
                        GENERIC_READ,
                        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                        std::ptr::null(),
                        OPEN_EXISTING,
                        FILE_ATTRIBUTE_NORMAL,
                        0,
                    );
                    if h_file == INVALID_HANDLE_VALUE {
                        continue;
                    }

                    let mut file_size: i64 = 0;
                    if GetFileSizeEx(h_file, &mut file_size) == 0
                        || (file_size as usize) < region_size
                    {
                        let _ = CloseHandle(h_file);
                        continue;
                    }

                    let h_map = CreateFileMappingW(
                        h_file,
                        std::ptr::null(),
                        PAGE_READONLY,
                        0,
                        0,
                        std::ptr::null(),
                    );
                    if h_map == 0 {
                        let _ = CloseHandle(h_file);
                        continue;
                    }

                    let view = MapViewOfFile(h_map, FILE_MAP_READ, 0, 0, region_size);
                    if view.is_null() {
                        let _ = CloseHandle(h_map);
                        let _ = CloseHandle(h_file);
                        continue;
                    }

                    self.file = h_file;
                    self.mapping = h_map;
                    self.view = view as *const WPShmRegion;
                    return true;
                }
            }
            false
        }

        fn read_packet(&mut self, last_seq: Option<u64>) -> Result<Option<Vec<u8>>, String> {
            if !self.ensure_mapped() || self.view.is_null() {
                return Ok(None);
            }

            unsafe {
                let region = &*self.view;
                let magic = std::ptr::read_volatile(&region.header.magic);
                let version = std::ptr::read_volatile(&region.header.version);
                let slot_count = std::ptr::read_volatile(&region.header.slot_count);
                if magic != WP_SHM_MAGIC || version != WP_SHM_VERSION || slot_count != WP_RING_SLOTS {
                    self.close();
                    return Ok(None);
                }

                fence(Ordering::Acquire);
                let stream_state = std::ptr::read_volatile(&region.header.stream_state);
                let hb = std::ptr::read_volatile(&region.header.producer_heartbeat_ms);
                let now_ms = GetTickCount64();
                if hb == 0 || now_ms.saturating_sub(hb) > 3000 {
                    self.close();
                    return Ok(None);
                }
                if stream_state != WP_STREAM_STREAMING && stream_state != WP_STREAM_TEST_PATTERN {
                    return Ok(None);
                }

                let active_slot = std::ptr::read_volatile(&region.header.active_slot);
                let start_idx = active_slot % WP_RING_SLOTS;
                let mut packet = Vec::new();

                for attempt in 0..WP_RING_SLOTS {
                    let idx = ((start_idx + WP_RING_SLOTS - attempt) % WP_RING_SLOTS) as usize;
                    let slot = &region.slots[idx];

                    let seq1 = std::ptr::read_volatile(&slot.seq);
                    fence(Ordering::Acquire);
                    let flags = std::ptr::read_volatile(&slot.flags);
                    if (seq1 & 1) != 0 || (flags & 1) == 0 {
                        continue;
                    }
                    if last_seq == Some(seq1) {
                        return Ok(None);
                    }

                    let w = std::ptr::read_volatile(&slot.width);
                    let h = std::ptr::read_volatile(&slot.height);
                    let stride = std::ptr::read_volatile(&slot.stride);
                    let data_size = std::ptr::read_volatile(&slot.data_size);
                    let pixfmt = std::ptr::read_volatile(&slot.pixel_format);

                    if w < 2
                        || h < 2
                        || (w & 1) != 0
                        || (h & 1) != 0
                        || stride < w
                        || pixfmt != WP_PIXFMT_NV12
                        || (data_size as usize) > WP_MAX_SLOT_BYTES
                    {
                        continue;
                    }

                    let src_slice = &slot.data[..(data_size as usize)];
                    if pack_downscaled_nv12_packet(src_slice, w, h, stride, seq1, &mut packet).is_none() {
                        continue;
                    }

                    fence(Ordering::Acquire);
                    let seq2 = std::ptr::read_volatile(&slot.seq);
                    if seq1 == seq2 {
                        return Ok(Some(packet));
                    }
                }
            }

            Ok(None)
        }
    }

    impl Drop for ShmPreviewReader {
        fn drop(&mut self) {
            self.close();
        }
    }

    pub fn read_preview_binary_packet(last_seq: Option<u64>) -> Result<Option<Vec<u8>>, String> {
        static READER: OnceLock<Mutex<ShmPreviewReader>> = OnceLock::new();
        let mutex = READER.get_or_init(|| Mutex::new(ShmPreviewReader::new()));
        let mut guard = mutex
            .lock()
            .map_err(|_| "Shared memory reader mutex poisoned".to_string())?;
        guard.read_packet(last_seq)
    }
}

pub fn read_preview_binary_packet(last_seq: Option<u64>) -> Result<Option<Vec<u8>>, String> {
    #[cfg(target_os = "windows")]
    {
        shm_reader::read_preview_binary_packet(last_seq)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = last_seq;
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::pack_downscaled_nv12_packet;

    #[test]
    fn test_pack_downscaled_nv12_packet() {
        let w = 1280u32;
        let h = 720u32;
        let src = vec![42u8; (w * h * 3 / 2) as usize];
        let mut out = Vec::new();
        let (pw, ph) = pack_downscaled_nv12_packet(&src, w, h, w, 98, &mut out).unwrap();
        assert_eq!((pw, ph), (640, 360));
        assert_eq!(&out[0..4], b"WPNV");
        assert_eq!(u32::from_le_bytes(out[4..8].try_into().unwrap()), 640);
        assert_eq!(u32::from_le_bytes(out[8..12].try_into().unwrap()), 360);
        assert_eq!(u64::from_le_bytes(out[12..20].try_into().unwrap()), 98);
        assert_eq!(out.len(), 20 + 640 * 360 * 3 / 2);
        assert!(out[20..].iter().all(|&b| b == 42));
    }
}
