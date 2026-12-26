use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::net::TcpStream;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nnnoiseless::DenoiseState;
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioClient, IAudioRenderClient, IMMDevice, IMMDeviceEnumerator,
    MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, DEVICE_STATE_ACTIVE, WAVEFORMATEX,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;

use crate::adb::{
    find_binary, pick_ephemeral_port, push_scrcpy_server, remove_adb_forward, setup_adb_forward,
};
use crate::av_sync::AvSyncState;
use crate::protocol::{AudioOutputDevice, PhoneMicConfig, PhoneMicStatus};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const SCRCPY_AUDIO_RAW_ID_NUL: u32 = 0x0072_6177; // "\0raw" sent by scrcpy AudioCodec.RAW
const SCRCPY_AUDIO_RAW_ID_TRAILING_NUL: u32 = 0x7261_7700; // "raw\0"
const SCRCPY_AUDIO_RAW_ID_SPACE: u32 = 0x7261_7720; // "raw "
const FRAME_SAMPLES: usize = DenoiseState::FRAME_SIZE; // 480 samples = 10ms @ 48kHz

pub fn is_scrcpy_raw_codec_id(codec_id: u32) -> bool {
    matches!(
        codec_id,
        SCRCPY_AUDIO_RAW_ID_NUL | SCRCPY_AUDIO_RAW_ID_TRAILING_NUL | SCRCPY_AUDIO_RAW_ID_SPACE
    )
}
const WAVE_FORMAT_PCM_TAG: u16 = 1;
const WAVE_FORMAT_IEEE_FLOAT_TAG: u16 = 3;

const PKEY_DEVICE_FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: windows::core::GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};

fn is_virtual_cable_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains("cable input")
        || lower.contains("vb-audio")
        || lower.contains("voicemeeter")
        || lower.contains("virtual audio")
        || lower.contains("virtual mic")
}

unsafe fn get_device_friendly_name(dev: &IMMDevice) -> String {
    if let Ok(store) = dev.OpenPropertyStore(STGM_READ) {
        if let Ok(prop) = store.GetValue(&PKEY_DEVICE_FRIENDLY_NAME) {
            let s = prop.to_string();
            if !s.is_empty() {
                return s;
            }
        }
    }
    "Audio Output".to_string()
}

unsafe fn get_device_id(dev: &IMMDevice) -> Option<String> {
    let pw = dev.GetId().ok()?;
    let mut len = 0usize;
    while *pw.0.add(len) != 0 {
        len += 1;
    }
    let slice = std::slice::from_raw_parts(pw.0, len);
    let out = String::from_utf16_lossy(slice);
    CoTaskMemFree(Some(pw.0 as *const _));
    Some(out)
}

pub fn list_audio_outputs() -> Vec<AudioOutputDevice> {
    unsafe {
        let did_init = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let res = list_audio_outputs_inner();
        if did_init {
            CoUninitialize();
        }
        res
    }
}

unsafe fn list_audio_outputs_inner() -> Vec<AudioOutputDevice> {
    let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
    else {
        return Vec::new();
    };

    let default_id = enumerator
        .GetDefaultAudioEndpoint(eRender, eConsole)
        .ok()
        .and_then(|d| get_device_id(&d));

    let Ok(coll) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
        return Vec::new();
    };
    let count = coll.GetCount().unwrap_or(0);
    let mut list = Vec::with_capacity(count as usize);

    for i in 0..count {
        let Ok(dev) = coll.Item(i) else {
            continue;
        };
        let Some(id) = get_device_id(&dev) else {
            continue;
        };
        let name = get_device_friendly_name(&dev);
        let is_virtual_cable = is_virtual_cable_name(&name);
        let is_default = default_id.as_deref() == Some(id.as_str());
        list.push(AudioOutputDevice {
            id,
            name,
            is_virtual_cable,
            is_default,
        });
    }

    // Put Virtual Cable devices first, then default device, then alphabetical
    list.sort_by(|a, b| {
        b.is_virtual_cable
            .cmp(&a.is_virtual_cable)
            .then_with(|| b.is_default.cmp(&a.is_default))
            .then_with(|| a.name.cmp(&b.name))
    });
    list
}

struct WasapiSink {
    client: IAudioClient,
    render: IAudioRenderClient,
    buffer_frames: u32,
    device_name: String,
    is_virtual_cable: bool,
}

impl WasapiSink {
    unsafe fn open(preferred_id: Option<&str>) -> Result<Option<Self>, String> {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("MMDeviceEnumerator failed: {e}"))?;

        let selected_dev = if let Some(id) = preferred_id.filter(|s| !s.is_empty()) {
            let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
            enumerator
                .GetDevice(PCWSTR(wide.as_ptr()))
                .ok()
        } else {
            None
        };

        let dev = if let Some(d) = selected_dev {
            d
        } else {
            // In Auto mode only route audio automatically to a Virtual Audio Cable so
            // PC speakers never produce accidental acoustic feedback / echo loops.
            let outputs = list_audio_outputs_inner();
            if let Some(vc) = outputs.iter().find(|o| o.is_virtual_cable) {
                let wide: Vec<u16> = vc.id.encode_utf16().chain(std::iter::once(0)).collect();
                enumerator
                    .GetDevice(PCWSTR(wide.as_ptr()))
                    .map_err(|e| format!("Open virtual cable failed: {e}"))?
            } else {
                return Ok(None);
            }
        };

        let device_name = get_device_friendly_name(&dev);
        let is_virtual_cable = is_virtual_cable_name(&device_name);
        let client: IAudioClient = dev
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("IAudioClient Activate failed: {e}"))?;

        let wfx = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_IEEE_FLOAT_TAG,
            nChannels: 2,
            nSamplesPerSec: 48_000,
            nAvgBytesPerSec: 48_000 * 2 * 4,
            nBlockAlign: 8,
            wBitsPerSample: 32,
            cbSize: 0,
        };

        let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        // 150 ms shared device ring buffer prevents burst overflows / dropped packets on Wi-Fi ADB
        client
            .Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 1_500_000, 0, &wfx, None)
            .map_err(|e| format!("IAudioClient Initialize(48k f32) failed: {e}"))?;

        let buffer_frames = client
            .GetBufferSize()
            .map_err(|e| format!("GetBufferSize: {e}"))?;
        let render: IAudioRenderClient = client
            .GetService()
            .map_err(|e| format!("GetService IAudioRenderClient: {e}"))?;
        client
            .Start()
            .map_err(|e| format!("IAudioClient Start: {e}"))?;

        Ok(Some(Self {
            client,
            render,
            buffer_frames,
            device_name,
            is_virtual_cable,
        }))
    }

    unsafe fn queued_ms(&self) -> f32 {
        match self.client.GetCurrentPadding() {
            Ok(padding) => (padding as f32) / 48.0,
            Err(_) => 20.0,
        }
    }

    /// Writes every stereo sample without dropping packets; waits briefly if the
    /// 150ms WASAPI buffer is nearly full due to bursty Wi-Fi packet arrival.
    unsafe fn write_all_stereo_frames(
        &self,
        interleaved: &[f32],
        stop_flag: &AtomicBool,
        shutdown_flag: &AtomicBool,
    ) -> Result<(), String> {
        let mut frame_offset = 0usize;
        let total_frames = interleaved.len() / 2;
        while frame_offset < total_frames {
            if stop_flag.load(Ordering::Acquire) || shutdown_flag.load(Ordering::Acquire) {
                return Ok(());
            }
            let padding = self
                .client
                .GetCurrentPadding()
                .map_err(|e| format!("GetCurrentPadding: {e}"))?;
            let avail = self.buffer_frames.saturating_sub(padding) as usize;
            if avail == 0 {
                std::thread::sleep(Duration::from_millis(4));
                continue;
            }
            let to_write = (total_frames - frame_offset).min(avail);
            let ptr = self
                .render
                .GetBuffer(to_write as u32)
                .map_err(|e| format!("GetBuffer: {e}"))?;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(
                    interleaved[frame_offset * 2..].as_ptr(),
                    ptr as *mut f32,
                    to_write * 2,
                );
            }
            self.render
                .ReleaseBuffer(to_write as u32, 0)
                .map_err(|e| format!("ReleaseBuffer: {e}"))?;
            frame_offset += to_write;
        }
        Ok(())
    }
}

impl Drop for WasapiSink {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

#[derive(Clone, Copy)]
struct BiquadFilter {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl BiquadFilter {
    fn highpass(freq_hz: f32, sample_rate: f32) -> Self {
        let w0 = 2.0 * std::f32::consts::PI * (freq_hz / sample_rate);
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / std::f32::consts::SQRT_2;
        let a0 = 1.0 + alpha;
        Self {
            b0: ((1.0 + cos_w0) * 0.5) / a0,
            b1: -(1.0 + cos_w0) / a0,
            b2: ((1.0 + cos_w0) * 0.5) / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn peaking(freq_hz: f32, sample_rate: f32, gain_db: f32, q: f32) -> Self {
        let a = 10.0f32.powf(gain_db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * (freq_hz / sample_rate);
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha / a;
        Self {
            b0: (1.0 + alpha * a) / a0,
            b1: (-2.0 * cos_w0) / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha / a) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

pub struct VoiceDsp {
    denoiser: Box<DenoiseState<'static>>,
    dc_offset: f32,
    hpf: BiquadFilter,
    warmth_eq: BiquadFilter,
    presence_eq: BiquadFilter,
    pre_agc_gain: f32,
    gate_env: f32,
    gate_hold_frames: u32,
    comp_gain: f32,
    warmup_frames: u32,
}

impl VoiceDsp {
    pub fn new() -> Self {
        Self {
            denoiser: DenoiseState::new(),
            dc_offset: 0.0,
            hpf: BiquadFilter::highpass(90.0, 48_000.0),
            warmth_eq: BiquadFilter::peaking(180.0, 48_000.0, 1.5, 0.9),
            presence_eq: BiquadFilter::peaking(3_200.0, 48_000.0, 2.8, 0.95),
            pre_agc_gain: 1.4,
            gate_env: 0.05,
            gate_hold_frames: 0,
            comp_gain: 1.0,
            warmup_frames: 0,
        }
    }

    /// Studio broadcast voice DSP chain:
    /// DC removal + 90 Hz 2nd-order Butterworth HPF -> smart speech pre-leveler ->
    /// RNNoise neural noise suppression -> warmth/presence EQ ->
    /// hysteresis gate with 180 ms hold -> 3:1 soft compressor + transparent peak ceiling.
    pub fn process_10ms(
        &mut self,
        mono_i16_scale: &[f32; FRAME_SAMPLES],
        cfg: &PhoneMicConfig,
        out_stereo_f32: &mut [f32; FRAME_SAMPLES * 2],
    ) -> (f32, bool) {
        if cfg.muted {
            out_stereo_f32.fill(0.0);
            return (0.0, false);
        }

        // 1. Remove DC bias and sub-90Hz AC/desk rumble
        let mut hp = [0.0f32; FRAME_SAMPLES];
        let mut sum_sq = 0.0f32;
        for (i, &x) in mono_i16_scale.iter().enumerate() {
            self.dc_offset = self.dc_offset * 0.998 + x * 0.002;
            let cleaned = self.hpf.process(x - self.dc_offset);
            hp[i] = cleaned;
            sum_sq += cleaned * cleaned;
        }
        let raw_rms = (sum_sq / (FRAME_SAMPLES as f32)).sqrt();

        // 2. Smart pre-RNNoise speech normalization (never boosts quiet noise floor)
        if raw_rms > 600.0 {
            let desired = (6800.0 / raw_rms).clamp(0.85, 2.8);
            let rate = if desired < self.pre_agc_gain { 0.25 } else { 0.04 };
            self.pre_agc_gain += (desired - self.pre_agc_gain) * rate;
        }
        let mut leveled = [0.0f32; FRAME_SAMPLES];
        for i in 0..FRAME_SAMPLES {
            leveled[i] = (hp[i] * self.pre_agc_gain).clamp(-31_500.0, 31_500.0);
        }

        // 3. Stage 1 AI Neural Noise Suppression (RNNoise)
        let mut denoised = [0.0f32; FRAME_SAMPLES];
        let vad = if cfg.noise_suppression > 0.01 {
            let v = self.denoiser.process_frame(&mut denoised, &leveled);
            if self.warmup_frames < 3 {
                // Smoothly fade in RNNoise over first 30ms to prevent startup clicks
                let blend = (self.warmup_frames as f32) / 3.0;
                for i in 0..FRAME_SAMPLES {
                    denoised[i] = leveled[i] * (1.0 - blend) + denoised[i] * blend;
                }
                self.warmup_frames += 1;
            }
            v
        } else {
            denoised.copy_from_slice(&leveled);
            1.0
        };

        // 4. Stage 2 Hysteresis Expander / Gate with 180ms hold (prevents trailing consonant chop)
        let ns_mix = cfg.noise_suppression.clamp(0.0, 1.0);
        let mut denoised_rms_sq = 0.0f32;
        for &s in &denoised {
            denoised_rms_sq += s * s;
        }
        let denoised_rms = (denoised_rms_sq / (FRAME_SAMPLES as f32)).sqrt();

        let open_vad = 0.20 + cfg.noise_gate * 0.38;
        let close_vad = open_vad * 0.65;
        let speech_detected = if cfg.noise_suppression > 0.01 {
            vad >= open_vad || (self.gate_hold_frames > 0 && vad >= close_vad)
        } else {
            denoised_rms > 320.0
        };

        if speech_detected {
            self.gate_hold_frames = 18; // 180ms silky speech hangover
        } else if self.gate_hold_frames > 0 {
            self.gate_hold_frames -= 1;
        }

        let target_gate = if cfg.noise_gate > 0.01 && cfg.noise_suppression > 0.01 {
            if self.gate_hold_frames > 0 || speech_detected {
                1.0
            } else {
                // Downward expander attenuation (-22 dB to -40 dB) removes steady room hiss between phrases
                (0.08 * (1.0 - cfg.noise_gate * 0.90)).clamp(0.008, 0.25)
            }
        } else {
            1.0
        };
        let coeff = if target_gate > self.gate_env { 0.45 } else { 0.085 };
        self.gate_env += (target_gate - self.gate_env) * coeff;

        // 5. Studio Vocal EQ + Broadcast 3:1 Soft-Knee Compressor + Clean Ceiling
        let mut out_rms_sq = 0.0f32;
        let mut norm_buf = [0.0f32; FRAME_SAMPLES];
        for i in 0..FRAME_SAMPLES {
            let mixed = leveled[i] * (1.0 - ns_mix) + denoised[i] * ns_mix;
            let eq = if ns_mix > 0.15 {
                let warm = self.warmth_eq.process(mixed);
                let crisp = self.presence_eq.process(warm);
                mixed * (1.0 - 0.55 * ns_mix) + crisp * (0.55 * ns_mix)
            } else {
                mixed
            };
            let s = (eq / 32768.0) * cfg.gain * self.gate_env;
            norm_buf[i] = s;
            out_rms_sq += s * s;
        }

        let frame_rms = (out_rms_sq / (FRAME_SAMPLES as f32)).sqrt();
        let target_comp = if frame_rms > 0.30 {
            // Soft 3:1 compression above -10.5 dBFS keeps loud speech smooth
            let over = frame_rms / 0.30;
            (0.30 * over.powf(0.333)) / frame_rms
        } else {
            1.0
        };
        let comp_rate = if target_comp < self.comp_gain { 0.35 } else { 0.06 };
        self.comp_gain += (target_comp - self.comp_gain) * comp_rate;

        let mut peak = 0.0f32;
        for i in 0..FRAME_SAMPLES {
            let val = norm_buf[i] * self.comp_gain;
            // Transparent soft ceiling at ~ -0.8 dBFS (0.91)
            let limited = if val.abs() > 0.85 {
                val.signum() * (0.85 + 0.10 * ((val.abs() - 0.85) * 3.0).tanh())
            } else {
                val
            };
            let a = limited.abs();
            if a > peak {
                peak = a;
            }
            out_stereo_f32[i * 2] = limited;
            out_stereo_f32[i * 2 + 1] = limited;
        }

        let active = (speech_detected || self.gate_hold_frames > 10) && peak > 0.012;
        (peak.clamp(0.0, 1.0), active)
    }
}

pub struct AudioSyncDelayLine {
    queue: VecDeque<([f32; FRAME_SAMPLES * 2], f32)>,
    primed: bool,
    last_adjust: Instant,
}

impl AudioSyncDelayLine {
    pub fn new() -> Self {
        Self {
            queue: VecDeque::with_capacity(96),
            primed: false,
            last_adjust: Instant::now() - Duration::from_secs(1),
        }
    }

    /// Buffers 10ms stereo PCM frames so voice never exits ahead of delayed video frames.
    pub fn push_and_pop(
        &mut self,
        stereo: &[f32; FRAME_SAMPLES * 2],
        peak: f32,
        target_hold_ms: u32,
    ) -> Option<[f32; FRAME_SAMPLES * 2]> {
        self.queue.push_back((*stereo, peak));
        let target_frames = ((target_hold_ms + 5) / 10).min(80) as usize;

        if !self.primed {
            if self.queue.len() <= target_frames {
                return None;
            }
            self.primed = true;
        }

        if target_frames > 0 && self.queue.len() <= target_frames {
            let front_peak = self.queue.front().map(|x| x.1).unwrap_or(1.0);
            let quiet = front_peak < 0.035;
            if quiet && self.last_adjust.elapsed().as_millis() >= 40 {
                self.last_adjust = Instant::now();
                return Some([0.0f32; FRAME_SAMPLES * 2]);
            }
        } else if self.queue.len() > target_frames + 2 {
            let front_peak = self.queue.front().map(|x| x.1).unwrap_or(1.0);
            let quiet = front_peak < 0.035;
            let cooldown = if quiet { 40 } else { 120 };
            if self.last_adjust.elapsed().as_millis() >= cooldown {
                if let Some((dropped, _)) = self.queue.pop_front() {
                    if let Some((ref mut next, _)) = self.queue.front_mut() {
                        // 5ms raised-cosine crossfade prevents clicks/pops when trimming drift
                        let fade_frames = 240usize.min(FRAME_SAMPLES);
                        for i in 0..fade_frames {
                            let a = (i + 1) as f32 / (fade_frames + 1) as f32;
                            next[i * 2] = dropped[i * 2] * (1.0 - a) + next[i * 2] * a;
                            next[i * 2 + 1] = dropped[i * 2 + 1] * (1.0 - a) + next[i * 2 + 1] * a;
                        }
                    }
                    self.last_adjust = Instant::now();
                }
            }
        }

        self.queue.pop_front().map(|(buf, _)| buf)
    }

    pub fn current_hold_ms(&self) -> u32 {
        (self.queue.len() as u32) * 10
    }
}

/// Opens the default Windows playback speaker endpoint and plays raw 48kHz stereo 16-bit PCM
/// packets coming from a `scrcpy-server` audio socket (used by Native D3D11 Mirror).
pub fn run_mirror_audio_stream(
    mut sock: TcpStream,
    stop_flag: &AtomicBool,
    shutdown_flag: &AtomicBool,
) {
    unsafe {
        let did_init = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        run_mirror_audio_inner(&mut sock, stop_flag, shutdown_flag);
        if did_init {
            CoUninitialize();
        }
    }
}

unsafe fn run_mirror_audio_inner(
    sock: &mut TcpStream,
    stop_flag: &AtomicBool,
    shutdown_flag: &AtomicBool,
) {
    let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
    else {
        return;
    };
    let Ok(dev) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) else {
        return;
    };
    let Ok(client) = dev.Activate::<IAudioClient>(CLSCTX_ALL, None) else {
        return;
    };
    let wfx = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT_TAG,
        nChannels: 2,
        nSamplesPerSec: 48_000,
        nAvgBytesPerSec: 48_000 * 2 * 4,
        nBlockAlign: 8,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    if client
        .Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 1_000_000, 0, &wfx, None)
        .is_err()
    {
        return;
    }
    let Ok(buffer_frames) = client.GetBufferSize() else {
        return;
    };
    let Ok(render) = client.GetService::<IAudioRenderClient>() else {
        return;
    };
    if client.Start().is_err() {
        return;
    }

    let sink = WasapiSink {
        client,
        render,
        buffer_frames,
        device_name: "Default Speakers".to_string(),
        is_virtual_cable: false,
    };

    let mut codec_buf = [0u8; 4];
    if read_exact_audio(sock, &mut codec_buf, stop_flag, shutdown_flag).is_err() {
        return;
    }
    let codec_id = u32::from_be_bytes(codec_buf);
    if !is_scrcpy_raw_codec_id(codec_id) {
        return;
    }

    let mut pkt_buf = Vec::<u8>::with_capacity(8192);
    let mut f32_buf = Vec::<f32>::with_capacity(4096);

    while !stop_flag.load(Ordering::Acquire) && !shutdown_flag.load(Ordering::Acquire) {
        let mut hdr = [0u8; 12];
        if read_exact_audio(sock, &mut hdr, stop_flag, shutdown_flag).is_err() {
            break;
        }
        let hi_flags = u64::from_be_bytes(hdr[0..8].try_into().unwrap());
        let is_config = (hi_flags & (1u64 << 63)) != 0;
        let pkt_size = u32::from_be_bytes(hdr[8..12].try_into().unwrap()) as usize;
        if pkt_size == 0 || pkt_size > 1024 * 1024 {
            if pkt_size == 0 {
                continue;
            }
            break;
        }
        pkt_buf.resize(pkt_size, 0);
        if read_exact_audio(sock, &mut pkt_buf, stop_flag, shutdown_flag).is_err() {
            break;
        }
        if is_config {
            continue;
        }

        f32_buf.clear();
        for pair in pkt_buf.chunks_exact(2) {
            let s = i16::from_le_bytes([pair[0], pair[1]]) as f32 / 32768.0;
            f32_buf.push(s);
        }
        if !f32_buf.is_empty() {
            let _ = sink.write_all_stereo_frames(&f32_buf, stop_flag, shutdown_flag);
        }
    }
    let _ = sink.client.Stop();
}

pub fn run_phone_mic_worker(
    config: Arc<Mutex<PhoneMicConfig>>,
    status: Arc<Mutex<PhoneMicStatus>>,
    av_sync: Arc<Mutex<AvSyncState>>,
    stop_flag: Arc<AtomicBool>,
    shutdown_flag: Arc<AtomicBool>,
) {
    unsafe {
        let did_init = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();

        let mut backoff_ms = 1000u64;
        while !stop_flag.load(Ordering::Acquire) && !shutdown_flag.load(Ordering::Acquire) {
            let cfg = config.lock().unwrap().clone();
            if !cfg.enabled || cfg.serial.is_empty() {
                break;
            }

            let res = run_mic_session(&cfg, &config, &status, &av_sync, &stop_flag, &shutdown_flag);
            if stop_flag.load(Ordering::Acquire) || shutdown_flag.load(Ordering::Acquire) {
                break;
            }
            {
                let mut st = status.lock().unwrap();
                st.streaming = false;
                st.peak_level = 0.0;
                st.voice_detected = false;
                if let Err(ref e) = res {
                    st.last_error = Some(e.clone());
                }
            }
            for _ in 0..(backoff_ms / 100).max(1) {
                if stop_flag.load(Ordering::Acquire) || shutdown_flag.load(Ordering::Acquire) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            backoff_ms = (backoff_ms + 1000).min(4000);
        }

        {
            let mut st = status.lock().unwrap();
            st.running = false;
            st.streaming = false;
            st.peak_level = 0.0;
            st.voice_detected = false;
        }

        if did_init {
            CoUninitialize();
        }
    }
}

unsafe fn run_mic_session(
    initial_cfg: &PhoneMicConfig,
    shared_cfg: &Arc<Mutex<PhoneMicConfig>>,
    status: &Arc<Mutex<PhoneMicStatus>>,
    av_sync: &Arc<Mutex<AvSyncState>>,
    stop_flag: &AtomicBool,
    shutdown_flag: &AtomicBool,
) -> Result<(), String> {
    let sink = WasapiSink::open(initial_cfg.output_device_id.as_deref())?;
    let active_output_id = initial_cfg.output_device_id.clone();
    let active_source_mode = initial_cfg.source_mode.clone();

    {
        let mut st = status.lock().unwrap();
        st.running = true;
        st.device_serial = Some(initial_cfg.serial.clone());
        st.output_device_name = Some(
            sink.as_ref()
                .map(|s| s.device_name.clone())
                .unwrap_or_else(|| "Silent Meter (No VB-Cable)".to_string()),
        );
        st.is_virtual_cable = sink.as_ref().is_some_and(|s| s.is_virtual_cable);
        st.virtual_cable_detected = list_audio_outputs_inner()
            .iter()
            .any(|o| o.is_virtual_cable);
        st.last_error = None;
    }

    // Reuse cached scrcpy-server push across video & mic sessions
    push_scrcpy_server(&initial_cfg.serial)?;
    let adb = find_binary("adb");

    let _ = Command::new(&adb.path)
        .args([
            "-s",
            &initial_cfg.serial,
            "shell",
            "pkill -f 'com\\.genymobile\\.scrcpy\\.Server.*scid=5751' >/dev/null 2>&1 || true",
        ])
        .current_dir(&adb.cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    let port = pick_ephemeral_port()?;
    let scid: u32 = 0x5751_0001;
    setup_adb_forward(&initial_cfg.serial, port, scid)?;

    struct Cleanup {
        serial: String,
        port: u16,
        child: Option<Child>,
    }
    impl Drop for Cleanup {
        fn drop(&mut self) {
            if let Some(mut c) = self.child.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
            remove_adb_forward(&self.serial, self.port);
        }
    }

    let shell_args = vec![
        "-s".to_string(),
        initial_cfg.serial.clone(),
        "shell".to_string(),
        "CLASSPATH=/data/local/tmp/scrcpy-server.jar".to_string(),
        "app_process".to_string(),
        "/".to_string(),
        "com.genymobile.scrcpy.Server".to_string(),
        "5.2".to_string(),
        format!("scid={scid:08x}"),
        "log_level=info".to_string(),
        "cleanup=false".to_string(),
        "video=false".to_string(),
        "audio=true".to_string(),
        format!("audio_source={}", initial_cfg.source_mode),
        "audio_codec=raw".to_string(),
        "control=false".to_string(),
        "tunnel_forward=true".to_string(),
        "send_dummy_byte=true".to_string(),
        "send_device_meta=true".to_string(),
        "send_frame_meta=true".to_string(),
    ];

    let mut proc = Command::new(&adb.path)
        .args(&shell_args)
        .current_dir(&adb.cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Failed starting scrcpy mic server: {e}"))?;

    let logs = Arc::new(Mutex::new(String::new()));
    if let Some(stdout) = proc.stdout.take() {
        let l = Arc::clone(&logs);
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().flatten() {
                let mut g = l.lock().unwrap();
                if g.len() < 4096 {
                    g.push_str(&line);
                    g.push('\n');
                }
            }
        });
    }
    if let Some(stderr) = proc.stderr.take() {
        let l = Arc::clone(&logs);
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().flatten() {
                let mut g = l.lock().unwrap();
                if g.len() < 4096 {
                    g.push_str(&line);
                    g.push('\n');
                }
            }
        });
    }

    let mut guard = Cleanup {
        serial: initial_cfg.serial.clone(),
        port,
        child: Some(proc),
    };

    let addr = format!("127.0.0.1:{port}");
    let mut sock_opt = None;
    for _ in 0..140 {
        if stop_flag.load(Ordering::Acquire) || shutdown_flag.load(Ordering::Acquire) {
            return Ok(());
        }
        if let Some(ref mut c) = guard.child {
            if let Ok(Some(ec)) = c.try_wait() {
                let l = logs.lock().unwrap().clone();
                return Err(format!("scrcpy mic exited ({ec}): {l}"));
            }
        }
        if let Ok(mut s) = TcpStream::connect(&addr) {
            let _ = s.set_nodelay(true);
            let _ = s.set_read_timeout(Some(Duration::from_millis(250)));
            let mut dummy = [0u8; 1];
            if matches!(s.read_exact(&mut dummy), Ok(())) {
                let _ = s.set_read_timeout(Some(Duration::from_millis(1500)));
                sock_opt = Some(s);
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    let mut sock = sock_opt.ok_or_else(|| {
        let l = logs.lock().unwrap().clone();
        format!("Timed out connecting to phone mic stream: {l}")
    })?;

    // 64-byte device name + 4-byte audio codec id ("\0raw" = 0x00726177)
    let mut dev_name = [0u8; 64];
    read_exact_audio(&mut sock, &mut dev_name, stop_flag, shutdown_flag)?;
    let mut codec_buf = [0u8; 4];
    read_exact_audio(&mut sock, &mut codec_buf, stop_flag, shutdown_flag)?;
    let codec_id = u32::from_be_bytes(codec_buf);
    if codec_id == 0 {
        return Err("Android audio stream is disabled on this device".to_string());
    }
    if codec_id == 1 {
        return Err(
            "Android rejected microphone capture (check app/USB debugging audio permission on phone)"
                .to_string(),
        );
    }
    if !is_scrcpy_raw_codec_id(codec_id) {
        return Err(format!("Unexpected audio codec_id 0x{codec_id:08X} (expected raw)"));
    }

    {
        let mut st = status.lock().unwrap();
        st.streaming = true;
        st.last_error = None;
    }

    let mut dsp = VoiceDsp::new();
    let mut delay_line = AudioSyncDelayLine::new();
    let mut mono_fifo: VecDeque<f32> = VecDeque::with_capacity(FRAME_SAMPLES * 4);
    let mut frame_mono = [0.0f32; FRAME_SAMPLES];
    let mut out_stereo = [0.0f32; FRAME_SAMPLES * 2];
    let mut pkt_buf = Vec::<u8>::with_capacity(8192);
    let mut packets: u64 = 0;
    let mut last_meter_update = Instant::now();

    while !stop_flag.load(Ordering::Acquire) && !shutdown_flag.load(Ordering::Acquire) {
        let cur_cfg = shared_cfg.lock().unwrap().clone();
        if !cur_cfg.enabled {
            break;
        }
        // Output endpoint or Android capture source switched live -> reopen cleanly
        if cur_cfg.output_device_id != active_output_id || cur_cfg.source_mode != active_source_mode {
            return Ok(());
        }

        let mut hdr = [0u8; 12];
        if let Err(e) = read_exact_audio(&mut sock, &mut hdr, stop_flag, shutdown_flag) {
            if e == "stopped" {
                break;
            }
            return Err(e);
        }
        let hi_flags = u64::from_be_bytes(hdr[0..8].try_into().unwrap());
        let is_config = (hi_flags & (1u64 << 63)) != 0;
        let pts_us = hi_flags & ((1u64 << 61) - 1);
        let pkt_size = u32::from_be_bytes(hdr[8..12].try_into().unwrap()) as usize;
        if pkt_size > 1024 * 1024 {
            return Err(format!("Invalid audio packet size {pkt_size}"));
        }
        if pkt_size == 0 {
            continue;
        }

        pkt_buf.resize(pkt_size, 0);
        if let Err(e) = read_exact_audio(&mut sock, &mut pkt_buf, stop_flag, shutdown_flag) {
            if e == "stopped" {
                break;
            }
            return Err(e);
        }
        if is_config {
            continue;
        }

        // Smart stereo->mono downmix: preserves full 0 dB amplitude on mono-left/mono-right phones
        let mut l_sq = 0.0f32;
        let mut r_sq = 0.0f32;
        for ch_pair in pkt_buf.chunks_exact(4) {
            let l = i16::from_le_bytes([ch_pair[0], ch_pair[1]]) as f32;
            let r = i16::from_le_bytes([ch_pair[2], ch_pair[3]]) as f32;
            l_sq += l * l;
            r_sq += r * r;
        }
        let use_left_only = l_sq > 100.0 && r_sq < l_sq * 0.01;
        let use_right_only = r_sq > 100.0 && l_sq < r_sq * 0.01;
        for ch_pair in pkt_buf.chunks_exact(4) {
            let l = i16::from_le_bytes([ch_pair[0], ch_pair[1]]) as f32;
            let r = i16::from_le_bytes([ch_pair[2], ch_pair[3]]) as f32;
            let mono = if use_left_only {
                l
            } else if use_right_only {
                r
            } else {
                0.5 * (l + r)
            };
            mono_fifo.push_back(mono);
        }

        let wasapi_ms = sink.as_ref().map_or(0.0, |s| s.queued_ms());
        let (video_lead_ms, target_hold_ms, pts_locked) = {
            let mut sync = av_sync.lock().unwrap();
            sync.record_audio_packet(pts_us);
            sync.compute_target_hold_ms(&cur_cfg, wasapi_ms)
        };
        // Keep at least a 20ms adaptive jitter cushion so Wi-Fi bursts never drop or pop
        let effective_hold_ms = target_hold_ms.max(20);

        while mono_fifo.len() >= FRAME_SAMPLES {
            for dst in frame_mono.iter_mut() {
                *dst = mono_fifo.pop_front().unwrap();
            }
            let (peak, vad) = dsp.process_10ms(&frame_mono, &cur_cfg, &mut out_stereo);
            if let Some(aligned_frame) = delay_line.push_and_pop(&out_stereo, peak, effective_hold_ms) {
                if let Some(ref active_sink) = sink {
                    active_sink.write_all_stereo_frames(&aligned_frame, stop_flag, shutdown_flag)?;
                }
            }
            packets += 1;

            if last_meter_update.elapsed().as_millis() >= 60 {
                last_meter_update = Instant::now();
                let mut st = status.lock().unwrap();
                st.peak_level = peak;
                st.voice_detected = vad;
                st.packets_processed = packets;
                st.measured_video_latency_ms = video_lead_ms;
                st.applied_audio_delay_ms = delay_line.current_hold_ms() + wasapi_ms.round() as u32;
                st.pts_sync_locked = pts_locked;
            }
        }
    }

    let _ = WAVE_FORMAT_PCM_TAG; // kept for reference
    Ok(())
}

fn read_exact_audio(
    sock: &mut TcpStream,
    buf: &mut [u8],
    stop_flag: &AtomicBool,
    shutdown_flag: &AtomicBool,
) -> Result<(), String> {
    let mut off = 0usize;
    while off < buf.len() {
        if stop_flag.load(Ordering::Acquire) || shutdown_flag.load(Ordering::Acquire) {
            return Err("stopped".to_string());
        }
        match sock.read(&mut buf[off..]) {
            Ok(0) => return Err("Phone microphone stream closed".to_string()),
            Ok(n) => off += n,
            Err(e)
                if e.kind() == std::io::ErrorKind::TimedOut
                    || e.kind() == std::io::ErrorKind::WouldBlock =>
            {
                continue;
            }
            Err(e) => return Err(format!("Audio stream read error: {e}")),
        }
    }
    Ok(())
}
