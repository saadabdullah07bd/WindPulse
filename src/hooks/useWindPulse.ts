import { useCallback, useEffect, useRef, useState } from "react";
import type {
  DeviceInfo,
  GpuProfileInfo,
  NativeMirrorInput,
  PreviewFramePayload,
  VirtualCamStatus,
} from "@/types/windpulse";
import {
  cleanDeviceDisplayName,
  getDeviceHistory,
  getSavedDevices,
  recordDeviceHistory,
  saveDevice,
  type DeviceHistoryEntry,
} from "@/lib/savedDevices";

export type ConnectionStatus = "initializing" | "ready" | "active" | "disconnected";

export type { LogEntry } from "@/types/log";
import type { LogEntry } from "@/types/log";

let logIdCounter = 0;

function getApi() {
  return window.windpulse;
}

function isElectron() {
  return !!window.windpulse;
}

export function useWindPulse() {
  const [status, setStatus] = useState<ConnectionStatus>("initializing");
  const [devices, setDevices] = useState<DeviceInfo[]>([]);
  const [deviceHistory, setDeviceHistory] = useState<DeviceHistoryEntry[]>(() => getDeviceHistory());
  const [selectedDevice, setSelectedDevice] = useState<string>("");
  const [logs, setLogs] = useState<LogEntry[]>([]);
  const [sessions, setSessions] = useState<number[]>([]);
  const [binariesOk, setBinariesOk] = useState(true);
  const [gpuProfile, setGpuProfile] = useState<GpuProfileInfo | null>(null);
  const [nativeMirrorActive, setNativeMirrorActive] = useState(false);
  const [nativeMirrorStatus, setNativeMirrorStatus] = useState<VirtualCamStatus | null>(null);
  const [nativePreviewFrame, setNativePreviewFrame] = useState<PreviewFramePayload | null>(null);
  const [nativePreviewBinaryUrl, setNativePreviewBinaryUrl] = useState<string | undefined>(undefined);
  const pollRef = useRef<ReturnType<typeof setInterval>>();
  const selectedDeviceRef = useRef(selectedDevice);
  const devicesRef = useRef<DeviceInfo[]>([]);
  const deviceNameCacheRef = useRef<Map<string, string>>(new Map());
  const warnedSerialsRef = useRef<Set<string>>(new Set());
  const lastSavedProbeRef = useRef<Map<string, number>>(new Map());
  const lastLaunchRef = useRef<{
    config: Record<string, unknown>;
    usedLowLatency: boolean;
    startedAt: number;
  } | null>(null);
  const startMirrorRef = useRef<((cfg: Record<string, unknown>) => Promise<void>) | null>(null);

  // Keep refs in sync to avoid stale closures
  useEffect(() => {
    selectedDeviceRef.current = selectedDevice;
  }, [selectedDevice]);

  useEffect(() => {
    devicesRef.current = devices;
  }, [devices]);

  const addLog = useCallback((message: string, type: LogEntry["type"] = "info") => {
    const time = new Date().toLocaleTimeString("en-US", { hour12: false, hour: "2-digit", minute: "2-digit", second: "2-digit" });
    setLogs(prev => [...prev.slice(-200), { id: ++logIdCounter, time, message, type }]);
  }, []);

  const refreshDevices = useCallback(async (forceSaved = false) => {
    if (!isElectron()) return;
    const api = getApi()!;
    const saved = getSavedDevices();
    const savedIps = saved
      .map((s) => s.ip)
      .filter((ip) => /^\d{1,3}(?:\.\d{1,3}){3}:\d+$/.test(ip));

    let res = api.adbReconnectSaved && savedIps.length > 0
      ? await api.adbReconnectSaved(savedIps, forceSaved)
      : await api.adbDevices();
    if (!res.success) return;

    // Fallback path if running under a bridge without adbReconnectSaved
    if (!api.adbReconnectSaved && saved.length > 0) {
      const now = Date.now();
      let reconnectedAny = false;
      for (const entry of saved) {
        if (!/^\d{1,3}(?:\.\d{1,3}){3}:\d+$/.test(entry.ip)) continue;
        const alreadyActive = res.devices.some((d) => d.serial === entry.ip && d.state === "device");
        if (alreadyActive) continue;
        const lastProbe = lastSavedProbeRef.current.get(entry.ip) ?? 0;
        if (!forceSaved && now - lastProbe < 10000) continue;
        lastSavedProbeRef.current.set(entry.ip, now);
        try {
          const conn = await api.adbConnect(entry.ip);
          if (conn.success) reconnectedAny = true;
        } catch {
          // Ignore transient offline errors
        }
      }
      if (reconnectedAny) {
        const refreshed = await api.adbDevices();
        if (refreshed.success) res = refreshed;
      }
    }

    // Process devices and cache friendly names
    const devicesWithNames = await Promise.all(
      res.devices.map(async (d) => {
        if (d.state === "unauthorized") {
          if (!warnedSerialsRef.current.has(d.serial)) {
            warnedSerialsRef.current.add(d.serial);
            addLog(`Device ${d.serial} is unauthorized. Please accept the USB debugging prompt on your phone.`, "warning");
          }
          return { ...d, name: `${d.model || d.serial} (Unauthorized)` };
        }

        if (d.state === "offline") {
          return { ...d, name: `${d.model || d.serial} (Offline)` };
        }

        // Cached friendly name check
        if (deviceNameCacheRef.current.has(d.serial)) {
          return { ...d, name: deviceNameCacheRef.current.get(d.serial)! };
        }

        try {
          const nameRes = await api.adbGetDeviceName(d.serial);
          if (nameRes.success && nameRes.name) {
            deviceNameCacheRef.current.set(d.serial, nameRes.name);
            return { ...d, name: nameRes.name };
          }
        } catch {
          /* use default model or serial */
        }

        const fallback = d.model || d.serial;
        deviceNameCacheRef.current.set(d.serial, fallback);
        return { ...d, name: fallback };
      })
    );

    // Disambiguate when multiple phones or USB + Wireless transports share the same display name
    const nameCounts = new Map<string, number>();
    const transportCounts = new Map<string, number>();
    for (const d of devicesWithNames) {
      nameCounts.set(d.name, (nameCounts.get(d.name) ?? 0) + 1);
      const isWifi = d.serial.includes(":") || d.serial.includes(".") || d.serial.startsWith("adb-");
      const key = `${d.name}::${isWifi ? "wifi" : "usb"}`;
      transportCounts.set(key, (transportCounts.get(key) ?? 0) + 1);
    }
    const finalDevices = devicesWithNames.map((d) => {
      if ((nameCounts.get(d.name) ?? 0) <= 1) return d;
      const isWifi = d.serial.includes(":") || d.serial.includes(".") || d.serial.startsWith("adb-");
      const sameTransportCount = transportCounts.get(`${d.name}::${isWifi ? "wifi" : "usb"}`) ?? 0;
      if (sameTransportCount > 1) {
        const tag = isWifi
          ? (d.serial.split(":")[0].startsWith("adb-") ? d.serial.slice(0, 14) : d.serial.split(":")[0])
          : d.serial.slice(-4);
        return { ...d, name: `${d.name} (${isWifi ? "Wi-Fi" : "USB"} ${tag})` };
      }
      return { ...d, name: `${d.name} (${isWifi ? "Wi-Fi" : "USB"})` };
    });

    setDevices(finalDevices);

    // Record active connected devices into persistent history (one entry per phone, latest transport wins)
    const connectedActive = finalDevices.filter((d) => d.state === "device");
    if (connectedActive.length > 0) {
      let latestHistory = getDeviceHistory();
      for (const d of connectedActive) {
        const isWifi = d.serial.includes(":") || d.serial.includes(".") || d.serial.startsWith("adb-");
        const cleanName = cleanDeviceDisplayName(d.name);
        if (isWifi && /^\d{1,3}(?:\.\d{1,3}){3}:\d+$/.test(d.serial) && cleanName && cleanName !== d.serial) {
          const savedMatch = getSavedDevices().find((s) => s.ip === d.serial);
          if (savedMatch && savedMatch.name !== cleanName) {
            saveDevice(d.serial, cleanName);
          }
        }
        latestHistory = recordDeviceHistory({
          serial: d.serial,
          name: cleanName,
          transport: isWifi ? "Wi-Fi" : "USB",
        });
      }
      setDeviceHistory(latestHistory);
    }

    // Auto-select first active device if current selection is invalid
    const activeDevices = finalDevices.filter(d => d.state !== "offline");
    if (activeDevices.length > 0) {
      if (!activeDevices.some(d => d.serial === selectedDeviceRef.current)) {
        setSelectedDevice(activeDevices[0].serial);
      }
    } else if (finalDevices.length > 0) {
      setSelectedDevice(finalDevices[0].serial);
    } else {
      setSelectedDevice("");
    }
  }, [addLog]);

  // Boot
  useEffect(() => {
    if (!isElectron()) {
      addLog("Running in web preview mode", "warning");
      addLog("Electron IPC not available — using simulated data", "info");
      const timer = setTimeout(() => {
        setStatus("ready");
        setDevices([{ serial: "demo", model: "Demo Device", name: "Demo Device (preview)", state: "device" }]);
        setSelectedDevice("demo");
        addLog("Demo device loaded", "success");
      }, 500);
      return () => clearTimeout(timer);
    }

    const api = getApi()!;
    (async () => {
      const bins = await api.checkBinaries();
      if (!bins.scrcpyExists || !bins.adbExists) {
        if (!bins.scrcpyExists) addLog("scrcpy not found in bin/ or system PATH", "error");
        if (!bins.adbExists) addLog("adb not found in bin/ or system PATH", "error");
        addLog("Tip: Place binaries in the bin/ folder or install them to your system PATH", "warning");
        setBinariesOk(false);
      } else {
        setBinariesOk(true);
      }

      if (api.getGpuProfile) {
        try {
          const prof = await api.getGpuProfile();
          setGpuProfile(prof);
          addLog(`GPU optimized (${prof.vendor}): ${prof.name}`, "info");
        } catch {
          // Non-fatal GPU detection fallback
        }
      }

      addLog("Starting ADB server...", "info");
      const res = await api.adbStartServer();
      if (res.success) addLog("ADB server started", "success");
      else addLog(`ADB start failed: ${res.error}`, "error");

      await refreshDevices();
    })();

    const unsub1 = api.onScrcpyStdout(({ data }) => { if (data?.trim()) addLog(data.trim(), "info"); });
    const unsub2 = api.onScrcpyStderr(({ data }) => {
      const msg = data?.trim();
      if (!msg) return;
      addLog(msg, "warning");
      if (msg.includes("java.lang.IllegalArgumentException")) {
        addLog("Phone encoder rejected the selected codec/resolution (e.g., AV1 without phone HW encoder). Switch Encoder to H.265 or H.264.", "error");
      } else if (msg.includes("Interop d3d11va unavailable")) {
        addLog("D3D11VA hardware decode requires Direct3D 11 renderer; try Auto (Hardware) if your GPU driver lacks D3D11VA interop.", "error");
      }
    });
    const unsub3 = api.onScrcpyClosed(({ id, code }) => {
      addLog(`Session ${id} ended (code ${code})`, "info");
      setSessions(prev => prev.filter(s => s !== id));
      const last = lastLaunchRef.current;
      if (
        code &&
        code !== 0 &&
        last &&
        last.usedLowLatency &&
        Date.now() - last.startedAt < 4500 &&
        startMirrorRef.current
      ) {
        const retryCfg = { ...last.config, lowLatencyCodec: false };
        lastLaunchRef.current = null;
        addLog("Retrying stream without MediaCodec low-latency flags...", "warning");
        void startMirrorRef.current(retryCfg);
      }
    });
    const unsub4 = api.onScrcpyError(({ id, error }) => {
      addLog(`Session ${id} error: ${error}`, "error");
      setSessions(prev => prev.filter(s => s !== id));
    });

    pollRef.current = setInterval(refreshDevices, 3000);

    return () => {
      unsub1(); unsub2(); unsub3(); unsub4();
      if (pollRef.current) clearInterval(pollRef.current);
    };
  }, [addLog, refreshDevices]);

  // Update status based on sessions/native mirror/devices
  useEffect(() => {
    if (sessions.length > 0 || nativeMirrorActive) setStatus("active");
    else if (devices.some(d => d.state !== "offline" && d.state !== "unauthorized")) setStatus("ready");
    else if (status !== "initializing") setStatus("disconnected");
  }, [sessions, nativeMirrorActive, devices, status]);

  // Poll Native Rust D3D11 Mirror status & preview frames when active
  useEffect(() => {
    if (!nativeMirrorActive || !isElectron()) return;
    const api = getApi()!;
    setNativePreviewBinaryUrl(api.vcamGetPreviewBinaryUrl?.());
    let cancelled = false;
    const tick = async () => {
      try {
        const res = await api.vcamGetStatus?.();
        if (cancelled || !res?.status) return;
        setNativeMirrorStatus(res.status);
        if (!res.status.native_mirror_mode && !res.status.streaming && res.status.state !== "initializing") {
          setNativeMirrorActive(false);
          if (res.status.last_error) {
            addLog(`Native mirror stopped: ${res.status.last_error}`, "error");
          }
        }
      } catch {
        // Ignore transient IPC error while service shuts down
      }
    };
    void tick();
    const timer = setInterval(tick, 750);
    return () => {
      cancelled = true;
      clearInterval(timer);
    };
  }, [nativeMirrorActive, addLog]);

  const onNativePreviewFallback = useCallback(async () => {
    setNativePreviewBinaryUrl(undefined);
    const res = await getApi()?.vcamGetPreviewFrame?.();
    if (res?.preview) setNativePreviewFrame(res.preview);
  }, []);

  const connectIp = useCallback(async (ip: string) => {
    if (!isElectron()) {
      addLog(`Simulated connect to ${ip}`, "success");
      saveDevice(ip);
      return;
    }
    addLog(`Connecting to ${ip}...`, "info");
    const res = await getApi()!.adbConnect(ip);
    if (res.success) {
      addLog(res.message || "Connected", "success");
      saveDevice(ip);
      setTimeout(refreshDevices, 1500);
    } else {
      addLog(`Connection failed: ${res.error}`, "error");
    }
  }, [addLog, refreshDevices]);

  const activateWireless = useCallback(async (serial?: string) => {
    const target = serial || selectedDevice;
    if (!target || !isElectron()) {
      addLog("Select a USB device first", "warning");
      return;
    }
    addLog(`Switching ${target} to Wireless (TCP/IP 5555)...`, "info");
    const res = await getApi()!.adbTcpip(target);
    if (res.success) {
      const endpoint = res.message?.trim() ?? "";
      if (/^\d{1,3}(?:\.\d{1,3}){3}:\d+$/.test(endpoint)) {
        const currentDev = devicesRef.current.find((d) => d.serial === target);
        const cleanName = cleanDeviceDisplayName(currentDev?.name || currentDev?.model || endpoint);
        saveDevice(endpoint, cleanName);
        selectedDeviceRef.current = endpoint;
        setSelectedDevice(endpoint);
        addLog(`Wireless TCP/IP active at ${endpoint} (${cleanName}). Saved for auto-reconnect — you can unplug USB now.`, "success");
      } else {
        addLog(res.message || "TCP/IP mode activated on port 5555. Connect via Wi-Fi or Hotspot IP.", "success");
      }
      await refreshDevices(true);
    } else {
      addLog(`Wireless activation failed: ${res.error}`, "error");
    }
  }, [selectedDevice, addLog, refreshDevices]);

  const selectAndSaveDevice = useCallback(async (serial: string) => {
    if (!serial) return;
    selectedDeviceRef.current = serial;
    setSelectedDevice(serial);
    // Save explicit ip:port endpoints for one-click reconnect
    if (/^\d{1,3}(?:\.\d{1,3}){3}:\d+$/.test(serial)) {
      saveDevice(serial);
    }
    await refreshDevices();
  }, [refreshDevices]);

  const startMirror = useCallback(async (config: {
    audioOnly?: boolean;
    enableMirror?: boolean;
    enableCamera?: boolean;
    tabletMode?: boolean;
    incognito?: boolean;
    mirrorEngine?: "scrcpy" | "native";
    mirrorMaxSize?: string;
    mirrorMaxFps?: string;
    lowLatencyCodec?: boolean;
    noMouseHover?: boolean;
    printFps?: boolean;
    encoder?: string;
    bitrate?: number;
    camSource?: string;
    camRes?: string;
    camFps?: string;
    camOrientation?: string;
    noCamAudio?: boolean;
    disableAudio?: boolean;
    audioRoute?: "pc" | "both" | "phone";
    keepAwake?: boolean;
    screenOff?: boolean;
    hidKeyboard?: boolean;
    hidMouse?: boolean;
    hidGamepad?: boolean;
    hwdec?: string;
    alwaysOnTop?: boolean;
    borderless?: boolean;
    audioBuffer?: number;
    camTorch?: boolean;
    camZoom?: number;
    camHighSpeed?: boolean;
    tabletRes?: string;
    tabletDpi?: string;
  }) => {
    if (!selectedDevice) { addLog("No device selected", "error"); return; }

    const targetDev = devices.find(d => d.serial === selectedDevice);
    if (targetDev?.state === "unauthorized") {
      addLog("Cannot start mirror: device is unauthorized. Confirm USB debugging on phone.", "error");
      return;
    }

    const isWifiTarget = selectedDevice.includes(":") || selectedDevice.includes(".") || selectedDevice.startsWith("adb-");
    if (isWifiTarget && (config.mirrorMaxFps === "120" || (config.bitrate ?? 0) >= 20)) {
      addLog("Wireless link active — use USB or 5 GHz Wi-Fi for lowest 120Hz gaming jitter.", "info");
    }

    // Native Rust + Media Foundation D3D11 In-App Mirror Engine (zero external SDL3 process overhead)
    if (
      config.mirrorEngine === "native" &&
      !config.audioOnly &&
      !config.enableCamera &&
      !config.tabletMode &&
      !config.incognito
    ) {
      if (!isElectron() || !getApi()?.vcamStartNativeMirror) {
        addLog("Native D3D11 Mirror Engine requires desktop app IPC", "warning");
        return;
      }
      const parsedSize =
        config.mirrorMaxSize && /^\d+$/.test(config.mirrorMaxSize)
          ? parseInt(config.mirrorMaxSize, 10)
          : 0;
      const parsedFps =
        config.mirrorMaxFps && /^\d+$/.test(config.mirrorMaxFps)
          ? parseInt(config.mirrorMaxFps, 10)
          : 120;
      const codecStr = config.encoder?.includes("H.265") ? "h265" : "h264";
      addLog(
        `Starting Native Rust D3D11 Mirror (${parsedSize || "Native"}px • ${parsedFps} FPS • ${codecStr.toUpperCase()})...`,
        "info"
      );
      const res = await getApi()!.vcamStartNativeMirror!({
        serial: selectedDevice,
        max_size: parsedSize,
        fps: parsedFps,
        bitrate_mbps: config.bitrate || 16,
        codec: codecStr,
        low_latency: config.lowLatencyCodec !== false,
        audio_route: config.audioRoute || "pc",
        enable_control: true,
      });
      if (res.ok) {
        setNativeMirrorActive(true);
        if (res.status) setNativeMirrorStatus(res.status);
        setNativePreviewBinaryUrl(getApi()!.vcamGetPreviewBinaryUrl?.());
        addLog("Native D3D11 GPU Mirror started cleanly inside WindPulse.", "success");
      } else {
        addLog(`Native Mirror failed: ${res.error || "Unknown error"}`, "error");
      }
      return;
    }

    const args: string[] = ["--serial", selectedDevice];

    if (config.audioOnly) {
      args.push("--no-video", "--no-control");
      if (config.audioRoute === "both") {
        args.push("--audio-source=playback", "--audio-dup");
      }
      if (config.audioBuffer && config.audioBuffer !== 50) {
        args.push(`--audio-buffer=${config.audioBuffer}`);
      }
      addLog("Starting audio-only stream...", "info");
    } else if (config.incognito) {
      // Strictly view-only incognito mode: zero HID/control, no stay-awake/screen-off; audio is either None (Phone Only) or Both (Phone + PC).
      if (config.audioRoute === "both") {
        args.push("--audio-source=playback", "--audio-dup", "--no-control");
      } else {
        args.push("--no-audio", "--no-control");
      }

      const enc = config.encoder || "H.264 (AVC)";
      if (enc.includes("H.265")) args.push("--video-codec=h265");
      else if (enc.includes("AV1")) args.push("--video-codec=av1");

      if (config.mirrorMaxSize && /^\d+$/.test(config.mirrorMaxSize)) {
        args.push("--max-size", config.mirrorMaxSize);
      }
      if (config.mirrorMaxFps && /^\d+$/.test(config.mirrorMaxFps)) {
        args.push("--max-fps", config.mirrorMaxFps);
      }
      if (config.lowLatencyCodec !== false && !enc.includes("AV1")) {
        args.push("--video-codec-options=low-latency=1,i-frame-interval=1,max-bframes=0");
      }
      if (config.printFps) args.push("--print-fps");

      const requestedAv1 = enc.includes("AV1");
      if (requestedAv1) {
        addLog("AV1 selected — requires hardware AV1 on your phone; switch to H.265 or H.264 if encoding fails.", "info");
      }
      if (requestedAv1 && gpuProfile && !gpuProfile.av1_hwdec && config.hwdec !== "Software (CPU)") {
        addLog("Your GPU has no hardware AV1 decoder — using safe auto decode (switch to H.265/H.264 for lowest latency).", "warning");
        args.push("--hwdec=auto");
      } else if (config.hwdec === "D3D11VA (Direct3D 11)") {
        args.push("--hwdec=d3d11va");
      } else if (config.hwdec === "Software (CPU)") {
        args.push("--hwdec=disabled");
      } else {
        args.push("--hwdec=auto");
      }
      if (config.hwdec !== "Software (CPU)") {
        // SDL3 D3D11VA interop requires `--render-driver=direct3d11` (`direct3d` is legacy D3D9).
        args.push("--render-driver=direct3d11");
      }

      if (config.alwaysOnTop) args.push("--always-on-top");
      if (config.borderless) args.push("--window-borderless");

      args.push("--video-bit-rate", `${config.bitrate || 12}M`);
      const displayName = targetDev?.name || targetDev?.model || selectedDevice;
      args.push("--window-title", `${displayName} (Incognito)`);
    } else {
      if (config.hidKeyboard) args.push("-K");
      if (config.hidMouse) args.push("-M");
      if (config.hidGamepad) args.push("--gamepad=uhid");
      if (config.noMouseHover) args.push("--no-mouse-hover");

      const enc = config.encoder || "H.264 (AVC)";
      if (config.tabletMode) {
        // Android 16 VirtualDisplay stalls on H.265/AV1; H.264 + software decode avoids AMD D3D11VA green-screen textures.
        args.push("--video-codec=h264", "--hwdec=disabled");
      } else {
        if (enc.includes("H.265")) args.push("--video-codec=h265");
        else if (enc.includes("AV1")) args.push("--video-codec=av1");

        const requestedAv1 = enc.includes("AV1");
        if (requestedAv1) {
          addLog("AV1 selected — requires hardware AV1 on your phone; switch to H.265 or H.264 if encoding fails.", "info");
        }
        // Hardware decoding (scrcpy v5.0+) + Direct3D 11 presentation
        if (requestedAv1 && gpuProfile && !gpuProfile.av1_hwdec && config.hwdec !== "Software (CPU)") {
          addLog("Your GPU has no hardware AV1 decoder — using safe auto decode (H.265/H.264 recommended).", "warning");
          args.push("--hwdec=auto");
        } else if (config.hwdec === "D3D11VA (Direct3D 11)") {
          args.push("--hwdec=d3d11va");
        } else if (config.hwdec === "Software (CPU)") {
          args.push("--hwdec=disabled");
        } else {
          args.push("--hwdec=auto");
        }
        if (config.hwdec !== "Software (CPU)") {
          // SDL3 D3D11VA interop requires `--render-driver=direct3d11` (`direct3d` is legacy D3D9).
          args.push("--render-driver=direct3d11");
        }
      }

      if (!config.enableCamera && !config.tabletMode) {
        if (config.mirrorMaxSize && /^\d+$/.test(config.mirrorMaxSize)) {
          args.push("--max-size", config.mirrorMaxSize);
        }
        if (config.mirrorMaxFps && /^\d+$/.test(config.mirrorMaxFps)) {
          args.push("--max-fps", config.mirrorMaxFps);
        }
      }
      if (config.lowLatencyCodec !== false && !enc.includes("AV1") && !config.tabletMode) {
        args.push("--video-codec-options=low-latency=1,i-frame-interval=1,max-bframes=0");
      }
      if (config.printFps) args.push("--print-fps");

      // Display customization
      if (config.alwaysOnTop) args.push("--always-on-top");
      if (config.borderless) args.push("--window-borderless");

      // Audio buffer tuning
      if (config.audioBuffer && config.audioBuffer !== 50) {
        args.push(`--audio-buffer=${config.audioBuffer}`);
      }

      if (config.enableCamera) {
        args.push("--video-source=camera", "--camera-facing", config.camSource || "back");
        args.push("--camera-fps", config.camFps || "30");
        args.push("--camera-size", config.camRes || "1920x1080");
        if (config.camTorch) args.push("--camera-torch");
        if (config.camZoom && config.camZoom > 1) args.push(`--camera-zoom=${config.camZoom}`);
        if (config.camHighSpeed) args.push("--camera-high-speed");
        const orient = config.camOrientation || "Normal";
        if (orient !== "Normal") {
          const orientMap: Record<string, string> = { "90° CW": "90", "180°": "180", "270° CW": "270", "Flip": "flip0" };
          if (orientMap[orient]) args.push(`--capture-orientation=${orientMap[orient]}`);
        }
        if (config.noCamAudio) args.push("--no-audio");
      } else if (config.tabletMode) {
        const res = config.tabletRes || "1920x1080";
        const dpi = (config.tabletDpi || "240 DPI").split(" ")[0];
        args.push(`--new-display=${res}/${dpi}`);
        if (config.audioRoute === "both") {
          args.push("--audio-source=playback", "--audio-dup");
        } else if (config.audioRoute === "phone" || (!config.audioRoute && config.disableAudio)) {
          args.push("--no-audio");
        }
      } else {
        if (config.audioRoute === "both") {
          args.push("--audio-source=playback", "--audio-dup");
        } else if (config.audioRoute === "phone" || (!config.audioRoute && config.disableAudio)) {
          args.push("--no-audio");
        }
      }

      args.push("--video-bit-rate", `${config.bitrate || 12}M`);
      if (config.tabletMode) {
        // Virtual display pauses in Doze if screen power is turned off; keep device awake instead.
        if (!selectedDevice.includes(":")) {
          args.push("--stay-awake");
        }
      } else {
        if (config.keepAwake) args.push("--stay-awake");
        if (config.screenOff) args.push("--turn-screen-off");
      }

      const displayName = targetDev?.name || targetDev?.model || selectedDevice;
      args.push("--window-title", displayName);
    }

    lastLaunchRef.current = {
      config: { ...config },
      usedLowLatency: args.some((a) => a.startsWith("--video-codec-options=")),
      startedAt: Date.now(),
    };

    if (!isElectron()) {
      addLog(`[Preview] Would run: scrcpy ${args.join(" ")}`, "info");
      addLog("Mirror stream active (simulated)", "success");
      setSessions(prev => [...prev, ++logIdCounter]);
      return;
    }

    if (config.tabletMode) {
      await getApi()?.adbWakeUp?.(selectedDevice);
    }

    addLog("Launching scrcpy...", "info");
    const res = await getApi()!.scrcpyStart(args);
    if (res.success && res.id) {
      setSessions(prev => [...prev, res.id!]);
      addLog(`Session ${res.id} started`, "success");
    } else {
      addLog(`Failed to start: ${res.error}`, "error");
    }
  }, [selectedDevice, devices, gpuProfile, addLog]);

  startMirrorRef.current = startMirror as unknown as (cfg: Record<string, unknown>) => Promise<void>;

  const sendNativeMirrorInput = useCallback((input: NativeMirrorInput) => {
    if (!isElectron()) return;
    void getApi()?.vcamSendMirrorInput?.(input);
  }, []);

  const stopAll = useCallback(async () => {
    addLog("Stopping all sessions...", "warning");
    if (isElectron()) {
      await getApi()!.scrcpyStopAll();
      if (nativeMirrorActive) {
        await getApi()?.vcamStopNativeMirror?.();
      }
    }
    setNativeMirrorActive(false);
    setSessions([]);
    addLog("All sessions stopped", "info");
  }, [addLog, nativeMirrorActive]);

  const getConnectionType = useCallback((serial: string) => {
    if (!serial) return "Unknown";
    if (serial.includes(":") || serial.includes(".") || serial.startsWith("adb-")) return "Wireless";
    return "USB";
  }, []);

  return {
    status,
    devices,
    deviceHistory,
    selectedDevice,
    setSelectedDevice,
    logs,
    sessions,
    binariesOk,
    gpuProfile,
    addLog,
    nativeMirrorActive,
    nativeMirrorStatus,
    nativePreviewFrame,
    nativePreviewBinaryUrl,
    onNativePreviewFallback,
    sendNativeMirrorInput,
    connectIp,
    selectAndSaveDevice,
    activateWireless,
    startMirror,
    stopAll,
    refreshDevices,
    getConnectionType,
    isElectron: isElectron(),
  };
}
