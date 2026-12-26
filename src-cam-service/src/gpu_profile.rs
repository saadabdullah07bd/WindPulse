use windows::core::Interface;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11VideoDevice, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_NV12;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter, IDXGIAdapter1, IDXGIFactory6, DXGI_ADAPTER_DESC1,
    DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
};

const D3D11_DECODER_PROFILE_H264_VLD_NOFGT: windows::core::GUID =
    windows::core::GUID::from_u128(0x1b81be68_a0c7_11d3_b984_00c04f2e73c5);
const D3D11_DECODER_PROFILE_HEVC_VLD_MAIN: windows::core::GUID =
    windows::core::GUID::from_u128(0x5b11d51b_2f4c_4452_bcc3_09f2a1160cc0);
const D3D11_DECODER_PROFILE_AV1_VLD_PROFILE0: windows::core::GUID =
    windows::core::GUID::from_u128(0xb8be4ccb_cf53_46ba_8d59_d6b8a6da5d2a);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GpuTier {
    NvidiaRtxBlackwellAda, // RTX 40 / 50
    NvidiaRtxAmpere,      // RTX 30 (3060+)
    NvidiaGtxOrOlder,     // GTX 16 / 10 / RTX 20
    AmdRdnaModern,        // RX 6000 / 7000 / 9000
    AmdRdna1,             // RX 5000
    AmdPolaris,           // RX 500 / 580 / 400
    AmdRyzenApu,          // Ryzen 5600G / 5700G Vega & integrated AMD APUs (UMA)
    IntelArc,             // Intel Arc A/B series
    IntelIntegrated,      // Intel UHD / Iris Xe
    SoftwareFallback,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct GpuTuningProfile {
    pub name: String,
    pub vendor: &'static str,
    pub tier: GpuTier,
    pub dedicated_vram_mb: u64,
    pub shared_mem_mb: u64,
    pub is_integrated_apu: bool,
    pub h264_hwdec: bool,
    pub hevc_hwdec: bool,
    pub av1_hwdec: bool,
    pub ai_eval_interval_ms: u128,
    pub blur_downsample: u32,
}

impl Default for GpuTuningProfile {
    fn default() -> Self {
        Self {
            name: "Generic GPU".to_string(),
            vendor: "Unknown",
            tier: GpuTier::SoftwareFallback,
            dedicated_vram_mb: 0,
            shared_mem_mb: 0,
            is_integrated_apu: false,
            h264_hwdec: true,
            hevc_hwdec: false,
            av1_hwdec: false,
            ai_eval_interval_ms: 40,
            blur_downsample: 2,
        }
    }
}

pub fn classify_gpu(
    vendor_id: u32,
    description: &str,
    dedicated_vram_mb: u64,
    shared_mem_mb: u64,
    h264_hw: Option<bool>,
    hevc_hw: Option<bool>,
    av1_hw: Option<bool>,
) -> GpuTuningProfile {
    let low = description.to_lowercase();

    match vendor_id {
        0x10DE => {
            let tier = if low.contains("rtx 50") || low.contains("rtx 40") {
                GpuTier::NvidiaRtxBlackwellAda
            } else if low.contains("rtx 30") {
                GpuTier::NvidiaRtxAmpere
            } else {
                GpuTier::NvidiaGtxOrOlder
            };
            let is_rtx_30_plus = matches!(
                tier,
                GpuTier::NvidiaRtxBlackwellAda | GpuTier::NvidiaRtxAmpere
            );
            GpuTuningProfile {
                name: description.to_string(),
                vendor: "NVIDIA",
                tier,
                dedicated_vram_mb,
                shared_mem_mb,
                is_integrated_apu: false,
                h264_hwdec: h264_hw.unwrap_or(true),
                hevc_hwdec: hevc_hw.unwrap_or(true),
                av1_hwdec: av1_hw.unwrap_or(is_rtx_30_plus),
                ai_eval_interval_ms: if is_rtx_30_plus { 20 } else { 32 },
                blur_downsample: 2,
            }
        }
        0x1002 => {
            let looks_discrete_rx = low.contains("rx ")
                || low.contains("radeon pro")
                || low.contains("r9 ")
                || low.contains("vega 56")
                || low.contains("vega 64")
                || dedicated_vram_mb >= 3072;

            let is_rdna1 = low.contains("rx 5300")
                || low.contains("rx 5500")
                || low.contains("rx 5600")
                || low.contains("rx 5700");

            let is_polaris = !is_rdna1
                && (low.contains("rx 550")
                    || low.contains("rx 560")
                    || low.contains("rx 570")
                    || low.contains("rx 580")
                    || low.contains("rx 590")
                    || low.contains("rx580")
                    || low.contains("rx 460")
                    || low.contains("rx 470")
                    || low.contains("rx 480")
                    || low.contains("polaris"));

            let is_rdna_modern = low.contains("rx 6")
                || low.contains("rx 7")
                || low.contains("rx 9");

            let is_apu = !looks_discrete_rx
                || low.contains("radeon(tm) graphics")
                || low.contains("radeon graphics")
                || (dedicated_vram_mb <= 2048 && !is_polaris);

            let (tier, ai_ms, blur_div, default_av1) = if is_apu {
                (GpuTier::AmdRyzenApu, 55, 4, false)
            } else if is_rdna1 {
                (GpuTier::AmdRdna1, 35, 2, false)
            } else if is_polaris {
                (GpuTier::AmdPolaris, 45, 2, false)
            } else if is_rdna_modern || dedicated_vram_mb >= 6144 {
                (GpuTier::AmdRdnaModern, 25, 2, true)
            } else {
                (GpuTier::AmdPolaris, 45, 2, false)
            };

            GpuTuningProfile {
                name: description.to_string(),
                vendor: "AMD",
                tier,
                dedicated_vram_mb,
                shared_mem_mb,
                is_integrated_apu: is_apu,
                h264_hwdec: h264_hw.unwrap_or(true),
                hevc_hwdec: hevc_hw.unwrap_or(true),
                av1_hwdec: av1_hw.unwrap_or(default_av1),
                ai_eval_interval_ms: ai_ms,
                blur_downsample: blur_div,
            }
        }
        0x8086 => {
            let is_arc = low.contains("arc") || dedicated_vram_mb >= 3072;
            GpuTuningProfile {
                name: description.to_string(),
                vendor: "Intel",
                tier: if is_arc {
                    GpuTier::IntelArc
                } else {
                    GpuTier::IntelIntegrated
                },
                dedicated_vram_mb,
                shared_mem_mb,
                is_integrated_apu: !is_arc,
                h264_hwdec: h264_hw.unwrap_or(true),
                hevc_hwdec: hevc_hw.unwrap_or(true),
                av1_hwdec: av1_hw.unwrap_or(is_arc),
                ai_eval_interval_ms: if is_arc { 25 } else { 50 },
                blur_downsample: if is_arc { 2 } else { 4 },
            }
        }
        _ => GpuTuningProfile {
            name: description.to_string(),
            vendor: "Other",
            tier: GpuTier::SoftwareFallback,
            dedicated_vram_mb,
            shared_mem_mb,
            is_integrated_apu: dedicated_vram_mb < 1024,
            h264_hwdec: h264_hw.unwrap_or(false),
            hevc_hwdec: hevc_hw.unwrap_or(false),
            av1_hwdec: av1_hw.unwrap_or(false),
            ai_eval_interval_ms: 60,
            blur_downsample: 4,
        },
    }
}

fn adapter_preference_score(desc: &DXGI_ADAPTER_DESC1) -> i64 {
    if (desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32)) != 0 || desc.VendorId == 0x1414 {
        return -1;
    }
    let vram_mb = (desc.DedicatedVideoMemory as u64) / (1024 * 1024);
    let mut score: i64 = (vram_mb as i64).min(65536);
    if vram_mb >= 2048 {
        score += 100_000;
    }
    if desc.VendorId == 0x10DE || desc.VendorId == 0x1002 || desc.VendorId == 0x8086 {
        score += 10_000;
    }
    score
}

pub unsafe fn pick_best_dxgi_adapter() -> Option<IDXGIAdapter> {
    let factory: IDXGIFactory6 = CreateDXGIFactory1().ok()?;
    let mut best: Option<(i64, IDXGIAdapter)> = None;

    for idx in 0u32..8 {
        let adapter: IDXGIAdapter1 = match factory.EnumAdapterByGpuPreference(
            idx,
            DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
        ) {
            Ok(a) => a,
            Err(_) => break,
        };
        if let Ok(desc) = adapter.GetDesc1() {
            let score = adapter_preference_score(&desc);
            if score < 0 {
                continue;
            }
            if let Ok(base) = adapter.cast::<IDXGIAdapter>() {
                if best.as_ref().is_none_or(|(s, _)| score > *s) {
                    best = Some((score, base));
                }
            }
        }
    }

    best.map(|(_, a)| a)
}

unsafe fn probe_video_codecs(dev: &ID3D11Device) -> (Option<bool>, Option<bool>, Option<bool>) {
    let Ok(vdev) = dev.cast::<ID3D11VideoDevice>() else {
        return (None, None, None);
    };
    let count = vdev.GetVideoDecoderProfileCount();
    let mut h264 = false;
    let mut hevc = false;
    let mut av1 = false;

    for i in 0..count {
        if let Ok(guid) = vdev.GetVideoDecoderProfile(i) {
            if guid == D3D11_DECODER_PROFILE_H264_VLD_NOFGT {
                if vdev
                    .CheckVideoDecoderFormat(&guid, DXGI_FORMAT_NV12)
                    .map(|b| b.as_bool())
                    .unwrap_or(false)
                {
                    h264 = true;
                }
            } else if guid == D3D11_DECODER_PROFILE_HEVC_VLD_MAIN {
                if vdev
                    .CheckVideoDecoderFormat(&guid, DXGI_FORMAT_NV12)
                    .map(|b| b.as_bool())
                    .unwrap_or(false)
                {
                    hevc = true;
                }
            } else if guid == D3D11_DECODER_PROFILE_AV1_VLD_PROFILE0
                && vdev
                    .CheckVideoDecoderFormat(&guid, DXGI_FORMAT_NV12)
                    .map(|b| b.as_bool())
                    .unwrap_or(false)
            {
                av1 = true;
            }
        }
    }

    (Some(h264), Some(hevc), Some(av1))
}

pub unsafe fn profile_from_d3d11_device(dev: &ID3D11Device) -> GpuTuningProfile {
    let (h264_hw, hevc_hw, av1_hw) = probe_video_codecs(dev);

    let Ok(dxgi_dev) = dev.cast::<windows::Win32::Graphics::Dxgi::IDXGIDevice>() else {
        return GpuTuningProfile::default();
    };
    let Ok(adapter) = dxgi_dev.GetAdapter() else {
        return GpuTuningProfile::default();
    };
    let Ok(desc) = adapter.GetDesc() else {
        return GpuTuningProfile::default();
    };

    let end = desc
        .Description
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(desc.Description.len());
    let name = String::from_utf16_lossy(&desc.Description[..end])
        .trim()
        .to_string();
    let vram_mb = (desc.DedicatedVideoMemory as u64) / (1024 * 1024);
    let shared_mb = (desc.SharedSystemMemory as u64) / (1024 * 1024);

    classify_gpu(
        desc.VendorId,
        &name,
        vram_mb,
        shared_mb,
        h264_hw,
        hevc_hw,
        av1_hw,
    )
}

pub unsafe fn create_optimized_hardware_device() -> Option<(windows::Win32::Graphics::Direct3D11::ID3D11Device, windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext)> {
    let levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0];
    let flags = D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT;
    let adapter = pick_best_dxgi_adapter()?;
    let mut dev = None;
    let mut ctx = None;
    D3D11CreateDevice(
        &adapter,
        D3D_DRIVER_TYPE_UNKNOWN,
        None,
        flags,
        Some(&levels),
        D3D11_SDK_VERSION,
        Some(&mut dev),
        None,
        Some(&mut ctx),
    )
    .ok()?;
    Some((dev?, ctx?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classify_rx580_polaris() {
        let p = classify_gpu(
            0x1002,
            "Radeon RX 580 Series",
            8192,
            8192,
            Some(true),
            Some(true),
            Some(false),
        );
        assert_eq!(p.tier, GpuTier::AmdPolaris);
        assert!(!p.is_integrated_apu);
        assert!(!p.av1_hwdec);
        assert!(p.hevc_hwdec);
        assert_eq!(p.ai_eval_interval_ms, 45);
    }

    #[test]
    fn test_classify_ryzen_5600g_apu() {
        let p = classify_gpu(
            0x1002,
            "AMD Radeon(TM) Graphics",
            512,
            7800,
            Some(true),
            Some(true),
            Some(false),
        );
        assert_eq!(p.tier, GpuTier::AmdRyzenApu);
        assert!(p.is_integrated_apu);
        assert!(!p.av1_hwdec);
        assert_eq!(p.ai_eval_interval_ms, 55);
        assert_eq!(p.blur_downsample, 4);
    }

    #[test]
    fn test_classify_rtx_3060_40_50() {
        let p3060 = classify_gpu(
            0x10DE,
            "NVIDIA GeForce RTX 3060",
            12288,
            16384,
            Some(true),
            Some(true),
            Some(true),
        );
        assert_eq!(p3060.tier, GpuTier::NvidiaRtxAmpere);
        assert!(p3060.av1_hwdec);
        assert_eq!(p3060.ai_eval_interval_ms, 20);

        let p50 = classify_gpu(
            0x10DE,
            "NVIDIA GeForce RTX 5080",
            16384,
            16384,
            Some(true),
            Some(true),
            Some(true),
        );
        assert_eq!(p50.tier, GpuTier::NvidiaRtxBlackwellAda);
        assert!(p50.av1_hwdec);
    }

    #[test]
    fn test_classify_rx_5000_6000_7000_9000() {
        let rx5700 = classify_gpu(0x1002, "AMD Radeon RX 5700 XT", 8192, 8192, None, None, None);
        assert_eq!(rx5700.tier, GpuTier::AmdRdna1);
        assert!(!rx5700.av1_hwdec);

        let rx6800 = classify_gpu(0x1002, "AMD Radeon RX 6800", 16384, 16384, None, None, None);
        assert_eq!(rx6800.tier, GpuTier::AmdRdnaModern);
        assert!(rx6800.av1_hwdec);

        let rx9070 = classify_gpu(0x1002, "AMD Radeon RX 9070 XT", 16384, 16384, Some(true), Some(true), Some(true));
        assert_eq!(rx9070.tier, GpuTier::AmdRdnaModern);
        assert!(rx9070.av1_hwdec);
        assert_eq!(rx9070.ai_eval_interval_ms, 25);
    }

    #[test]
    fn test_classify_intel_arc() {
        let arc = classify_gpu(
            0x8086,
            "Intel(R) Arc(TM) A770 Graphics",
            16384,
            16384,
            Some(true),
            Some(true),
            Some(true),
        );
        assert_eq!(arc.tier, GpuTier::IntelArc);
        assert!(!arc.is_integrated_apu);
        assert!(arc.av1_hwdec);
        assert_eq!(arc.ai_eval_interval_ms, 25);
    }
}
