import { useCallback, useEffect, useRef, useState } from "react";
import type {
  AudioOutputDevice,
  DeviceInfo,
  DiscoveredCamera,
  PhoneMicConfig,
  PreviewFramePayload,
  VideoEffectsConfig,
  VirtualCamConfig,
  VirtualCamState,
  VirtualCamStatus,
} from "@/types/windpulse";

const VCAM_PREFS_KEY = "windpulse_vcam_prefs_v1";

export const DEFAULT_VIDEO_EFFECTS: VideoEffectsConfig = {
  enabled: false,
  preset: "off",
  exposure: 0,
  brightness: 0,
  contrast: 1,
  highlights: 0,
  shadows: 0,
  gamma: 1,
  temperature: 0,
  tint: 0,
  saturation: 1,
  vibrance: 0,
  sharpness: 0,
  skin_smooth: 0,
  vignette: 0,
  mirror_horizontal: false,
  zoom: 1,
  pan_x: 0,
  pan_y: 0,
  bg_blur_mode: "off",
  bg_blur_strength: 0.55,
  bg_preset: "office",
  bg_image_path: null,
  auto_frame: false,
};

export const DEFAULT_PHONE_MIC_CONFIG: PhoneMicConfig = {
  enabled: false,
  serial: "",
  source_mode: "mic-unprocessed",
  output_device_id: null,
  noise_suppression: 0.85,
  gain: 1.25,
  noise_gate: 0.25,
  muted: false,
  auto_sync: true,
  sync_offset_ms: 0,
};

export interface StudioLookPreset {
  id: string;
  label: string;
  patch: Partial<VideoEffectsConfig>;
}

export const STUDIO_LOOK_PRESETS: StudioLookPreset[] = [
  {
    id: "off",
    label: "Natural",
    patch: { ...DEFAULT_VIDEO_EFFECTS, enabled: false, preset: "off" },
  },
  {
    id: "studio_pro",
    label: "Studio Pro",
    patch: {
      ...DEFAULT_VIDEO_EFFECTS,
      enabled: true,
      preset: "studio_pro",
      exposure: 0.12,
      contrast: 1.1,
      highlights: -0.12,
      shadows: 0.18,
      temperature: 0.08,
      vibrance: 0.16,
      sharpness: 0.35,
      skin_smooth: 0.18,
      vignette: 0.16,
    },
  },
  {
    id: "portrait_bokeh",
    label: "DSLR Portrait",
    patch: {
      ...DEFAULT_VIDEO_EFFECTS,
      enabled: true,
      preset: "portrait_bokeh",
      exposure: 0.1,
      contrast: 1.08,
      highlights: -0.08,
      shadows: 0.14,
      temperature: 0.06,
      vibrance: 0.14,
      sharpness: 0.28,
      skin_smooth: 0.22,
      vignette: 0.22,
      bg_blur_mode: "blur",
      bg_blur_strength: 0.65,
    },
  },
  {
    id: "office_bg",
    label: "Modern Office",
    patch: {
      ...DEFAULT_VIDEO_EFFECTS,
      enabled: true,
      preset: "office_bg",
      exposure: 0.08,
      contrast: 1.08,
      shadows: 0.15,
      temperature: 0.05,
      vibrance: 0.12,
      sharpness: 0.25,
      bg_blur_mode: "image",
      bg_preset: "office",
      bg_blur_strength: 0.2,
    },
  },
  {
    id: "living_bg",
    label: "Living Room",
    patch: {
      ...DEFAULT_VIDEO_EFFECTS,
      enabled: true,
      preset: "living_bg",
      exposure: 0.1,
      contrast: 1.06,
      shadows: 0.16,
      temperature: 0.12,
      vibrance: 0.1,
      skin_smooth: 0.15,
      bg_blur_mode: "image",
      bg_preset: "living_room",
      bg_blur_strength: 0.2,
    },
  },
  {
    id: "studio_bg",
    label: "Creator Loft",
    patch: {
      ...DEFAULT_VIDEO_EFFECTS,
      enabled: true,
      preset: "studio_bg",
      exposure: 0.06,
      contrast: 1.14,
      highlights: -0.1,
      shadows: 0.12,
      vibrance: 0.18,
      sharpness: 0.35,
      vignette: 0.2,
      bg_blur_mode: "image",
      bg_preset: "studio",
      bg_blur_strength: 0.15,
    },
  },
  {
    id: "warm_golden",
    label: "Warm Golden",
    patch: {
      ...DEFAULT_VIDEO_EFFECTS,
      enabled: true,
      preset: "warm_golden",
      exposure: 0.14,
      contrast: 1.06,
      shadows: 0.22,
      temperature: 0.24,
      tint: 0.04,
      vibrance: 0.18,
      skin_smooth: 0.25,
      vignette: 0.15,
    },
  },
  {
    id: "crisp_meeting",
    label: "Crisp Meeting",
    patch: {
      ...DEFAULT_VIDEO_EFFECTS,
      enabled: true,
      preset: "crisp_meeting",
      exposure: 0.08,
      contrast: 1.14,
      highlights: -0.15,
      shadows: 0.2,
      temperature: -0.04,
      sharpness: 0.45,
    },
  },
  {
    id: "low_light",
    label: "Low Light",
    patch: {
      ...DEFAULT_VIDEO_EFFECTS,
      enabled: true,
      preset: "low_light",
      exposure: 0.45,
      brightness: 0.04,
      contrast: 1.06,
      highlights: -0.18,
      shadows: 0.38,
      gamma: 1.12,
      skin_smooth: 0.32,
      sharpness: 0.2,
    },
  },
  {
    id: "spotlight",
    label: "Spotlight",
    patch: {
      ...DEFAULT_VIDEO_EFFECTS,
      enabled: true,
      preset: "spotlight",
      exposure: 0.08,
      contrast: 1.14,
      highlights: -0.1,
      shadows: 0.12,
      sharpness: 0.3,
      bg_blur_mode: "spotlight",
      bg_blur_strength: 0.62,
    },
  },
  {
    id: "cinema",
    label: "Cinema",
    patch: {
      ...DEFAULT_VIDEO_EFFECTS,
      enabled: true,
      preset: "cinema",
      exposure: -0.05,
      contrast: 1.22,
      highlights: -0.2,
      shadows: -0.08,
      temperature: 0.14,
      vibrance: 0.18,
      sharpness: 0.24,
      vignette: 0.34,
      bg_blur_mode: "blur",
      bg_blur_strength: 0.38,
    },
  },
  {
    id: "bw_noir",
    label: "B&W Noir",
    patch: {
      ...DEFAULT_VIDEO_EFFECTS,
      enabled: true,
      preset: "bw_noir",
      exposure: 0.05,
      contrast: 1.3,
      highlights: -0.12,
      shadows: -0.1,
      saturation: 0,
      sharpness: 0.35,
      vignette: 0.4,
    },
  },
];

interface VcamSavedPrefs {
  prefsVersion?: number;
  facing?: "back" | "front" | "external";
  cameraId?: string;
  resolution?: string;
  fps?: string;
  orientation?: string;
  bitrateMbps?: number;
  backgroundMode?: boolean;
  effects?: Partial<VideoEffectsConfig>;
  mic?: Partial<PhoneMicConfig>;
}

function loadSavedPrefs(): VcamSavedPrefs {
  try {
    if (typeof localStorage === "undefined") return {};
    const raw = localStorage.getItem(VCAM_PREFS_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as VcamSavedPrefs;
    if ((parsed.prefsVersion ?? 1) < 2) {
      // Reset backgroundMode to OFF by default once on upgrade
      parsed.backgroundMode = false;
      parsed.prefsVersion = 2;
    }
    return parsed;
  } catch {
    return {};
  }
}

function savePrefs(prefs: VcamSavedPrefs) {
  try {
    if (typeof localStorage === "undefined") return;
    localStorage.setItem(VCAM_PREFS_KEY, JSON.stringify(prefs));
  } catch {
    // Ignore storage errors
  }
}

export function sortResolutionsDesc(sizes: string[]): string[] {
  const unique = Array.from(new Set(sizes)).filter((s) => /^\d+x\d+$/.test(s));
  return unique.sort((a, b) => {
    const [aw, ah] = a.split("x").map(Number);
    const [bw, bh] = b.split("x").map(Number);
    const areaDiff = bw * bh - aw * ah;
    if (areaDiff !== 0) return areaDiff;
    return bw - aw;
  });
}

export function formatAspectRatio(resolution: string): string {
  const [wStr, hStr] = resolution.split("x");
  const w = Number(wStr);
  const h = Number(hStr);
  if (!w || !h) return "";

  const ratio = w / h;
  const known: Array<[number, string]> = [
    [16 / 9, "16:9"],
    [4 / 3, "4:3"],
    [3 / 2, "3:2"],
    [1, "1:1"],
    [16 / 10, "16:10"],
    [21 / 9, "21:9"],
    [19.5 / 9, "19.5:9"],
    [20 / 9, "20:9"],
    [18 / 9, "18:9"],
    [11 / 9, "11:9"],
    [9 / 16, "9:16"],
  ];
  for (const [val, label] of known) {
    if (Math.abs(ratio - val) < 0.03) return label;
  }

  const gcd = (a: number, b: number): number => (b === 0 ? a : gcd(b, a % b));
  const d = gcd(w, h);
  const rw = w / d;
  const rh = h / d;
  if (rw <= 32 && rh <= 32) return `${rw}:${rh}`;
  return `${ratio.toFixed(2)}:1`;
}

export function useVirtualWebcam(
  devices: DeviceInfo[],
  selectedDevice: string,
  addLog: (message: string, type?: "info" | "success" | "warning" | "error") => void,
  panelVisible = true
) {
  const initialPrefs = useRef<VcamSavedPrefs | null>(null);
  if (initialPrefs.current === null) {
    initialPrefs.current = loadSavedPrefs();
  }
  const prefs = initialPrefs.current;

  const [status, setStatus] = useState<VirtualCamStatus | null>(null);
  const [serviceRunning, setServiceRunning] = useState(false);
  const [busy, setBusy] = useState(false);
  const [lastError, setLastError] = useState<string | null>(null);
  const [previewEnabled, setPreviewEnabled] = useState(false);
  const [previewFrame, setPreviewFrame] = useState<PreviewFramePayload | null>(null);
  const [webglFallback, setWebglFallback] = useState(false);
  const [discoveredCameras, setDiscoveredCameras] = useState<DiscoveredCamera[]>([]);
  const [supportedSizes, setSupportedSizes] = useState<string[]>(
    sortResolutionsDesc(["1920x1080", "1280x720"])
  );

  const [facing, setFacing] = useState<"back" | "front" | "external">(prefs.facing || "back");
  const [cameraId, setCameraId] = useState<string>(prefs.cameraId || "");
  const [resolution, setResolution] = useState<string>(prefs.resolution || "1920x1080");
  const [fps, setFps] = useState<string>(prefs.fps || "30");
  const [orientation, setOrientation] = useState<string>(prefs.orientation || "Normal");
  const [bitrateMbps, setBitrateMbps] = useState<number>(prefs.bitrateMbps ?? 8);
  const [backgroundMode, setBackgroundMode] = useState<boolean>(prefs.backgroundMode ?? false);
  const [effects, setEffects] = useState<VideoEffectsConfig>({
    ...DEFAULT_VIDEO_EFFECTS,
    ...(prefs.effects || {}),
  });
  const [micConfig, setMicConfig] = useState<PhoneMicConfig>({
    ...DEFAULT_PHONE_MIC_CONFIG,
    ...(prefs.mic || {}),
  });
  const [audioOutputs, setAudioOutputs] = useState<AudioOutputDevice[]>([]);
  const [micBusy, setMicBusy] = useState(false);
  const [previewGrid, setPreviewGrid] = useState(false);

  const pollTimerRef = useRef<ReturnType<typeof setInterval>>();
  const previewTimerRef = useRef<ReturnType<typeof setTimeout>>();
  const effectsPushTimerRef = useRef<ReturnType<typeof setTimeout>>();
  const pendingEffectsRef = useRef<VideoEffectsConfig | null>(null);
  const micPushTimerRef = useRef<ReturnType<typeof setTimeout>>();
  const pendingMicRef = useRef<PhoneMicConfig | null>(null);
  const probedSerialsRef = useRef<Set<string>>(new Set());

  const hasApi = typeof window !== "undefined" && !!window.windpulse?.vcamGetStatus;

  // Persist user webcam settings across app launches
  useEffect(() => {
    savePrefs({
      prefsVersion: 2,
      facing,
      cameraId,
      resolution,
      fps,
      orientation,
      bitrateMbps,
      backgroundMode,
      effects,
      mic: { ...micConfig, enabled: false, serial: "" },
    });
  }, [facing, cameraId, resolution, fps, orientation, bitrateMbps, backgroundMode, effects, micConfig]);

  useEffect(() => {
    return () => {
      if (effectsPushTimerRef.current) clearTimeout(effectsPushTimerRef.current);
      if (micPushTimerRef.current) clearTimeout(micPushTimerRef.current);
    };
  }, []);

  const refreshStatus = useCallback(async () => {
    if (!window.windpulse?.vcamGetStatus) return;
    try {
      const res = await window.windpulse.vcamGetStatus();
      setServiceRunning(res.service_running);
      if (res.status) {
        setStatus(res.status);
        if (res.status.last_error) {
          setLastError(res.status.last_error);
        } else if (res.ok) {
          setLastError(null);
        }
      } else if (!res.ok && res.error) {
        setLastError(res.error);
      }
    } catch (err) {
      setLastError(err instanceof Error ? err.message : String(err));
    }
  }, []);

  useEffect(() => {
    if (!hasApi) return;
    refreshStatus();
    pollTimerRef.current = setInterval(refreshStatus, 2000);
    return () => {
      if (pollTimerRef.current) clearInterval(pollTimerRef.current);
    };
  }, [hasApi, refreshStatus]);

  const previewBinaryUrl =
    !webglFallback && typeof window !== "undefined"
      ? window.windpulse?.vcamGetPreviewBinaryUrl?.()
      : undefined;

  useEffect(() => {
    if (!previewEnabled || !panelVisible || previewBinaryUrl || !window.windpulse?.vcamGetPreviewFrame) {
      if (previewTimerRef.current) clearTimeout(previewTimerRef.current);
      if (!previewEnabled) setPreviewFrame(null);
      return;
    }
    const cancelled = { current: false };
    const loop = async () => {
      try {
        if (typeof document === "undefined" || !document.hidden) {
          const res = await window.windpulse?.vcamGetPreviewFrame?.();
          if (!cancelled.current && res?.preview) {
            setPreviewFrame(res.preview);
          }
        }
      } catch {
        // Ignore transient preview errors
      }
      if (!cancelled.current) {
        previewTimerRef.current = setTimeout(loop, 50);
      }
    };
    loop();
    return () => {
      cancelled.current = true;
      if (previewTimerRef.current) clearTimeout(previewTimerRef.current);
    };
  }, [previewEnabled, panelVisible, previewBinaryUrl]);

  const probeCameras = useCallback(
    async (serial: string, force = false) => {
      if (!serial || !window.windpulse?.vcamListCameras) return;
      if (!force && probedSerialsRef.current.has(serial)) return;
      probedSerialsRef.current.add(serial);
      try {
        const res = await window.windpulse.vcamListCameras(serial);
        if (res.success) {
          setDiscoveredCameras(res.cameras);
          const filteredSizes = res.sizes.filter((s) => {
            const [wStr, hStr] = s.split("x");
            const w = Number(wStr);
            const h = Number(hStr);
            return w >= 320 && w <= 1920 && h >= 240 && h <= 1080 && w % 2 === 0 && h % 2 === 0;
          });
          if (filteredSizes.length > 0) {
            const merged = sortResolutionsDesc(["1920x1080", "1280x720", ...filteredSizes]);
            setSupportedSizes(merged);
            setResolution((prev) => (merged.includes(prev) ? prev : merged[0]));
          }
        }
      } catch {
        // Keep defaults
      }
    },
    []
  );

  useEffect(() => {
    const dev = devices.find((d) => d.serial === selectedDevice && d.state === "device");
    if (dev) {
      probeCameras(dev.serial);
    }
  }, [devices, selectedDevice, probeCameras]);

  const buildConfig = useCallback(
    (overrides?: Partial<{
      facing: "back" | "front" | "external";
      cameraId: string;
      resolution: string;
      fps: string;
      orientation: string;
      bitrateMbps: number;
    }>): VirtualCamConfig => {
      const nextRes = overrides?.resolution ?? resolution;
      const [wStr, hStr] = nextRes.split("x");
      const nextId = overrides?.cameraId !== undefined ? overrides.cameraId : cameraId;
      return {
        serial: selectedDevice,
        camera_facing: overrides?.facing ?? facing,
        camera_id: nextId ? nextId : null,
        width: Number(wStr) || 1280,
        height: Number(hStr) || 720,
        fps: Number(overrides?.fps ?? fps) || 30,
        orientation: overrides?.orientation ?? orientation,
        torch: false,
        bitrate_mbps: overrides?.bitrateMbps ?? bitrateMbps,
        background_mode: backgroundMode,
        effects,
      };
    },
    [selectedDevice, facing, cameraId, resolution, fps, orientation, bitrateMbps, backgroundMode, effects]
  );

  const pushLiveEffects = useCallback(
    (next: VideoEffectsConfig, immediate = false) => {
      if (!serviceRunning || !window.windpulse?.vcamSetVideoEffects) return;
      pendingEffectsRef.current = next;
      if (immediate) {
        if (effectsPushTimerRef.current) {
          clearTimeout(effectsPushTimerRef.current);
          effectsPushTimerRef.current = undefined;
        }
        void window.windpulse.vcamSetVideoEffects(next).then((res) => {
          if (res.status) setStatus(res.status);
        });
        return;
      }
      if (!effectsPushTimerRef.current) {
        effectsPushTimerRef.current = setTimeout(() => {
          effectsPushTimerRef.current = undefined;
          const payload = pendingEffectsRef.current;
          if (!payload || !window.windpulse?.vcamSetVideoEffects) return;
          void window.windpulse.vcamSetVideoEffects(payload).then((res) => {
            if (res.status) setStatus(res.status);
          });
        }, 32);
      }
    },
    [serviceRunning]
  );

  const updateEffects = useCallback(
    (patch: Partial<VideoEffectsConfig>, options?: { preset?: string; immediate?: boolean }) => {
      setEffects((prev) => {
        const next: VideoEffectsConfig = {
          ...prev,
          ...patch,
          enabled: patch.enabled !== undefined ? patch.enabled : true,
          preset: options?.preset ?? patch.preset ?? "custom",
        };
        pushLiveEffects(next, options?.immediate);
        return next;
      });
    },
    [pushLiveEffects]
  );

  const applyStudioPreset = useCallback(
    (presetId: string) => {
      const found = STUDIO_LOOK_PRESETS.find((p) => p.id === presetId);
      if (!found) return;
      const next: VideoEffectsConfig = {
        ...DEFAULT_VIDEO_EFFECTS,
        ...found.patch,
      };
      setEffects(next);
      pushLiveEffects(next, true);
    },
    [pushLiveEffects]
  );

  const resetEffects = useCallback(() => {
    const next: VideoEffectsConfig = { ...DEFAULT_VIDEO_EFFECTS };
    setEffects(next);
    pushLiveEffects(next, true);
  }, [pushLiveEffects]);

  const refreshAudioOutputs = useCallback(async () => {
    if (!window.windpulse?.vcamListAudioOutputs) return;
    try {
      const res = await window.windpulse.vcamListAudioOutputs();
      if (res.audio_outputs) {
        setAudioOutputs(res.audio_outputs);
      }
      if (res.status) {
        setStatus(res.status);
        setServiceRunning(res.service_running);
      }
    } catch {
      // Ignore transient query failures
    }
  }, []);

  const updateMicConfig = useCallback(
    (patch: Partial<PhoneMicConfig>, immediate = false) => {
      setMicConfig((prev) => {
        const next: PhoneMicConfig = {
          ...prev,
          ...patch,
          serial: patch.serial ?? (selectedDevice || prev.serial),
        };
        if (status?.mic?.running && window.windpulse?.vcamUpdateMicConfig) {
          pendingMicRef.current = next;
          if (immediate) {
            if (micPushTimerRef.current) {
              clearTimeout(micPushTimerRef.current);
              micPushTimerRef.current = undefined;
            }
            void window.windpulse.vcamUpdateMicConfig(next).then((res) => {
              if (res.status) setStatus(res.status);
            });
          } else if (!micPushTimerRef.current) {
            micPushTimerRef.current = setTimeout(() => {
              micPushTimerRef.current = undefined;
              const p = pendingMicRef.current;
              if (p && window.windpulse?.vcamUpdateMicConfig) {
                void window.windpulse.vcamUpdateMicConfig(p).then((res) => {
                  if (res.status) setStatus(res.status);
                });
              }
            }, 35);
          }
        }
        return next;
      });
    },
    [selectedDevice, status?.mic?.running]
  );

  const startPhoneMic = useCallback(async () => {
    if (!window.windpulse?.vcamStartMic) return;
    if (!selectedDevice) {
      addLog("Phone Mic: select an authorized Android device first", "error");
      return;
    }
    setMicBusy(true);
    try {
      const cfg: PhoneMicConfig = {
        ...micConfig,
        enabled: true,
        serial: selectedDevice,
      };
      setMicConfig(cfg);
      const res = await window.windpulse.vcamStartMic(cfg);
      setServiceRunning(res.service_running);
      if (res.status) setStatus(res.status);
      if (res.ok) {
        addLog("Phone Microphone streaming with RNNoise noise cancellation", "success");
        void refreshAudioOutputs();
      } else if (res.error) {
        addLog(`Phone Microphone error: ${res.error}`, "error");
      }
    } finally {
      setMicBusy(false);
    }
  }, [selectedDevice, micConfig, addLog, refreshAudioOutputs]);

  const stopPhoneMic = useCallback(async () => {
    if (!window.windpulse?.vcamStopMic) return;
    setMicBusy(true);
    try {
      const res = await window.windpulse.vcamStopMic();
      if (res.status) setStatus(res.status);
      setMicConfig((prev) => ({ ...prev, enabled: false }));
      addLog("Phone Microphone stopped", "info");
    } finally {
      setMicBusy(false);
    }
  }, [addLog]);

  const installVbCable = useCallback(async () => {
    if (!window.windpulse?.vcamInstallVbCable) return;
    setMicBusy(true);
    try {
      addLog("Installing VB-Audio Virtual Cable (Windows Virtual Microphone driver)...", "info");
      const res = await window.windpulse.vcamInstallVbCable();
      if (res.ok) {
        addLog(res.message || "VB-Audio Virtual Cable installed", "success");
        await refreshAudioOutputs();
      } else if (res.error) {
        addLog(res.error, "warning");
      }
    } finally {
      setMicBusy(false);
    }
  }, [addLog, refreshAudioOutputs]);

  const applyLiveUpdate = useCallback(
    async (cfg: VirtualCamConfig) => {
      if (!status?.streaming || status.test_pattern_active || !window.windpulse?.vcamUpdateConfig || !cfg.serial) {
        return;
      }
      setBusy(true);
      setLastError(null);
      try {
        const res = await window.windpulse.vcamUpdateConfig(cfg);
        setServiceRunning(res.service_running);
        if (res.status) setStatus(res.status);
        if (!res.ok && res.error) {
          setLastError(res.error);
          addLog(`Virtual Webcam config update error: ${res.error}`, "error");
        }
      } finally {
        setBusy(false);
      }
    },
    [status?.streaming, status?.test_pattern_active, addLog]
  );

  const handleSetFacing = useCallback(
    (nextFacing: "back" | "front" | "external") => {
      setFacing(nextFacing);
      setCameraId("");
      void applyLiveUpdate(buildConfig({ facing: nextFacing, cameraId: "" }));
    },
    [applyLiveUpdate, buildConfig]
  );

  const handleSetCameraId = useCallback(
    (nextId: string) => {
      const matched = discoveredCameras.find((c) => c.id === nextId);
      const nextFacing = (matched?.facing as "back" | "front" | "external" | undefined) ?? facing;
      setCameraId(nextId);
      if (matched && (matched.facing === "back" || matched.facing === "front" || matched.facing === "external")) {
        setFacing(matched.facing);
      }
      void applyLiveUpdate(buildConfig({ cameraId: nextId, facing: nextFacing }));
    },
    [discoveredCameras, facing, applyLiveUpdate, buildConfig]
  );

  const handleSetResolution = useCallback(
    (nextRes: string) => {
      setResolution(nextRes);
      void applyLiveUpdate(buildConfig({ resolution: nextRes }));
    },
    [applyLiveUpdate, buildConfig]
  );

  const handleSetFps = useCallback(
    (nextFps: string) => {
      setFps(nextFps);
      void applyLiveUpdate(buildConfig({ fps: nextFps }));
    },
    [applyLiveUpdate, buildConfig]
  );

  const handleSetOrientation = useCallback(
    (nextOrient: string) => {
      setOrientation(nextOrient);
      void applyLiveUpdate(buildConfig({ orientation: nextOrient }));
    },
    [applyLiveUpdate, buildConfig]
  );

  const startVirtualWebcam = useCallback(async () => {
    if (!window.windpulse?.vcamStart) return;
    if (!selectedDevice) {
      setLastError("Select an authorized Android device first");
      addLog("Virtual Webcam: no device selected", "error");
      return;
    }
    const dev = devices.find((d) => d.serial === selectedDevice);
    if (dev?.state === "unauthorized") {
      setLastError("Device is unauthorized. Accept USB debugging on your phone.");
      addLog("Virtual Webcam: device is unauthorized", "error");
      return;
    }

    setBusy(true);
    setLastError(null);
    try {
      const cfg = buildConfig();
      addLog(`Starting Virtual Webcam (${cfg.width}x${cfg.height} @ ${cfg.fps} FPS, ${cfg.camera_facing})...`, "info");
      const res = await window.windpulse.vcamStart(cfg);
      setServiceRunning(res.service_running);
      if (res.status) setStatus(res.status);
      if (res.ok) {
        addLog("Virtual Webcam service initialized ('WindPulse Virtual Camera')", "success");
      } else {
        const msg = res.error || "Failed to start Virtual Webcam";
        setLastError(msg);
        addLog(`Virtual Webcam error: ${msg}`, "error");
      }
    } finally {
      setBusy(false);
    }
  }, [selectedDevice, devices, buildConfig, addLog]);

  const stopVirtualWebcam = useCallback(async () => {
    if (!window.windpulse?.vcamStop) return;
    setBusy(true);
    try {
      const res = await window.windpulse.vcamStop();
      setServiceRunning(res.service_running);
      if (res.status) setStatus(res.status);
      setPreviewEnabled(false);
      addLog("Virtual Webcam stream stopped", "info");
    } finally {
      setBusy(false);
    }
  }, [addLog]);

  const toggleTestPattern = useCallback(
    async (enable: boolean) => {
      if (!window.windpulse?.vcamSetTestPattern) return;
      setBusy(true);
      setLastError(null);
      try {
        const [wStr, hStr] = resolution.split("x");
        const w = Number(wStr) || 1280;
        const h = Number(hStr) || 720;
        const f = Number(fps) || 30;
        const res = await window.windpulse.vcamSetTestPattern(enable, w, h, f);
        setServiceRunning(res.service_running);
        if (res.status) setStatus(res.status);
      } finally {
        setBusy(false);
      }
    },
    [resolution, fps]
  );

  const updateBackgroundMode = useCallback(
    async (enabled: boolean) => {
      setBackgroundMode(enabled);
      if (window.windpulse?.vcamSetBackgroundMode && serviceRunning) {
        const res = await window.windpulse.vcamSetBackgroundMode(enabled);
        if (res.status) setStatus(res.status);
      }
    },
    [serviceRunning]
  );

  const shutdownService = useCallback(async () => {
    if (!window.windpulse?.vcamShutdownService) return;
    setBusy(true);
    try {
      const res = await window.windpulse.vcamShutdownService();
      setServiceRunning(res.service_running);
      if (res.status) setStatus(res.status);
      setPreviewEnabled(false);
      addLog("Background Virtual Camera service stopped", "warning");
    } finally {
      setBusy(false);
    }
  }, [addLog]);

  const registerDll = useCallback(async () => {
    if (!window.windpulse?.vcamRegisterDll) return;
    setBusy(true);
    setLastError(null);
    try {
      addLog("Registering Windows 11 Virtual Camera COM driver (UAC prompt)...", "info");
      const res = await window.windpulse.vcamRegisterDll();
      if (res.status) setStatus(res.status);
      if (res.ok && res.status?.dll_registered) {
        addLog("Virtual Camera COM DLL registered in Windows 11", "success");
      } else {
        const err = res.error || "COM DLL registration did not complete";
        setLastError(err);
        addLog(`Registration error: ${err}`, "error");
      }
    } finally {
      setBusy(false);
    }
  }, [addLog]);

  const unregisterDll = useCallback(async () => {
    if (!window.windpulse?.vcamUnregisterDll) return;
    setBusy(true);
    try {
      const res = await window.windpulse.vcamUnregisterDll();
      if (res.status) setStatus(res.status);
      if (res.ok) addLog("Virtual Camera COM DLL unregistered", "info");
      else if (res.error) setLastError(res.error);
    } finally {
      setBusy(false);
    }
  }, [addLog]);

  const effectiveState: VirtualCamState = (() => {
    if (lastError && status?.state === "error") return "error";
    if (status?.streaming) return "streaming";
    if (status?.state === "reconnecting") return "reconnecting";
    if (status?.state === "temporarily_unavailable") return "temporarily_unavailable";
    if (status?.state === "initializing") return "initializing";
    if (status?.vcam_registered) return "camera_ready";
    const activeDev = devices.find((d) => d.serial === selectedDevice && d.state === "device");
    if (activeDev) return "device_connected";
    return "not_connected";
  })();

  return {
    hasApi,
    status,
    serviceRunning,
    effectiveState,
    busy,
    lastError,
    previewEnabled,
    setPreviewEnabled,
    previewFrame,
    previewBinaryUrl,
    onPreviewFallback: useCallback(() => setWebglFallback(true), []),
    discoveredCameras,
    supportedSizes,
    facing,
    setFacing: handleSetFacing,
    cameraId,
    setCameraId: handleSetCameraId,
    resolution,
    setResolution: handleSetResolution,
    fps,
    setFps: handleSetFps,
    orientation,
    setOrientation: handleSetOrientation,
    bitrateMbps,
    setBitrateMbps,
    backgroundMode,
    updateBackgroundMode,
    effects,
    updateEffects,
    applyStudioPreset,
    resetEffects,
    micConfig,
    audioOutputs,
    micBusy,
    refreshAudioOutputs,
    updateMicConfig,
    startPhoneMic,
    stopPhoneMic,
    installVbCable,
    previewGrid,
    setPreviewGrid,
    startVirtualWebcam,
    stopVirtualWebcam,
    toggleTestPattern,
    shutdownService,
    registerDll,
    unregisterDll,
    refreshStatus,
    probeCameras,
  };
}
