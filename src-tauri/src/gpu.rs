use serde::{Deserialize, Serialize};
#[cfg(target_os = "windows")]
use windows::core::Interface;
#[cfg(target_os = "windows")]
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
#[cfg(target_os = "windows")]
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11VideoDevice, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION,
};
#[cfg(target_os = "windows")]
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_NV12;
#[cfg(target_os = "windows")]
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory6, DXGI_ADAPTER_DESC1,
    DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct GpuProfileInfo {
    pub name: String,
    pub vendor: String,
    pub tier: String,
    pub dedicated_vram_mb: u64,
    pub shared_mem_mb: u64,
    pub is_integrated_apu: bool,
    pub h264_hwdec: bool,
    pub hevc_hwdec: bool,
    pub av1_hwdec: bool,
    pub recommended_encoder: String,
    pub recommended_hwdec: String,
    pub recommended_render_driver: String,
    pub recommended_bitrate_mbps: u32,
    pub profile_note: String,
}

impl Default for GpuProfileInfo {
    fn default() -> Self {
        Self {
            name: "Software / Generic Display".to_string(),
            vendor: "Software".to_string(),
            tier: "software".to_string(),
            dedicated_vram_mb: 0,
            shared_mem_mb: 0,
            is_integrated_apu: false,
            h264_hwdec: false,
            hevc_hwdec: false,
            av1_hwdec: false,
            recommended_encoder: "H.264 (AVC)".to_string(),
            recommended_hwdec: "Software (CPU)".to_string(),
            recommended_render_driver: "software".to_string(),
            recommended_bitrate_mbps: 10,
            profile_note: "Low-overhead CPU path active (H.264 recommended)".to_string(),
        }
    }
}

pub fn classify_gpu_profile(
    vendor_id: u32,
    description: &str,
    dedicated_vram_mb: u64,
    shared_mem_mb: u64,
    h264_hw: Option<bool>,
    hevc_hw: Option<bool>,
    av1_hw: Option<bool>,
) -> GpuProfileInfo {
    let low = description.to_lowercase();

    match vendor_id {
        0x10DE => {
            let is_50_or_40 = low.contains("rtx 50") || low.contains("rtx 40");
            let is_30 = low.contains("rtx 30");
            let tier = if is_50_or_40 {
                "nvidia_rtx_ada_blackwell"
            } else if is_30 {
                "nvidia_rtx_30"
            } else {
                "nvidia_other"
            };
            let rtx_modern = is_50_or_40 || is_30;
            let h264 = h264_hw.unwrap_or(true);
            let hevc = hevc_hw.unwrap_or(true);
            let av1 = av1_hw.unwrap_or(rtx_modern);
            let rec_enc = if hevc {
                "H.265 (HEVC)"
            } else {
                "H.264 (AVC)"
            };
            GpuProfileInfo {
                name: description.to_string(),
                vendor: "NVIDIA".to_string(),
                tier: tier.to_string(),
                dedicated_vram_mb,
                shared_mem_mb,
                is_integrated_apu: false,
                h264_hwdec: h264,
                hevc_hwdec: hevc,
                av1_hwdec: av1,
                recommended_encoder: rec_enc.to_string(),
                recommended_hwdec: "D3D11VA (Direct3D 11)".to_string(),
                recommended_render_driver: "direct3d".to_string(),
                recommended_bitrate_mbps: if rtx_modern { 20 } else { 14 },
                profile_note: if av1 {
                    "NVDEC + Tensor DirectML tuned (H.264 / HEVC / AV1 ready)".to_string()
                } else {
                    "NVDEC hardware decode tuned (H.264 / HEVC ready)".to_string()
                },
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

            let (tier, default_av1, bitrate, rec_enc, note) = if is_apu {
                (
                    "amd_ryzen_apu",
                    false,
                    12,
                    "H.264 (AVC)",
                    "Ryzen APU / UMA tuned — quarter-res bokeh & low-bandwidth D3D11VA",
                )
            } else if is_rdna1 {
                (
                    "amd_rdna1",
                    false,
                    16,
                    "H.265 (HEVC)",
                    "AMD RDNA1 (RX 5000) tuned — VCN H.264/HEVC hardware decode",
                )
            } else if is_polaris {
                (
                    "amd_polaris",
                    false,
                    12,
                    "H.264 (AVC)",
                    "AMD Polaris (RX 500/580) tuned — D3D11VA H.264/HEVC, balanced AI cadence",
                )
            } else if is_rdna_modern || dedicated_vram_mb >= 6144 {
                (
                    "amd_rdna_modern",
                    true,
                    20,
                    "H.265 (HEVC)",
                    "AMD RDNA2/3/4 (RX 6000/7000/9000) tuned — VCN H.264/HEVC/AV1 ready",
                )
            } else {
                (
                    "amd_polaris",
                    false,
                    12,
                    "H.264 (AVC)",
                    "AMD Radeon tuned — D3D11VA H.264/HEVC decode",
                )
            };

            let h264 = h264_hw.unwrap_or(true);
            let hevc = hevc_hw.unwrap_or(true);
            let av1 = av1_hw.unwrap_or(default_av1);

            GpuProfileInfo {
                name: description.to_string(),
                vendor: "AMD".to_string(),
                tier: tier.to_string(),
                dedicated_vram_mb,
                shared_mem_mb,
                is_integrated_apu: is_apu,
                h264_hwdec: h264,
                hevc_hwdec: hevc,
                av1_hwdec: av1,
                recommended_encoder: rec_enc.to_string(),
                recommended_hwdec: if h264 {
                    "D3D11VA (Direct3D 11)".to_string()
                } else {
                    "Software (CPU)".to_string()
                },
                recommended_render_driver: if h264 {
                    "direct3d".to_string()
                } else {
                    "software".to_string()
                },
                recommended_bitrate_mbps: bitrate,
                profile_note: note.to_string(),
            }
        }
        0x8086 => {
            let is_arc = low.contains("arc") || dedicated_vram_mb >= 3072;
            let h264 = h264_hw.unwrap_or(true);
            let hevc = hevc_hw.unwrap_or(true);
            let av1 = av1_hw.unwrap_or(is_arc);
            GpuProfileInfo {
                name: description.to_string(),
                vendor: "Intel".to_string(),
                tier: if is_arc {
                    "intel_arc".to_string()
                } else {
                    "intel_igpu".to_string()
                },
                dedicated_vram_mb,
                shared_mem_mb,
                is_integrated_apu: !is_arc,
                h264_hwdec: h264,
                hevc_hwdec: hevc,
                av1_hwdec: av1,
                recommended_encoder: if is_arc && hevc {
                    "H.265 (HEVC)".to_string()
                } else {
                    "H.264 (AVC)".to_string()
                },
                recommended_hwdec: "D3D11VA (Direct3D 11)".to_string(),
                recommended_render_driver: "direct3d".to_string(),
                recommended_bitrate_mbps: if is_arc { 20 } else { 12 },
                profile_note: if is_arc {
                    "Intel Arc Xe Media Engine tuned (H.264 / HEVC / AV1 ready)".to_string()
                } else {
                    "Intel QuickSync iGPU tuned — UMA bandwidth saver".to_string()
                },
            }
        }
        _ => GpuProfileInfo {
            name: description.to_string(),
            vendor: "Other".to_string(),
            tier: "software".to_string(),
            dedicated_vram_mb,
            shared_mem_mb,
            is_integrated_apu: dedicated_vram_mb < 1024,
            h264_hwdec: h264_hw.unwrap_or(false),
            hevc_hwdec: hevc_hw.unwrap_or(false),
            av1_hwdec: av1_hw.unwrap_or(false),
            recommended_encoder: "H.264 (AVC)".to_string(),
            recommended_hwdec: "Auto (Hardware)".to_string(),
            recommended_render_driver: "direct3d".to_string(),
            recommended_bitrate_mbps: 12,
            profile_note: "Generic display adapter — Auto hardware/software decode".to_string(),
        },
    }
}

#[cfg(target_os = "windows")]
const D3D11_DECODER_PROFILE_H264_VLD_NOFGT: windows::core::GUID =
    windows::core::GUID::from_u128(0x1b81be68_a0c7_11d3_b984_00c04f2e73c5);
#[cfg(target_os = "windows")]
const D3D11_DECODER_PROFILE_HEVC_VLD_MAIN: windows::core::GUID =
    windows::core::GUID::from_u128(0x5b11d51b_2f4c_4452_bcc3_09f2a1160cc0);
#[cfg(target_os = "windows")]
const D3D11_DECODER_PROFILE_AV1_VLD_PROFILE0: windows::core::GUID =
    windows::core::GUID::from_u128(0xb8be4ccb_cf53_46ba_8d59_d6b8a6da5d2a);

#[cfg(target_os = "windows")]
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

#[cfg(target_os = "windows")]
unsafe fn probe_d3d11_codecs(dev: &ID3D11Device) -> (Option<bool>, Option<bool>, Option<bool>) {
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

#[cfg(target_os = "windows")]
pub fn detect_gpu_profile() -> GpuProfileInfo {
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory6>() else {
            return GpuProfileInfo::default();
        };
        let mut best: Option<(i64, IDXGIAdapter1, DXGI_ADAPTER_DESC1)> = None;
        for idx in 0u32..8 {
            let Ok(adapter) = factory.EnumAdapterByGpuPreference::<IDXGIAdapter1>(
                idx,
                DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
            ) else {
                break;
            };
            if let Ok(desc) = adapter.GetDesc1() {
                let score = adapter_preference_score(&desc);
                if score < 0 {
                    continue;
                }
                if best.as_ref().is_none_or(|(s, _, _)| score > *s) {
                    best = Some((score, adapter, desc));
                }
            }
        }

        let Some((_, adapter, desc)) = best else {
            return GpuProfileInfo::default();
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

        let levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0];
        let mut dev: Option<ID3D11Device> = None;
        let _ = D3D11CreateDevice(
            &adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            None,
            D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut dev),
            None,
            None,
        );

        let (h264_hw, hevc_hw, av1_hw) = dev
            .as_ref()
            .map(|d| probe_d3d11_codecs(d))
            .unwrap_or((None, None, None));

        classify_gpu_profile(
            desc.VendorId,
            &name,
            vram_mb,
            shared_mb,
            h264_hw,
            hevc_hw,
            av1_hw,
        )
    }
}

#[cfg(not(target_os = "windows"))]
pub fn detect_gpu_profile() -> GpuProfileInfo {
    GpuProfileInfo::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classify_rx580_and_ryzen_apu() {
        let rx580 = classify_gpu_profile(
            0x1002,
            "Radeon RX 580 Series",
            8192,
            8192,
            Some(true),
            Some(true),
            Some(false),
        );
        assert_eq!(rx580.tier, "amd_polaris");
        assert!(!rx580.is_integrated_apu);
        assert!(!rx580.av1_hwdec);
        assert_eq!(rx580.recommended_hwdec, "D3D11VA (Direct3D 11)");

        let apu = classify_gpu_profile(
            0x1002,
            "AMD Radeon(TM) Graphics",
            512,
            7900,
            Some(true),
            Some(true),
            Some(false),
        );
        assert_eq!(apu.tier, "amd_ryzen_apu");
        assert!(apu.is_integrated_apu);
        assert_eq!(apu.recommended_encoder, "H.264 (AVC)");
    }

    #[test]
    fn test_classify_rtx_3060_40_50_and_arc_and_rdna() {
        let rtx3060 = classify_gpu_profile(
            0x10DE,
            "NVIDIA GeForce RTX 3060",
            12288,
            16384,
            Some(true),
            Some(true),
            Some(true),
        );
        assert_eq!(rtx3060.tier, "nvidia_rtx_30");
        assert!(rtx3060.av1_hwdec);
        assert_eq!(rtx3060.recommended_bitrate_mbps, 20);

        let rtx5090 = classify_gpu_profile(
            0x10DE,
            "NVIDIA GeForce RTX 5090",
            32768,
            16384,
            Some(true),
            Some(true),
            Some(true),
        );
        assert_eq!(rtx5090.tier, "nvidia_rtx_ada_blackwell");
        assert!(rtx5090.av1_hwdec);

        let arc = classify_gpu_profile(
            0x8086,
            "Intel(R) Arc(TM) B580 Graphics",
            12288,
            16384,
            Some(true),
            Some(true),
            Some(true),
        );
        assert_eq!(arc.tier, "intel_arc");
        assert!(arc.av1_hwdec);
        assert_eq!(arc.recommended_encoder, "H.265 (HEVC)");

        let rx5700 = classify_gpu_profile(0x1002, "AMD Radeon RX 5700 XT", 8192, 8192, None, None, None);
        assert_eq!(rx5700.tier, "amd_rdna1");
        assert!(!rx5700.av1_hwdec);
    }
}
