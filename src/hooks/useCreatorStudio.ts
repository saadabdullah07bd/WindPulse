import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  DEFAULT_CREATOR_PIP,
  loadSavedCreatorPrefs,
  saveCreatorPrefs,
  sortResolutionsDesc,
  type CreatorSavedPrefs,
} from "@/lib/vcamPrefs";
import type {
  CreatorPipConfig,
  CreatorStudioConfig,
  DeviceInfo,
  DiscoveredCamera,
} from "@/types/windpulse";

export type StagePreset = "landscape_1080" | "landscape_720" | "portrait_1080";

const STAGE_DIMENSIONS: Record<StagePreset, { width: number; height: number }> = {
  landscape_1080: { width: 1920, height: 1080 },
  landscape_720: { width: 1280, height: 720 },
  portrait_1080: { width: 1080, height: 1920 },
};

export function useCreatorStudio(
  devices: DeviceInfo[],
  selectedDevice: string,
  discoveredCameras: DiscoveredCamera[],
  supportedSizes: string[],
  supportedFps: string[],
  isStreaming: boolean,
  isCreatorMode: boolean,
  addLog: (message: string, type?: "info" | "success" | "warning" | "error") => void,
  refreshVcamStatus: () => Promise<void>
) {
  const initialRef = useRef<CreatorSavedPrefs | null>(null);
  if (initialRef.current === null) {
    initialRef.current = loadSavedCreatorPrefs();
  }
  const prefs = initialRef.current;

  const [stagePreset, setStagePreset] = useState<StagePreset>(
    prefs.stagePreset || "landscape_1080"
  );
  const [screenMaxSize, setScreenMaxSize] = useState<number>(prefs.screenMaxSize ?? 1920);
  const [screenFps, setScreenFps] = useState<string>(prefs.screenFps || "30");
  const [screenBitrateMbps, setScreenBitrateMbps] = useState<number>(
    prefs.screenBitrateMbps ?? 12
  );
  const [screenOrientation, setScreenOrientation] = useState<string>(
    prefs.screenOrientation || "Normal"
  );
  const [audioRoute, setAudioRoute] = useState<"pc" | "both" | "phone">(
    prefs.audioRoute || "both"
  );
  const [hidControl, setHidControl] = useState<boolean>(prefs.hidControl ?? true);

  const [cameraFacing, setCameraFacing] = useState<"front" | "back" | "external">(
    prefs.cameraFacing || "front"
  );
  const [cameraId, setCameraId] = useState<string>(prefs.cameraId || "");
  const [cameraRes, setCameraRes] = useState<string>(prefs.cameraRes || "1280x720");
  const [cameraFps, setCameraFps] = useState<string>(prefs.cameraFps || "30");

  const [exposeToVcam, setExposeToVcam] = useState<boolean>(prefs.exposeToVcam ?? true);
  const [applyCamStudioFx, setApplyCamStudioFx] = useState<boolean>(
    prefs.applyCamStudioFx ?? false
  );
  const [pip, setPip] = useState<CreatorPipConfig>({
    ...DEFAULT_CREATOR_PIP,
    ...(prefs.pip || {}),
  });

  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [audioHelperId, setAudioHelperId] = useState<number | null>(null);

  const pipTimerRef = useRef<ReturnType<typeof setTimeout>>();
  const pendingPipRef = useRef<CreatorPipConfig | null>(null);

  // Persist user Creator Studio preferences
  useEffect(() => {
    saveCreatorPrefs({
      stagePreset,
      screenMaxSize,
      screenFps,
      screenBitrateMbps,
      screenOrientation,
      audioRoute,
      hidControl,
      cameraFacing,
      cameraId,
      cameraRes,
      cameraFps,
      exposeToVcam,
      applyCamStudioFx,
      pip,
    });
  }, [
    stagePreset,
    screenMaxSize,
    screenFps,
    screenBitrateMbps,
    screenOrientation,
    audioRoute,
    hidControl,
    cameraFacing,
    cameraId,
    cameraRes,
    cameraFps,
    exposeToVcam,
    applyCamStudioFx,
    pip,
  ]);

  const activeCamera = useMemo(() => {
    if (discoveredCameras.length === 0) return undefined;
    if (cameraId) {
      const byId = discoveredCameras.find((c) => c.id === cameraId);
      if (byId) return byId;
    }
    return (
      discoveredCameras.find((c) => c.facing.toLowerCase() === cameraFacing.toLowerCase()) ??
      discoveredCameras[0]
    );
  }, [discoveredCameras, cameraId, cameraFacing]);

  const camSizesForLens = useMemo(() => {
    const lensRaw =
      activeCamera?.sizes && activeCamera.sizes.length > 0 ? activeCamera.sizes : [];
    const fallbackCommon = [
      "3840x2160",
      "2560x1440",
      "1920x1080",
      "1600x900",
      "1280x720",
      "960x540",
      "640x480",
    ];
    const combined = Array.from(new Set([...lensRaw, ...supportedSizes, ...fallbackCommon]));
    const valid = combined.filter((s) => {
      const [w, h] = s.split("x").map(Number);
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
    return sortResolutionsDesc(valid);
  }, [activeCamera, supportedSizes]);

  const camFpsForLens = useMemo(() => {
    const raw = activeCamera?.fps_list ?? [];
    const allowed = raw.filter((v) => [10, 15, 20, 24, 25, 30, 60].includes(v));
    if (allowed.length > 0) return Array.from(new Set(allowed)).sort((a, b) => a - b).map(String);
    return supportedFps.length > 0 ? supportedFps : ["15", "24", "30", "60"];
  }, [activeCamera, supportedFps]);

  useEffect(() => {
    if (camSizesForLens.length > 0 && !camSizesForLens.includes(cameraRes)) {
      setCameraRes(
        camSizesForLens.includes("1280x720") ? "1280x720" : camSizesForLens[0]
      );
    }
  }, [camSizesForLens, cameraRes]);

  useEffect(() => {
    if (camFpsForLens.length > 0 && !camFpsForLens.includes(cameraFps)) {
      setCameraFps(
        camFpsForLens.includes("30") ? "30" : camFpsForLens[camFpsForLens.length - 1]
      );
    }
  }, [camFpsForLens, cameraFps]);

  const pushPip = useCallback(
    async (nextPip: CreatorPipConfig) => {
      if (!window.windpulse?.vcamUpdateCreatorPip) return;
      if (!isStreaming || !isCreatorMode) return;
      await window.windpulse.vcamUpdateCreatorPip(nextPip);
    },
    [isStreaming, isCreatorMode]
  );

  const updatePip = useCallback(
    (patch: Partial<CreatorPipConfig>, immediate = false) => {
      setPip((prev) => {
        const next = { ...prev, ...patch };
        pendingPipRef.current = next;
        if (pipTimerRef.current) clearTimeout(pipTimerRef.current);
        if (immediate) {
          void pushPip(next);
        } else {
          pipTimerRef.current = setTimeout(() => {
            if (pendingPipRef.current) {
              void pushPip(pendingPipRef.current);
            }
          }, 35);
        }
        return next;
      });
    },
    [pushPip]
  );

  const resetPip = useCallback(() => {
    updatePip(DEFAULT_CREATOR_PIP, true);
  }, [updatePip]);

  const buildStudioConfig = useCallback((): CreatorStudioConfig => {
    const stage = STAGE_DIMENSIONS[stagePreset];
    const [cw, ch] = cameraRes.split("x").map(Number);
    return {
      serial: selectedDevice,
      screen_max_size: screenMaxSize,
      screen_fps: Number(screenFps) || 30,
      screen_bitrate_mbps: screenBitrateMbps,
      screen_orientation: screenOrientation,
      camera_facing: cameraFacing,
      camera_id: cameraId || null,
      camera_width: cw || 1280,
      camera_height: ch || 720,
      camera_fps: Number(cameraFps) || 30,
      output_width: stage.width,
      output_height: stage.height,
      output_fps: Math.max(Number(screenFps) || 30, Number(cameraFps) || 30),
      expose_to_vcam: exposeToVcam,
      apply_cam_studio_fx: applyCamStudioFx,
      pip,
    };
  }, [
    stagePreset,
    cameraRes,
    selectedDevice,
    screenMaxSize,
    screenFps,
    screenBitrateMbps,
    screenOrientation,
    cameraFacing,
    cameraId,
    cameraFps,
    exposeToVcam,
    applyCamStudioFx,
    pip,
  ]);

  const stopAudioHelper = useCallback(async () => {
    if (audioHelperId !== null && window.windpulse?.scrcpyStop) {
      await window.windpulse.scrcpyStop(audioHelperId);
      setAudioHelperId(null);
    }
  }, [audioHelperId]);

  const startAudioHelper = useCallback(async () => {
    if (!window.windpulse?.scrcpyStart || !selectedDevice) return;
    if (audioRoute === "phone" && !hidControl) return;

    const args = ["--serial", selectedDevice, "--no-video", "--no-window"];
    if (audioRoute === "both") {
      args.push("--audio-source=playback", "--audio-dup");
    } else if (audioRoute === "phone") {
      args.push("--no-audio");
    }
    if (hidControl) {
      args.push("-K", "-M");
    } else {
      args.push("--no-control");
    }

    const res = await window.windpulse.scrcpyStart(args);
    if (res.success && res.id) {
      setAudioHelperId(res.id);
    }
  }, [selectedDevice, audioRoute, hidControl]);

  const startCreatorStudio = useCallback(async () => {
    if (!window.windpulse?.vcamStartCreatorStudio) return;
    if (!selectedDevice) {
      setError("Select a connected Android device first");
      return;
    }
    const dev = devices.find((d) => d.serial === selectedDevice);
    if (dev?.state === "unauthorized") {
      setError("Device is unauthorized. Accept USB debugging on your phone.");
      return;
    }

    setBusy(true);
    setError(null);
    try {
      await stopAudioHelper();
      const cfg = buildStudioConfig();
      addLog(
        `Starting Creator Studio (${cfg.output_width}x${cfg.output_height}, Screen + ${cfg.camera_facing} camera PiP)...`,
        "info"
      );
      const res = await window.windpulse.vcamStartCreatorStudio(cfg);
      if (res.ok) {
        await startAudioHelper();
        addLog("Creator Studio live (GPU PiP compositor running)", "success");
      } else {
        const msg = res.error || "Failed to start Creator Studio";
        setError(msg);
        addLog(`Creator Studio error: ${msg}`, "error");
      }
      await refreshVcamStatus();
    } finally {
      setBusy(false);
    }
  }, [
    selectedDevice,
    devices,
    stopAudioHelper,
    buildStudioConfig,
    addLog,
    startAudioHelper,
    refreshVcamStatus,
  ]);

  const stopCreatorStudio = useCallback(async () => {
    setBusy(true);
    try {
      await stopAudioHelper();
      if (window.windpulse?.vcamStopCreatorStudio) {
        await window.windpulse.vcamStopCreatorStudio();
      }
      await refreshVcamStatus();
      addLog("Creator Studio stopped", "info");
    } finally {
      setBusy(false);
    }
  }, [stopAudioHelper, refreshVcamStatus, addLog]);

  return {
    stagePreset,
    setStagePreset,
    screenMaxSize,
    setScreenMaxSize,
    screenFps,
    setScreenFps,
    screenBitrateMbps,
    setScreenBitrateMbps,
    screenOrientation,
    setScreenOrientation,
    audioRoute,
    setAudioRoute,
    hidControl,
    setHidControl,
    cameraFacing,
    setCameraFacing,
    cameraId,
    setCameraId,
    cameraRes,
    setCameraRes,
    cameraFps,
    setCameraFps,
    camSizesForLens,
    camFpsForLens,
    exposeToVcam,
    setExposeToVcam,
    applyCamStudioFx,
    setApplyCamStudioFx,
    pip,
    updatePip,
    resetPip,
    busy,
    error,
    startCreatorStudio,
    stopCreatorStudio,
  };
}
