use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

use windows::core::{Interface, HSTRING};
use windows::AI::MachineLearning::{
    ILearningModelFeatureDescriptor, LearningModel, LearningModelBinding, LearningModelDevice,
    LearningModelDeviceKind, LearningModelSession, TensorFeatureDescriptor, TensorFloat,
};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D11::{
    ID3D11Buffer, ID3D11ComputeShader, ID3D11Device, ID3D11DeviceContext,
    ID3D11SamplerState, ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11Texture3D,
    ID3D11UnorderedAccessView, D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_SHADER_RESOURCE,
    D3D11_BIND_UNORDERED_ACCESS, D3D11_BOX, D3D11_BUFFER_DESC, D3D11_BUFFER_UAV,
    D3D11_CPU_ACCESS_READ, D3D11_CPU_ACCESS_WRITE, D3D11_FILTER_MIN_MAG_MIP_LINEAR,
    D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_FLAG_DO_NOT_WAIT, D3D11_MAP_READ, D3D11_MAP_WRITE_DISCARD,
    D3D11_RESOURCE_MISC_BUFFER_ALLOW_RAW_VIEWS, D3D11_RESOURCE_MISC_BUFFER_STRUCTURED,
    D3D11_SAMPLER_DESC, D3D11_SHADER_RESOURCE_VIEW_DESC, D3D11_SHADER_RESOURCE_VIEW_DESC_0,
    D3D11_TEX2D_SRV, D3D11_TEX3D_SRV, D3D11_TEXTURE2D_DESC, D3D11_TEXTURE3D_DESC,
    D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_UAV_DIMENSION_BUFFER,
    D3D11_UNORDERED_ACCESS_VIEW_DESC, D3D11_UNORDERED_ACCESS_VIEW_DESC_0, D3D11_USAGE_DEFAULT,
    D3D11_USAGE_DYNAMIC, D3D11_USAGE_STAGING,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_NV12, DXGI_FORMAT_R32G32B32A32_FLOAT, DXGI_FORMAT_R32_FLOAT,
    DXGI_FORMAT_R32_TYPELESS, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R8G8_UNORM,
    DXGI_FORMAT_R8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice;

use crate::gpu_profile::GpuTuningProfile;
use crate::protocol::VideoEffectsConfig;

const AI_RES: u32 = 256;
const AI_FLOATS: usize = (AI_RES * AI_RES * 3) as usize;
const AI_MASK_PIXELS: usize = (AI_RES * AI_RES) as usize;

#[repr(C)]
#[derive(Clone, Copy)]
struct StudioCBuffer {
    out_w: u32,
    out_h: u32,
    out_stride: u32,
    half_w: u32,
    half_h: u32,
    ai_nchw: u32,
    bg_blur_mode: u32,   // 0=off, 1=blur, 2=desaturate, 3=spotlight, 4=image
    mirror_h: u32,
    exposure: f32,
    brightness: f32,
    contrast: f32,
    highlights: f32,
    shadows: f32,
    gamma: f32,
    temperature: f32,
    tint: f32,
    saturation: f32,
    vibrance: f32,
    sharpness: f32,
    skin_smooth: f32,
    vignette: f32,
    zoom: f32,
    pan_x: f32,
    pan_y: f32,
    bg_blur_strength: f32,
    bg_img_aspect: f32,
    lut_intensity: f32,
    has_lut: u32,
    lut_size: f32,
    ring_light_intensity: f32,
    ring_light_warmth: f32,
    ring_light_size: f32,
}

const STUDIO_HLSL: &str = r#"
cbuffer StudioParams : register(b0) {
    uint out_w;
    uint out_h;
    uint out_stride;
    uint half_w;
    uint half_h;
    uint ai_nchw;
    uint bg_blur_mode;
    uint mirror_h;
    float exposure;
    float brightness;
    float contrast;
    float highlights;
    float shadows;
    float gamma;
    float temperature;
    float tint;
    float saturation;
    float vibrance;
    float sharpness;
    float skin_smooth;
    float vignette;
    float zoom;
    float pan_x;
    float pan_y;
    float bg_blur_strength;
    float bg_img_aspect;
    float lut_intensity;
    uint has_lut;
    float lut_size;
    float ring_light_intensity;
    float ring_light_warmth;
    float ring_light_size;
};

Texture2D<float> tex_y : register(t0);
Texture2D<float2> tex_uv : register(t1);
Texture2D<float4> tex_half : register(t2);
Texture2D<float4> tex_blur_out : register(t3);
Texture2D<float> tex_mask : register(t4);
Texture2D<float4> tex_bg_img : register(t5);
Texture3D<float4> tex_lut : register(t6);
SamplerState samp_linear : register(s0);

RWStructuredBuffer<float> dst_ai_floats : register(u0);
RWTexture2D<float4> dst_half_uav : register(u1);
RWTexture2D<float4> dst_blur_tmp : register(u2);
RWByteAddressBuffer out_nv12 : register(u3);

float3 yuv_to_rgb(float y_raw, float2 uv_raw) {
    float y = max(0.0, (y_raw - 16.0 / 255.0) * (255.0 / 219.0));
    float cb = (uv_raw.x - 128.0 / 255.0) * (255.0 / 224.0);
    float cr = (uv_raw.y - 128.0 / 255.0) * (255.0 / 224.0);
    float r = y + 1.402 * cr;
    float g = y - 0.344136 * cb - 0.714136 * cr;
    float b = y + 1.772 * cb;
    return saturate(float3(r, g, b));
}

float2 transform_uv(float2 uv) {
    float2 centered = uv - 0.5;
    float z = max(zoom, 1.0);
    float max_shift = 0.5 * (1.0 - 1.0 / z);
    float2 p = centered / z + float2(pan_x * max_shift, -pan_y * max_shift);
    float2 final_uv = p + 0.5;
    if (mirror_h != 0) {
        final_uv.x = 1.0 - final_uv.x;
    }
    return clamp(final_uv, 0.0, 1.0);
}

[numthreads(16, 16, 1)]
void cs_downscale_ai(uint3 dtid : SV_DispatchThreadID) {
    if (dtid.x >= 256 || dtid.y >= 256) return;
    float2 uv = transform_uv((float2(dtid.xy) + 0.5) / 256.0);
    float yv = tex_y.SampleLevel(samp_linear, uv, 0.0);
    float2 uvv = tex_uv.SampleLevel(samp_linear, uv, 0.0);
    float3 rgb = yuv_to_rgb(yv, uvv);

    uint idx = dtid.y * 256 + dtid.x;
    if (ai_nchw != 0) {
        uint plane = 256 * 256;
        dst_ai_floats[idx] = rgb.r;
        dst_ai_floats[plane + idx] = rgb.g;
        dst_ai_floats[2 * plane + idx] = rgb.b;
    } else {
        uint base_idx = idx * 3;
        dst_ai_floats[base_idx] = rgb.r;
        dst_ai_floats[base_idx + 1] = rgb.g;
        dst_ai_floats[base_idx + 2] = rgb.b;
    }
}

float2 cover_bg_uv(float2 out_uv) {
    float out_ar = float(out_w) / max(float(out_h), 1.0);
    float img_ar = max(bg_img_aspect, 0.1);
    float2 uv = out_uv;
    if (out_ar > img_ar) {
        float scale = img_ar / out_ar;
        uv.y = (uv.y - 0.5) * scale + 0.5;
    } else {
        float scale = out_ar / img_ar;
        uv.x = (uv.x - 0.5) * scale + 0.5;
    }
    return clamp(uv, 0.0, 1.0);
}

[numthreads(16, 16, 1)]
void cs_half_rgb(uint3 dtid : SV_DispatchThreadID) {
    if (dtid.x >= half_w || dtid.y >= half_h) return;
    float2 uv = (float2(dtid.xy) + 0.5) / float2(half_w, half_h);
    if (bg_blur_mode == 4) {
        float2 buv = cover_bg_uv(uv);
        dst_half_uav[dtid.xy] = float4(tex_bg_img.SampleLevel(samp_linear, buv, 0.0).rgb, 1.0);
        return;
    }
    uv = transform_uv(uv);
    float yv = tex_y.SampleLevel(samp_linear, uv, 0.0);
    float2 uvv = tex_uv.SampleLevel(samp_linear, uv, 0.0);
    dst_half_uav[dtid.xy] = float4(yuv_to_rgb(yv, uvv), 1.0);
}

static const float kGaussWeights[7] = {
    0.19648255, 0.175713, 0.120985, 0.064759, 0.026995, 0.008764, 0.002216
};

[numthreads(16, 16, 1)]
void cs_blur_h(uint3 dtid : SV_DispatchThreadID) {
    if (dtid.x >= half_w || dtid.y >= half_h) return;
    float2 uv = (float2(dtid.xy) + 0.5) / float2(half_w, half_h);
    float texel = (1.0 / max(float(half_w), 1.0)) * (0.75 + bg_blur_strength * 2.5);
    float3 acc = tex_half.SampleLevel(samp_linear, uv, 0.0).rgb * kGaussWeights[0];
    [unroll]
    for (int i = 1; i < 7; ++i) {
        float off = float(i) * texel;
        acc += tex_half.SampleLevel(samp_linear, uv + float2(off, 0.0), 0.0).rgb * kGaussWeights[i];
        acc += tex_half.SampleLevel(samp_linear, uv - float2(off, 0.0), 0.0).rgb * kGaussWeights[i];
    }
    dst_blur_tmp[dtid.xy] = float4(acc, 1.0);
}

[numthreads(16, 16, 1)]
void cs_blur_v(uint3 dtid : SV_DispatchThreadID) {
    if (dtid.x >= half_w || dtid.y >= half_h) return;
    float2 uv = (float2(dtid.xy) + 0.5) / float2(half_w, half_h);
    float texel = (1.0 / max(float(half_h), 1.0)) * (0.75 + bg_blur_strength * 2.5);
    float3 acc = tex_half.SampleLevel(samp_linear, uv, 0.0).rgb * kGaussWeights[0];
    [unroll]
    for (int i = 1; i < 7; ++i) {
        float off = float(i) * texel;
        acc += tex_half.SampleLevel(samp_linear, uv + float2(0.0, off), 0.0).rgb * kGaussWeights[i];
        acc += tex_half.SampleLevel(samp_linear, uv - float2(0.0, off), 0.0).rgb * kGaussWeights[i];
    }
    dst_blur_tmp[dtid.xy] = float4(acc, 1.0);
}

float3 process_studio_pixel(float2 out_px) {
    float2 out_uv = (out_px + 0.5) / float2(out_w, out_h);
    float2 src_uv = transform_uv(out_uv);
    float2 src_texel = 1.0 / float2(out_w, out_h);

    float yc = tex_y.SampleLevel(samp_linear, src_uv, 0.0);
    float2 uvc = tex_uv.SampleLevel(samp_linear, src_uv, 0.0);

    // Subtle bilateral skin/denoise smooth on luma (preserves strong edges like eyes/glasses)
    if (skin_smooth > 0.005) {
        float step_uv = 1.75;
        float y1 = tex_y.SampleLevel(samp_linear, src_uv + float2(src_texel.x * step_uv, 0.0), 0.0);
        float y2 = tex_y.SampleLevel(samp_linear, src_uv - float2(src_texel.x * step_uv, 0.0), 0.0);
        float y3 = tex_y.SampleLevel(samp_linear, src_uv + float2(0.0, src_texel.y * step_uv), 0.0);
        float y4 = tex_y.SampleLevel(samp_linear, src_uv - float2(0.0, src_texel.y * step_uv), 0.0);
        float edge_thr = 0.07;
        float w1 = exp(-pow(abs(y1 - yc) / edge_thr, 2.0));
        float w2 = exp(-pow(abs(y2 - yc) / edge_thr, 2.0));
        float w3 = exp(-pow(abs(y3 - yc) / edge_thr, 2.0));
        float w4 = exp(-pow(abs(y4 - yc) / edge_thr, 2.0));
        float wsum = 1.0 + w1 + w2 + w3 + w4;
        float y_smooth = (yc + y1 * w1 + y2 * w2 + y3 * w3 + y4 * w4) / wsum;
        yc = lerp(yc, y_smooth, skin_smooth * 0.78);
    }

    // Optical unsharp mask sharpening on luma
    if (sharpness > 0.005) {
        float y1 = tex_y.SampleLevel(samp_linear, src_uv + float2(src_texel.x, 0.0), 0.0);
        float y2 = tex_y.SampleLevel(samp_linear, src_uv - float2(src_texel.x, 0.0), 0.0);
        float y3 = tex_y.SampleLevel(samp_linear, src_uv + float2(0.0, src_texel.y), 0.0);
        float y4 = tex_y.SampleLevel(samp_linear, src_uv - float2(0.0, src_texel.y), 0.0);
        float y_blur = 0.25 * (y1 + y2 + y3 + y4);
        yc = clamp(yc + (yc - y_blur) * sharpness, 16.0 / 255.0, 235.0 / 255.0);
    }

    float3 fg_rgb = yuv_to_rgb(yc, uvc);

    // AI Portrait / Background effect & Virtual Background compositing
    if (bg_blur_mode != 0 && (bg_blur_mode == 4 || bg_blur_strength > 0.005)) {
        // tex_mask is already generated in transformed output coordinates (`out_uv`), so sample with `out_uv`
        // to avoid double-flipping or misaligning the mask when Mirror Flip / Zoom is active.
        float raw_mask = tex_mask.SampleLevel(samp_linear, out_uv, 0.0);
        float fg_alpha = smoothstep(0.24, 0.72, raw_mask);
        float3 bg_rgb;
        if (bg_blur_mode == 4) {
            if (bg_blur_strength > 0.05) {
                bg_rgb = tex_blur_out.SampleLevel(samp_linear, out_uv, 0.0).rgb;
            } else {
                bg_rgb = tex_bg_img.SampleLevel(samp_linear, cover_bg_uv(out_uv), 0.0).rgb;
            }
        } else {
            bg_rgb = tex_blur_out.SampleLevel(samp_linear, out_uv, 0.0).rgb;
            if (bg_blur_mode == 2) {
                float bg_lum = dot(bg_rgb, float3(0.299, 0.587, 0.114));
                bg_rgb = lerp(bg_rgb, bg_lum.xxx, 0.92 * bg_blur_strength + 0.08);
            } else if (bg_blur_mode == 3) {
                bg_rgb *= lerp(1.0, 0.42, bg_blur_strength);
            }
        }
        fg_rgb = lerp(bg_rgb, fg_rgb, fg_alpha);
    }

    // Exposure (EV stops) & brightness
    float3 col = fg_rgb * exp2(exposure) + brightness;
    col = saturate(col);

    // Shadows & highlights recovery
    float luma = dot(col, float3(0.299, 0.587, 0.114));
    float shadow_w = pow(1.0 - luma, 2.0);
    float highlight_w = pow(luma, 2.0);
    col += col * (shadows * 0.55 * shadow_w);
    col += (highlights * 0.45 * highlight_w);
    col = saturate(col);

    // Contrast & gamma
    col = saturate((col - 0.5) * contrast + 0.5);
    col = pow(max(col, 1e-5), 1.0 / max(gamma, 0.1));

    // White balance: temperature (blue<->amber) & tint (green<->magenta)
    col.r *= (1.0 + temperature * 0.18 + tint * 0.08);
    col.g *= (1.0 - tint * 0.14);
    col.b *= (1.0 - temperature * 0.18 + tint * 0.08);
    col = saturate(col);

    // Vibrance (protects saturated tones/skin) & overall Saturation
    float maxc = max(col.r, max(col.g, col.b));
    float minc = min(col.r, min(col.g, col.b));
    float sat_now = maxc - minc;
    float lum = dot(col, float3(0.299, 0.587, 0.114));
    float vib_amt = 1.0 + vibrance * (1.0 - sat_now);
    col = lerp(lum.xxx, col, clamp(vib_amt * saturation, 0.0, 2.5));

    // Hardware trilinear 3D LUT color grading (.cube or curated studio LUT)
    if (has_lut != 0 && lut_intensity > 0.005) {
        float n = max(lut_size, 2.0);
        float3 lut_uv = saturate(col) * ((n - 1.0) / n) + (0.5 / n);
        float3 graded = tex_lut.SampleLevel(samp_linear, lut_uv, 0.0).rgb;
        col = lerp(col, saturate(graded), saturate(lut_intensity));
    }

    // Virtual Studio Ring Light soft facial fill illumination
    if (ring_light_intensity > 0.005) {
        float2 centered = (out_uv - float2(0.5, 0.45));
        centered.x *= float(out_w) / max(float(out_h), 1.0);
        float radius = max(ring_light_size, 0.2);
        float d2 = dot(centered / radius, centered / radius);
        float soft_fill = exp(-d2 * 1.45);
        float lum_cur = dot(col, float3(0.299, 0.587, 0.114));
        float shadow_boost = lerp(1.15, 0.35, saturate(lum_cur));
        float3 light_tint = float3(
            1.0 + ring_light_warmth * 0.16,
            1.0 + ring_light_warmth * 0.04,
            1.0 - ring_light_warmth * 0.16
        );
        col += soft_fill * ring_light_intensity * 0.34 * shadow_boost * light_tint;
    }

    // Subtle studio vignette
    if (vignette > 0.005) {
        float2 d = out_uv - 0.5;
        float dist2 = dot(d, d);
        float vig = saturate(1.0 - dist2 * vignette * 1.45);
        col *= vig;
    }

    return saturate(col);
}

uint pack_y_byte(float3 rgb) {
    float y = 16.0 + (0.257 * rgb.r + 0.504 * rgb.g + 0.098 * rgb.b) * 255.0;
    return (uint)clamp(round(y), 16.0, 235.0);
}

uint2 pack_uv_bytes(float3 rgb) {
    float u = 128.0 + (-0.148 * rgb.r - 0.291 * rgb.g + 0.439 * rgb.b) * 255.0;
    float v = 128.0 + (0.439 * rgb.r - 0.368 * rgb.g - 0.071 * rgb.b) * 255.0;
    return uint2((uint)clamp(round(u), 16.0, 240.0), (uint)clamp(round(v), 16.0, 240.0));
}

[numthreads(16, 16, 1)]
void cs_studio_output(uint3 dtid : SV_DispatchThreadID) {
    uint x0 = dtid.x * 4;
    uint y0 = dtid.y * 2;
    if (x0 >= out_w || y0 >= out_h) return;

    float3 p00 = process_studio_pixel(float2(x0, y0));
    float3 p10 = process_studio_pixel(float2(x0 + 1, y0));
    float3 p20 = process_studio_pixel(float2(x0 + 2, y0));
    float3 p30 = process_studio_pixel(float2(x0 + 3, y0));

    float3 p01 = process_studio_pixel(float2(x0, y0 + 1));
    float3 p11 = process_studio_pixel(float2(x0 + 1, y0 + 1));
    float3 p21 = process_studio_pixel(float2(x0 + 2, y0 + 1));
    float3 p31 = process_studio_pixel(float2(x0 + 3, y0 + 1));

    uint y_top = pack_y_byte(p00)
        | (pack_y_byte(p10) << 8)
        | (pack_y_byte(p20) << 16)
        | (pack_y_byte(p30) << 24);
    uint y_bot = pack_y_byte(p01)
        | (pack_y_byte(p11) << 8)
        | (pack_y_byte(p21) << 16)
        | (pack_y_byte(p31) << 24);

    float3 left_avg = 0.25 * (p00 + p10 + p01 + p11);
    float3 right_avg = 0.25 * (p20 + p30 + p21 + p31);
    uint2 uv_left = pack_uv_bytes(left_avg);
    uint2 uv_right = pack_uv_bytes(right_avg);
    uint uv_pack = uv_left.x
        | (uv_left.y << 8)
        | (uv_right.x << 16)
        | (uv_right.y << 24);

    out_nv12.Store(y0 * out_stride + x0, y_top);
    out_nv12.Store((y0 + 1) * out_stride + x0, y_bot);
    out_nv12.Store(out_stride * out_h + (y0 >> 1) * out_stride + x0, uv_pack);
}
"#;

pub struct WinMlSegmenter {
    // Drop order: binding -> session -> device -> model
    binding: LearningModelBinding,
    session: LearningModelSession,
    _device: LearningModelDevice,
    _model: LearningModel,
    input_name: HSTRING,
    output_name: HSTRING,
    input_shape: Vec<i64>,
    is_nchw: bool,
    output_two_class: bool,
    output_nhwc: bool,
    raw_out: Vec<f32>,
}

impl WinMlSegmenter {
    pub fn try_load_high_perf() -> Result<Self, String> {
        let model_path = find_segmentation_model_path()
            .ok_or_else(|| "selfie_segmentation.onnx not found in bin directory".to_string())?;

        let path_hstr = HSTRING::from(model_path.to_string_lossy().as_ref());
        let model = LearningModel::LoadFromFilePath(&path_hstr)
            .map_err(|e| format!("WinML LoadFromFilePath failed: {e}"))?;

        let device = LearningModelDevice::Create(LearningModelDeviceKind::DirectXHighPerformance)
            .map_err(|e| format!("LearningModelDevice create failed: {e}"))?;
        Self::finish_load(model, device)
    }

    #[allow(dead_code)]
    pub fn try_load(d3d_dev: &ID3D11Device) -> Result<Self, String> {
        let model_path = find_segmentation_model_path()
            .ok_or_else(|| "selfie_segmentation.onnx not found in bin directory".to_string())?;

        let path_hstr = HSTRING::from(model_path.to_string_lossy().as_ref());
        let model = LearningModel::LoadFromFilePath(&path_hstr)
            .map_err(|e| format!("WinML LoadFromFilePath failed: {e}"))?;

        let device = unsafe {
            if let Ok(dxgi_dev) = d3d_dev.cast::<IDXGIDevice>() {
                if let Ok(winrt_insp) = CreateDirect3D11DeviceFromDXGIDevice(&dxgi_dev) {
                    if let Ok(winrt_d3d) =
                        winrt_insp.cast::<windows::Graphics::DirectX::Direct3D11::IDirect3DDevice>()
                    {
                        LearningModelDevice::CreateFromDirect3D11Device(&winrt_d3d)
                    } else {
                        LearningModelDevice::Create(LearningModelDeviceKind::DirectXHighPerformance)
                    }
                } else {
                    LearningModelDevice::Create(LearningModelDeviceKind::DirectXHighPerformance)
                }
            } else {
                LearningModelDevice::Create(LearningModelDeviceKind::DirectXHighPerformance)
            }
        }
        .map_err(|e| format!("LearningModelDevice create failed: {e}"))?;

        Self::finish_load(model, device)
    }

    fn finish_load(model: LearningModel, device: LearningModelDevice) -> Result<Self, String> {

        let session = LearningModelSession::CreateFromModelOnDevice(&model, &device)
            .map_err(|e| format!("LearningModelSession create failed: {e}"))?;
        let binding = LearningModelBinding::CreateFromSession(&session)
            .map_err(|e| format!("LearningModelBinding create failed: {e}"))?;

        let in_features = model
            .InputFeatures()
            .map_err(|e| format!("InputFeatures: {e}"))?;
        let in_desc: ILearningModelFeatureDescriptor = in_features
            .GetAt(0)
            .map_err(|e| format!("InputFeatures[0]: {e}"))?;
        let input_name = in_desc.Name().map_err(|e| format!("Input Name: {e}"))?;
        let in_tensor_desc = in_desc
            .cast::<TensorFeatureDescriptor>()
            .map_err(|e| format!("Input cast TensorFeatureDescriptor: {e}"))?;
        let in_shape_view = in_tensor_desc.Shape().map_err(|e| format!("Input Shape: {e}"))?;
        let mut input_shape = Vec::new();
        for i in 0..in_shape_view.Size().unwrap_or(0) {
            let d = in_shape_view.GetAt(i).unwrap_or(1);
            input_shape.push(if d <= 0 { 1 } else { d });
        }
        // Detect NCHW [1, 3, 256, 256] vs NHWC [1, 256, 256, 3]
        let is_nchw = input_shape.len() == 4 && input_shape[1] == 3;
        if input_shape.len() != 4 {
            input_shape = vec![1, 3, 256, 256];
        } else {
            for (idx, d) in input_shape.iter_mut().enumerate() {
                if *d <= 0 {
                    *d = if idx == 0 { 1 } else { 256 };
                }
            }
        }

        let out_features = model
            .OutputFeatures()
            .map_err(|e| format!("OutputFeatures: {e}"))?;
        let out_desc: ILearningModelFeatureDescriptor = out_features
            .GetAt(0)
            .map_err(|e| format!("OutputFeatures[0]: {e}"))?;
        let output_name = out_desc.Name().map_err(|e| format!("Output Name: {e}"))?;
        let out_tensor_desc = out_desc
            .cast::<TensorFeatureDescriptor>()
            .map_err(|e| format!("Output cast TensorFeatureDescriptor: {e}"))?;
        let out_shape_view = out_tensor_desc.Shape().map_err(|e| format!("Output Shape: {e}"))?;
        let mut out_shape = Vec::new();
        for i in 0..out_shape_view.Size().unwrap_or(0) {
            out_shape.push(out_shape_view.GetAt(i).unwrap_or(1));
        }
        let output_two_class = out_shape.contains(&2);
        let output_nhwc = out_shape.len() == 4 && (out_shape[3] == 1 || out_shape[3] == 2);
        let raw_cap = if output_two_class {
            AI_MASK_PIXELS * 2
        } else {
            AI_MASK_PIXELS
        };

        Ok(Self {
            _model: model,
            _device: device,
            session,
            binding,
            input_name,
            output_name,
            input_shape,
            is_nchw,
            output_two_class,
            output_nhwc,
            raw_out: vec![0.0; raw_cap],
        })
    }

    pub fn is_nchw(&self) -> bool {
        self.is_nchw
    }

    pub fn infer_mask(&mut self, rgb_floats: &[f32], out_mask: &mut [f32]) -> Result<(), String> {
        if rgb_floats.len() != AI_FLOATS || out_mask.len() != AI_MASK_PIXELS {
            return Err("Invalid AI tensor dimensions".to_string());
        }
        let tensor = TensorFloat::CreateFromShapeArrayAndDataArray(&self.input_shape, rgb_floats)
            .map_err(|e| format!("TensorFloat::CreateFromShapeArrayAndDataArray: {e}"))?;
        self.binding
            .Clear()
            .map_err(|e| format!("binding.Clear: {e}"))?;
        self.binding
            .Bind(&self.input_name, &tensor)
            .map_err(|e| format!("binding.Bind: {e}"))?;

        let eval = self
            .session
            .Evaluate(&self.binding, &HSTRING::from("wp"))
            .map_err(|e| format!("session.Evaluate: {e}"))?;
        let outputs = eval.Outputs().map_err(|e| format!("Outputs: {e}"))?;
        let out_val = outputs
            .Lookup(&self.output_name)
            .map_err(|e| format!("Outputs.Lookup: {e}"))?;
        let out_tensor = out_val
            .cast::<TensorFloat>()
            .map_err(|e| format!("Output cast TensorFloat: {e}"))?;
        let vec_view = out_tensor
            .GetAsVectorView()
            .map_err(|e| format!("GetAsVectorView: {e}"))?;
        let total = vec_view.Size().unwrap_or(0) as usize;
        if total == 0 {
            return Err("Empty AI output vector".to_string());
        }
        if self.raw_out.len() < total {
            self.raw_out.resize(total, 0.0);
        }
        let copied = vec_view
            .GetMany(0, &mut self.raw_out[..total])
            .map_err(|e| format!("IVectorView::GetMany: {e}"))? as usize;
        let data = &self.raw_out[..copied];

        if self.output_two_class && copied >= AI_MASK_PIXELS * 2 {
            if self.output_nhwc {
                for i in 0..AI_MASK_PIXELS {
                    out_mask[i] = softmax_fg(data[i * 2], data[i * 2 + 1]);
                }
            } else {
                for i in 0..AI_MASK_PIXELS {
                    out_mask[i] = softmax_fg(data[i], data[AI_MASK_PIXELS + i]);
                }
            }
        } else if copied >= AI_MASK_PIXELS {
            for i in 0..AI_MASK_PIXELS {
                let mut v = data[i];
                if !(0.0..=1.0).contains(&v) {
                    v = 1.0 / (1.0 + (-v).exp());
                }
                out_mask[i] = v.clamp(0.0, 1.0);
            }
        } else {
            return Err(format!("Unexpected AI output length: {copied}"));
        }
        Ok(())
    }
}

#[inline]
fn softmax_fg(bg: f32, fg: f32) -> f32 {
    let m = bg.max(fg);
    let eb = (bg - m).exp();
    let ef = (fg - m).exp();
    (ef / (eb + ef)).clamp(0.0, 1.0)
}

pub fn find_segmentation_model_path() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for candidate in [
                dir.join("selfie_segmentation.onnx"),
                dir.join("bin").join("selfie_segmentation.onnx"),
                dir.join("resources").join("selfie_segmentation.onnx"),
                dir.join("..").join("bin").join("selfie_segmentation.onnx"),
                dir.join("..").join("assets").join("selfie_segmentation.onnx"),
                dir.join("..").join("..").join("..").join("bin").join("selfie_segmentation.onnx"),
                dir.join("..").join("..").join("..").join("assets").join("selfie_segmentation.onnx"),
                dir.join("..").join("..").join("..").join("..").join("bin").join("selfie_segmentation.onnx"),
                dir.join("..").join("..").join("..").join("..").join("src-cam-service").join("assets").join("selfie_segmentation.onnx"),
            ] {
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }
    for rel in [
        "bin/selfie_segmentation.onnx",
        "src-cam-service/assets/selfie_segmentation.onnx",
        "assets/selfie_segmentation.onnx",
        "../bin/selfie_segmentation.onnx",
        "selfie_segmentation.onnx",
    ] {
        let p = PathBuf::from(rel);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

pub struct GpuStudioProcessor {
    // Dedicated background WinML worker so AI inference never blocks 60fps video output
    ai_worker: Option<AsyncAiWorker>,
    ai_attempted: bool,
    dev: ID3D11Device,
    ctx: ID3D11DeviceContext,
    cbuffer: ID3D11Buffer,
    sampler: ID3D11SamplerState,

    cs_downscale_ai: ID3D11ComputeShader,
    cs_half_rgb: ID3D11ComputeShader,
    cs_blur_h: ID3D11ComputeShader,
    cs_blur_v: ID3D11ComputeShader,
    cs_studio_output: ID3D11ComputeShader,

    width: u32,
    height: u32,
    aligned_stride: u32,
    half_w: u32,
    half_h: u32,

    input_nv12_tex: Option<ID3D11Texture2D>,
    srv_y: Option<ID3D11ShaderResourceView>,
    srv_uv: Option<ID3D11ShaderResourceView>,

    tex_half: Option<ID3D11Texture2D>,
    srv_half: Option<ID3D11ShaderResourceView>,
    uav_half: Option<ID3D11UnorderedAccessView>,

    tex_blur_tmp: Option<ID3D11Texture2D>,
    srv_blur_tmp: Option<ID3D11ShaderResourceView>,
    uav_blur_tmp: Option<ID3D11UnorderedAccessView>,

    tex_blur_out: Option<ID3D11Texture2D>,
    srv_blur_out: Option<ID3D11ShaderResourceView>,
    uav_blur_out: Option<ID3D11UnorderedAccessView>,

    buf_ai_floats: ID3D11Buffer,
    uav_ai_floats: ID3D11UnorderedAccessView,
    buf_ai_staging: [ID3D11Buffer; 2],
    ai_stage_write_idx: usize,
    ai_stage_pending: bool,

    tex_mask: ID3D11Texture2D,
    srv_mask: ID3D11ShaderResourceView,

    tex_bg_img: Option<ID3D11Texture2D>,
    srv_bg_img: Option<ID3D11ShaderResourceView>,
    bg_img_key: String,
    bg_img_aspect: f32,

    tex_lut: Option<ID3D11Texture3D>,
    srv_lut: Option<ID3D11ShaderResourceView>,
    lut_key: String,
    lut_size: u32,

    out_nv12_buf: Option<ID3D11Buffer>,
    uav_out_nv12: Option<ID3D11UnorderedAccessView>,
    staging_out_buf: Option<ID3D11Buffer>,

    ai_in_floats: Vec<f32>,
    ai_mask_curr: Vec<f32>,
    ai_mask_smooth: Vec<f32>,
    has_mask: bool,
    auto_zoom: f32,
    auto_pan_x: f32,
    auto_pan_y: f32,
    last_ai_eval: Instant,
    ai_eval_interval_ms: u128,
    blur_downsample: u32,
}

impl Drop for WinMlSegmenter {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self._model.Close();
    }
}

struct AiShared {
    pending_input: Mutex<Option<Vec<f32>>>,
    latest_mask: Mutex<Option<Vec<f32>>>,
    cv: Condvar,
    mask_cv: Condvar,
    stop: AtomicBool,
}

struct AsyncAiWorker {
    shared: Arc<AiShared>,
    is_nchw: bool,
    handle: Option<JoinHandle<()>>,
}

impl AsyncAiWorker {
    fn start() -> Result<Self, String> {
        let shared = Arc::new(AiShared {
            pending_input: Mutex::new(None),
            latest_mask: Mutex::new(None),
            cv: Condvar::new(),
            mask_cv: Condvar::new(),
            stop: AtomicBool::new(false),
        });
        let (init_tx, init_rx) = mpsc::sync_channel::<Result<bool, String>>(1);
        let worker_shared = Arc::clone(&shared);
        let handle = std::thread::Builder::new()
            .name("wp-winml-ai".to_string())
            .spawn(move || {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }
                let mut seg = match WinMlSegmenter::try_load_high_perf() {
                    Ok(s) => {
                        let _ = init_tx.send(Ok(s.is_nchw()));
                        s
                    }
                    Err(e) => {
                        let _ = init_tx.send(Err(e));
                        unsafe {
                            CoUninitialize();
                        }
                        return;
                    }
                };
                let mut out_mask = vec![1.0f32; AI_MASK_PIXELS];
                loop {
                    let local_in = {
                        let mut guard = worker_shared.pending_input.lock().unwrap();
                        while guard.is_none() && !worker_shared.stop.load(Ordering::Acquire) {
                            guard = worker_shared.cv.wait(guard).unwrap();
                        }
                        if worker_shared.stop.load(Ordering::Acquire) {
                            break;
                        }
                        guard.take()
                    };
                    if let Some(ref input) = local_in {
                        if seg.infer_mask(input, &mut out_mask).is_ok() {
                            let mut mg = worker_shared.latest_mask.lock().unwrap();
                            *mg = Some(out_mask.clone());
                            worker_shared.mask_cv.notify_all();
                        }
                    }
                }
                drop(seg);
                unsafe {
                    CoUninitialize();
                }
            })
            .map_err(|e| format!("Spawn AsyncAiWorker failed: {e}"))?;

        let is_nchw = init_rx
            .recv()
            .map_err(|_| "AsyncAiWorker init channel closed".to_string())??;
        Ok(Self {
            shared,
            is_nchw,
            handle: Some(handle),
        })
    }

    fn is_nchw(&self) -> bool {
        self.is_nchw
    }

    fn submit_async(&self, floats: &[f32]) {
        if let Ok(mut guard) = self.shared.pending_input.try_lock() {
            let mut buf = guard.take().unwrap_or_else(|| Vec::with_capacity(AI_FLOATS));
            buf.resize(AI_FLOATS, 0.0);
            buf.copy_from_slice(floats);
            *guard = Some(buf);
            self.shared.cv.notify_one();
        }
    }

    fn submit_warmup_blocking(&self, floats: &[f32], dst: &mut [f32]) -> bool {
        {
            let mut guard = self.shared.pending_input.lock().unwrap();
            let mut buf = guard.take().unwrap_or_else(|| Vec::with_capacity(AI_FLOATS));
            buf.resize(AI_FLOATS, 0.0);
            buf.copy_from_slice(floats);
            *guard = Some(buf);
            self.shared.cv.notify_one();
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(600);
        let mut mg = self.shared.latest_mask.lock().unwrap();
        while mg.is_none() {
            let now = std::time::Instant::now();
            if now >= deadline {
                return false;
            }
            let (next_g, timeout) = self.shared.mask_cv.wait_timeout(mg, deadline - now).unwrap();
            mg = next_g;
            if timeout.timed_out() && mg.is_none() {
                return false;
            }
        }
        if let Some(ref m) = *mg {
            dst.copy_from_slice(m);
            *mg = None;
            return true;
        }
        false
    }

    fn take_latest_mask(&self, dst: &mut [f32]) -> bool {
        if let Ok(mut mg) = self.shared.latest_mask.try_lock() {
            if let Some(ref m) = *mg {
                if m.len() == dst.len() {
                    dst.copy_from_slice(m);
                    *mg = None;
                    return true;
                }
            }
        }
        false
    }
}

impl Drop for AsyncAiWorker {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        self.shared.cv.notify_all();
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl GpuStudioProcessor {
    pub fn new(dev: ID3D11Device, ctx: ID3D11DeviceContext, profile: &GpuTuningProfile) -> Result<Self, String> {
        unsafe {
            let cs_downscale_ai = compile_cs(&dev, "cs_downscale_ai")?;
            let cs_half_rgb = compile_cs(&dev, "cs_half_rgb")?;
            let cs_blur_h = compile_cs(&dev, "cs_blur_h")?;
            let cs_blur_v = compile_cs(&dev, "cs_blur_v")?;
            let cs_studio_output = compile_cs(&dev, "cs_studio_output")?;

            let cb_desc = D3D11_BUFFER_DESC {
                ByteWidth: std::mem::size_of::<StudioCBuffer>() as u32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                MiscFlags: 0,
                StructureByteStride: 0,
            };
            let mut cbuffer: Option<ID3D11Buffer> = None;
            dev.CreateBuffer(&cb_desc, None, Some(&mut cbuffer))
                .map_err(|e| format!("CreateBuffer cbuffer: {e}"))?;
            let cbuffer = cbuffer.ok_or("cbuffer null")?;

            let samp_desc = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                MinLOD: 0.0,
                MaxLOD: f32::MAX,
                ..Default::default()
            };
            let mut sampler: Option<ID3D11SamplerState> = None;
            dev.CreateSamplerState(&samp_desc, Some(&mut sampler))
                .map_err(|e| format!("CreateSamplerState: {e}"))?;
            let sampler = sampler.ok_or("sampler null")?;

            let ai_bytes = (AI_FLOATS * std::mem::size_of::<f32>()) as u32;
            let ai_desc = D3D11_BUFFER_DESC {
                ByteWidth: ai_bytes,
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_UNORDERED_ACCESS.0 as u32,
                CPUAccessFlags: 0,
                MiscFlags: D3D11_RESOURCE_MISC_BUFFER_STRUCTURED.0 as u32,
                StructureByteStride: 4,
            };
            let mut buf_ai_floats: Option<ID3D11Buffer> = None;
            dev.CreateBuffer(&ai_desc, None, Some(&mut buf_ai_floats))
                .map_err(|e| format!("CreateBuffer ai_floats: {e}"))?;
            let buf_ai_floats = buf_ai_floats.ok_or("buf_ai_floats null")?;

            let uav_ai_desc = D3D11_UNORDERED_ACCESS_VIEW_DESC {
                Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_UNKNOWN,
                ViewDimension: D3D11_UAV_DIMENSION_BUFFER,
                Anonymous: D3D11_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Buffer: D3D11_BUFFER_UAV {
                        FirstElement: 0,
                        NumElements: AI_FLOATS as u32,
                        Flags: 0,
                    },
                },
            };
            let mut uav_ai_floats: Option<ID3D11UnorderedAccessView> = None;
            dev.CreateUnorderedAccessView(&buf_ai_floats, Some(&uav_ai_desc), Some(&mut uav_ai_floats))
                .map_err(|e| format!("CreateUAV ai_floats: {e}"))?;
            let uav_ai_floats = uav_ai_floats.ok_or("uav_ai_floats null")?;

            let ai_stage_desc = D3D11_BUFFER_DESC {
                ByteWidth: ai_bytes,
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
                StructureByteStride: 0,
            };
            let mut buf_ai_staging_0: Option<ID3D11Buffer> = None;
            dev.CreateBuffer(&ai_stage_desc, None, Some(&mut buf_ai_staging_0))
                .map_err(|e| format!("CreateBuffer ai_staging_0: {e}"))?;
            let mut buf_ai_staging_1: Option<ID3D11Buffer> = None;
            dev.CreateBuffer(&ai_stage_desc, None, Some(&mut buf_ai_staging_1))
                .map_err(|e| format!("CreateBuffer ai_staging_1: {e}"))?;
            let buf_ai_staging = [
                buf_ai_staging_0.ok_or("buf_ai_staging_0 null")?,
                buf_ai_staging_1.ok_or("buf_ai_staging_1 null")?,
            ];

            let mask_desc = D3D11_TEXTURE2D_DESC {
                Width: AI_RES,
                Height: AI_RES,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_R32_FLOAT,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut tex_mask: Option<ID3D11Texture2D> = None;
            dev.CreateTexture2D(&mask_desc, None, Some(&mut tex_mask))
                .map_err(|e| format!("CreateTexture2D mask: {e}"))?;
            let tex_mask = tex_mask.ok_or("tex_mask null")?;

            let mask_srv_desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT_R32_FLOAT,
                ViewDimension: windows::Win32::Graphics::Direct3D::D3D11_SRV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2D: D3D11_TEX2D_SRV {
                        MostDetailedMip: 0,
                        MipLevels: 1,
                    },
                },
            };
            let mut srv_mask: Option<ID3D11ShaderResourceView> = None;
            dev.CreateShaderResourceView(&tex_mask, Some(&mask_srv_desc), Some(&mut srv_mask))
                .map_err(|e| format!("CreateSRV mask: {e}"))?;
            let srv_mask = srv_mask.ok_or("srv_mask null")?;

            Ok(Self {
                ai_worker: None,
                ai_attempted: false,
                dev,
                ctx,
                cbuffer,
                sampler,
                cs_downscale_ai,
                cs_half_rgb,
                cs_blur_h,
                cs_blur_v,
                cs_studio_output,
                width: 0,
                height: 0,
                aligned_stride: 0,
                half_w: 0,
                half_h: 0,
                input_nv12_tex: None,
                srv_y: None,
                srv_uv: None,
                tex_half: None,
                srv_half: None,
                uav_half: None,
                tex_blur_tmp: None,
                srv_blur_tmp: None,
                uav_blur_tmp: None,
                tex_blur_out: None,
                srv_blur_out: None,
                uav_blur_out: None,
                buf_ai_floats,
                uav_ai_floats,
                buf_ai_staging,
                ai_stage_write_idx: 0,
                ai_stage_pending: false,
                tex_mask,
                srv_mask,
                tex_bg_img: None,
                srv_bg_img: None,
                bg_img_key: String::new(),
                bg_img_aspect: 16.0 / 9.0,
                tex_lut: None,
                srv_lut: None,
                lut_key: String::new(),
                lut_size: 17,
                out_nv12_buf: None,
                uav_out_nv12: None,
                staging_out_buf: None,
                ai_in_floats: vec![0.0; AI_FLOATS],
                ai_mask_curr: vec![1.0; AI_MASK_PIXELS],
                ai_mask_smooth: vec![1.0; AI_MASK_PIXELS],
                has_mask: false,
                auto_zoom: 1.0,
                auto_pan_x: 0.0,
                auto_pan_y: 0.0,
                last_ai_eval: Instant::now() - std::time::Duration::from_secs(1),
                ai_eval_interval_ms: profile.ai_eval_interval_ms,
                blur_downsample: profile.blur_downsample.max(2),
            })
        }
    }

    pub fn ensure_ai_loaded(&mut self) -> bool {
        if self.ai_worker.is_some() {
            return true;
        }
        if !self.ai_attempted {
            self.ai_attempted = true;
            self.ai_worker = AsyncAiWorker::start().ok();
        }
        self.ai_worker.is_some()
    }

    unsafe fn ensure_bg_image_loaded(&mut self, preset: &str, custom_path: Option<&str>) {
        let key = format!("{preset}::{}", custom_path.unwrap_or(""));
        if self.bg_img_key == key && self.srv_bg_img.is_some() {
            return;
        }
        self.bg_img_key = key;

        let path = if preset == "custom" {
            custom_path.map(PathBuf::from).filter(|p| p.exists())
        } else {
            find_bg_preset_path(preset)
        };

        let Some(p) = path else {
            return;
        };
        let Ok(img) = image::open(&p) else {
            return;
        };
        let rgba = if img.width() > 1920 || img.height() > 1080 {
            img.resize(1920, 1080, image::imageops::FilterType::Triangle).to_rgba8()
        } else {
            img.to_rgba8()
        };
        let iw = rgba.width().max(2);
        let ih = rgba.height().max(2);

        let desc = D3D11_TEXTURE2D_DESC {
            Width: iw,
            Height: ih,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let subres = windows::Win32::Graphics::Direct3D11::D3D11_SUBRESOURCE_DATA {
            pSysMem: rgba.as_ptr() as *const _,
            SysMemPitch: iw * 4,
            SysMemSlicePitch: 0,
        };
        let mut tex: Option<ID3D11Texture2D> = None;
        if self.dev.CreateTexture2D(&desc, Some(&subres), Some(&mut tex)).is_err() {
            return;
        }
        if let Some(t) = tex {
            let mut srv: Option<ID3D11ShaderResourceView> = None;
            if self.dev.CreateShaderResourceView(&t, None, Some(&mut srv)).is_ok() {
                self.tex_bg_img = Some(t);
                self.srv_bg_img = srv;
                self.bg_img_aspect = (iw as f32) / (ih as f32);
            }
        }
    }

    unsafe fn ensure_lut_loaded(&mut self, preset: &str, custom_path: Option<&str>) {
        if preset == "none" {
            self.srv_lut = None;
            self.tex_lut = None;
            self.lut_key.clear();
            return;
        }
        let key = format!("{preset}::{}", custom_path.unwrap_or(""));
        if self.lut_key == key && self.srv_lut.is_some() {
            return;
        }
        self.lut_key = key;

        let loaded = if preset == "custom" {
            custom_path
                .and_then(|p| std::fs::read_to_string(p).ok())
                .and_then(|txt| parse_cube_lut(&txt).ok())
        } else {
            build_preset_lut(preset)
        };

        let Some((n, rgba_data)) = loaded else {
            self.srv_lut = None;
            self.tex_lut = None;
            return;
        };

        let desc = D3D11_TEXTURE3D_DESC {
            Width: n,
            Height: n,
            Depth: n,
            MipLevels: 1,
            Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let subres = windows::Win32::Graphics::Direct3D11::D3D11_SUBRESOURCE_DATA {
            pSysMem: rgba_data.as_ptr() as *const _,
            SysMemPitch: n * 16,
            SysMemSlicePitch: n * n * 16,
        };
        let mut tex: Option<ID3D11Texture3D> = None;
        if self.dev.CreateTexture3D(&desc, Some(&subres), Some(&mut tex)).is_err() {
            return;
        }
        if let Some(t) = tex {
            let srv_desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
                ViewDimension: windows::Win32::Graphics::Direct3D::D3D11_SRV_DIMENSION_TEXTURE3D,
                Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture3D: D3D11_TEX3D_SRV {
                        MostDetailedMip: 0,
                        MipLevels: 1,
                    },
                },
            };
            let mut srv: Option<ID3D11ShaderResourceView> = None;
            if self.dev.CreateShaderResourceView(&t, Some(&srv_desc), Some(&mut srv)).is_ok() {
                self.tex_lut = Some(t);
                self.srv_lut = srv;
                self.lut_size = n;
            }
        }
    }

    pub fn is_ai_ready(&self) -> bool {
        self.ai_worker.is_some() || find_segmentation_model_path().is_some()
    }

    unsafe fn ensure_size(&mut self, w: u32, h: u32) -> Result<(), String> {
        if self.width == w && self.height == h && self.input_nv12_tex.is_some() {
            return Ok(());
        }
        let aligned_stride = (w + 3) & !3;
        let blur_div = self.blur_downsample.max(2);
        let half_w = ((w / blur_div) & !1).max(16);
        let half_h = ((h / blur_div) & !1).max(16);

        let nv12_desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_NV12,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut input_tex: Option<ID3D11Texture2D> = None;
        self.dev
            .CreateTexture2D(&nv12_desc, None, Some(&mut input_tex))
            .map_err(|e| format!("CreateTexture2D input nv12: {e}"))?;
        let input_tex = input_tex.ok_or("input_tex null")?;

        let srv_y_desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R8_UNORM,
            ViewDimension: windows::Win32::Graphics::Direct3D::D3D11_SRV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1 },
            },
        };
        let mut srv_y: Option<ID3D11ShaderResourceView> = None;
        self.dev
            .CreateShaderResourceView(&input_tex, Some(&srv_y_desc), Some(&mut srv_y))
            .map_err(|e| format!("CreateSRV Y: {e}"))?;

        let srv_uv_desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R8G8_UNORM,
            ViewDimension: windows::Win32::Graphics::Direct3D::D3D11_SRV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1 },
            },
        };
        let mut srv_uv: Option<ID3D11ShaderResourceView> = None;
        self.dev
            .CreateShaderResourceView(&input_tex, Some(&srv_uv_desc), Some(&mut srv_uv))
            .map_err(|e| format!("CreateSRV UV: {e}"))?;

        let (t_h, s_h, u_h) = create_rgba8_tex(&self.dev, half_w, half_h)?;
        let (t_bt, s_bt, u_bt) = create_rgba8_tex(&self.dev, half_w, half_h)?;
        let (t_bo, s_bo, u_bo) = create_rgba8_tex(&self.dev, half_w, half_h)?;

        let out_bytes = aligned_stride * h * 3 / 2;
        let out_desc = D3D11_BUFFER_DESC {
            ByteWidth: out_bytes,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_UNORDERED_ACCESS.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: D3D11_RESOURCE_MISC_BUFFER_ALLOW_RAW_VIEWS.0 as u32,
            StructureByteStride: 0,
        };
        let mut out_buf: Option<ID3D11Buffer> = None;
        self.dev
            .CreateBuffer(&out_desc, None, Some(&mut out_buf))
            .map_err(|e| format!("CreateBuffer out_nv12: {e}"))?;
        let out_buf = out_buf.ok_or("out_buf null")?;

        let out_uav_desc = D3D11_UNORDERED_ACCESS_VIEW_DESC {
            Format: DXGI_FORMAT_R32_TYPELESS,
            ViewDimension: D3D11_UAV_DIMENSION_BUFFER,
            Anonymous: D3D11_UNORDERED_ACCESS_VIEW_DESC_0 {
                Buffer: D3D11_BUFFER_UAV {
                    FirstElement: 0,
                    NumElements: out_bytes / 4,
                    Flags: 1, // D3D11_BUFFER_UAV_FLAG_RAW
                },
            },
        };
        let mut uav_out: Option<ID3D11UnorderedAccessView> = None;
        self.dev
            .CreateUnorderedAccessView(&out_buf, Some(&out_uav_desc), Some(&mut uav_out))
            .map_err(|e| format!("CreateUAV out_nv12: {e}"))?;

        let stage_desc = D3D11_BUFFER_DESC {
            ByteWidth: out_bytes,
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
            StructureByteStride: 0,
        };
        let mut stage_out: Option<ID3D11Buffer> = None;
        self.dev
            .CreateBuffer(&stage_desc, None, Some(&mut stage_out))
            .map_err(|e| format!("CreateBuffer stage_out: {e}"))?;

        self.width = w;
        self.height = h;
        self.aligned_stride = aligned_stride;
        self.half_w = half_w;
        self.half_h = half_h;
        self.input_nv12_tex = Some(input_tex);
        self.srv_y = srv_y;
        self.srv_uv = srv_uv;
        self.tex_half = Some(t_h);
        self.srv_half = Some(s_h);
        self.uav_half = Some(u_h);
        self.tex_blur_tmp = Some(t_bt);
        self.srv_blur_tmp = Some(s_bt);
        self.uav_blur_tmp = Some(u_bt);
        self.tex_blur_out = Some(t_bo);
        self.srv_blur_out = Some(s_bo);
        self.uav_blur_out = Some(u_bo);
        self.out_nv12_buf = Some(out_buf);
        self.uav_out_nv12 = uav_out;
        self.staging_out_buf = stage_out;
        Ok(())
    }

    pub fn process_dxgi_texture(
        &mut self,
        src_tex: &ID3D11Texture2D,
        subresource: u32,
        w: u32,
        h: u32,
        effects: &VideoEffectsConfig,
        dst_nv12: &mut [u8],
    ) -> Result<(), String> {
        unsafe {
            self.ensure_size(w, h)?;
            let input_tex = self.input_nv12_tex.as_ref().ok_or("input_tex missing")?;
            let src_box = D3D11_BOX {
                left: 0,
                top: 0,
                front: 0,
                right: w,
                bottom: h,
                back: 1,
            };
            self.ctx
                .CopySubresourceRegion(input_tex, 0, 0, 0, 0, src_tex, subresource, Some(&src_box));
            self.run_pipeline_and_readback(w, h, effects, dst_nv12)
        }
    }

    pub fn process_cpu_nv12(
        &mut self,
        src_nv12: &[u8],
        w: u32,
        h: u32,
        effects: &VideoEffectsConfig,
        dst_nv12: &mut [u8],
    ) -> Result<(), String> {
        unsafe {
            self.ensure_size(w, h)?;
            let input_tex = self.input_nv12_tex.as_ref().ok_or("input_tex missing")?;
            // Upload packed CPU NV12 into DEFAULT texture
            self.ctx
                .UpdateSubresource(input_tex, 0, None, src_nv12.as_ptr() as *const _, w, 0);
            self.run_pipeline_and_readback(w, h, effects, dst_nv12)
        }
    }

    unsafe fn run_pipeline_and_readback(
        &mut self,
        w: u32,
        h: u32,
        effects: &VideoEffectsConfig,
        dst_nv12: &mut [u8],
    ) -> Result<(), String> {
        if effects.bg_blur_mode == "image" {
            self.ensure_bg_image_loaded(&effects.bg_preset, effects.bg_image_path.as_deref());
        }
        if effects.lut_preset != "none" && effects.lut_intensity > 0.005 {
            self.ensure_lut_loaded(&effects.lut_preset, effects.lut_path.as_deref());
        } else if self.srv_lut.is_some() {
            self.srv_lut = None;
            self.tex_lut = None;
            self.lut_key.clear();
        }
        if effects.needs_ai_mask() {
            self.ensure_ai_loaded();
        }
        let needs_ai = effects.needs_ai_mask() && self.ai_worker.is_some();
        let bg_mode_num = match effects.bg_blur_mode.as_str() {
            "blur" if self.ai_worker.is_some() => 1,
            "desaturate" if self.ai_worker.is_some() => 2,
            "spotlight" if self.ai_worker.is_some() => 3,
            "image" if self.ai_worker.is_some() && self.srv_bg_img.is_some() => 4,
            _ => 0,
        };

        let mut eff_zoom = effects.zoom;
        let mut eff_pan_x = effects.pan_x;
        let mut eff_pan_y = effects.pan_y;
        if effects.auto_frame && self.has_mask {
            eff_zoom = (effects.zoom * self.auto_zoom).clamp(1.0, 2.5);
            eff_pan_x = (effects.pan_x + self.auto_pan_x).clamp(-1.0, 1.0);
            eff_pan_y = (effects.pan_y + self.auto_pan_y).clamp(-1.0, 1.0);
        }

        let ai_nchw = self.ai_worker.as_ref().map_or(1, |s| u32::from(s.is_nchw()));
        let cb = StudioCBuffer {
            out_w: w,
            out_h: h,
            out_stride: self.aligned_stride,
            half_w: self.half_w,
            half_h: self.half_h,
            ai_nchw,
            bg_blur_mode: bg_mode_num,
            mirror_h: u32::from(effects.mirror_horizontal),
            exposure: effects.exposure,
            brightness: effects.brightness,
            contrast: effects.contrast,
            highlights: effects.highlights,
            shadows: effects.shadows,
            gamma: effects.gamma,
            temperature: effects.temperature,
            tint: effects.tint,
            saturation: effects.saturation,
            vibrance: effects.vibrance,
            sharpness: effects.sharpness,
            skin_smooth: effects.skin_smooth,
            vignette: effects.vignette,
            zoom: eff_zoom,
            pan_x: eff_pan_x,
            pan_y: eff_pan_y,
            bg_blur_strength: effects.bg_blur_strength,
            bg_img_aspect: self.bg_img_aspect,
            lut_intensity: effects.lut_intensity,
            has_lut: u32::from(effects.lut_preset != "none" && self.srv_lut.is_some()),
            lut_size: self.lut_size as f32,
            ring_light_intensity: effects.ring_light_intensity,
            ring_light_warmth: effects.ring_light_warmth,
            ring_light_size: effects.ring_light_size,
        };

        let mut mapped_cb = D3D11_MAPPED_SUBRESOURCE::default();
        self.ctx
            .Map(&self.cbuffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped_cb))
            .map_err(|e| format!("Map cbuffer: {e}"))?;
        std::ptr::copy_nonoverlapping(&cb as *const StudioCBuffer, mapped_cb.pData as *mut StudioCBuffer, 1);
        self.ctx.Unmap(&self.cbuffer, 0);

        let cbs = [Some(self.cbuffer.clone())];
        let samps = [Some(self.sampler.clone())];
        self.ctx.CSSetConstantBuffers(0, Some(&cbs));
        self.ctx.CSSetSamplers(0, Some(&samps));

        // 1. Optional AI segmentation — ping-pong staging + dedicated AsyncAiWorker
        // so WinML DirectML inference NEVER stalls the 60fps video output thread.
        if needs_ai {
            let mask_arrived = self
                .ai_worker
                .as_ref()
                .is_some_and(|w| w.take_latest_mask(&mut self.ai_mask_curr));
            if mask_arrived {
                if !self.has_mask {
                    self.ai_mask_smooth.copy_from_slice(&self.ai_mask_curr);
                    self.has_mask = true;
                } else {
                    for i in 0..AI_MASK_PIXELS {
                        self.ai_mask_smooth[i] =
                            self.ai_mask_smooth[i] * 0.35 + self.ai_mask_curr[i] * 0.65;
                    }
                }
                if effects.auto_frame {
                    update_auto_framing(
                        &self.ai_mask_smooth,
                        &mut self.auto_zoom,
                        &mut self.auto_pan_x,
                        &mut self.auto_pan_y,
                    );
                } else {
                    self.auto_zoom = 1.0;
                    self.auto_pan_x = 0.0;
                    self.auto_pan_y = 0.0;
                }
                self.ctx.UpdateSubresource(
                    &self.tex_mask,
                    0,
                    None,
                    self.ai_mask_smooth.as_ptr() as *const _,
                    AI_RES * 4,
                    0,
                );
            }

            if !self.has_mask && !self.ai_stage_pending {
                // One-time synchronous warmup on the very first AI frame so frame #1 has an active mask.
                let srvs = [self.srv_y.clone(), self.srv_uv.clone()];
                let uavs = [Some(self.uav_ai_floats.clone())];
                self.ctx.CSSetShaderResources(0, Some(&srvs));
                self.ctx.CSSetUnorderedAccessViews(0, 1, Some(uavs.as_ptr()), None);
                self.ctx.CSSetShader(&self.cs_downscale_ai, None);
                self.ctx.Dispatch(AI_RES / 16, AI_RES / 16, 1);
                let empty_uav: [Option<ID3D11UnorderedAccessView>; 1] = [None];
                self.ctx.CSSetUnorderedAccessViews(0, 1, Some(empty_uav.as_ptr()), None);

                let stage = &self.buf_ai_staging[0];
                self.ctx.CopyResource(stage, &self.buf_ai_floats);
                let mut mapped_ai = D3D11_MAPPED_SUBRESOURCE::default();
                if self.ctx.Map(stage, 0, D3D11_MAP_READ, 0, Some(&mut mapped_ai)).is_ok()
                    && !mapped_ai.pData.is_null()
                {
                    std::ptr::copy_nonoverlapping(
                        mapped_ai.pData as *const f32,
                        self.ai_in_floats.as_mut_ptr(),
                        AI_FLOATS,
                    );
                    self.ctx.Unmap(stage, 0);
                    let got = self
                        .ai_worker
                        .as_ref()
                        .is_some_and(|w| w.submit_warmup_blocking(&self.ai_in_floats, &mut self.ai_mask_curr));
                    if got {
                        self.ai_mask_smooth.copy_from_slice(&self.ai_mask_curr);
                        self.has_mask = true;
                        self.last_ai_eval = Instant::now();
                        if effects.auto_frame {
                            update_auto_framing(
                                &self.ai_mask_smooth,
                                &mut self.auto_zoom,
                                &mut self.auto_pan_x,
                                &mut self.auto_pan_y,
                            );
                        }
                        self.ctx.UpdateSubresource(
                            &self.tex_mask,
                            0,
                            None,
                            self.ai_mask_smooth.as_ptr() as *const _,
                            AI_RES * 4,
                            0,
                        );
                    }
                }
            } else {
                // Non-blocking harvest from previous staging slot
                if self.ai_stage_pending {
                    let read_idx = self.ai_stage_write_idx ^ 1;
                    let stage = &self.buf_ai_staging[read_idx];
                    let mut mapped_ai = D3D11_MAPPED_SUBRESOURCE::default();
                    if self
                        .ctx
                        .Map(stage, 0, D3D11_MAP_READ, D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32, Some(&mut mapped_ai))
                        .is_ok()
                    {
                        if !mapped_ai.pData.is_null() {
                            std::ptr::copy_nonoverlapping(
                                mapped_ai.pData as *const f32,
                                self.ai_in_floats.as_mut_ptr(),
                                AI_FLOATS,
                            );
                            if let Some(ref worker) = self.ai_worker {
                                worker.submit_async(&self.ai_in_floats);
                            }
                        }
                        self.ctx.Unmap(stage, 0);
                        self.ai_stage_pending = false;
                    }
                }

                // Enqueue next async AI downsample according to GPU-tuned interval
                if !self.ai_stage_pending && self.last_ai_eval.elapsed().as_millis() >= self.ai_eval_interval_ms {
                    self.last_ai_eval = Instant::now();
                    let srvs = [self.srv_y.clone(), self.srv_uv.clone()];
                    let uavs = [Some(self.uav_ai_floats.clone())];
                    self.ctx.CSSetShaderResources(0, Some(&srvs));
                    self.ctx.CSSetUnorderedAccessViews(0, 1, Some(uavs.as_ptr()), None);
                    self.ctx.CSSetShader(&self.cs_downscale_ai, None);
                    self.ctx.Dispatch(AI_RES / 16, AI_RES / 16, 1);
                    let empty_uav: [Option<ID3D11UnorderedAccessView>; 1] = [None];
                    self.ctx.CSSetUnorderedAccessViews(0, 1, Some(empty_uav.as_ptr()), None);

                    self.ctx.CopyResource(&self.buf_ai_staging[self.ai_stage_write_idx], &self.buf_ai_floats);
                    self.ai_stage_pending = true;
                    self.ai_stage_write_idx ^= 1;
                }
            }
        }

        // 2. Separable Gaussian background bokeh passes at half resolution
        if bg_mode_num != 0
            && ((bg_mode_num != 4 && effects.bg_blur_strength > 0.005)
                || (bg_mode_num == 4 && effects.bg_blur_strength > 0.05))
        {
            let empty_uav: [Option<ID3D11UnorderedAccessView>; 1] = [None];
            let empty_srv: [Option<ID3D11ShaderResourceView>; 1] = [None];

            // Half-res RGB extract (or cover-cropped virtual background image)
            let srvs = [
                self.srv_y.clone(),
                self.srv_uv.clone(),
                None,
                None,
                None,
                self.srv_bg_img.clone(),
            ];
            self.ctx.CSSetShaderResources(0, Some(&srvs));
            self.ctx.CSSetUnorderedAccessViews(1, 1, Some(&self.uav_half), None);
            self.ctx.CSSetShader(&self.cs_half_rgb, None);
            self.ctx.Dispatch((self.half_w + 15) / 16, (self.half_h + 15) / 16, 1);
            self.ctx.CSSetUnorderedAccessViews(1, 1, Some(empty_uav.as_ptr()), None);

            // Blur H: tex_half -> tex_blur_tmp
            let srv_h = [self.srv_half.clone()];
            self.ctx.CSSetShaderResources(2, Some(&srv_h));
            self.ctx.CSSetUnorderedAccessViews(2, 1, Some(&self.uav_blur_tmp), None);
            self.ctx.CSSetShader(&self.cs_blur_h, None);
            self.ctx.Dispatch((self.half_w + 15) / 16, (self.half_h + 15) / 16, 1);
            self.ctx.CSSetShaderResources(2, Some(&empty_srv));
            self.ctx.CSSetUnorderedAccessViews(2, 1, Some(empty_uav.as_ptr()), None);

            // Blur V: tex_blur_tmp -> tex_blur_out
            let srv_bt = [self.srv_blur_tmp.clone()];
            self.ctx.CSSetShaderResources(2, Some(&srv_bt));
            self.ctx.CSSetUnorderedAccessViews(2, 1, Some(&self.uav_blur_out), None);
            self.ctx.CSSetShader(&self.cs_blur_v, None);
            self.ctx.Dispatch((self.half_w + 15) / 16, (self.half_h + 15) / 16, 1);
            self.ctx.CSSetShaderResources(2, Some(&empty_srv));
            self.ctx.CSSetUnorderedAccessViews(2, 1, Some(empty_uav.as_ptr()), None);
        }

        // 3. Final studio grading + composite + packed NV12 output
        let srvs = [
            self.srv_y.clone(),
            self.srv_uv.clone(),
            None,
            self.srv_blur_out.clone(),
            Some(self.srv_mask.clone()),
            self.srv_bg_img.clone(),
            self.srv_lut.clone(),
        ];
        self.ctx.CSSetShaderResources(0, Some(&srvs));
        self.ctx.CSSetUnorderedAccessViews(3, 1, Some(&self.uav_out_nv12), None);
        self.ctx.CSSetShader(&self.cs_studio_output, None);
        let tiles_x = (w + 3) / 4;
        let tiles_y = h / 2;
        self.ctx.Dispatch((tiles_x + 15) / 16, (tiles_y + 15) / 16, 1);

        let empty_uav: [Option<ID3D11UnorderedAccessView>; 1] = [None];
        self.ctx.CSSetUnorderedAccessViews(3, 1, Some(empty_uav.as_ptr()), None);
        let empty_srvs: [Option<ID3D11ShaderResourceView>; 7] = [None, None, None, None, None, None, None];
        self.ctx.CSSetShaderResources(0, Some(&empty_srvs));

        let out_buf = self.out_nv12_buf.as_ref().ok_or("out_nv12_buf missing")?;
        let stage_buf = self.staging_out_buf.as_ref().ok_or("staging_out_buf missing")?;
        self.ctx.CopyResource(stage_buf, out_buf);

        let mut mapped_out = D3D11_MAPPED_SUBRESOURCE::default();
        self.ctx
            .Map(stage_buf, 0, D3D11_MAP_READ, 0, Some(&mut mapped_out))
            .map_err(|e| format!("Map staging_out: {e}"))?;
        if !mapped_out.pData.is_null() {
            let src = mapped_out.pData as *const u8;
            let s = self.aligned_stride as usize;
            let wu = w as usize;
            let hu = h as usize;
            if s == wu {
                std::ptr::copy_nonoverlapping(src, dst_nv12.as_mut_ptr(), wu * hu * 3 / 2);
            } else {
                for y in 0..hu {
                    std::ptr::copy_nonoverlapping(src.add(y * s), dst_nv12.as_mut_ptr().add(y * wu), wu);
                }
                let uv_src = src.add(s * hu);
                let uv_dst = dst_nv12.as_mut_ptr().add(wu * hu);
                for y in 0..(hu / 2) {
                    std::ptr::copy_nonoverlapping(uv_src.add(y * s), uv_dst.add(y * wu), wu);
                }
            }
        }
        self.ctx.Unmap(stage_buf, 0);
        Ok(())
    }
}

fn update_auto_framing(mask: &[f32], zoom: &mut f32, pan_x: &mut f32, pan_y: &mut f32) {
    let mut sum_w = 0.0f32;
    let mut sum_x = 0.0f32;
    let mut min_y = AI_RES as f32;
    let mut min_x = AI_RES as f32;
    let mut max_x = 0.0f32;

    // Sample every 2nd pixel for instant centroid + framing box
    for y in (0..AI_RES).step_by(2) {
        let row = (y * AI_RES) as usize;
        for x in (0..AI_RES).step_by(2) {
            let v = mask[row + x as usize];
            if v > 0.5 {
                let xf = x as f32;
                let yf = y as f32;
                sum_w += v;
                sum_x += xf * v;
                if yf < min_y {
                    min_y = yf;
                }
                if xf < min_x {
                    min_x = xf;
                }
                if xf > max_x {
                    max_x = xf;
                }
            }
        }
    }

    if sum_w < 80.0 {
        *zoom = *zoom * 0.92 + 1.0 * 0.08;
        *pan_x *= 0.92;
        *pan_y *= 0.92;
        return;
    }

    let cx = (sum_x / sum_w) / (AI_RES as f32);
    let head_y = (min_y / (AI_RES as f32)) + 0.22;
    let span_x = ((max_x - min_x) / (AI_RES as f32)).clamp(0.18, 0.95);
    let target_zoom = (0.62 / span_x).clamp(1.12, 1.85);
    let max_shift = 0.5 * (1.0 - 1.0 / target_zoom);
    let target_pan_x = if max_shift > 0.01 {
        ((cx - 0.5) / max_shift).clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let target_pan_y = if max_shift > 0.01 {
        ((0.46 - head_y) / max_shift).clamp(-1.0, 1.0)
    } else {
        0.0
    };

    *zoom = *zoom * 0.90 + target_zoom * 0.10;
    *pan_x = *pan_x * 0.88 + target_pan_x * 0.12;
    *pan_y = *pan_y * 0.88 + target_pan_y * 0.12;
}

pub fn parse_cube_lut(text: &str) -> Result<(u32, Vec<f32>), String> {
    let mut size: Option<u32> = None;
    let mut entries: Vec<f32> = Vec::new();
    let mut domain_min = [0.0f32; 3];
    let mut domain_max = [1.0f32; 3];

    for raw_line in text.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(head) = parts.next() else {
            continue;
        };
        if head.eq_ignore_ascii_case("TITLE") || head.eq_ignore_ascii_case("LUT_1D_SIZE") {
            continue;
        }
        if head.eq_ignore_ascii_case("LUT_3D_SIZE") {
            let n: u32 = parts
                .next()
                .and_then(|s| s.parse().ok())
                .ok_or_else(|| "Invalid LUT_3D_SIZE".to_string())?;
            if !(2..=65).contains(&n) {
                return Err(format!("Unsupported 3D LUT size {n}"));
            }
            size = Some(n);
            entries.reserve((n as usize).pow(3) * 4);
            continue;
        }
        if head.eq_ignore_ascii_case("DOMAIN_MIN") {
            if let (Some(r), Some(g), Some(b)) = (
                parts.next().and_then(|s| s.parse::<f32>().ok()),
                parts.next().and_then(|s| s.parse::<f32>().ok()),
                parts.next().and_then(|s| s.parse::<f32>().ok()),
            ) {
                domain_min = [r, g, b];
            }
            continue;
        }
        if head.eq_ignore_ascii_case("DOMAIN_MAX") {
            if let (Some(r), Some(g), Some(b)) = (
                parts.next().and_then(|s| s.parse::<f32>().ok()),
                parts.next().and_then(|s| s.parse::<f32>().ok()),
                parts.next().and_then(|s| s.parse::<f32>().ok()),
            ) {
                domain_max = [r, g, b];
            }
            continue;
        }

        if let (Ok(r), Some(g), Some(b)) = (
            head.parse::<f32>(),
            parts.next().and_then(|s| s.parse::<f32>().ok()),
            parts.next().and_then(|s| s.parse::<f32>().ok()),
        ) {
            let nr = ((r - domain_min[0]) / (domain_max[0] - domain_min[0]).max(1e-5)).clamp(0.0, 1.0);
            let ng = ((g - domain_min[1]) / (domain_max[1] - domain_min[1]).max(1e-5)).clamp(0.0, 1.0);
            let nb = ((b - domain_min[2]) / (domain_max[2] - domain_min[2]).max(1e-5)).clamp(0.0, 1.0);
            entries.push(nr);
            entries.push(ng);
            entries.push(nb);
            entries.push(1.0);
        }
    }

    let n = size.ok_or_else(|| "Missing LUT_3D_SIZE in .cube file".to_string())?;
    let expected = (n as usize).pow(3) * 4;
    if entries.len() != expected {
        return Err(format!(
            "LUT entry count mismatch: got {}, expected {}",
            entries.len() / 4,
            (n as usize).pow(3)
        ));
    }
    Ok((n, entries))
}

fn build_preset_lut(preset: &str) -> Option<(u32, Vec<f32>)> {
    if !matches!(preset, "kodak_warm" | "fuji_crisp" | "teal_orange" | "matte_film") {
        return None;
    }
    let n = 17u32;
    let mut out = Vec::with_capacity((n as usize).pow(3) * 4);
    let denom = (n - 1) as f32;
    for b_i in 0..n {
        for g_i in 0..n {
            for r_i in 0..n {
                let r0 = (r_i as f32) / denom;
                let g0 = (g_i as f32) / denom;
                let b0 = (b_i as f32) / denom;
                let lum = 0.299 * r0 + 0.587 * g0 + 0.114 * b0;
                let (mut r, mut g, mut b) = (r0, g0, b0);
                match preset {
                    "kodak_warm" => {
                        // Rich golden highlights + warm shadow rolloff
                        r = r0 * 1.05 + 0.025 * (1.0 - lum);
                        g = g0 * 1.01 + 0.012 * (1.0 - lum);
                        b = b0 * 0.90 + 0.02 * (1.0 - r0);
                        let s = |v: f32| v + 0.06 * (v * (1.0 - v) * (2.0 * v - 1.0));
                        r = s(r);
                        g = s(g);
                        b = s(b);
                    }
                    "fuji_crisp" => {
                        // Crisp clean whites + slightly cool teal greens
                        r = r0 * 0.97 + 0.02 * lum;
                        g = g0 * 1.03;
                        b = b0 * 1.05 + 0.015 * lum;
                    }
                    "teal_orange" => {
                        // Split-tone teal shadows + warm skin/highlight push
                        let hi = lum.clamp(0.0, 1.0);
                        let sh = 1.0 - hi;
                        r = r0 + 0.09 * hi - 0.06 * sh;
                        g = g0 + 0.02 * hi + 0.02 * sh;
                        b = b0 - 0.07 * hi + 0.09 * sh;
                    }
                    "matte_film" => {
                        // Lifted blacks + soft highlight shoulder
                        let lift = |v: f32| 0.055 + v * 0.89;
                        r = lift(r0) * 1.02;
                        g = lift(g0);
                        b = lift(b0) * 0.96;
                    }
                    _ => {}
                }
                out.push(r.clamp(0.0, 1.0));
                out.push(g.clamp(0.0, 1.0));
                out.push(b.clamp(0.0, 1.0));
                out.push(1.0);
            }
        }
    }
    Some((n, out))
}

fn find_bg_preset_path(preset: &str) -> Option<PathBuf> {
    let filename = match preset {
        "office" => "office.jpg",
        "living_room" => "living_room.jpg",
        "studio" => "studio.jpg",
        "minimal_loft" => "minimal_loft.jpg",
        _ => return None,
    };
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for candidate in [
                dir.join("bin").join("backgrounds").join(filename),
                dir.join("backgrounds").join(filename),
                dir.join("..").join("bin").join("backgrounds").join(filename),
                dir.join("..").join("..").join("..").join("src-cam-service").join("assets").join("backgrounds").join(filename),
                dir.join("..").join("..").join("..").join("..").join("src-cam-service").join("assets").join("backgrounds").join(filename),
            ] {
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }
    for rel in [
        format!("bin/backgrounds/{filename}"),
        format!("src-cam-service/assets/backgrounds/{filename}"),
        format!("assets/backgrounds/{filename}"),
    ] {
        let p = PathBuf::from(rel);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

unsafe fn create_rgba8_tex(
    dev: &ID3D11Device,
    w: u32,
    h: u32,
) -> Result<(ID3D11Texture2D, ID3D11ShaderResourceView, ID3D11UnorderedAccessView), String> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_UNORDERED_ACCESS.0) as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let mut tex: Option<ID3D11Texture2D> = None;
    dev.CreateTexture2D(&desc, None, Some(&mut tex))
        .map_err(|e| format!("CreateTexture2D rgba8: {e}"))?;
    let tex = tex.ok_or("rgba8 tex null")?;

    let mut srv: Option<ID3D11ShaderResourceView> = None;
    dev.CreateShaderResourceView(&tex, None, Some(&mut srv))
        .map_err(|e| format!("CreateSRV rgba8: {e}"))?;
    let srv = srv.ok_or("rgba8 srv null")?;

    let mut uav: Option<ID3D11UnorderedAccessView> = None;
    dev.CreateUnorderedAccessView(&tex, None, Some(&mut uav))
        .map_err(|e| format!("CreateUAV rgba8: {e}"))?;
    let uav = uav.ok_or("rgba8 uav null")?;

    Ok((tex, srv, uav))
}

unsafe fn compile_cs(dev: &ID3D11Device, entry: &str) -> Result<ID3D11ComputeShader, String> {
    let mut code: Option<ID3DBlob> = None;
    let mut err: Option<ID3DBlob> = None;
    let entry_cstr = std::ffi::CString::new(entry).unwrap();
    let target_cstr = std::ffi::CString::new("cs_5_0").unwrap();

    let hr = D3DCompile(
        STUDIO_HLSL.as_ptr() as *const _,
        STUDIO_HLSL.len(),
        None,
        None,
        None,
        windows::core::PCSTR(entry_cstr.as_ptr() as *const u8),
        windows::core::PCSTR(target_cstr.as_ptr() as *const u8),
        1 << 15, // optimization level 3
        0,
        &mut code,
        Some(&mut err),
    );
    if hr.is_err() {
        let msg = err
            .map(|b| {
                let s = std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize());
                String::from_utf8_lossy(s).to_string()
            })
            .unwrap_or_else(|| format!("{hr:?}"));
        return Err(format!("HLSL compile {entry} failed: {msg}"));
    }
    let blob = code.ok_or("Shader blob null")?;
    let bytecode = std::slice::from_raw_parts(
        blob.GetBufferPointer() as *const u8,
        blob.GetBufferSize(),
    );
    let mut shader: Option<ID3D11ComputeShader> = None;
    dev.CreateComputeShader(bytecode, None, Some(&mut shader))
        .map_err(|e| format!("CreateComputeShader {entry}: {e}"))?;
    shader.ok_or_else(|| format!("CreateComputeShader {entry} returned null"))
}
