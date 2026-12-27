// Type definitions for the windpulse IPC bridge exposed via preload
export interface ScrcpyEvent {
  id: number;
  data?: string;
  code?: number;
  error?: string;
}

export interface DeviceInfo {
  serial: string;
  model: string;
  name: string;
  state?: "device" | "unauthorized" | "offline";
}

export interface MdnsService {
  name: string;
  type: string;
  address: string;
}

export interface UpdateInfo {
  available: boolean;
  current_version: string;
  latest_version: string;
  release_notes?: string;
  download_url?: string;
  file_name?: string;
  file_size?: number;
}

export interface DownloadProgress {
  downloaded_bytes: number;
  total_bytes: number;
  percentage: number;
}

export interface UpdaterStatus {
  current_version: string;
  is_downloading: boolean;
  is_ready: boolean;
  latest_version?: string;
  download_percent: number;
}

export interface PhoneMicConfig {
  enabled: boolean;
  serial: string;
  source_mode: "mic" | "mic-unprocessed" | "mic-voice-communication" | "mic-camcorder";
  output_device_id?: string | null;
  noise_suppression: number;
  gain: number;
  noise_gate: number;
  muted: boolean;
  auto_sync: boolean;
  sync_offset_ms: number;
}

export interface AudioOutputDevice {
  id: string;
  name: string;
  is_virtual_cable: boolean;
  is_default: boolean;
}

export interface PhoneMicStatus {
  running: boolean;
  streaming: boolean;
  device_serial?: string | null;
  output_device_name?: string | null;
  is_virtual_cable: boolean;
  virtual_cable_detected: boolean;
  peak_level: number;
  voice_detected: boolean;
  packets_processed: number;
  measured_video_latency_ms?: number;
  applied_audio_delay_ms?: number;
  pts_sync_locked?: boolean;
  last_error?: string | null;
  config: PhoneMicConfig;
}

export interface VideoEffectsConfig {
  enabled: boolean;
  preset: string;
  exposure: number;
  brightness: number;
  contrast: number;
  highlights: number;
  shadows: number;
  gamma: number;
  temperature: number;
  tint: number;
  saturation: number;
  vibrance: number;
  sharpness: number;
  skin_smooth: number;
  vignette: number;
  mirror_horizontal: boolean;
  zoom: number;
  pan_x: number;
  pan_y: number;
  bg_blur_mode: "off" | "blur" | "desaturate" | "spotlight" | "image";
  bg_blur_strength: number;
  bg_preset: "office" | "living_room" | "studio" | "minimal_loft" | "custom";
  bg_image_path?: string | null;
  auto_frame: boolean;
  lut_preset: "none" | "kodak_warm" | "fuji_crisp" | "teal_orange" | "matte_film" | "custom";
  lut_path?: string | null;
  lut_intensity: number;
  ring_light_intensity: number;
  ring_light_warmth: number;
  ring_light_size: number;
}

export interface CreatorPipConfig {
  shape: "circle" | "rounded" | "square" | "wide";
  pos_x: number;
  pos_y: number;
  scale: number;
  cam_zoom: number;
  cam_rotation_deg: number;
  cam_flip_h: boolean;
  border_width: number;
  border_color: string;
  shadow_strength: number;
  bg_color: string;
  screen_margin: number;
  screen_radius: number;
}

export interface CreatorStudioConfig {
  serial: string;
  screen_max_size: number;
  screen_fps: number;
  screen_bitrate_mbps: number;
  screen_orientation: string;
  camera_facing: "front" | "back" | "external";
  camera_id?: string | null;
  camera_width: number;
  camera_height: number;
  camera_fps: number;
  output_width: number;
  output_height: number;
  output_fps: number;
  expose_to_vcam: boolean;
  apply_cam_studio_fx: boolean;
  pip: CreatorPipConfig;
}

export interface VirtualCamConfig {
  serial: string;
  camera_facing: string;
  camera_id?: string | null;
  width: number;
  height: number;
  fps: number;
  orientation: string;
  torch: boolean;
  bitrate_mbps: number;
  background_mode: boolean;
  effects?: VideoEffectsConfig;
}

export type VirtualCamState =
  | "not_connected"
  | "device_connected"
  | "initializing"
  | "camera_ready"
  | "streaming"
  | "reconnecting"
  | "temporarily_unavailable"
  | "error";

export interface VirtualCamStatus {
  protocol_version: number;
  service_pid: number;
  state: VirtualCamState;
  vcam_registered: boolean;
  dll_registered: boolean;
  dll_path?: string | null;
  vcam_supported: boolean;
  vcam_backend?: string;
  streaming: boolean;
  test_pattern_active: boolean;
  consumer_count: number;
  device_serial?: string | null;
  device_model?: string | null;
  transport?: string | null;
  camera_facing: string;
  camera_id?: string | null;
  width: number;
  height: number;
  fps: number;
  background_mode: boolean;
  frames_decoded: number;
  frames_dropped: number;
  reconnect_attempts: number;
  shm_path: string;
  last_error?: string | null;
  effects?: VideoEffectsConfig;
  ai_segmentation_ready?: boolean;
  gpu_effects_active?: boolean;
  creator_mode?: boolean;
  native_mirror_mode?: boolean;
  mic?: PhoneMicStatus;
}

export interface NativeMirrorConfig {
  serial: string;
  max_size: number;
  fps: number;
  bitrate_mbps: number;
  codec: string;
  low_latency: boolean;
  audio_route?: "pc" | "both" | "phone";
  enable_control?: boolean;
}

export type NativeMirrorInput =
  | { kind: "touch"; action: number; x: number; y: number; width: number; height: number }
  | { kind: "scroll"; x: number; y: number; width: number; height: number; hscroll: number; vscroll: number }
  | { kind: "keycode"; action: number; keycode: number }
  | { kind: "back_or_screen_on"; action: number }
  | { kind: "text"; text: string };

export interface PreviewFramePayload {
  width: number;
  height: number;
  format: string;
  seq: number;
  data_base64: string;
}

export interface VcamServiceResponse {
  ok: boolean;
  service_running: boolean;
  message?: string | null;
  error?: string | null;
  status?: VirtualCamStatus | null;
  preview?: PreviewFramePayload | null;
  audio_outputs?: AudioOutputDevice[] | null;
}

export interface DiscoveredCamera {
  id: string;
  facing: string;
  description: string;
  sizes?: string[];
  fps_list?: number[];
}

export interface CameraCapabilitiesResponse {
  success: boolean;
  cameras: DiscoveredCamera[];
  sizes: string[];
  error?: string | null;
}

export interface GpuProfileInfo {
  name: string;
  vendor: string;
  architecture: string;
  tier: string;
  dedicated_vram_mb: number;
  shared_mem_mb: number;
  is_integrated_apu: boolean;
  h264_hwdec: boolean;
  hevc_hwdec: boolean;
  av1_hwdec: boolean;
  h264_hwenc: boolean;
  hevc_hwenc: boolean;
  av1_hwenc: boolean;
  recommended_encoder: string;
  recommended_hwdec: string;
  recommended_render_driver: string;
  recommended_bitrate_mbps: number;
  profile_note: string;
}

export interface WindPulseAPI {
  adbStartServer: () => Promise<{ success: boolean; error?: string }>;
  adbDevices: () => Promise<{ success: boolean; devices: DeviceInfo[]; error?: string }>;
  adbConnect: (ip: string) => Promise<{ success: boolean; message?: string; error?: string }>;
  adbTcpip: (serial: string) => Promise<{ success: boolean; message?: string; error?: string }>;
  adbReconnectSaved?: (
    ips: string[],
    force?: boolean
  ) => Promise<{ success: boolean; devices: DeviceInfo[]; error?: string }>;
  adbDisconnect: (serial: string) => Promise<{ success: boolean; error?: string }>;
  adbGetDeviceName: (serial: string) => Promise<{ success: boolean; name: string }>;
  adbPair: (address: string, code: string) => Promise<{ success: boolean; error?: string }>;
  adbWakeUp?: (serial: string) => Promise<{ success: boolean; message?: string; error?: string }>;
  adbMdndServices: () => Promise<{ success: boolean; services?: MdnsService[]; error?: string }>;

  scrcpyStart: (args: string[]) => Promise<{ success: boolean; id?: number; error?: string }>;
  scrcpyStop: (id: number) => Promise<{ success: boolean; error?: string }>;
  scrcpyStopAll: () => Promise<{ success: boolean }>;
  scrcpyActiveCount: () => Promise<{ count: number }>;

  onScrcpyStdout: (cb: (data: ScrcpyEvent) => void) => () => void;
  onScrcpyStderr: (cb: (data: ScrcpyEvent) => void) => () => void;
  onScrcpyClosed: (cb: (data: ScrcpyEvent) => void) => () => void;
  onScrcpyError: (cb: (data: ScrcpyEvent) => void) => () => void;

  checkBinaries: () => Promise<{ scrcpyExists: boolean; adbExists: boolean }>;
  getGpuProfile?: () => Promise<GpuProfileInfo>;

  updaterCheck?: () => Promise<UpdateInfo>;
  updaterStatus?: () => Promise<UpdaterStatus>;
  updaterDownload?: (downloadUrl: string, fileName: string) => Promise<string>;
  updaterApplyAndRestart?: () => Promise<void>;
  updaterOpenInstaller?: () => Promise<void>;

  onUpdaterAvailable?: (cb: (info: UpdateInfo) => void) => () => void;
  onUpdaterProgress?: (cb: (progress: DownloadProgress) => void) => () => void;
  onUpdaterReady?: (cb: (data: { version?: string; installer_path?: string }) => void) => () => void;

  windowMinimize: () => Promise<void>;
  windowMaximize: () => Promise<void>;
  windowClose: () => Promise<void>;
  windowPin: (pin: boolean) => Promise<void>;
  windowStartDragging?: () => Promise<void>;

  vcamGetStatus?: () => Promise<VcamServiceResponse>;
  vcamStart?: (config: VirtualCamConfig) => Promise<VcamServiceResponse>;
  vcamUpdateConfig?: (config: VirtualCamConfig) => Promise<VcamServiceResponse>;
  vcamStop?: () => Promise<VcamServiceResponse>;
  vcamSetTestPattern?: (enabled: boolean, width: number, height: number, fps: number) => Promise<VcamServiceResponse>;
  vcamSetBackgroundMode?: (enabled: boolean) => Promise<VcamServiceResponse>;
  vcamSetVideoEffects?: (effects: VideoEffectsConfig) => Promise<VcamServiceResponse>;
  vcamStartCreatorStudio?: (config: CreatorStudioConfig) => Promise<VcamServiceResponse>;
  vcamUpdateCreatorPip?: (pip: CreatorPipConfig) => Promise<VcamServiceResponse>;
  vcamStopCreatorStudio?: () => Promise<VcamServiceResponse>;
  vcamStartNativeMirror?: (config: NativeMirrorConfig) => Promise<VcamServiceResponse>;
  vcamSendMirrorInput?: (input: NativeMirrorInput) => Promise<VcamServiceResponse>;
  vcamStopNativeMirror?: () => Promise<VcamServiceResponse>;
  vcamStartMic?: (config: PhoneMicConfig) => Promise<VcamServiceResponse>;
  vcamUpdateMicConfig?: (config: PhoneMicConfig) => Promise<VcamServiceResponse>;
  vcamStopMic?: () => Promise<VcamServiceResponse>;
  vcamListAudioOutputs?: () => Promise<VcamServiceResponse>;
  vcamInstallVbCable?: () => Promise<VcamServiceResponse>;
  vcamPickImageFile?: () => Promise<string | null>;
  vcamPickLutFile?: () => Promise<string | null>;
  vcamGetPreviewFrame?: () => Promise<VcamServiceResponse>;
  vcamGetPreviewBinaryUrl?: () => string;
  vcamShutdownService?: () => Promise<VcamServiceResponse>;
  vcamRegisterDll?: () => Promise<VcamServiceResponse>;
  vcamUnregisterDll?: () => Promise<VcamServiceResponse>;
  vcamListCameras?: (serial: string) => Promise<CameraCapabilitiesResponse>;
  vcamOpenPreviewWindow?: () => Promise<void>;
  vcamOpenMiniWindow?: () => Promise<void>;
  vcamToggleRingLightWindow?: (enabled: boolean) => Promise<boolean>;
  onVcamHotkey?: (cb: (action: string) => void) => () => void;
}

declare global {
  interface Window {
    windpulse?: WindPulseAPI;
  }
}
