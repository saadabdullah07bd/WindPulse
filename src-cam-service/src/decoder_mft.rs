use std::mem::ManuallyDrop;

use windows::core::{Interface, GUID, VARIANT};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0,
    D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D10::ID3D10Multithread;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_BOX,
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
    D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_STAGING,
};
use windows::Win32::Media::MediaFoundation::{
    ICodecAPI, IMF2DBuffer, IMFActivate, IMFDXGIBuffer, IMFDXGIDeviceManager, IMFMediaBuffer,
    IMFSample, IMFTransform, MFCreateDXGIDeviceManager, MFCreateMediaType, MFCreateMemoryBuffer,
    MFCreateSample, MFMediaType_Video, MFTEnumEx, MFVideoArea, MFVideoFormat_H264,
    MFVideoFormat_HEVC, MFVideoFormat_NV12, MFVideoInterlace_Progressive, MFT_CATEGORY_VIDEO_DECODER,
    MFT_ENUM_FLAG_ASYNCMFT, MFT_ENUM_FLAG_HARDWARE, MFT_ENUM_FLAG_SORTANDFILTER,
    MFT_ENUM_FLAG_SYNCMFT, MFT_MESSAGE_COMMAND_FLUSH, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
    MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_MESSAGE_SET_D3D_MANAGER, MFT_OUTPUT_DATA_BUFFER,
    MFT_OUTPUT_STREAM_INFO, MFT_REGISTER_TYPE_INFO, MF_E_TRANSFORM_NEED_MORE_INPUT,
    MF_E_TRANSFORM_STREAM_CHANGE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE,
    MF_MT_MINIMUM_DISPLAY_APERTURE, MF_MT_SUBTYPE, MF_SA_D3D11_AWARE,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};

use crate::gpu_profile::{pick_best_dxgi_adapter, profile_from_d3d11_device};
use crate::gpu_studio::GpuStudioProcessor;
use crate::protocol::VideoEffectsConfig;

// CLSID_CMSH264DecoderMFT from wmcodecdsp.h: {62CE7E72-4C71-4D20-B15D-452831A87D9D}
const CLSID_CMSH264_DECODER_MFT: GUID = GUID::from_u128(0x62ce7e72_4c71_4d20_b15d_452831a87d9d);
// CODECAPI_AVLowLatencyMode from codecapi.h: {9C27891A-ED7A-40E1-88E8-B22727A024EE}
const CODECAPI_AV_LOW_LATENCY_MODE: GUID = GUID::from_u128(0x9c27891a_ed7a_40e1_88e8_b22727a024ee);
// CODECAPI_AVDecVideoAcceleration_H264 from codecapi.h: {F7DB8A2F-4F48-4EE8-AE31-8B6EBE558AE2}
const CODECAPI_AV_DEC_VIDEO_ACCEL_H264: GUID =
    GUID::from_u128(0xf7db8a2f_4f48_4ee8_ae31_8b6ebe558ae2);

struct D3d11HwContext {
    _dxgi_mgr: IMFDXGIDeviceManager,
    d3d_ctx: ID3D11DeviceContext,
    d3d_dev: ID3D11Device,
    staging_tex: Option<ID3D11Texture2D>,
    staging_w: u32,
    staging_h: u32,
    staging_fmt: u32,
    studio: Option<GpuStudioProcessor>,
    cpu_scratch: Vec<u8>,
}

pub struct H264MftDecoder {
    // Declare MFT BEFORE D3D11 context so Rust drops MFT first during teardown.
    mft: ManuallyDrop<Option<IMFTransform>>,
    hw_ctx: Option<D3d11HwContext>,
    coded_width: u32,
    coded_height: u32,
    display_width: u32,
    display_height: u32,
    provides_samples: bool,
    #[allow(dead_code)]
    hw_accelerated: bool,
}

unsafe impl Send for H264MftDecoder {}

impl Drop for H264MftDecoder {
    fn drop(&mut self) {
        // Release MFT before tearing down DXGI device manager / D3D11 device.
        unsafe {
            ManuallyDrop::drop(&mut self.mft);
        }
        self.hw_ctx = None;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoCodec {
    H264,
    Hevc,
}

unsafe fn activate_video_decoder_mft(subtype: GUID) -> Result<IMFTransform, String> {
    let in_info = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: subtype,
    };
    let flags = MFT_ENUM_FLAG_HARDWARE
        | MFT_ENUM_FLAG_ASYNCMFT
        | MFT_ENUM_FLAG_SYNCMFT
        | MFT_ENUM_FLAG_SORTANDFILTER;

    let mut ptr: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut count = 0u32;
    MFTEnumEx(
        MFT_CATEGORY_VIDEO_DECODER,
        flags,
        Some(&in_info),
        None,
        &mut ptr,
        &mut count,
    )
    .map_err(|e| format!("MFTEnumEx failed: {e}"))?;

    if ptr.is_null() || count == 0 {
        if !ptr.is_null() {
            CoTaskMemFree(Some(ptr as *const _));
        }
        return Err("No matching Windows Media Foundation decoder MFT registered".to_string());
    }

    let slice = std::slice::from_raw_parts_mut(ptr, count as usize);
    let mut result: Result<IMFTransform, String> =
        Err("Failed activating enumerated decoder MFT".to_string());
    for slot in slice.iter_mut() {
        if let Some(activate) = slot.take() {
            if result.is_err() {
                if let Ok(mft) = activate.ActivateObject::<IMFTransform>() {
                    result = Ok(mft);
                }
            }
            drop(activate);
        }
    }
    CoTaskMemFree(Some(ptr as *const _));
    result
}

impl H264MftDecoder {
    pub fn supports_hevc() -> bool {
        unsafe { activate_video_decoder_mft(MFVideoFormat_HEVC).is_ok() }
    }

    pub fn new(initial_width: u32, initial_height: u32) -> Result<Self, String> {
        Self::new_with_codec(VideoCodec::H264, initial_width, initial_height)
    }

    pub fn new_with_codec(
        codec: VideoCodec,
        initial_width: u32,
        initial_height: u32,
    ) -> Result<Self, String> {
        unsafe {
            let mft: IMFTransform = match codec {
                VideoCodec::H264 => {
                    CoCreateInstance(&CLSID_CMSH264_DECODER_MFT, None, CLSCTX_INPROC_SERVER)
                        .map_err(|e| format!("CoCreateInstance(CMSH264DecoderMFT) failed: {e}"))?
                }
                VideoCodec::Hevc => activate_video_decoder_mft(MFVideoFormat_HEVC)?,
            };

            // Enable low-latency & hardware DXVA/D3D11 decode mode when supported
            if let Ok(codec_api) = mft.cast::<ICodecAPI>() {
                let v_true = VARIANT::from(true);
                let _ = codec_api.SetValue(&CODECAPI_AV_LOW_LATENCY_MODE, &v_true);
                if codec == VideoCodec::H264 {
                    let v_one = VARIANT::from(1u32);
                    let _ = codec_api.SetValue(&CODECAPI_AV_DEC_VIDEO_ACCEL_H264, &v_one);
                }
            }
            if let Ok(attrs) = mft.GetAttributes() {
                let _ = attrs.SetUINT32(&CODECAPI_AV_LOW_LATENCY_MODE, 1);
            }

            // Attach highest-performance discrete GPU (NVIDIA NVDEC / AMD VCN / Intel QSV) via D3D11
            let mut hw_ctx: Option<D3d11HwContext> = None;
            let mut hw_accelerated = false;
            if let Some(ctx) = try_attach_d3d11(&mft) {
                hw_ctx = Some(ctx);
                hw_accelerated = true;
            }

            let in_subtype = match codec {
                VideoCodec::H264 => MFVideoFormat_H264,
                VideoCodec::Hevc => MFVideoFormat_HEVC,
            };

            let in_type = MFCreateMediaType().map_err(|e| format!("MFCreateMediaType: {e}"))?;
            in_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(|e| format!("SetGUID major: {e}"))?;
            in_type
                .SetGUID(&MF_MT_SUBTYPE, &in_subtype)
                .map_err(|e| format!("SetGUID subtype: {e}"))?;
            in_type
                .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                .map_err(|e| format!("SetUINT32 interlace: {e}"))?;
            let frame_size = ((initial_width as u64) << 32) | (initial_height as u64);
            in_type
                .SetUINT64(&MF_MT_FRAME_SIZE, frame_size)
                .map_err(|e| format!("SetUINT64 frame_size: {e}"))?;

            mft.SetInputType(0, &in_type, 0)
                .map_err(|e| format!("SetInputType({codec:?}) failed: {e}"))?;

            let mut decoder = Self {
                mft: ManuallyDrop::new(Some(mft)),
                hw_ctx,
                coded_width: initial_width,
                coded_height: initial_height,
                display_width: initial_width,
                display_height: initial_height,
                provides_samples: false,
                hw_accelerated,
            };
            decoder.select_nv12_output()?;
            if let Some(m) = decoder.mft.as_ref() {
                m.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)
                    .map_err(|e| format!("BEGIN_STREAMING failed: {e}"))?;
                m.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)
                    .map_err(|e| format!("START_OF_STREAM failed: {e}"))?;
            }

            Ok(decoder)
        }
    }

    #[allow(dead_code)]
    pub fn is_hardware_accelerated(&self) -> bool {
        self.hw_accelerated
    }

    pub fn is_ai_segmentation_ready(&self) -> bool {
        self.hw_ctx
            .as_ref()
            .and_then(|c| c.studio.as_ref())
            .is_some_and(|s| s.is_ai_ready())
    }

    unsafe fn select_nv12_output(&mut self) -> Result<(), String> {
        let mft = self.mft.as_ref().ok_or("Decoder released")?;
        let mut idx = 0u32;
        loop {
            let out_type = match mft.GetOutputAvailableType(0, idx) {
                Ok(t) => t,
                Err(_) => return Err("CMSH264DecoderMFT did not offer NV12 output".to_string()),
            };
            if let Ok(sub) = out_type.GetGUID(&MF_MT_SUBTYPE) {
                if sub == MFVideoFormat_NV12 {
                    mft.SetOutputType(0, &out_type, 0)
                        .map_err(|e| format!("SetOutputType(NV12) failed: {e}"))?;

                    if let Ok(fs) = out_type.GetUINT64(&MF_MT_FRAME_SIZE) {
                        let w = (fs >> 32) as u32;
                        let h = (fs & 0xFFFF_FFFF) as u32;
                        if w > 0 && h > 0 {
                            self.coded_width = w;
                            self.coded_height = h;
                            self.display_width = w;
                            self.display_height = h;
                        }
                    }

                    // Crop H.264 macroblock padding (e.g. 1920x1088 -> 1920x1080) using display aperture
                    let mut area = MFVideoArea::default();
                    let area_bytes = std::slice::from_raw_parts_mut(
                        (&mut area as *mut MFVideoArea) as *mut u8,
                        std::mem::size_of::<MFVideoArea>(),
                    );
                    if out_type.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, area_bytes, None).is_ok() {
                        let aw = area.Area.cx.max(0) as u32;
                        let ah = area.Area.cy.max(0) as u32;
                        if aw >= 16 && ah >= 16 && aw <= self.coded_width && ah <= self.coded_height {
                            self.display_width = aw & !1;
                            self.display_height = ah & !1;
                        }
                    }

                    let info: MFT_OUTPUT_STREAM_INFO = mft
                        .GetOutputStreamInfo(0)
                        .map_err(|e| format!("GetOutputStreamInfo failed: {e}"))?;
                    // MFT_OUTPUT_STREAM_PROVIDES_SAMPLES = 0x100
                    self.provides_samples = (info.dwFlags & 0x100) != 0;
                    return Ok(());
                }
            }
            idx += 1;
        }
    }

    pub fn flush(&mut self) {
        if let Some(mft) = self.mft.as_ref() {
            unsafe {
                let _ = mft.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
            }
        }
    }

    /// Decodes an H.264 Annex-B packet, optionally skipping GPU staging readback when catching
    /// up on buffered TCP packets while preserving MFT reference-frame state.
    #[allow(dead_code)]
    pub fn decode_packet_with_skip<F>(
        &mut self,
        annex_b: &[u8],
        pts_100ns: u64,
        skip_readback: bool,
        mut on_frame: F,
    ) -> Result<(), String>
    where
        F: FnMut(u32, u32, u64, &mut dyn FnMut(&mut [u8]) -> Result<(), String>) -> Result<(), String>,
    {
        self.decode_packet_with_effects(annex_b, pts_100ns, skip_readback, None, move |w, h, p, wr| {
            on_frame(w, h, p, wr)
        })
    }

    pub fn decode_packet_with_effects<F>(
        &mut self,
        annex_b: &[u8],
        pts_100ns: u64,
        skip_readback: bool,
        effects: Option<&VideoEffectsConfig>,
        mut on_frame: F,
    ) -> Result<(), String>
    where
        F: FnMut(u32, u32, u64, &mut dyn FnMut(&mut [u8]) -> Result<(), String>) -> Result<(), String>,
    {
        if annex_b.is_empty() {
            return Ok(());
        }

        unsafe {
            let buf: IMFMediaBuffer = MFCreateMemoryBuffer(annex_b.len() as u32)
                .map_err(|e| format!("MFCreateMemoryBuffer failed: {e}"))?;
            let mut ptr = std::ptr::null_mut();
            buf.Lock(&mut ptr, None, None)
                .map_err(|e| format!("Buffer lock failed: {e}"))?;
            std::ptr::copy_nonoverlapping(annex_b.as_ptr(), ptr, annex_b.len());
            let _ = buf.Unlock();
            buf.SetCurrentLength(annex_b.len() as u32)
                .map_err(|e| format!("SetCurrentLength failed: {e}"))?;

            let sample: IMFSample = MFCreateSample().map_err(|e| format!("MFCreateSample: {e}"))?;
            sample
                .AddBuffer(&buf)
                .map_err(|e| format!("AddBuffer: {e}"))?;
            sample
                .SetSampleTime(pts_100ns as i64)
                .map_err(|e| format!("SetSampleTime: {e}"))?;

            let mft = self.mft.as_ref().ok_or("Decoder released")?.clone();
            mft.ProcessInput(0, &sample, 0)
                .map_err(|e| format!("MFT ProcessInput failed: {e}"))?;

            loop {
                let mut out_sample_opt: Option<IMFSample> = None;
                if !self.provides_samples {
                    let info = mft
                        .GetOutputStreamInfo(0)
                        .map_err(|e| format!("GetOutputStreamInfo: {e}"))?;
                    let alloc_sz = info.cbSize.max(self.coded_width * self.coded_height * 2);
                    let out_buf = MFCreateMemoryBuffer(alloc_sz)
                        .map_err(|e| format!("MFCreateMemoryBuffer out: {e}"))?;
                    let s = MFCreateSample().map_err(|e| format!("MFCreateSample out: {e}"))?;
                    s.AddBuffer(&out_buf).map_err(|e| format!("AddBuffer out: {e}"))?;
                    out_sample_opt = Some(s);
                }

                let mut out_data = [MFT_OUTPUT_DATA_BUFFER {
                    dwStreamID: 0,
                    pSample: ManuallyDrop::new(out_sample_opt),
                    dwStatus: 0,
                    pEvents: ManuallyDrop::new(None),
                }];

                let mut status = 0u32;
                let res = mft.ProcessOutput(0, &mut out_data, &mut status);
                match res {
                    Ok(()) => {
                        let sample_opt = ManuallyDrop::take(&mut out_data[0].pSample);
                        let _ = ManuallyDrop::take(&mut out_data[0].pEvents);
                        if let Some(out_s) = sample_opt {
                            if !skip_readback {
                                let sample_pts = out_s
                                    .GetSampleTime()
                                    .map(|t| if t >= 0 { t as u64 } else { pts_100ns })
                                    .unwrap_or(pts_100ns);
                                let dw = self.display_width;
                                let dh = self.display_height;
                                let mut write_err: Option<String> = None;
                                {
                                    let mut writer = |dst: &mut [u8]| -> Result<(), String> {
                                        self.extract_nv12_into(&out_s, dst, effects)
                                    };
                                    if let Err(e) = on_frame(dw, dh, sample_pts, &mut writer) {
                                        write_err = Some(e);
                                    }
                                }
                                if let Some(e) = write_err {
                                    return Err(e);
                                }
                            }
                        }
                    }
                    Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => {
                        let _ = ManuallyDrop::take(&mut out_data[0].pSample);
                        let _ = ManuallyDrop::take(&mut out_data[0].pEvents);
                        break;
                    }
                    Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                        let _ = ManuallyDrop::take(&mut out_data[0].pSample);
                        let _ = ManuallyDrop::take(&mut out_data[0].pEvents);
                        self.select_nv12_output()?;
                    }
                    Err(e) => {
                        let _ = ManuallyDrop::take(&mut out_data[0].pSample);
                        let _ = ManuallyDrop::take(&mut out_data[0].pEvents);
                        if e.code() == E_FAIL {
                            break;
                        }
                        return Err(format!("MFT ProcessOutput failed: {e}"));
                    }
                }
            }
            Ok(())
        }
    }

    unsafe fn extract_nv12_into(
        &mut self,
        sample: &IMFSample,
        dst_nv12: &mut [u8],
        effects: Option<&VideoEffectsConfig>,
    ) -> Result<(), String> {
        let w = self.display_width as usize;
        let h = self.display_height as usize;
        let coded_h = self.coded_height.max(self.display_height) as usize;
        let packed_len = w * h * 3 / 2;
        if dst_nv12.len() < packed_len {
            return Err("Target NV12 slice too small".to_string());
        }

        // Fast path: direct D3D11 staging copy (or in-GPU studio processing) from DXVA surface
        if let Ok(first_buf) = sample.GetBufferByIndex(0) {
            if let Ok(dxgi_buf) = first_buf.cast::<IMFDXGIBuffer>() {
                if self.try_copy_from_dxgi_buffer(
                    &dxgi_buf,
                    w,
                    h,
                    &mut dst_nv12[..packed_len],
                    effects,
                ) {
                    return Ok(());
                }
            }
        }

        let buf = sample
            .ConvertToContiguousBuffer()
            .map_err(|e| format!("ConvertToContiguousBuffer failed: {e}"))?;

        if let Ok(buf2d) = buf.cast::<IMF2DBuffer>() {
            let mut scan0 = std::ptr::null_mut();
            let mut pitch = 0i32;
            buf2d
                .Lock2D(&mut scan0, &mut pitch)
                .map_err(|e| format!("Lock2D failed: {e}"))?;
            let stride = pitch.unsigned_abs() as usize;
            let src = scan0 as *const u8;
            if stride >= w {
                copy_nv12_strided(src, stride, coded_h, w, h, &mut dst_nv12[..packed_len]);
            }
            let _ = buf2d.Unlock2D();
        } else {
            let mut ptr = std::ptr::null_mut();
            let mut cur_len = 0u32;
            buf.Lock(&mut ptr, None, Some(&mut cur_len))
                .map_err(|e| format!("Buffer lock failed: {e}"))?;
            let src = ptr as *const u8;
            let coded_w = self.coded_width.max(self.display_width) as usize;
            let total_avail = cur_len as usize;
            if coded_w == w && coded_h == h {
                let copy_len = total_avail.min(packed_len);
                std::ptr::copy_nonoverlapping(src, dst_nv12.as_mut_ptr(), copy_len);
            } else if total_avail >= coded_w * (coded_h + h / 2) {
                copy_nv12_strided(src, coded_w, coded_h, w, h, &mut dst_nv12[..packed_len]);
            }
            let _ = buf.Unlock();
        }

        if let Some(fx) = effects {
            if !fx.is_passthrough() {
                if let Some(hw) = self.hw_ctx.as_mut() {
                    if let Some(studio) = hw.studio.as_mut() {
                        if hw.cpu_scratch.len() < packed_len {
                            hw.cpu_scratch.resize(packed_len, 0);
                        }
                        hw.cpu_scratch[..packed_len].copy_from_slice(&dst_nv12[..packed_len]);
                        let _ = studio.process_cpu_nv12(
                            &hw.cpu_scratch[..packed_len],
                            w as u32,
                            h as u32,
                            fx,
                            &mut dst_nv12[..packed_len],
                        );
                    }
                }
            }
        }

        Ok(())
    }

    unsafe fn try_copy_from_dxgi_buffer(
        &mut self,
        dxgi_buf: &IMFDXGIBuffer,
        w: usize,
        h: usize,
        dst_nv12: &mut [u8],
        effects: Option<&VideoEffectsConfig>,
    ) -> bool {
        let Some(hw) = self.hw_ctx.as_mut() else {
            return false;
        };
        let mut raw_tex: *mut std::ffi::c_void = std::ptr::null_mut();
        if dxgi_buf
            .GetResource(&ID3D11Texture2D::IID, &mut raw_tex)
            .is_err()
            || raw_tex.is_null()
        {
            return false;
        }
        let src_tex = ID3D11Texture2D::from_raw(raw_tex);
        let Ok(subresource) = dxgi_buf.GetSubresourceIndex() else {
            return false;
        };

        let mut desc = D3D11_TEXTURE2D_DESC::default();
        src_tex.GetDesc(&mut desc);
        if (desc.Width as usize) < w || (desc.Height as usize) < h {
            return false;
        }

        if let Some(fx) = effects {
            if !fx.is_passthrough() {
                if let Some(studio) = hw.studio.as_mut() {
                    if studio
                        .process_dxgi_texture(&src_tex, subresource, w as u32, h as u32, fx, dst_nv12)
                        .is_ok()
                    {
                        return true;
                    }
                }
            }
        }

        let fmt_raw = desc.Format.0 as u32;
        if hw.staging_tex.is_none()
            || hw.staging_w != w as u32
            || hw.staging_h != h as u32
            || hw.staging_fmt != fmt_raw
        {
            let mut sdesc = desc;
            sdesc.Width = w as u32;
            sdesc.Height = h as u32;
            sdesc.MipLevels = 1;
            sdesc.ArraySize = 1;
            sdesc.Usage = D3D11_USAGE_STAGING;
            sdesc.BindFlags = 0;
            sdesc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            sdesc.MiscFlags = 0;

            let mut staging: Option<ID3D11Texture2D> = None;
            if hw.d3d_dev.CreateTexture2D(&sdesc, None, Some(&mut staging)).is_err() {
                return false;
            }
            hw.staging_tex = staging;
            hw.staging_w = w as u32;
            hw.staging_h = h as u32;
            hw.staging_fmt = fmt_raw;
        }

        let Some(staging) = hw.staging_tex.as_ref() else {
            return false;
        };

        let src_box = D3D11_BOX {
            left: 0,
            top: 0,
            front: 0,
            right: w as u32,
            bottom: h as u32,
            back: 1,
        };
        hw.d3d_ctx.CopySubresourceRegion(
            staging,
            0,
            0,
            0,
            0,
            &src_tex,
            subresource,
            Some(&src_box),
        );

        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        if hw.d3d_ctx.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).is_err() {
            return false;
        }

        let stride = mapped.RowPitch as usize;
        let ok = if stride >= w && !mapped.pData.is_null() {
            copy_nv12_strided(mapped.pData as *const u8, stride, h, w, h, dst_nv12);
            true
        } else {
            false
        };
        hw.d3d_ctx.Unmap(staging, 0);
        ok
    }
}

unsafe fn copy_nv12_strided(
    src: *const u8,
    stride: usize,
    src_coded_h: usize,
    w: usize,
    h: usize,
    dst: &mut [u8],
) {
    if stride == w {
        let y_bytes = w * h;
        std::ptr::copy_nonoverlapping(src, dst.as_mut_ptr(), y_bytes);
        let uv_src = src.add(src_coded_h * stride);
        std::ptr::copy_nonoverlapping(uv_src, dst.as_mut_ptr().add(y_bytes), w * (h / 2));
    } else {
        for y in 0..h {
            std::ptr::copy_nonoverlapping(src.add(y * stride), dst.as_mut_ptr().add(y * w), w);
        }
        let uv_src = src.add(src_coded_h * stride);
        let uv_dst = dst.as_mut_ptr().add(w * h);
        for y in 0..(h / 2) {
            std::ptr::copy_nonoverlapping(uv_src.add(y * stride), uv_dst.add(y * w), w);
        }
    }
}

unsafe fn try_attach_d3d11(mft: &IMFTransform) -> Option<D3d11HwContext> {
    let attrs = mft.GetAttributes().ok()?;
    let aware = attrs.GetUINT32(&MF_SA_D3D11_AWARE).unwrap_or(0);
    if aware == 0 {
        return None;
    }

    let levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0];
    let mut d3d_dev: Option<ID3D11Device> = None;
    let mut d3d_ctx: Option<ID3D11DeviceContext> = None;
    let flags = D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT;

    let adapter = pick_best_dxgi_adapter();
    let created = if let Some(ref gpu) = adapter {
        D3D11CreateDevice(
            gpu,
            D3D_DRIVER_TYPE_UNKNOWN,
            None,
            flags,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut d3d_dev),
            None,
            Some(&mut d3d_ctx),
        )
    } else {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            None,
            flags,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut d3d_dev),
            None,
            Some(&mut d3d_ctx),
        )
    };

    if created.is_err() {
        return None;
    }

    let d3d_dev = d3d_dev?;
    let d3d_ctx = d3d_ctx?;

    if let Ok(mt) = d3d_dev.cast::<ID3D10Multithread>() {
        let _ = mt.SetMultithreadProtected(true);
    }

    let mut reset_token = 0u32;
    let mut dxgi_mgr: Option<IMFDXGIDeviceManager> = None;
    MFCreateDXGIDeviceManager(&mut reset_token, &mut dxgi_mgr).ok()?;
    let dxgi_mgr = dxgi_mgr?;
    dxgi_mgr.ResetDevice(&d3d_dev, reset_token).ok()?;

    let mgr_ptr = dxgi_mgr.as_raw() as usize;
    mft.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, mgr_ptr).ok()?;

    let gpu_profile = profile_from_d3d11_device(&d3d_dev);
    let studio = GpuStudioProcessor::new(d3d_dev.clone(), d3d_ctx.clone(), &gpu_profile).ok();

    Some(D3d11HwContext {
        _dxgi_mgr: dxgi_mgr,
        d3d_ctx,
        d3d_dev,
        staging_tex: None,
        staging_w: 0,
        staging_h: 0,
        staging_fmt: 0,
        studio,
        cpu_scratch: Vec::new(),
    })
}

/// Generates a compact 24-bit uncompressed BMP (downscaled to max 480px wide) as base64
/// for UI preview without adding image encoding dependencies.
pub fn nv12_to_preview_bmp_base64(nv12: &[u8], src_w: u32, src_h: u32) -> Option<(u32, u32, String)> {
    if src_w < 16 || src_h < 16 || nv12.len() < (src_w * src_h * 3 / 2) as usize {
        return None;
    }
    let dst_w = 480u32.min(src_w) & !1;
    let dst_h = ((src_h * dst_w) / src_w).max(2) & !1;

    let row_stride = ((dst_w * 3 + 3) & !3) as usize;
    let pixel_bytes = row_stride * dst_h as usize;
    let file_size = 54 + pixel_bytes;

    let mut bmp = vec![0u8; file_size];
    bmp[0] = b'B';
    bmp[1] = b'M';
    bmp[2..6].copy_from_slice(&(file_size as u32).to_le_bytes());
    bmp[10..14].copy_from_slice(&54u32.to_le_bytes());
    bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
    bmp[18..22].copy_from_slice(&(dst_w as i32).to_le_bytes());
    bmp[22..26].copy_from_slice(&(-(dst_h as i32)).to_le_bytes()); // top-down
    bmp[26..28].copy_from_slice(&1u16.to_le_bytes());
    bmp[28..30].copy_from_slice(&24u16.to_le_bytes());

    let y_plane = &nv12[..(src_w * src_h) as usize];
    let uv_plane = &nv12[(src_w * src_h) as usize..];

    let x_map: Vec<usize> = (0..dst_w).map(|dx| ((dx * src_w) / dst_w) as usize).collect();

    for dy in 0..dst_h {
        let sy = ((dy * src_h) / dst_h) as usize;
        let y_row = &y_plane[sy * src_w as usize..];
        let uv_row = &uv_plane[(sy / 2) * src_w as usize..];
        let out_row = &mut bmp[54 + dy as usize * row_stride..54 + (dy as usize + 1) * row_stride];
        for (dx, &sx) in x_map.iter().enumerate() {
            let y_val = y_row[sx] as i32;
            let uv_idx = sx & !1;
            let u_val = uv_row[uv_idx] as i32 - 128;
            let v_val = uv_row[uv_idx + 1] as i32 - 128;

            let c = (y_val - 16).max(0);
            let r = ((298 * c + 409 * v_val + 128) >> 8).clamp(0, 255) as u8;
            let g = ((298 * c - 100 * u_val - 208 * v_val + 128) >> 8).clamp(0, 255) as u8;
            let b = ((298 * c + 516 * u_val + 128) >> 8).clamp(0, 255) as u8;

            let off = dx * 3;
            out_row[off] = b;
            out_row[off + 1] = g;
            out_row[off + 2] = r;
        }
    }

    Some((dst_w, dst_h, base64_encode(&bmp)))
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = *chunk.get(1).unwrap_or(&0) as usize;
        let b2 = *chunk.get(2).unwrap_or(&0) as usize;
        out.push(TABLE[b0 >> 2] as char);
        out.push(TABLE[((b0 & 0x03) << 4) | (b1 >> 4)] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((b1 & 0x0f) << 2) | (b2 >> 6)] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[b2 & 0x3f] as char
        } else {
            '='
        });
    }
    out
}
