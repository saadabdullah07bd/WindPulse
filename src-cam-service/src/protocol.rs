use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;
pub const WINDSPULSE_CLSID_STR: &str = "{8F4B9E2A-7C31-4D88-9A1E-5B2C7F4D1024}";
pub const WINDSPULSE_DS_CLSID_STR: &str = "{8F4B9E2B-7C31-4D88-9A1E-5B2C7F4D1025}";
pub const WINDSPULSE_FRIENDLY_NAME: &str = "WindPulse Virtual Camera";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CameraState {
    NotConnected,
    DeviceConnected,
    Initializing,
    CameraReady,
    Streaming,
    Reconnecting,
    TemporarilyUnavailable,
    Error,
}

fn default_preset() -> String {
    "off".to_string()
}
fn default_one() -> f32 {
    1.0
}
fn default_bg_blur_mode() -> String {
    "off".to_string()
}
fn default_bg_preset() -> String {
    "office".to_string()
}
fn default_lut_preset() -> String {
    "none".to_string()
}
fn default_lut_intensity() -> f32 {
    0.75
}
fn default_ring_warmth() -> f32 {
    0.15
}
fn default_ring_size() -> f32 {
    0.65
}

fn default_bg_blur_strength() -> f32 {
    0.55
}
fn default_mic_source() -> String {
    "mic-voice-communication".to_string()
}
fn default_mic_ns() -> f32 {
    0.85
}
fn default_mic_gain() -> f32 {
    1.25
}
fn default_mic_gate() -> f32 {
    0.25
}
fn default_true_sync() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PhoneMicConfig {
    pub enabled: bool,
    pub serial: String,
    #[serde(default = "default_mic_source")]
    pub source_mode: String,
    pub output_device_id: Option<String>,
    #[serde(default = "default_mic_ns")]
    pub noise_suppression: f32,
    #[serde(default = "default_mic_gain")]
    pub gain: f32,
    #[serde(default = "default_mic_gate")]
    pub noise_gate: f32,
    pub muted: bool,
    #[serde(default = "default_true_sync")]
    pub auto_sync: bool,
    #[serde(default)]
    pub sync_offset_ms: i32,
}

impl Default for PhoneMicConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            serial: String::new(),
            source_mode: default_mic_source(),
            output_device_id: None,
            noise_suppression: default_mic_ns(),
            gain: default_mic_gain(),
            noise_gate: default_mic_gate(),
            muted: false,
            auto_sync: true,
            sync_offset_ms: 0,
        }
    }
}

impl PhoneMicConfig {
    pub fn sanitized(mut self) -> Self {
        self.noise_suppression = self.noise_suppression.clamp(0.0, 1.0);
        self.gain = self.gain.clamp(0.5, 3.0);
        self.noise_gate = self.noise_gate.clamp(0.0, 1.0);
        self.sync_offset_ms = self.sync_offset_ms.clamp(-250, 500);
        if !matches!(
            self.source_mode.as_str(),
            "mic" | "mic-unprocessed" | "mic-voice-communication" | "mic-camcorder"
        ) {
            self.source_mode = default_mic_source();
        }
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.serial.is_empty() || self.serial.len() > 128 {
            return Err("Invalid device serial for microphone".to_string());
        }
        if !self
            .serial
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '-' | '_'))
        {
            return Err("Microphone device serial contains disallowed characters".to_string());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioOutputDevice {
    pub id: String,
    pub name: String,
    pub is_virtual_cable: bool,
    pub is_default: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PhoneMicStatus {
    pub running: bool,
    pub streaming: bool,
    pub device_serial: Option<String>,
    pub output_device_name: Option<String>,
    pub is_virtual_cable: bool,
    pub virtual_cable_detected: bool,
    pub peak_level: f32,
    pub voice_detected: bool,
    pub packets_processed: u64,
    #[serde(default)]
    pub measured_video_latency_ms: f32,
    #[serde(default)]
    pub applied_audio_delay_ms: u32,
    #[serde(default)]
    pub pts_sync_locked: bool,
    pub last_error: Option<String>,
    pub config: PhoneMicConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoEffectsConfig {
    pub enabled: bool,
    #[serde(default = "default_preset")]
    pub preset: String,
    pub exposure: f32,
    pub brightness: f32,
    #[serde(default = "default_one")]
    pub contrast: f32,
    pub highlights: f32,
    pub shadows: f32,
    #[serde(default = "default_one")]
    pub gamma: f32,
    pub temperature: f32,
    pub tint: f32,
    #[serde(default = "default_one")]
    pub saturation: f32,
    pub vibrance: f32,
    pub sharpness: f32,
    pub skin_smooth: f32,
    pub vignette: f32,
    pub mirror_horizontal: bool,
    #[serde(default = "default_one")]
    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    #[serde(default = "default_bg_blur_mode")]
    pub bg_blur_mode: String,
    #[serde(default = "default_bg_blur_strength")]
    pub bg_blur_strength: f32,
    #[serde(default = "default_bg_preset")]
    pub bg_preset: String,
    pub bg_image_path: Option<String>,
    pub auto_frame: bool,
    #[serde(default = "default_lut_preset")]
    pub lut_preset: String,
    pub lut_path: Option<String>,
    #[serde(default = "default_lut_intensity")]
    pub lut_intensity: f32,
    pub ring_light_intensity: f32,
    #[serde(default = "default_ring_warmth")]
    pub ring_light_warmth: f32,
    #[serde(default = "default_ring_size")]
    pub ring_light_size: f32,
}

impl Default for VideoEffectsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: default_preset(),
            exposure: 0.0,
            brightness: 0.0,
            contrast: 1.0,
            highlights: 0.0,
            shadows: 0.0,
            gamma: 1.0,
            temperature: 0.0,
            tint: 0.0,
            saturation: 1.0,
            vibrance: 0.0,
            sharpness: 0.0,
            skin_smooth: 0.0,
            vignette: 0.0,
            mirror_horizontal: false,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            bg_blur_mode: default_bg_blur_mode(),
            bg_blur_strength: default_bg_blur_strength(),
            bg_preset: default_bg_preset(),
            bg_image_path: None,
            auto_frame: false,
            lut_preset: default_lut_preset(),
            lut_path: None,
            lut_intensity: default_lut_intensity(),
            ring_light_intensity: 0.0,
            ring_light_warmth: default_ring_warmth(),
            ring_light_size: default_ring_size(),
        }
    }
}

impl VideoEffectsConfig {
    pub fn sanitized(mut self) -> Self {
        self.exposure = self.exposure.clamp(-1.5, 1.5);
        self.brightness = self.brightness.clamp(-0.35, 0.35);
        self.contrast = self.contrast.clamp(0.6, 1.6);
        self.highlights = self.highlights.clamp(-1.0, 1.0);
        self.shadows = self.shadows.clamp(-1.0, 1.0);
        self.gamma = self.gamma.clamp(0.6, 1.5);
        self.temperature = self.temperature.clamp(-1.0, 1.0);
        self.tint = self.tint.clamp(-1.0, 1.0);
        self.saturation = self.saturation.clamp(0.0, 2.0);
        self.vibrance = self.vibrance.clamp(-0.5, 1.0);
        self.sharpness = self.sharpness.clamp(0.0, 1.5);
        self.skin_smooth = self.skin_smooth.clamp(0.0, 1.0);
        self.vignette = self.vignette.clamp(0.0, 1.0);
        self.zoom = self.zoom.clamp(1.0, 2.5);
        self.pan_x = self.pan_x.clamp(-1.0, 1.0);
        self.pan_y = self.pan_y.clamp(-1.0, 1.0);
        self.bg_blur_strength = self.bg_blur_strength.clamp(0.0, 1.0);
        self.lut_intensity = self.lut_intensity.clamp(0.0, 1.0);
        self.ring_light_intensity = self.ring_light_intensity.clamp(0.0, 1.0);
        self.ring_light_warmth = self.ring_light_warmth.clamp(-1.0, 1.0);
        self.ring_light_size = self.ring_light_size.clamp(0.2, 1.0);
        if !matches!(
            self.bg_blur_mode.as_str(),
            "off" | "blur" | "desaturate" | "spotlight" | "image"
        ) {
            self.bg_blur_mode = "off".to_string();
        }
        if !matches!(
            self.bg_preset.as_str(),
            "office" | "living_room" | "studio" | "minimal_loft" | "custom"
        ) {
            self.bg_preset = default_bg_preset();
        }
        if !matches!(
            self.lut_preset.as_str(),
            "none" | "kodak_warm" | "fuji_crisp" | "teal_orange" | "matte_film" | "custom"
        ) {
            self.lut_preset = default_lut_preset();
        }
        self
    }

    pub fn is_passthrough(&self) -> bool {
        if !self.enabled {
            return true;
        }
        let near = |a: f32, b: f32| (a - b).abs() < 0.005;
        near(self.exposure, 0.0)
            && near(self.brightness, 0.0)
            && near(self.contrast, 1.0)
            && near(self.highlights, 0.0)
            && near(self.shadows, 0.0)
            && near(self.gamma, 1.0)
            && near(self.temperature, 0.0)
            && near(self.tint, 0.0)
            && near(self.saturation, 1.0)
            && near(self.vibrance, 0.0)
            && near(self.sharpness, 0.0)
            && near(self.skin_smooth, 0.0)
            && near(self.vignette, 0.0)
            && !self.mirror_horizontal
            && self.zoom <= 1.005
            && near(self.pan_x, 0.0)
            && near(self.pan_y, 0.0)
            && (self.bg_blur_mode == "off"
                || (self.bg_blur_mode != "image" && self.bg_blur_strength <= 0.005))
            && !self.auto_frame
            && (self.lut_preset == "none" || self.lut_intensity <= 0.005)
            && self.ring_light_intensity <= 0.005
    }

    pub fn needs_ai_mask(&self) -> bool {
        self.enabled
            && (self.auto_frame
                || self.bg_blur_mode == "image"
                || (self.bg_blur_mode != "off" && self.bg_blur_strength > 0.005))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CameraConfig {
    pub serial: String,
    #[serde(default = "default_facing")]
    pub camera_facing: String,
    pub camera_id: Option<String>,
    #[serde(default = "default_width")]
    pub width: u32,
    #[serde(default = "default_height")]
    pub height: u32,
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default)]
    pub orientation: String,
    #[serde(default)]
    pub torch: bool,
    #[serde(default = "default_bitrate_mbps")]
    pub bitrate_mbps: u32,
    #[serde(default = "default_true")]
    pub background_mode: bool,
    #[serde(default = "default_codec")]
    pub codec: String,
    #[serde(default)]
    pub effects: VideoEffectsConfig,
}

fn default_facing() -> String {
    "back".to_string()
}
fn default_codec() -> String {
    "auto".to_string()
}
fn default_width() -> u32 {
    1280
}
fn default_height() -> u32 {
    720
}
fn default_fps() -> u32 {
    30
}
fn default_bitrate_mbps() -> u32 {
    12
}
fn default_true() -> bool {
    true
}

impl Default for CameraConfig {
    fn default() -> Self {
        Self {
            serial: String::new(),
            camera_facing: default_facing(),
            camera_id: None,
            width: default_width(),
            height: default_height(),
            fps: default_fps(),
            orientation: "Normal".to_string(),
            torch: false,
            bitrate_mbps: default_bitrate_mbps(),
            background_mode: true,
            codec: default_codec(),
            effects: VideoEffectsConfig::default(),
        }
    }
}

impl CameraConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.serial.is_empty() || self.serial.len() > 128 {
            return Err("Invalid device serial".to_string());
        }
        if !self
            .serial
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '-' | '_'))
        {
            return Err("Device serial contains disallowed characters".to_string());
        }
        if !matches!(self.camera_facing.as_str(), "front" | "back" | "external") {
            return Err("camera_facing must be front, back, or external".to_string());
        }
        if let Some(id) = &self.camera_id {
            if id.len() > 32 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
                return Err("Invalid camera_id".to_string());
            }
        }
        if self.width < 320 || self.width > 3840 || (self.width & 1) != 0 {
            return Err("Width must be an even integer in 320..=3840".to_string());
        }
        if self.height < 240 || self.height > 3840 || (self.height & 1) != 0 {
            return Err("Height must be an even integer in 240..=3840".to_string());
        }
        if (self.width as u64) * (self.height as u64) > 3840 * 2160 {
            return Err("Resolution exceeds 4K UHD (3840x2160) limit".to_string());
        }
        if !matches!(self.fps, 10 | 15 | 20 | 24 | 25 | 30 | 60) {
            return Err("FPS must be one of 10, 15, 20, 24, 25, 30, 60".to_string());
        }
        if self.bitrate_mbps < 2 || self.bitrate_mbps > 40 {
            return Err("Bitrate must be 2..=40 Mbps".to_string());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VirtualCamStatus {
    pub protocol_version: u32,
    pub service_pid: u32,
    pub state: CameraState,
    pub vcam_registered: bool,
    pub dll_registered: bool,
    pub dll_path: Option<String>,
    pub vcam_supported: bool,
    #[serde(default)]
    pub vcam_backend: String,
    pub streaming: bool,
    pub test_pattern_active: bool,
    pub consumer_count: u32,
    pub device_serial: Option<String>,
    pub device_model: Option<String>,
    pub transport: Option<String>,
    pub camera_facing: String,
    pub camera_id: Option<String>,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub background_mode: bool,
    pub frames_decoded: u64,
    pub frames_dropped: u64,
    pub reconnect_attempts: u32,
    pub shm_path: String,
    pub last_error: Option<String>,
    #[serde(default)]
    pub effects: VideoEffectsConfig,
    #[serde(default)]
    pub ai_segmentation_ready: bool,
    #[serde(default)]
    pub gpu_effects_active: bool,
    #[serde(default)]
    pub creator_mode: bool,
    #[serde(default)]
    pub native_mirror_mode: bool,
    #[serde(default)]
    pub mic: PhoneMicStatus,
}

fn default_audio_route() -> String {
    "pc".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NativeMirrorConfig {
    pub serial: String,
    pub max_size: u32,
    pub fps: u32,
    pub bitrate_mbps: u32,
    pub codec: String,
    pub low_latency: bool,
    #[serde(default = "default_audio_route")]
    pub audio_route: String, // "pc" | "both" | "phone"
    #[serde(default = "default_true")]
    pub enable_control: bool,
}

impl Default for NativeMirrorConfig {
    fn default() -> Self {
        Self {
            serial: String::new(),
            max_size: 0,
            fps: 120,
            bitrate_mbps: 16,
            codec: "h265".to_string(),
            low_latency: true,
            audio_route: default_audio_route(),
            enable_control: true,
        }
    }
}

impl NativeMirrorConfig {
    pub fn sanitized(mut self) -> Self {
        self.max_size = if self.max_size == 0 {
            0
        } else {
            self.max_size.clamp(480, 3840) & !1
        };
        self.fps = self.fps.clamp(15, 240);
        self.bitrate_mbps = self.bitrate_mbps.clamp(2, 60);
        let c = self.codec.to_lowercase();
        self.codec = if c.contains("265") || c.contains("hevc") {
            "h265".to_string()
        } else {
            "h264".to_string()
        };
        if !matches!(self.audio_route.as_str(), "pc" | "both" | "phone") {
            self.audio_route = default_audio_route();
        }
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.serial.is_empty() || self.serial.len() > 128 {
            return Err("Invalid device serial".to_string());
        }
        if !self
            .serial
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '-' | '_'))
        {
            return Err("Device serial contains disallowed characters".to_string());
        }
        Ok(())
    }
}

/// Binary `scrcpy 5.2` control message sent over the control TCP socket in Native D3D11 Mirror.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NativeMirrorInput {
    Touch {
        action: u8, // 0=DOWN, 1=UP, 2=MOVE
        x: i32,
        y: i32,
        width: u16,
        height: u16,
    },
    Scroll {
        x: i32,
        y: i32,
        width: u16,
        height: u16,
        hscroll: i16,
        vscroll: i16,
    },
    Keycode {
        action: u8, // 0=DOWN, 1=UP
        keycode: u32,
    },
    BackOrScreenOn {
        action: u8, // 0=DOWN, 1=UP
    },
    Text {
        text: String,
    },
}

impl NativeMirrorInput {
    pub fn encode_scrcpy_control_msg(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(32);
        match self {
            Self::Touch {
                action,
                x,
                y,
                width,
                height,
            } => {
                // SC_CONTROL_MSG_TYPE_INJECT_TOUCH_EVENT = 2 (32 bytes total)
                out.push(2);
                out.push(*action);
                out.extend_from_slice(&0xFFFF_FFFF_FFFF_FFF0u64.to_be_bytes()); // pointer_id_mouse
                out.extend_from_slice(&x.max(&0).to_be_bytes());
                out.extend_from_slice(&y.max(&0).to_be_bytes());
                out.extend_from_slice(&(*width).max(1).to_be_bytes());
                out.extend_from_slice(&(*height).max(1).to_be_bytes());
                let is_up = *action == 1;
                out.extend_from_slice(&(if is_up { 0u16 } else { 0xFFFFu16 }).to_be_bytes()); // pressure
                out.extend_from_slice(&1u32.to_be_bytes()); // action_button = primary
                out.extend_from_slice(&(if is_up { 0u32 } else { 1u32 }).to_be_bytes()); // buttons
            }
            Self::Scroll {
                x,
                y,
                width,
                height,
                hscroll,
                vscroll,
            } => {
                // SC_CONTROL_MSG_TYPE_INJECT_SCROLL_EVENT = 3 (21 bytes total)
                out.push(3);
                out.extend_from_slice(&x.max(&0).to_be_bytes());
                out.extend_from_slice(&y.max(&0).to_be_bytes());
                out.extend_from_slice(&(*width).max(1).to_be_bytes());
                out.extend_from_slice(&(*height).max(1).to_be_bytes());
                out.extend_from_slice(&hscroll.to_be_bytes());
                out.extend_from_slice(&vscroll.to_be_bytes());
                out.extend_from_slice(&0u32.to_be_bytes());
            }
            Self::Keycode { action, keycode } => {
                // SC_CONTROL_MSG_TYPE_INJECT_KEYCODE = 0 (14 bytes total)
                out.push(0);
                out.push(*action);
                out.extend_from_slice(&keycode.to_be_bytes());
                out.extend_from_slice(&0u32.to_be_bytes());
                out.extend_from_slice(&0u32.to_be_bytes());
            }
            Self::BackOrScreenOn { action } => {
                // SC_CONTROL_MSG_TYPE_BACK_OR_SCREEN_ON = 4 (2 bytes total)
                out.push(4);
                out.push(*action);
            }
            Self::Text { text } => {
                // SC_CONTROL_MSG_TYPE_INJECT_TEXT = 1
                let bytes = text.as_bytes();
                let len = bytes.len().min(300);
                out.push(1);
                out.extend_from_slice(&(len as u32).to_be_bytes());
                out.extend_from_slice(&bytes[..len]);
            }
        }
        out
    }
}

fn default_pip_shape() -> String {
    "circle".to_string()
}
fn default_pip_x() -> f32 {
    0.84
}
fn default_pip_y() -> f32 {
    0.78
}
fn default_pip_scale() -> f32 {
    0.26
}
fn default_border_color() -> String {
    "#00B4D8".to_string()
}
fn default_bg_color() -> String {
    "#0B0E14".to_string()
}
fn default_border_width() -> f32 {
    3.5
}
fn default_shadow_strength() -> f32 {
    0.65
}
fn default_screen_margin() -> f32 {
    0.025
}
fn default_screen_radius() -> f32 {
    18.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CreatorPipConfig {
    #[serde(default = "default_pip_shape")]
    pub shape: String, // "circle" | "rounded" | "square" | "wide"
    #[serde(default = "default_pip_x")]
    pub pos_x: f32,
    #[serde(default = "default_pip_y")]
    pub pos_y: f32,
    #[serde(default = "default_pip_scale")]
    pub scale: f32,
    #[serde(default = "default_one")]
    pub cam_zoom: f32,
    #[serde(default)]
    pub cam_rotation_deg: f32,
    #[serde(default = "default_true")]
    pub cam_flip_h: bool,
    #[serde(default = "default_border_width")]
    pub border_width: f32,
    #[serde(default = "default_border_color")]
    pub border_color: String,
    #[serde(default = "default_shadow_strength")]
    pub shadow_strength: f32,
    #[serde(default = "default_bg_color")]
    pub bg_color: String,
    #[serde(default = "default_screen_margin")]
    pub screen_margin: f32,
    #[serde(default = "default_screen_radius")]
    pub screen_radius: f32,
}

impl Default for CreatorPipConfig {
    fn default() -> Self {
        Self {
            shape: default_pip_shape(),
            pos_x: default_pip_x(),
            pos_y: default_pip_y(),
            scale: default_pip_scale(),
            cam_zoom: 1.0,
            cam_rotation_deg: 0.0,
            cam_flip_h: true,
            border_width: default_border_width(),
            border_color: default_border_color(),
            shadow_strength: default_shadow_strength(),
            bg_color: default_bg_color(),
            screen_margin: default_screen_margin(),
            screen_radius: default_screen_radius(),
        }
    }
}

impl CreatorPipConfig {
    pub fn sanitized(mut self) -> Self {
        if !matches!(self.shape.as_str(), "circle" | "rounded" | "square" | "wide") {
            self.shape = default_pip_shape();
        }
        self.pos_x = self.pos_x.clamp(0.05, 0.95);
        self.pos_y = self.pos_y.clamp(0.05, 0.95);
        self.scale = self.scale.clamp(0.12, 0.55);
        self.cam_zoom = self.cam_zoom.clamp(1.0, 2.5);
        self.cam_rotation_deg = self.cam_rotation_deg.clamp(-180.0, 180.0);
        self.border_width = self.border_width.clamp(0.0, 12.0);
        self.shadow_strength = self.shadow_strength.clamp(0.0, 1.0);
        self.screen_margin = self.screen_margin.clamp(0.0, 0.12);
        self.screen_radius = self.screen_radius.clamp(0.0, 48.0);
        self
    }
}

fn default_creator_cam_facing() -> String {
    "front".to_string()
}
fn default_creator_out_w() -> u32 {
    1920
}
fn default_creator_out_h() -> u32 {
    1080
}
fn default_creator_screen_max() -> u32 {
    1920
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CreatorStudioConfig {
    pub serial: String,
    #[serde(default = "default_creator_screen_max")]
    pub screen_max_size: u32,
    #[serde(default = "default_fps")]
    pub screen_fps: u32,
    #[serde(default = "default_bitrate_mbps")]
    pub screen_bitrate_mbps: u32,
    #[serde(default)]
    pub screen_orientation: String,
    #[serde(default = "default_creator_cam_facing")]
    pub camera_facing: String,
    pub camera_id: Option<String>,
    #[serde(default = "default_width")]
    pub camera_width: u32,
    #[serde(default = "default_height")]
    pub camera_height: u32,
    #[serde(default = "default_fps")]
    pub camera_fps: u32,
    #[serde(default = "default_creator_out_w")]
    pub output_width: u32,
    #[serde(default = "default_creator_out_h")]
    pub output_height: u32,
    #[serde(default = "default_fps")]
    pub output_fps: u32,
    #[serde(default = "default_true")]
    pub expose_to_vcam: bool,
    #[serde(default)]
    pub apply_cam_studio_fx: bool,
    #[serde(default)]
    pub pip: CreatorPipConfig,
}

impl Default for CreatorStudioConfig {
    fn default() -> Self {
        Self {
            serial: String::new(),
            screen_max_size: default_creator_screen_max(),
            screen_fps: 30,
            screen_bitrate_mbps: 12,
            screen_orientation: "Normal".to_string(),
            camera_facing: default_creator_cam_facing(),
            camera_id: None,
            camera_width: 1280,
            camera_height: 720,
            camera_fps: 30,
            output_width: 1920,
            output_height: 1080,
            output_fps: 30,
            expose_to_vcam: true,
            apply_cam_studio_fx: false,
            pip: CreatorPipConfig::default(),
        }
    }
}

impl CreatorStudioConfig {
    pub fn sanitized(mut self) -> Self {
        self.pip = self.pip.sanitized();
        self.screen_max_size = if self.screen_max_size == 0 {
            0
        } else {
            self.screen_max_size.clamp(480, 2560) & !1
        };
        self.screen_fps = self.screen_fps.clamp(15, 60);
        self.screen_bitrate_mbps = self.screen_bitrate_mbps.clamp(2, 40);
        self.camera_width = self.camera_width.clamp(320, 3840) & !1;
        self.camera_height = self.camera_height.clamp(240, 3840) & !1;
        self.camera_fps = self.camera_fps.clamp(10, 60);
        self.output_width = (self.output_width.clamp(640, 3840) & !3).max(640);
        self.output_height = (self.output_height.clamp(480, 3840) & !1).max(480);
        self.output_fps = self.output_fps.clamp(15, 60);
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.serial.is_empty() || self.serial.len() > 128 {
            return Err("Invalid device serial".to_string());
        }
        if !self
            .serial
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '-' | '_'))
        {
            return Err("Device serial contains disallowed characters".to_string());
        }
        if !matches!(self.camera_facing.as_str(), "front" | "back" | "external") {
            return Err("camera_facing must be front, back, or external".to_string());
        }
        if (self.output_width as u64) * (self.output_height as u64) > 3840 * 2160 {
            return Err("Output stage exceeds 4K UHD limit".to_string());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum PipeRequest {
    Ping,
    GetStatus,
    StartCamera {
        config: CameraConfig,
    },
    UpdateConfig {
        config: CameraConfig,
    },
    StopCamera,
    StartCreatorStudio {
        config: CreatorStudioConfig,
    },
    UpdateCreatorPip {
        pip: CreatorPipConfig,
    },
    StopCreatorStudio,
    StartNativeMirror {
        config: NativeMirrorConfig,
    },
    SendMirrorInput {
        input: NativeMirrorInput,
    },
    StopNativeMirror,
    SetTestPattern {
        enabled: bool,
        width: Option<u32>,
        height: Option<u32>,
        fps: Option<u32>,
    },
    SetBackgroundMode {
        enabled: bool,
    },
    SetVideoEffects {
        effects: VideoEffectsConfig,
    },
    StartMic {
        config: PhoneMicConfig,
    },
    UpdateMicConfig {
        config: PhoneMicConfig,
    },
    StopMic,
    ListAudioOutputs,
    GetPreviewFrame,
    ShutdownService,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewFramePayload {
    pub width: u32,
    pub height: u32,
    pub format: String,
    pub seq: u64,
    pub data_base64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipeResponse {
    pub ok: bool,
    pub message: Option<String>,
    pub error: Option<String>,
    pub status: Option<VirtualCamStatus>,
    pub preview: Option<PreviewFramePayload>,
    #[serde(default)]
    pub audio_outputs: Option<Vec<AudioOutputDevice>>,
}

impl PipeResponse {
    pub fn ok_status(status: VirtualCamStatus) -> Self {
        Self {
            ok: true,
            message: None,
            error: None,
            status: Some(status),
            preview: None,
            audio_outputs: None,
        }
    }

    pub fn ok_msg(message: impl Into<String>, status: Option<VirtualCamStatus>) -> Self {
        Self {
            ok: true,
            message: Some(message.into()),
            error: None,
            status,
            preview: None,
            audio_outputs: None,
        }
    }

    pub fn err(error: impl Into<String>, status: Option<VirtualCamStatus>) -> Self {
        Self {
            ok: false,
            message: None,
            error: Some(error.into()),
            status,
            preview: None,
            audio_outputs: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{NativeMirrorConfig, NativeMirrorInput};

    #[test]
    fn test_native_mirror_config_sanitize_and_validate() {
        let cfg = NativeMirrorConfig {
            serial: "R5CX42KNEVV".to_string(),
            max_size: 1601,
            fps: 120,
            bitrate_mbps: 24,
            codec: "H.265 (HEVC)".to_string(),
            low_latency: true,
            audio_route: "both".to_string(),
            enable_control: true,
        }
        .sanitized();
        assert_eq!(cfg.max_size, 1600);
        assert_eq!(cfg.fps, 120);
        assert_eq!(cfg.codec, "h265");
        assert_eq!(cfg.audio_route, "both");
        assert!(cfg.validate().is_ok());

        let touch = NativeMirrorInput::Touch {
            action: 0,
            x: 540,
            y: 1200,
            width: 1080,
            height: 2400,
        }
        .encode_scrcpy_control_msg();
        assert_eq!(touch.len(), 32);
        assert_eq!(touch[0], 2);

        let key = NativeMirrorInput::Keycode {
            action: 0,
            keycode: 4,
        }
        .encode_scrcpy_control_msg();
        assert_eq!(key.len(), 14);
        assert_eq!(key[0], 0);

        let invalid = NativeMirrorConfig {
            serial: "".to_string(),
            ..Default::default()
        };
        assert!(invalid.validate().is_err());
    }
}
