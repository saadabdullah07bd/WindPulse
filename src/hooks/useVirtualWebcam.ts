import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  DEFAULT_PHONE_MIC_CONFIG,
  DEFAULT_VIDEO_EFFECTS,
  STUDIO_LOOK_PRESETS,
  formatAspectRatio,
  loadSavedVcamPrefs,
  saveVcamPrefs,
  sortResolutionsDesc,
  type VcamSavedPrefs,
} from "@/lib/vcamPrefs";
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

export {
  DEFAULT_PHONE_MIC_CONFIG,
  DEFAULT_VIDEO_EFFECTS,
  STUDIO_LOOK_PRESETS,
  formatAspectRatio,
  sortResolutionsDesc,
};

export function useVirtualWebcam(
  devices: DeviceInfo[],
  selectedDevice: string,
  addLog: (message: string, type?: "info" | "success" | "warning" | "error") => void,
  panelVisible = true
) {
  const initialPrefs = useRef<VcamSavedPrefs | null>(null);
  if (initialPrefs.current === null) {
    initialPrefs.current = loadSavedVcamPrefs();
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
  const [discoveredSizes, setDiscoveredSizes] = useState<string[]>([]);

  const [facing, setFacing] = useState<"back" | "front" | "external">(prefs.facing || "back");
  const [cameraId, setCameraId] = useState<string>(prefs.cameraId || "");
  const [resolution, setResolution] = useState<string>(prefs.resolution || "1920x1080");
  const [fps, setFps] = useState<string>(prefs.fps || "30");
  const [orientation, setOrientation] = useState<string>(prefs.orientation || "Normal");
  const [bitrateMbps, setBitrateMbps] = useState<number>(prefs.bitrateMbps ?? 8);
  const [backgroundMode, setBackgroundMode] = useState<boolean>(prefs.backgroundMode ?? false);
  const [linkMicWithWebcam, setLinkMicWithWebcam] = useState<boolean>(prefs.linkMicWithWebcam ?? false);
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
  const [previewGrid, setPreviewGrid] = useState<boolean>(prefs.previewGrid ?? false);
  const [screenRingLight, setScreenRingLight] = useState(false);

  const pollTimerRef = useRef<ReturnType<typeof setInterval>>();
  const previewTimerRef = useRef<ReturnType<typeof setTimeout>>();
  const effectsPushTimerRef = useRef<ReturnType<typeof setTimeout>>();
  const pendingEffectsRef = useRef<VideoEffectsConfig | null>(null);
  const micPushTimerRef = useRef<ReturnType<typeof setTimeout>>();
  const pendingMicRef = useRef<PhoneMicConfig | null>(null);
  const probedSerialsRef = useRef<Set<string>>(new Set());
  const lastProbedSerialRef = useRef<string>("");

  const hasApi = typeof window !== "undefined" && !!window.windpulse?.vcamGetStatus;

  // Persist all user webcam, studio LUT, ring light, grid & AV sync settings across launches
  useEffect(() => {
    saveVcamPrefs({
      facing,
      cameraId,
      resolution,
      fps,
      orientation,
      bitrateMbps,
      backgroundMode,
      linkMicWithWebcam,
      previewGrid,
      effects,
      mic: { ...micConfig, enabled: false, serial: "" },
    });
  }, [facing, cameraId, resolution, fps, orientation, bitrateMbps, backgroundMode, linkMicWithWebcam, previewGrid, effects, micConfig]);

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

  const isSelectedDeviceConnected = devices.some(
    (d) => d.serial === selectedDevice && d.state === "device"
  );

const CAM_CAPS_STORAGE_KEY = "windpulse-cam-caps-v1";

function loadCachedCameraCaps(serial: string): { cameras: DiscoveredCamera[]; sizes: string[] } | null {
  try {
    if (!serial || typeof localStorage === "undefined") return null;
    const raw = JSON.parse(localStorage.getItem(CAM_CAPS_STORAGE_KEY) || "{}");
    const entry = raw?.[serial];
    if (entry && Array.isArray(entry.cameras) && Array.isArray(entry.sizes)) {
      return { cameras: entry.cameras, sizes: entry.sizes };
    }
  } catch {
    // Ignore storage corruption
  }
  return null;
}

function saveCachedCameraCaps(serial: string, cameras: DiscoveredCamera[], sizes: string[]) {
  try {
    if (!serial || typeof localStorage === "undefined") return;
    const raw = JSON.parse(localStorage.getItem(CAM_CAPS_STORAGE_KEY) || "{}");
    raw[serial] = { cameras, sizes, savedAt: Date.now() };
    const keys = Object.keys(raw);
    if (keys.length > 8) {
      keys.slice(0, keys.length - 8).forEach((k) => delete raw[k]);
    }
    localStorage.setItem(CAM_CAPS_STORAGE_KEY, JSON.stringify(raw));
  } catch {
    // Ignore storage quota errors
  }
}

  const probeCameras = useCallback(
    async (serial: string, force = false) => {
      if (!serial || !window.windpulse?.vcamListCameras) return;
      if (!force) {
        const cached = loadCachedCameraCaps(serial);
        if (cached && (cached.cameras.length > 0 || cached.sizes.length > 0)) {
          setDiscoveredCameras(cached.cameras);
          setDiscoveredSizes(cached.sizes);
        }
        if (probedSerialsRef.current.has(serial)) return;
      }
      try {
        const res = await window.windpulse.vcamListCameras(serial);
        if (
          res.success &&
          ((res.cameras && res.cameras.length > 0) || (res.sizes && res.sizes.length > 0))
        ) {
          probedSerialsRef.current.add(serial);
          const cams = res.cameras || [];
          const sizes = res.sizes || [];
          setDiscoveredCameras(cams);
          setDiscoveredSizes(sizes);
          saveCachedCameraCaps(serial, cams, sizes);
        }
      } catch {
        // Keep current capabilities and allow retry next time
      }
    },
    []
  );

  useEffect(() => {
    if (!selectedDevice) {
      lastProbedSerialRef.current = "";
      setDiscoveredCameras([]);
      setDiscoveredSizes([]);
      return;
    }

    if (lastProbedSerialRef.current !== selectedDevice) {
      const switchedFromOtherPhone = lastProbedSerialRef.current !== "";
      lastProbedSerialRef.current = selectedDevice;
      setDiscoveredCameras([]);
      setDiscoveredSizes([]);
      if (switchedFromOtherPhone) {
        setCameraId("");
      }
    }

    if (isSelectedDeviceConnected) {
      void probeCameras(selectedDevice);
    }
  }, [selectedDevice, isSelectedDeviceConnected, probeCameras]);

  const activeCamera = useMemo(() => {
    if (discoveredCameras.length === 0) return undefined;
    if (cameraId) {
      const byId = discoveredCameras.find((c) => c.id === cameraId);
      if (byId) return byId;
    }
    return (
      discoveredCameras.find((c) => c.facing.toLowerCase() === facing.toLowerCase()) ??
      discoveredCameras[0]
    );
  }, [discoveredCameras, cameraId, facing]);

  const supportedSizes = useMemo(() => {
    const rawSizes =
      activeCamera?.sizes && activeCamera.sizes.length > 0
        ? activeCamera.sizes
        : discoveredSizes;

    const valid = rawSizes.filter((s) => {
      const [wStr, hStr] = s.split("x");
      const w = Number(wStr);
      const h = Number(hStr);
      return (
        w >= 320 &&
        h >= 240 &&
        w <= 3840 &&
        h <= 3840 &&
        w * h <= 3840 * 2160 &&
        w % 2 === 0 &&
        h % 2 === 0
      );
    });

    if (valid.length > 0) {
      return sortResolutionsDesc(Array.from(new Set(valid)));
    }
    return sortResolutionsDesc(["1920x1080", "1280x720"]);
  }, [activeCamera, discoveredSizes]);

  const supportedFps = useMemo(() => {
    const raw = activeCamera?.fps_list ?? [];
    const allowed = raw.filter((v) => [10, 15, 20, 24, 25, 30, 60].includes(v));
    if (allowed.length > 0) {
      return Array.from(new Set(allowed))
        .sort((a, b) => a - b)
        .map(String);
    }
    return ["15", "20", "24", "30", "60"];
  }, [activeCamera]);

  useEffect(() => {
    if (supportedSizes.length > 0 && !supportedSizes.includes(resolution)) {
      const preferred = supportedSizes.includes("1920x1080")
        ? "1920x1080"
        : supportedSizes[0];
      setResolution(preferred);
    }
  }, [supportedSizes, resolution]);

  useEffect(() => {
    if (supportedFps.length > 0 && !supportedFps.includes(fps)) {
      const preferred = supportedFps.includes("30")
        ? "30"
        : supportedFps[supportedFps.length - 1];
      setFps(preferred);
    }
  }, [supportedFps, fps]);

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
        if (linkMicWithWebcam) {
          void startPhoneMic();
        }
      } else {
        const msg = res.error || "Failed to start Virtual Webcam";
        setLastError(msg);
        addLog(`Virtual Webcam error: ${msg}`, "error");
      }
    } finally {
      setBusy(false);
    }
  }, [selectedDevice, devices, buildConfig, addLog, linkMicWithWebcam, startPhoneMic]);

  const stopVirtualWebcam = useCallback(async () => {
    if (!window.windpulse?.vcamStop) return;
    setBusy(true);
    try {
      if (linkMicWithWebcam || status?.mic?.running) {
        await stopPhoneMic();
      }
      const res = await window.windpulse.vcamStop();
      setServiceRunning(res.service_running);
      if (res.status) setStatus(res.status);
      setPreviewEnabled(false);
      addLog("Virtual Webcam stream stopped", "info");
    } finally {
      setBusy(false);
    }
  }, [addLog, linkMicWithWebcam, status?.mic?.running, stopPhoneMic]);

  const toggleLinkMicWithWebcam = useCallback(
    async (enabled: boolean) => {
      setLinkMicWithWebcam(enabled);
      if (enabled && status?.streaming && !status.test_pattern_active && !status.mic?.running) {
        await startPhoneMic();
      } else if (!enabled && status?.mic?.running) {
        await stopPhoneMic();
      }
    },
    [status?.streaming, status?.test_pattern_active, status?.mic?.running, startPhoneMic, stopPhoneMic]
  );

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

  const toggleScreenRingLight = useCallback(async () => {
    if (!window.windpulse?.vcamToggleRingLightWindow) return;
    const next = !screenRingLight;
    try {
      const state = await window.windpulse.vcamToggleRingLightWindow(next);
      setScreenRingLight(state);
    } catch {
      // Ignore overlay toggle errors
    }
  }, [screenRingLight]);

  const openMiniController = useCallback(() => {
    void window.windpulse?.vcamOpenMiniWindow?.();
  }, []);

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

  // Register OS-wide global hotkey actions (Alt+Shift+M / Alt+Shift+B / Alt+Shift+V)
  useEffect(() => {
    const unsub = window.windpulse?.onVcamHotkey?.((action) => {
      if (action === "toggle-mic-mute") {
        updateMicConfig({ muted: !micConfig.muted }, true);
        addLog(`Hotkey: Phone Mic ${!micConfig.muted ? "muted" : "unmuted"}`, "info");
      } else if (action === "toggle-blur") {
        const isBlurred = effects.enabled && effects.bg_blur_mode !== "off";
        if (isBlurred) {
          updateEffects({ bg_blur_mode: "off" }, { immediate: true });
          addLog("Hotkey: AI Background Blur disabled", "info");
        } else {
          updateEffects({ enabled: true, bg_blur_mode: "blur" }, { immediate: true });
          addLog("Hotkey: AI Portrait Bokeh enabled", "info");
        }
      } else if (action === "toggle-stream") {
        if (status?.streaming) {
          void stopVirtualWebcam();
        } else {
          void startVirtualWebcam();
        }
      }
    });
    return () => {
      if (unsub) unsub();
    };
  }, [micConfig.muted, effects.enabled, effects.bg_blur_mode, status?.streaming, updateMicConfig, updateEffects, stopVirtualWebcam, startVirtualWebcam, addLog]);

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
    supportedFps,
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
    linkMicWithWebcam,
    toggleLinkMicWithWebcam,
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
    screenRingLight,
    toggleScreenRingLight,
    openMiniController,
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
