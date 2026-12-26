use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{ID3DBlob, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Buffer, ID3D11ComputeShader, ID3D11Device, ID3D11DeviceContext,
    ID3D11SamplerState, ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11UnorderedAccessView,
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_SHADER_RESOURCE, D3D11_BIND_UNORDERED_ACCESS,
    D3D11_BUFFER_DESC, D3D11_BUFFER_UAV, D3D11_BUFFER_UAV_FLAG_RAW, D3D11_CPU_ACCESS_READ,
    D3D11_CPU_ACCESS_WRITE, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_FILTER_MIN_MAG_MIP_LINEAR,
    D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_MAP_WRITE_DISCARD,
    D3D11_RESOURCE_MISC_BUFFER_ALLOW_RAW_VIEWS, D3D11_SAMPLER_DESC, D3D11_SDK_VERSION,
    D3D11_SHADER_RESOURCE_VIEW_DESC, D3D11_SHADER_RESOURCE_VIEW_DESC_0, D3D11_TEX2D_SRV,
    D3D11_TEXTURE2D_DESC, D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_UAV_DIMENSION_BUFFER,
    D3D11_UNORDERED_ACCESS_VIEW_DESC, D3D11_UNORDERED_ACCESS_VIEW_DESC_0, D3D11_USAGE_DEFAULT,
    D3D11_USAGE_DYNAMIC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_R32_TYPELESS, DXGI_FORMAT_R8G8_UNORM, DXGI_FORMAT_R8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::System::SystemInformation::GetTickCount64;

use crate::av_sync::AvSyncState;
use crate::decoder_mft::nv12_to_preview_bmp_base64;
use crate::protocol::{
    CameraState, CreatorPipConfig, CreatorStudioConfig, PreviewFramePayload, VideoEffectsConfig,
    VirtualCamStatus,
};
use crate::scrcpy_stream::{run_scrcpy_decoded_stream, VideoStreamTarget};
use crate::shm_ring::{ShmRingProducer, WPStreamState};

const SCID_CREATOR_DISPLAY_PREFIX: u32 = 0x5752_0000;
const SCID_CREATOR_CAMERA_PREFIX: u32 = 0x5753_0000;

#[repr(C)]
#[derive(Clone, Copy)]
struct CreatorCBuffer {
    out_w: u32,
    out_h: u32,
    out_stride: u32,
    scr_w: u32,
    scr_h: u32,
    cam_w: u32,
    cam_h: u32,
    has_scr: u32,
    has_cam: u32,
    pip_shape: u32, // 0=circle, 1=rounded, 2=square, 3=wide
    cam_flip_h: u32,
    pad0: u32,
    pip_x: f32,
    pip_y: f32,
    pip_scale: f32,
    cam_zoom: f32,
    cam_rot_cos: f32,
    cam_rot_sin: f32,
    border_width: f32,
    shadow_strength: f32,
    border_r: f32,
    border_g: f32,
    border_b: f32,
    screen_margin: f32,
    bg_r: f32,
    bg_g: f32,
    bg_b: f32,
    screen_radius: f32,
}

const _: () = assert!(std::mem::size_of::<CreatorCBuffer>() % 16 == 0);

const CREATOR_PIP_HLSL: &str = r#"
cbuffer CreatorParams : register(b0) {
    uint out_w;
    uint out_h;
    uint out_stride;
    uint scr_w;
    uint scr_h;
    uint cam_w;
    uint cam_h;
    uint has_scr;
    uint has_cam;
    uint pip_shape;
    uint cam_flip_h;
    uint pad0;
    float pip_x;
    float pip_y;
    float pip_scale;
    float cam_zoom;
    float cam_rot_cos;
    float cam_rot_sin;
    float border_width;
    float shadow_strength;
    float border_r;
    float border_g;
    float border_b;
    float screen_margin;
    float bg_r;
    float bg_g;
    float bg_b;
    float screen_radius;
};

Texture2D<float> tex_scr_y : register(t0);
Texture2D<float2> tex_scr_uv : register(t1);
Texture2D<float> tex_cam_y : register(t2);
Texture2D<float2> tex_cam_uv : register(t3);
SamplerState samp_linear : register(s0);

RWByteAddressBuffer out_nv12 : register(u0);

float3 yuv_to_rgb(float y_raw, float2 uv_raw) {
    float y = max(0.0, (y_raw - 16.0 / 255.0) * (255.0 / 219.0));
    float cb = (uv_raw.x - 128.0 / 255.0) * (255.0 / 224.0);
    float cr = (uv_raw.y - 128.0 / 255.0) * (255.0 / 224.0);
    float r = y + 1.402 * cr;
    float g = y - 0.344136 * cb - 0.714136 * cr;
    float b = y + 1.772 * cb;
    return saturate(float3(r, g, b));
}

float sd_rounded_box(float2 p, float2 b, float r) {
    float2 q = abs(p) - b + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

float3 eval_pixel(float2 px) {
    float fw = float(out_w);
    float fh = float(out_h);
    float2 uv = px / float2(fw, fh);

    // Subtle studio vertical gradient backdrop
    float3 bg_base = float3(bg_r, bg_g, bg_b);
    float3 col = saturate(bg_base * (1.08 - 0.16 * uv.y));

    // 1. Fit Screen Mirror centered inside canvas margin with rounded corners
    if (has_scr != 0 && scr_w >= 2 && scr_h >= 2) {
        float avail_w = fw * (1.0 - 2.0 * screen_margin);
        float avail_h = fh * (1.0 - 2.0 * screen_margin);
        float scr_aspect = float(scr_w) / float(scr_h);
        float avail_aspect = avail_w / max(avail_h, 1.0);

        float draw_w = avail_w;
        float draw_h = avail_h;
        if (scr_aspect > avail_aspect) {
            draw_h = avail_w / max(scr_aspect, 0.01);
        } else {
            draw_w = avail_h * scr_aspect;
        }

        float2 scr_center = float2(fw * 0.5, fh * 0.5);
        float2 rel = px - scr_center;
        float2 half_ext = float2(draw_w * 0.5, draw_h * 0.5);
        float rad = min(screen_radius, min(half_ext.x, half_ext.y) * 0.25);
        float sd_scr = sd_rounded_box(rel, half_ext, rad);

        // Soft screen drop shadow
        if (sd_scr > 0.0 && sd_scr < 28.0) {
            float sh = exp(-sd_scr * 0.14) * 0.42;
            col *= (1.0 - sh);
        }

        float scr_alpha = 1.0 - smoothstep(-1.0, 0.75, sd_scr);
        if (scr_alpha > 0.001) {
            float2 s_uv = saturate((rel / float2(draw_w, draw_h)) + 0.5);
            float sy = tex_scr_y.SampleLevel(samp_linear, s_uv, 0.0);
            float2 suv = tex_scr_uv.SampleLevel(samp_linear, s_uv, 0.0);
            float3 scr_rgb = yuv_to_rgb(sy, suv);
            col = lerp(col, scr_rgb, scr_alpha);
        }
    }

    // 2. Camera PiP Bubble Overlay (Circle / Rounded / Square / Wide)
    float min_dim = min(fw, fh);
    float pip_w = pip_scale * min_dim;
    float hx = pip_w * 0.5;
    float hy = hx;
    if (pip_shape == 1) {
        // Rounded portrait/landscape aspect matching camera
        float ca = (cam_w >= 2 && cam_h >= 2) ? (float(cam_w) / float(cam_h)) : (4.0 / 3.0);
        hy = hx / clamp(ca, 0.55, 1.85);
    } else if (pip_shape == 3) {
        // Wide 16:9 card
        hx = pip_w * 0.58;
        hy = hx * (9.0 / 16.0);
    }

    float2 pip_center = float2(pip_x * fw, pip_y * fh);
    float2 d_px = px - pip_center;

    float sd_pip;
    if (pip_shape == 0) {
        sd_pip = length(d_px) - hx;
    } else if (pip_shape == 2) {
        sd_pip = sd_rounded_box(d_px, float2(hx, hy), min(hx, hy) * 0.08);
    } else {
        sd_pip = sd_rounded_box(d_px, float2(hx, hy), min(hx, hy) * 0.26);
    }

    // Drop shadow behind PiP bubble
    float outer_sd = sd_pip - border_width;
    if (outer_sd > 0.0 && shadow_strength > 0.005 && outer_sd < 36.0) {
        float sh = exp(-outer_sd * 0.11) * 0.62 * shadow_strength;
        col *= (1.0 - sh);
    }

    float alpha_inner = 1.0 - smoothstep(-1.0, 0.65, sd_pip);
    float alpha_outer = 1.0 - smoothstep(border_width - 1.0, border_width + 0.65, sd_pip);

    if (alpha_outer > 0.001) {
        float3 cam_rgb = float3(0.08, 0.10, 0.14);
        if (has_cam != 0 && cam_w >= 2 && cam_h >= 2) {
            // Cover crop so circle/square bubbles never stretch camera faces
            float2 norm_p = d_px / max(float2(hx * 2.0, hy * 2.0), float2(1.0, 1.0));
            if (cam_flip_h != 0) {
                norm_p.x = -norm_p.x;
            }
            // Rotate in pixel-aspect space
            float2 rot_p = float2(
                norm_p.x * cam_rot_cos - norm_p.y * cam_rot_sin,
                norm_p.x * cam_rot_sin + norm_p.y * cam_rot_cos
            );

            float box_aspect = hx / max(hy, 1.0);
            float cam_aspect = float(cam_w) / float(cam_h);
            float2 scale_cov = float2(1.0, 1.0);
            if (cam_aspect > box_aspect) {
                scale_cov.x = box_aspect / cam_aspect;
            } else {
                scale_cov.y = cam_aspect / box_aspect;
            }

            float2 c_uv = saturate((rot_p * scale_cov) / max(cam_zoom, 1.0) + 0.5);
            float cy = tex_cam_y.SampleLevel(samp_linear, c_uv, 0.0);
            float2 cuv = tex_cam_uv.SampleLevel(samp_linear, c_uv, 0.0);
            cam_rgb = yuv_to_rgb(cy, cuv);
        }

        float3 border_rgb = float3(border_r, border_g, border_b);
        float3 pip_rgb = lerp(border_rgb, cam_rgb, alpha_inner);
        col = lerp(col, pip_rgb, alpha_outer);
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
void cs_creator_pip(uint3 dtid : SV_DispatchThreadID) {
    uint x0 = dtid.x * 4;
    uint y0 = dtid.y * 2;
    if (x0 >= out_w || y0 >= out_h) return;

    float3 p00 = eval_pixel(float2(x0, y0));
    float3 p10 = eval_pixel(float2(x0 + 1, y0));
    float3 p20 = eval_pixel(float2(x0 + 2, y0));
    float3 p30 = eval_pixel(float2(x0 + 3, y0));

    float3 p01 = eval_pixel(float2(x0, y0 + 1));
    float3 p11 = eval_pixel(float2(x0 + 1, y0 + 1));
    float3 p21 = eval_pixel(float2(x0 + 2, y0 + 1));
    float3 p31 = eval_pixel(float2(x0 + 3, y0 + 1));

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

struct Nv12PlaneTextures {
    w: u32,
    h: u32,
    tex_y: ID3D11Texture2D,
    srv_y: ID3D11ShaderResourceView,
    tex_uv: ID3D11Texture2D,
    srv_uv: ID3D11ShaderResourceView,
}

impl Nv12PlaneTextures {
    unsafe fn create(dev: &ID3D11Device, w: u32, h: u32) -> Result<Self, String> {
        let y_desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            ..Default::default()
        };
        let mut tex_y: Option<ID3D11Texture2D> = None;
        dev.CreateTexture2D(&y_desc, None, Some(&mut tex_y))
            .map_err(|e| format!("CreateTexture2D Y: {e}"))?;
        let tex_y = tex_y.ok_or("tex_y null")?;

        let uv_desc = D3D11_TEXTURE2D_DESC {
            Width: (w / 2).max(1),
            Height: (h / 2).max(1),
            Format: DXGI_FORMAT_R8G8_UNORM,
            ..y_desc
        };
        let mut tex_uv: Option<ID3D11Texture2D> = None;
        dev.CreateTexture2D(&uv_desc, None, Some(&mut tex_uv))
            .map_err(|e| format!("CreateTexture2D UV: {e}"))?;
        let tex_uv = tex_uv.ok_or("tex_uv null")?;

        let mut srv_y: Option<ID3D11ShaderResourceView> = None;
        let y_srv_desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R8_UNORM,
            ViewDimension: windows::Win32::Graphics::Direct3D::D3D11_SRV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_SRV {
                    MostDetailedMip: 0,
                    MipLevels: 1,
                },
            },
        };
        dev.CreateShaderResourceView(&tex_y, Some(&y_srv_desc), Some(&mut srv_y))
            .map_err(|e| format!("CreateSRV Y: {e}"))?;

        let mut srv_uv: Option<ID3D11ShaderResourceView> = None;
        let uv_srv_desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R8G8_UNORM,
            ..y_srv_desc
        };
        dev.CreateShaderResourceView(&tex_uv, Some(&uv_srv_desc), Some(&mut srv_uv))
            .map_err(|e| format!("CreateSRV UV: {e}"))?;

        Ok(Self {
            w,
            h,
            tex_y,
            srv_y: srv_y.ok_or("srv_y null")?,
            tex_uv,
            srv_uv: srv_uv.ok_or("srv_uv null")?,
        })
    }

    unsafe fn upload_nv12(&self, ctx: &ID3D11DeviceContext, nv12: &[u8]) {
        let y_bytes = (self.w as usize) * (self.h as usize);
        if nv12.len() < y_bytes + y_bytes / 2 {
            return;
        }
        ctx.UpdateSubresource(&self.tex_y, 0, None, nv12.as_ptr() as *const _, self.w, 0);
        ctx.UpdateSubresource(
            &self.tex_uv,
            0,
            None,
            nv12[y_bytes..].as_ptr() as *const _,
            self.w,
            0,
        );
    }
}

pub struct CreatorD3dCompositor {
    dev: ID3D11Device,
    ctx: ID3D11DeviceContext,
    cs_pip: ID3D11ComputeShader,
    cbuffer: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    dummy_tex: Nv12PlaneTextures,
    scr_tex: Option<Nv12PlaneTextures>,
    cam_tex: Option<Nv12PlaneTextures>,
    out_w: u32,
    out_h: u32,
    out_buf: Option<ID3D11Buffer>,
    out_uav: Option<ID3D11UnorderedAccessView>,
    staging_buf: Option<ID3D11Buffer>,
    last_scr_seq: u64,
    last_cam_seq: u64,
}

impl CreatorD3dCompositor {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let mut dev: Option<ID3D11Device> = None;
            let mut ctx: Option<ID3D11DeviceContext> = None;
            let levels = [D3D_FEATURE_LEVEL_11_0];
            if let Some((opt_dev, opt_ctx)) = crate::gpu_profile::create_optimized_hardware_device() {
                dev = Some(opt_dev);
                ctx = Some(opt_ctx);
            } else {
                let _ = D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_HARDWARE,
                    None,
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&mut dev),
                    None,
                    Some(&mut ctx),
                );
            }
            if dev.is_none() {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    None,
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&mut dev),
                    None,
                    Some(&mut ctx),
                )
                .map_err(|e| format!("D3D11CreateDevice(WARP) failed: {e}"))?;
            }
            let dev = dev.ok_or("D3D11Device null")?;
            let ctx = ctx.ok_or("D3D11DeviceContext null")?;

            let mut blob: Option<ID3DBlob> = None;
            let mut err_blob: Option<ID3DBlob> = None;
            let src_bytes = CREATOR_PIP_HLSL.as_bytes();
            let comp = D3DCompile(
                src_bytes.as_ptr() as *const _,
                src_bytes.len(),
                None,
                None,
                None,
                windows::core::PCSTR(b"cs_creator_pip\0".as_ptr()),
                windows::core::PCSTR(b"cs_5_0\0".as_ptr()),
                0,
                0,
                &mut blob,
                Some(&mut err_blob),
            );
            if let Err(e) = comp {
                let msg = err_blob
                    .as_ref()
                    .map(|b| {
                        std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize())
                    })
                    .map(|s| String::from_utf8_lossy(s).to_string())
                    .unwrap_or_default();
                return Err(format!("Creator HLSL compile failed: {e} {msg}"));
            }
            let blob = blob.ok_or("Compiled shader blob null")?;
            let shader_bytes = std::slice::from_raw_parts(
                blob.GetBufferPointer() as *const u8,
                blob.GetBufferSize(),
            );
            let mut cs_pip: Option<ID3D11ComputeShader> = None;
            dev.CreateComputeShader(shader_bytes, None, Some(&mut cs_pip))
                .map_err(|e| format!("CreateComputeShader failed: {e}"))?;
            let cs_pip = cs_pip.ok_or("cs_pip null")?;

            let cb_desc = D3D11_BUFFER_DESC {
                ByteWidth: std::mem::size_of::<CreatorCBuffer>() as u32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                MiscFlags: 0,
                StructureByteStride: 0,
            };
            let mut cbuffer: Option<ID3D11Buffer> = None;
            dev.CreateBuffer(&cb_desc, None, Some(&mut cbuffer))
                .map_err(|e| format!("CreateBuffer cbuffer: {e}"))?;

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

            let dummy_tex = Nv12PlaneTextures::create(&dev, 4, 4)?;
            Ok(Self {
                dev,
                ctx,
                cs_pip,
                cbuffer: cbuffer.ok_or("cbuffer null")?,
                sampler: sampler.ok_or("sampler null")?,
                dummy_tex,
                scr_tex: None,
                cam_tex: None,
                out_w: 0,
                out_h: 0,
                out_buf: None,
                out_uav: None,
                staging_buf: None,
                last_scr_seq: 0,
                last_cam_seq: 0,
            })
        }
    }

    unsafe fn ensure_output_buffers(&mut self, w: u32, h: u32) -> Result<(), String> {
        if self.out_w == w && self.out_h == h && self.out_buf.is_some() {
            return Ok(());
        }
        let total_bytes = ((w as usize) * (h as usize) * 3 / 2) as u32;
        let out_desc = D3D11_BUFFER_DESC {
            ByteWidth: total_bytes,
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

        let uav_desc = D3D11_UNORDERED_ACCESS_VIEW_DESC {
            Format: DXGI_FORMAT_R32_TYPELESS,
            ViewDimension: D3D11_UAV_DIMENSION_BUFFER,
            Anonymous: D3D11_UNORDERED_ACCESS_VIEW_DESC_0 {
                Buffer: D3D11_BUFFER_UAV {
                    FirstElement: 0,
                    NumElements: total_bytes / 4,
                    Flags: D3D11_BUFFER_UAV_FLAG_RAW.0 as u32,
                },
            },
        };
        let mut out_uav: Option<ID3D11UnorderedAccessView> = None;
        self.dev
            .CreateUnorderedAccessView(&out_buf, Some(&uav_desc), Some(&mut out_uav))
            .map_err(|e| format!("CreateUAV out_nv12: {e}"))?;

        let staging_desc = D3D11_BUFFER_DESC {
            ByteWidth: total_bytes,
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
            StructureByteStride: 0,
        };
        let mut staging_buf: Option<ID3D11Buffer> = None;
        self.dev
            .CreateBuffer(&staging_desc, None, Some(&mut staging_buf))
            .map_err(|e| format!("CreateBuffer staging: {e}"))?;

        self.out_w = w;
        self.out_h = h;
        self.out_buf = Some(out_buf);
        self.out_uav = out_uav;
        self.staging_buf = staging_buf;
        Ok(())
    }

    pub fn compose_nv12(
        &mut self,
        out_w: u32,
        out_h: u32,
        pip: &CreatorPipConfig,
        screen_frame: Option<(u64, u32, u32, &[u8])>,
        cam_frame: Option<(u64, u32, u32, &[u8])>,
        dst_nv12: &mut [u8],
    ) -> Result<(), String> {
        let out_w = (out_w & !3).max(64);
        let out_h = (out_h & !1).max(64);
        let needed = (out_w as usize) * (out_h as usize) * 3 / 2;
        if dst_nv12.len() < needed {
            return Err("Destination NV12 slice too small".to_string());
        }

        unsafe {
            self.ensure_output_buffers(out_w, out_h)?;

            let mut scr_w = 0u32;
            let mut scr_h = 0u32;
            let has_scr = if let Some((seq, w, h, data)) = screen_frame {
                scr_w = w;
                scr_h = h;
                if self.scr_tex.as_ref().map_or(true, |t| t.w != w || t.h != h) {
                    self.scr_tex = Some(Nv12PlaneTextures::create(&self.dev, w, h)?);
                    self.last_scr_seq = 0;
                }
                if seq != self.last_scr_seq {
                    if let Some(ref tex) = self.scr_tex {
                        tex.upload_nv12(&self.ctx, data);
                    }
                    self.last_scr_seq = seq;
                }
                1u32
            } else {
                0u32
            };

            let mut cam_w = 0u32;
            let mut cam_h = 0u32;
            let has_cam = if let Some((seq, w, h, data)) = cam_frame {
                cam_w = w;
                cam_h = h;
                if self.cam_tex.as_ref().map_or(true, |t| t.w != w || t.h != h) {
                    self.cam_tex = Some(Nv12PlaneTextures::create(&self.dev, w, h)?);
                    self.last_cam_seq = 0;
                }
                if seq != self.last_cam_seq {
                    if let Some(ref tex) = self.cam_tex {
                        tex.upload_nv12(&self.ctx, data);
                    }
                    self.last_cam_seq = seq;
                }
                1u32
            } else {
                0u32
            };

            let (br, bg, bb) = parse_hex_rgb(&pip.border_color, (0.0, 0.706, 0.847));
            let (bgr, bgg, bgb) = parse_hex_rgb(&pip.bg_color, (0.043, 0.055, 0.078));
            let rot_rad = pip.cam_rotation_deg.to_radians();
            let shape_id = match pip.shape.as_str() {
                "rounded" => 1u32,
                "square" => 2u32,
                "wide" => 3u32,
                _ => 0u32,
            };

            let cb = CreatorCBuffer {
                out_w,
                out_h,
                out_stride: out_w,
                scr_w,
                scr_h,
                cam_w,
                cam_h,
                has_scr,
                has_cam,
                pip_shape: shape_id,
                cam_flip_h: if pip.cam_flip_h { 1 } else { 0 },
                pad0: 0,
                pip_x: pip.pos_x,
                pip_y: pip.pos_y,
                pip_scale: pip.scale,
                cam_zoom: pip.cam_zoom,
                cam_rot_cos: rot_rad.cos(),
                cam_rot_sin: rot_rad.sin(),
                border_width: pip.border_width,
                shadow_strength: pip.shadow_strength,
                border_r: br,
                border_g: bg,
                border_b: bb,
                screen_margin: pip.screen_margin,
                bg_r: bgr,
                bg_g: bgg,
                bg_b: bgb,
                screen_radius: pip.screen_radius,
            };

            let mut mapped_cb = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx
                .Map(&self.cbuffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped_cb))
                .map_err(|e| format!("Map cbuffer: {e}"))?;
            std::ptr::copy_nonoverlapping(&cb, mapped_cb.pData as *mut CreatorCBuffer, 1);
            self.ctx.Unmap(&self.cbuffer, 0);

            let scr_planes = self.scr_tex.as_ref().unwrap_or(&self.dummy_tex);
            let cam_planes = self.cam_tex.as_ref().unwrap_or(&self.dummy_tex);
            let srvs = [
                Some(scr_planes.srv_y.clone()),
                Some(scr_planes.srv_uv.clone()),
                Some(cam_planes.srv_y.clone()),
                Some(cam_planes.srv_uv.clone()),
            ];
            let uavs = [self.out_uav.clone()];
            let cbs = [Some(self.cbuffer.clone())];
            let samps = [Some(self.sampler.clone())];

            self.ctx.CSSetShader(&self.cs_pip, None);
            self.ctx.CSSetConstantBuffers(0, Some(&cbs));
            self.ctx.CSSetSamplers(0, Some(&samps));
            self.ctx.CSSetShaderResources(0, Some(&srvs));
            self.ctx.CSSetUnorderedAccessViews(0, 1, Some(uavs.as_ptr()), None);

            let gx = ((out_w / 4) + 15) / 16;
            let gy = ((out_h / 2) + 15) / 16;
            self.ctx.Dispatch(gx, gy, 1);

            let null_uavs = [None];
            let null_srvs = [None, None, None, None];
            self.ctx.CSSetUnorderedAccessViews(0, 1, Some(null_uavs.as_ptr()), None);
            self.ctx.CSSetShaderResources(0, Some(&null_srvs));

            let out_buf = self.out_buf.as_ref().unwrap();
            let staging = self.staging_buf.as_ref().unwrap();
            self.ctx.CopyResource(staging, out_buf);

            let mut mapped_out = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx
                .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped_out))
                .map_err(|e| format!("Map staging: {e}"))?;
            std::ptr::copy_nonoverlapping(mapped_out.pData as *const u8, dst_nv12.as_mut_ptr(), needed);
            self.ctx.Unmap(staging, 0);
        }

        Ok(())
    }
}

fn parse_hex_rgb(hex: &str, fallback: (f32, f32, f32)) -> (f32, f32, f32) {
    let s = hex.trim().trim_start_matches('#');
    if s.len() != 6 {
        return fallback;
    }
    let Ok(r) = u8::from_str_radix(&s[0..2], 16) else {
        return fallback;
    };
    let Ok(g) = u8::from_str_radix(&s[2..4], 16) else {
        return fallback;
    };
    let Ok(b) = u8::from_str_radix(&s[4..6], 16) else {
        return fallback;
    };
    (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

#[derive(Default)]
struct MailboxFrame {
    seq: u64,
    width: u32,
    height: u32,
    data: Vec<u8>,
}

/// Zero-copy two-buffer ping-pong mailbox between decoder threads and the compositor loop.
/// Eliminates all full-frame `memcpy` & heap reallocations while waking the compositor via Condvar.
struct FrameMailbox {
    latest: Option<MailboxFrame>,
    spare: Option<Vec<u8>>,
}

impl FrameMailbox {
    fn new(cap_bytes: usize) -> Self {
        Self {
            latest: None,
            spare: Some(Vec::with_capacity(cap_bytes)),
        }
    }

    fn take_spare(&mut self, needed: usize) -> Vec<u8> {
        let mut buf = self.spare.take().unwrap_or_else(|| Vec::with_capacity(needed));
        if buf.len() < needed {
            buf.resize(needed, 0);
        }
        buf
    }

    fn publish(&mut self, seq: u64, width: u32, height: u32, buf: Vec<u8>) {
        if let Some(old) = self.latest.replace(MailboxFrame {
            seq,
            width,
            height,
            data: buf,
        }) {
            // Return dropped frame buffer to spare if compositor hasn't consumed it yet.
            self.spare = Some(old.data);
        }
    }

    fn swap_into(&mut self, local: &mut Option<MailboxFrame>) -> bool {
        let Some(fresh) = self.latest.take() else {
            return false;
        };
        if let Some(prev) = local.replace(fresh) {
            self.spare = Some(prev.data);
        }
        true
    }
}

pub fn run_creator_studio_session(
    config: &CreatorStudioConfig,
    pip: &Arc<Mutex<CreatorPipConfig>>,
    effects: &Arc<Mutex<VideoEffectsConfig>>,
    av_sync: &Arc<Mutex<AvSyncState>>,
    stop_flag: &AtomicBool,
    shutdown_flag: &AtomicBool,
    shm: &Arc<Mutex<ShmRingProducer>>,
    status: &Arc<Mutex<VirtualCamStatus>>,
    preview_slot: &Arc<Mutex<Option<PreviewFramePayload>>>,
    preview_last_req_ms: &AtomicU64,
) -> Result<(), String> {
    let mut compositor = CreatorD3dCompositor::new()?;
    let scr_box = Arc::new(Mutex::new(FrameMailbox::new(1920 * 1080 * 3 / 2)));
    let cam_box = Arc::new(Mutex::new(FrameMailbox::new(1280 * 720 * 3 / 2)));
    let wake = Arc::new((Mutex::new(0u64), Condvar::new()));
    let scr_err: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));

    let scr_target = VideoStreamTarget::Display {
        serial: config.serial.clone(),
        max_size: config.screen_max_size,
        fps: config.screen_fps,
        bitrate_mbps: config.screen_bitrate_mbps,
        orientation: config.screen_orientation.clone(),
        codec: "auto".to_string(),
        scid_prefix: SCID_CREATOR_DISPLAY_PREFIX,
    };

    let cam_target = VideoStreamTarget::Camera {
        serial: config.serial.clone(),
        facing: config.camera_facing.clone(),
        camera_id: config.camera_id.clone(),
        width: config.camera_width,
        height: config.camera_height,
        fps: config.camera_fps,
        bitrate_mbps: config.screen_bitrate_mbps.min(16),
        orientation: "Normal".to_string(),
        codec: "auto".to_string(),
        scid_prefix: SCID_CREATOR_CAMERA_PREFIX,
    };

    let scr_box_t = Arc::clone(&scr_box);
    let wake_t1 = Arc::clone(&wake);
    let scr_err_t = Arc::clone(&scr_err);
    let stop_t1 = Arc::new(AtomicBool::new(false));
    let stop_t1_clone = Arc::clone(&stop_t1);
    let scr_handle = std::thread::spawn(move || {
        while !stop_t1_clone.load(Ordering::Acquire) {
            let mut seq = 0u64;
            let res = run_scrcpy_decoded_stream(
                &scr_target,
                None,
                &stop_t1_clone,
                |_w, _h, _dev, _ai| {},
                |fw, fh, _pts, write_fn| {
                    let needed = (fw as usize) * (fh as usize) * 3 / 2;
                    let mut buf = scr_box_t.lock().unwrap().take_spare(needed);
                    write_fn(&mut buf[..needed])?;
                    seq += 1;
                    scr_box_t.lock().unwrap().publish(seq, fw, fh, buf);
                    let (ref mtx, ref cv) = *wake_t1;
                    let mut gen = mtx.lock().unwrap();
                    *gen = gen.wrapping_add(1);
                    cv.notify_one();
                    Ok(())
                },
            );
            if stop_t1_clone.load(Ordering::Acquire) {
                break;
            }
            if let Err(e) = res {
                *scr_err_t.lock().unwrap() = Some(e);
            }
            std::thread::sleep(Duration::from_millis(600));
        }
    });

    let cam_box_t = Arc::clone(&cam_box);
    let wake_t2 = Arc::clone(&wake);
    let cam_fx_opt = if config.apply_cam_studio_fx {
        Some(Arc::clone(effects))
    } else {
        None
    };
    let stop_t2 = Arc::new(AtomicBool::new(false));
    let stop_t2_clone = Arc::clone(&stop_t2);
    let cam_handle = std::thread::spawn(move || {
        while !stop_t2_clone.load(Ordering::Acquire) {
            let mut seq = 0u64;
            let _ = run_scrcpy_decoded_stream(
                &cam_target,
                cam_fx_opt.as_ref(),
                &stop_t2_clone,
                |_w, _h, _dev, _ai| {},
                |fw, fh, _pts, write_fn| {
                    let needed = (fw as usize) * (fh as usize) * 3 / 2;
                    let mut buf = cam_box_t.lock().unwrap().take_spare(needed);
                    write_fn(&mut buf[..needed])?;
                    seq += 1;
                    cam_box_t.lock().unwrap().publish(seq, fw, fh, buf);
                    let (ref mtx, ref cv) = *wake_t2;
                    let mut gen = mtx.lock().unwrap();
                    *gen = gen.wrapping_add(1);
                    cv.notify_one();
                    Ok(())
                },
            );
            if stop_t2_clone.load(Ordering::Acquire) {
                break;
            }
            std::thread::sleep(Duration::from_millis(800));
        }
    });

    {
        let mut st = status.lock().unwrap();
        st.state = CameraState::Streaming;
        st.streaming = true;
        st.creator_mode = true;
        st.width = config.output_width;
        st.height = config.output_height;
        st.fps = config.output_fps;
        st.frames_decoded = 0;
        st.frames_dropped = 0;
        st.last_error = None;
    }

    let frame_interval = Duration::from_micros((1_000_000 / config.output_fps.max(15)) as u64);
    let epoch = Instant::now();
    let mut frames_out = 0u64;
    let mut preview_seq = 0u64;
    let mut last_preview_gen_ms = 0u64;
    let mut scr_local: Option<MailboxFrame> = None;
    let mut cam_local: Option<MailboxFrame> = None;
    let mut cached_pip = pip.lock().unwrap().clone();
    let mut last_wake_gen = 0u64;

    while !stop_flag.load(Ordering::Acquire) && !shutdown_flag.load(Ordering::Acquire) {
        let tick_start = Instant::now();
        scr_box.lock().unwrap().swap_into(&mut scr_local);
        cam_box.lock().unwrap().swap_into(&mut cam_local);

        if let Ok(guard) = pip.try_lock() {
            if *guard != cached_pip {
                cached_pip = guard.clone();
            }
        }
        let pts_100ns = (epoch.elapsed().as_nanos() / 100) as u64;
        let scr_ref = scr_local.as_ref().map(|f| {
            let n = (f.width as usize) * (f.height as usize) * 3 / 2;
            (f.seq, f.width, f.height, &f.data[..n.min(f.data.len())])
        });
        let cam_ref = cam_local.as_ref().map(|f| {
            let n = (f.width as usize) * (f.height as usize) * 3 / 2;
            (f.seq, f.width, f.height, &f.data[..n.min(f.data.len())])
        });

        let last_req = preview_last_req_ms.load(Ordering::Relaxed);
        let now_ms = unsafe { GetTickCount64() };
        let preview_active = last_req != 0
            && now_ms.saturating_sub(last_req) <= 2000
            && now_ms.saturating_sub(last_preview_gen_ms) >= 50;

        let out_w = config.output_width;
        let out_h = config.output_height;
        let mut comp_err: Option<String> = None;
        let write_res = {
            let mut guard = shm.lock().unwrap();
            guard.write_nv12_with(out_w, out_h, pts_100ns, |dst| {
                compositor.compose_nv12(out_w, out_h, &cached_pip, scr_ref, cam_ref, dst)?;
                if preview_active {
                    if let Some((bw, bh, b64)) = nv12_to_preview_bmp_base64(dst, out_w, out_h) {
                        last_preview_gen_ms = now_ms;
                        preview_seq += 1;
                        *preview_slot.lock().unwrap() = Some(PreviewFramePayload {
                            width: bw,
                            height: bh,
                            format: "bmp".to_string(),
                            seq: preview_seq,
                            data_base64: b64,
                        });
                    }
                }
                Ok(())
            })
        };

        if let Err(e) = write_res {
            comp_err = Some(e);
        } else {
            frames_out += 1;
            let proc_ms = tick_start.elapsed().as_secs_f32() * 1000.0;
            av_sync
                .lock()
                .unwrap()
                .record_video_frame(pts_100ns / 10, proc_ms, config.output_fps);
        }

        if let Some(err) = comp_err.or_else(|| scr_err.lock().unwrap().take()) {
            status.lock().unwrap().last_error = Some(err);
        } else if frames_out % 15 == 1 {
            status.lock().unwrap().frames_decoded = frames_out;
        }

        // Event-driven wake: wake immediately when a new frame is published or at frame_interval max
        let elapsed = tick_start.elapsed();
        if elapsed < frame_interval {
            let (ref mtx, ref cv) = *wake;
            let gen = mtx.lock().unwrap();
            if *gen == last_wake_gen {
                let (guard, _) = cv.wait_timeout(gen, frame_interval - elapsed).unwrap();
                last_wake_gen = *guard;
            } else {
                last_wake_gen = *gen;
            }
        }
    }

    stop_t1.store(true, Ordering::Release);
    stop_t2.store(true, Ordering::Release);
    {
        let (_, ref cv) = *wake;
        cv.notify_all();
    }
    let _ = scr_handle.join();
    let _ = cam_handle.join();

    av_sync
        .lock()
        .unwrap()
        .set_video_streaming(false, config.output_fps);
    shm.lock().unwrap().update_state(
        WPStreamState::Idle,
        config.output_width,
        config.output_height,
        config.output_fps,
    );
    status.lock().unwrap().creator_mode = false;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_creator_pip_shader_and_compositing() {
        let mut comp = CreatorD3dCompositor::new().expect("CreatorD3dCompositor should initialize");
        let w = 640u32;
        let h = 360u32;
        let scr_w = 320u32;
        let scr_h = 640u32;
        let cam_w = 320u32;
        let cam_h = 240u32;

        let mut scr = vec![200u8; (scr_w * scr_h * 3 / 2) as usize];
        scr[(scr_w * scr_h) as usize..].fill(128);
        let mut cam = vec![90u8; (cam_w * cam_h * 3 / 2) as usize];
        cam[(cam_w * cam_h) as usize..].fill(190);

        let mut out = vec![0u8; (w * h * 3 / 2) as usize];
        let pip = CreatorPipConfig::default();
        comp.compose_nv12(
            w,
            h,
            &pip,
            Some((1, scr_w, scr_h, &scr)),
            Some((1, cam_w, cam_h, &cam)),
            &mut out,
        )
        .expect("compose_nv12 should succeed");

        // Center pixel lands on bright phone screen (Y ~ 200)
        let center_y = out[((h / 2) * w + (w / 2)) as usize];
        assert!(center_y > 160, "expected bright screen at center, got {center_y}");
    }
}
