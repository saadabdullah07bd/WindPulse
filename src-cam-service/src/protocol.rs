use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;
pub const WINDSPULSE_CLSID_STR: &str = "{8F4B9E2A-7C31-4D88-9A1E-5B2C7F4D1024}";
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
}

fn default_facing() -> String {
    "back".to_string()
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
        if self.width < 320 || self.width > 1920 || (self.width & 1) != 0 {
            return Err("Width must be an even integer in 320..=1920".to_string());
        }
        if self.height < 240 || self.height > 1080 || (self.height & 1) != 0 {
            return Err("Height must be an even integer in 240..=1080".to_string());
        }
        if !matches!(self.fps, 15 | 24 | 25 | 30 | 60) {
            return Err("FPS must be one of 15, 24, 25, 30, 60".to_string());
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
    SetTestPattern {
        enabled: bool,
        width: Option<u32>,
        height: Option<u32>,
        fps: Option<u32>,
    },
    SetBackgroundMode {
        enabled: bool,
    },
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
}

impl PipeResponse {
    pub fn ok_status(status: VirtualCamStatus) -> Self {
        Self {
            ok: true,
            message: None,
            error: None,
            status: Some(status),
            preview: None,
        }
    }

    pub fn ok_msg(message: impl Into<String>, status: Option<VirtualCamStatus>) -> Self {
        Self {
            ok: true,
            message: Some(message.into()),
            error: None,
            status,
            preview: None,
        }
    }

    pub fn err(error: impl Into<String>, status: Option<VirtualCamStatus>) -> Self {
        Self {
            ok: false,
            message: None,
            error: Some(error.into()),
            status,
            preview: None,
        }
    }
}
