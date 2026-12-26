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
    pub architecture: String,
    pub tier: String,
    pub dedicated_vram_mb: u64,
    pub shared_mem_mb: u64,
    pub is_integrated_apu: bool,
    pub h264_hwdec: bool,
    pub hevc_hwdec: bool,
    pub av1_hwdec: bool,
    pub h264_hwenc: bool,
    pub hevc_hwenc: bool,
    pub av1_hwenc: bool,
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
            architecture: "CPU Fallback".to_string(),
            tier: "software".to_string(),
            dedicated_vram_mb: 0,
            shared_mem_mb: 0,
            is_integrated_apu: false,
            h264_hwdec: false,
            hevc_hwdec: false,
            av1_hwdec: false,
            h264_hwenc: false,
            hevc_hwenc: false,
            av1_hwenc: false,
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
            let is_50 = low.contains("rtx 50");
            let is_40 = low.contains("rtx 40");
            let is_30 = low.contains("rtx 30");
            let (tier, arch, default_av1_enc) = if is_50 {
                ("nvidia_rtx_ada_blackwell", "NVIDIA Blackwell", true)
            } else if is_40 {
                ("nvidia_rtx_ada_blackwell", "NVIDIA Ada Lovelace", true)
            } else if is_30 {
                ("nvidia_rtx_30", "NVIDIA Ampere", false)
            } else {
                ("nvidia_other", "NVIDIA GeForce", false)
            };
            let rtx_modern = is_50 || is_40 || is_30;
            let h264 = h264_hw.unwrap_or(true);
            let hevc = hevc_hw.unwrap_or(true);
            let av1_dec = av1_hw.unwrap_or(rtx_modern);
            let rec_enc = if hevc { "H.265 (HEVC)" } else { "H.264 (AVC)" };
            GpuProfileInfo {
                name: description.to_string(),
                vendor: "NVIDIA".to_string(),
                architecture: arch.to_string(),
                tier: tier.to_string(),
                dedicated_vram_mb,
                shared_mem_mb,
                is_integrated_apu: false,
                h264_hwdec: h264,
                hevc_hwdec: hevc,
                av1_hwdec: av1_dec,
                h264_hwenc: true,
                hevc_hwenc: true,
                av1_hwenc: default_av1_enc,
                recommended_encoder: rec_enc.to_string(),
                recommended_hwdec: "D3D11VA (Direct3D 11)".to_string(),
                recommended_render_driver: "direct3d11".to_string(),
                recommended_bitrate_mbps: if rtx_modern { 20 } else { 14 },
                profile_note: if default_av1_enc {
                    format!("{arch} — NVDEC + NVENC full H.264 / HEVC / AV1 acceleration")
                } else if av1_dec {
                    format!("{arch} — AV1 HW Decode supported (no AV1 HW Encoder on RTX 30/older)")
                } else {
                    format!("{arch} — NVDEC H.264 / HEVC tuned")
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

            let is_rdna2 = low.contains("rx 6");
            let is_rdna3 = low.contains("rx 7");
            let is_rdna4 = low.contains("rx 9");

            let is_apu = !looks_discrete_rx
                || low.contains("radeon(tm) graphics")
                || low.contains("radeon graphics")
                || (dedicated_vram_mb <= 2048 && !is_polaris);

            let (tier, arch, default_av1_dec, av1_enc, bitrate, rec_enc, note) = if is_apu {
                (
                    "amd_ryzen_apu",
                    "AMD Ryzen APU (Vega)",
                    false,
                    false,
                    12,
                    "H.264 (AVC)",
                    "AMD Ryzen APU / UMA tuned — quarter-res bokeh & low-bandwidth D3D11VA (no AV1 HW)",
                )
            } else if is_rdna1 {
                (
                    "amd_rdna1",
                    "AMD RDNA 1",
                    false,
                    false,
                    16,
                    "H.265 (HEVC)",
                    "AMD RDNA 1 (RX 5000) — VCN 2.0 H.264/HEVC HW Decode & Encode (no AV1 HW)",
                )
            } else if is_polaris {
                (
                    "amd_polaris",
                    "AMD Polaris",
                    false,
                    false,
                    12,
                    "H.264 (AVC)",
                    "AMD Polaris (RX 500/580) — UVD/VCE H.264/HEVC, balanced AI cadence (no AV1 HW)",
                )
            } else if is_rdna4 {
                (
                    "amd_rdna_modern",
                    "AMD RDNA 4",
                    true,
                    true,
                    20,
                    "H.265 (HEVC)",
                    "AMD RDNA 4 (RX 9000) — VCN H.264 / HEVC / AV1 HW Decode & Encode ready",
                )
            } else if is_rdna3 {
                (
                    "amd_rdna_modern",
                    "AMD RDNA 3",
                    true,
                    true,
                    20,
                    "H.265 (HEVC)",
                    "AMD RDNA 3 (RX 7000) — VCN 4.0 H.264 / HEVC / AV1 HW Decode & Encode ready",
                )
            } else if is_rdna2 || dedicated_vram_mb >= 6144 {
                (
                    "amd_rdna_modern",
                    "AMD RDNA 2",
                    true,
                    false,
                    20,
                    "H.265 (HEVC)",
                    "AMD RDNA 2 (RX 6000) — VCN 3.0 H.264 / HEVC / AV1 HW Decode (no AV1 HW Encoder)",
                )
            } else {
                (
                    "amd_polaris",
                    "AMD Radeon",
                    false,
                    false,
                    12,
                    "H.264 (AVC)",
                    "AMD Radeon — D3D11VA H.264/HEVC decode (no AV1 HW)",
                )
            };

            let h264 = h264_hw.unwrap_or(true);
            let hevc = hevc_hw.unwrap_or(true);
            let av1_dec = av1_hw.unwrap_or(default_av1_dec);
            // Navi 24 (RX 6400/6500 XT) has neither AV1 decode nor hardware encoders.
            let is_navi24 = low.contains("rx 6400") || low.contains("rx 6500");

            GpuProfileInfo {
                name: description.to_string(),
                vendor: "AMD".to_string(),
                architecture: arch.to_string(),
                tier: tier.to_string(),
                dedicated_vram_mb,
                shared_mem_mb,
                is_integrated_apu: is_apu,
                h264_hwdec: h264,
                hevc_hwdec: hevc,
                av1_hwdec: if is_navi24 { false } else { av1_dec },
                h264_hwenc: !is_navi24,
                hevc_hwenc: !is_navi24,
                av1_hwenc: av1_enc,
                recommended_encoder: rec_enc.to_string(),
                recommended_hwdec: if h264 {
                    "D3D11VA (Direct3D 11)".to_string()
                } else {
                    "Software (CPU)".to_string()
                },
                recommended_render_driver: if h264 {
                    "direct3d11".to_string()
                } else {
                    "software".to_string()
                },
                recommended_bitrate_mbps: bitrate,
                profile_note: note.to_string(),
            }
        }
        0x8086 => {
            let is_arc = low.contains("arc") || dedicated_vram_mb >= 3072;
            let arch = if low.contains("b5") || low.contains("b7") || low.contains("battlemage") {
                "Intel Arc Battlemage"
            } else if is_arc {
                "Intel Arc Alchemist"
            } else {
                "Intel QuickSync"
            };
            let h264 = h264_hw.unwrap_or(true);
            let hevc = hevc_hw.unwrap_or(true);
            let av1_dec = av1_hw.unwrap_or(is_arc);
            GpuProfileInfo {
                name: description.to_string(),
                vendor: "Intel".to_string(),
                architecture: arch.to_string(),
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
                av1_hwdec: av1_dec,
                h264_hwenc: true,
                hevc_hwenc: true,
                av1_hwenc: is_arc,
                recommended_encoder: if is_arc && hevc {
                    "H.265 (HEVC)".to_string()
                } else {
                    "H.264 (AVC)".to_string()
                },
                recommended_hwdec: "D3D11VA (Direct3D 11)".to_string(),
                recommended_render_driver: "direct3d11".to_string(),
                recommended_bitrate_mbps: if is_arc { 20 } else { 12 },
                profile_note: if is_arc {
                    format!("{arch} — Xe Media Engine full H.264 / HEVC / AV1 Decode & Encode")
                } else {
                    format!("{arch} iGPU — UMA bandwidth saver")
                },
            }
        }
        _ => GpuProfileInfo {
            name: description.to_string(),
            vendor: "Other".to_string(),
            architecture: "Generic Display".to_string(),
            tier: "software".to_string(),
            dedicated_vram_mb,
            shared_mem_mb,
            is_integrated_apu: dedicated_vram_mb < 1024,
            h264_hwdec: h264_hw.unwrap_or(false),
            hevc_hwdec: hevc_hw.unwrap_or(false),
            av1_hwdec: av1_hw.unwrap_or(false),
            h264_hwenc: false,
            hevc_hwenc: false,
            av1_hwenc: false,
            recommended_encoder: "H.264 (AVC)".to_string(),
            recommended_hwdec: "Auto (Hardware)".to_string(),
            recommended_render_driver: "direct3d11".to_string(),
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
        assert_eq!(rx580.architecture, "AMD Polaris");
        assert!(!rx580.is_integrated_apu);
        assert!(!rx580.av1_hwdec);
        assert!(!rx580.av1_hwenc);

        let apu = classify_gpu_profile(
            0x1002,
            "AMD Radeon(TM) Graphics",
            512,
            7900,
            Some(true),
            Some(true),
            Some(false),
        );
        assert_eq!(apu.architecture, "AMD Ryzen APU (Vega)");
        assert!(apu.is_integrated_apu);
        assert!(!apu.av1_hwenc);
        assert_eq!(apu.recommended_encoder, "H.264 (AVC)");
    }

    #[test]
    fn test_classify_rdna2_rdna3_rdna4_and_av1_enc_distinction() {
        let rx6800 = classify_gpu_profile(
            0x1002,
            "AMD Radeon RX 6800",
            16384,
            16384,
            Some(true),
            Some(true),
            Some(true),
        );
        assert_eq!(rx6800.architecture, "AMD RDNA 2");
        assert!(rx6800.av1_hwdec);
        assert!(!rx6800.av1_hwenc);

        let rx7900 = classify_gpu_profile(
            0x1002,
            "AMD Radeon RX 7900 XTX",
            24576,
            16384,
            Some(true),
            Some(true),
            Some(true),
        );
        assert_eq!(rx7900.architecture, "AMD RDNA 3");
        assert!(rx7900.av1_hwdec);
        assert!(rx7900.av1_hwenc);

        let rx9070 = classify_gpu_profile(
            0x1002,
            "AMD Radeon RX 9070 XT",
            16384,
            16384,
            Some(true),
            Some(true),
            Some(true),
        );
        assert_eq!(rx9070.architecture, "AMD RDNA 4");
        assert!(rx9070.av1_hwenc);
    }

    #[test]
    fn test_classify_rtx_3060_40_50_and_arc_and_rdna1() {
        let rtx3060 = classify_gpu_profile(
            0x10DE,
            "NVIDIA GeForce RTX 3060",
            12288,
            16384,
            Some(true),
            Some(true),
            Some(true),
        );
        assert_eq!(rtx3060.architecture, "NVIDIA Ampere");
        assert!(rtx3060.av1_hwdec);
        assert!(!rtx3060.av1_hwenc);

        let rtx5090 = classify_gpu_profile(
            0x10DE,
            "NVIDIA GeForce RTX 5090",
            32768,
            16384,
            Some(true),
            Some(true),
            Some(true),
        );
        assert_eq!(rtx5090.architecture, "NVIDIA Blackwell");
        assert!(rtx5090.av1_hwenc);

        let arc = classify_gpu_profile(
            0x8086,
            "Intel(R) Arc(TM) B580 Graphics",
            12288,
            16384,
            Some(true),
            Some(true),
            Some(true),
        );
        assert_eq!(arc.architecture, "Intel Arc Battlemage");
        assert!(arc.av1_hwenc);

        let rx5700 = classify_gpu_profile(0x1002, "AMD Radeon RX 5700 XT", 8192, 8192, None, None, None);
        assert_eq!(rx5700.architecture, "AMD RDNA 1");
        assert!(!rx5700.av1_hwdec);
        assert!(!rx5700.av1_hwenc);
    }
}
