import { useCallback, useEffect, useRef, useState } from "react";
import type {
  DeviceInfo,
  DiscoveredCamera,
  PreviewFramePayload,
  VirtualCamConfig,
  VirtualCamState,
  VirtualCamStatus,
} from "@/types/windpulse";

export function useVirtualWebcam(
  devices: DeviceInfo[],
  selectedDevice: string,
  addLog: (message: string, type?: "info" | "success" | "warning" | "error") => void
) {
  const [status, setStatus] = useState<VirtualCamStatus | null>(null);
  const [serviceRunning, setServiceRunning] = useState(false);
  const [busy, setBusy] = useState(false);
  const [lastError, setLastError] = useState<string | null>(null);
  const [previewEnabled, setPreviewEnabled] = useState(false);
  const [previewFrame, setPreviewFrame] = useState<PreviewFramePayload | null>(null);
  const [discoveredCameras, setDiscoveredCameras] = useState<DiscoveredCamera[]>([]);
  const [supportedSizes, setSupportedSizes] = useState<string[]>(["1280x720", "1920x1080"]);

  const [facing, setFacing] = useState<"back" | "front" | "external">("back");
  const [cameraId, setCameraId] = useState<string>("");
  const [resolution, setResolution] = useState<string>("1280x720");
  const [fps, setFps] = useState<string>("30");
  const [orientation, setOrientation] = useState<string>("Normal");
  const [bitrateMbps, setBitrateMbps] = useState<number>(12);
  const [backgroundMode, setBackgroundMode] = useState<boolean>(true);

  const pollTimerRef = useRef<ReturnType<typeof setInterval>>();
  const previewTimerRef = useRef<ReturnType<typeof setInterval>>();

  const hasApi = typeof window !== "undefined" && !!window.windpulse?.vcamGetStatus;

  const refreshStatus = useCallback(async () => {
    if (!window.windpulse?.vcamGetStatus) return;
    try {
      const res = await window.windpulse.vcamGetStatus();
      setServiceRunning(res.service_running);
      if (res.status) {
        setStatus(res.status);
        setBackgroundMode(res.status.background_mode);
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
    pollTimerRef.current = setInterval(refreshStatus, 1500);
    return () => {
      if (pollTimerRef.current) clearInterval(pollTimerRef.current);
    };
  }, [hasApi, refreshStatus]);

  useEffect(() => {
    if (!previewEnabled || !window.windpulse?.vcamGetPreviewFrame) {
      if (previewTimerRef.current) clearTimeout(previewTimerRef.current);
      setPreviewFrame(null);
      return;
    }
    let cancelled = { current: false };
    const loop = async () => {
      try {
        const res = await window.windpulse?.vcamGetPreviewFrame?.();
        if (!cancelled.current && res?.preview) {
          setPreviewFrame(res.preview);
        }
      } catch {
        // Ignore transient preview errors
      }
      if (!cancelled.current) {
        previewTimerRef.current = setTimeout(loop, 33);
      }
    };
    loop();
    return () => {
      cancelled.current = true;
      if (previewTimerRef.current) clearTimeout(previewTimerRef.current);
    };
  }, [previewEnabled]);

  const probeCameras = useCallback(
    async (serial: string) => {
      if (!serial || !window.windpulse?.vcamListCameras) return;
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
            const merged = Array.from(new Set(["1280x720", "1920x1080", ...filteredSizes]));
            setSupportedSizes(merged);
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
      };
    },
    [selectedDevice, facing, cameraId, resolution, fps, orientation, bitrateMbps, backgroundMode]
  );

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
      // Clear pinned cameraId so camera_facing actually takes effect (e.g. front doesn't stay pinned to camera_id=0)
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
        if (res.ok) {
          addLog(enable ? "Virtual Webcam test pattern active" : "Virtual Webcam test pattern stopped", "info");
        } else if (res.error) {
          setLastError(res.error);
          addLog(`Test pattern error: ${res.error}`, "error");
        }
      } finally {
        setBusy(false);
      }
    },
    [resolution, fps, addLog]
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

  // Derive clear high-level state aligned with Section 9 requirements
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
