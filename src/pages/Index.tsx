import { useState, useEffect, useRef, useCallback } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Monitor, Clapperboard, Menu, X, Settings, BookOpen, Keyboard, Video, Check, Download
} from "lucide-react";
import HowToUseModal from "@/components/HowToUseModal";
import LoadingScreen from "@/components/LoadingScreen";
import StatusBadge from "@/components/StatusBadge";
import ShortcutsModal from "@/components/ShortcutsModal";
import QRCodeModal from "@/components/QRCodeModal";
import { useDeviceSelectModel } from "@/components/DeviceOptionBadges";
import VirtualWebcamPanel from "@/components/VirtualWebcamPanel";
import CreatorStudioPanel from "@/components/CreatorStudioPanel";
import Nv12PreviewCanvas from "@/components/Nv12PreviewCanvas";
import MirrorSettingsSection, { type PresetKey } from "@/components/MirrorSettingsSection";
import AppSettingsTab from "@/components/AppSettingsTab";
import MirrorSidebarTab from "@/components/MirrorSidebarTab";
import { useWindPulse } from "@/hooks/useWindPulse";
import { useVirtualWebcam } from "@/hooks/useVirtualWebcam";
import { useCreatorStudio } from "@/hooks/useCreatorStudio";
import { useAutoUpdater } from "@/hooks/useAutoUpdater";
import { useTheme } from "@/hooks/useTheme";
import {
  loadSavedMirrorPrefs,
  saveMirrorPrefs,
  type MirrorSavedPrefs,
} from "@/lib/mirrorPrefs";
import {
  getSavedDevices,
  removeSavedDevice,
  type DeviceHistoryEntry,
  type SavedDevice,
} from "@/lib/savedDevices";

/* ─── Active Tab type ─── */
type ActiveTab = "mirror" | "settings";

const slideVariants = {
  enterFromRight: { x: 60, opacity: 0 },
  enterFromLeft: { x: -60, opacity: 0 },
  center: { x: 0, opacity: 1 },
  exitToLeft: { x: -60, opacity: 0 },
  exitToRight: { x: 60, opacity: 0 },
};

const Index = () => {
  const [loading, setLoading] = useState(true);
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [howToUseOpen, setHowToUseOpen] = useState(false);
  const [sidebarOpen, setSidebarOpen] = useState(false);
  const [savedDevices, setSavedDevices] = useState<SavedDevice[]>([]);
  const [activeTab, setActiveTab] = useState<ActiveTab>("mirror");
  const prevTab = useRef<ActiveTab>("mirror");
  const [pairingOpen, setPairingOpen] = useState(false);
  const [qrModalOpen, setQrModalOpen] = useState(false);
  const [updateBannerDismissed, setUpdateBannerDismissed] = useState(false);
  const themeCtx = useTheme();

  const {
    updateInfo,
    isDownloading,
    isReady,
    progress: updateProgress,
    isChecking: isCheckingUpdates,
    checkError,
    checkForUpdates,
    applyUpdateAndRestart,
    openDownloadedInstaller,
  } = useAutoUpdater();

  // Wireless debugging pairing
  const [pairingCode, setPairingCode] = useState("");
  const [pairingAddress, setPairingAddress] = useState("");

  // Mode & configuration state (restored persistently across sessions)
  const initialMirrorPrefs = useRef<MirrorSavedPrefs | null>(null);
  if (initialMirrorPrefs.current === null) {
    initialMirrorPrefs.current = loadSavedMirrorPrefs();
  }
  const mp = initialMirrorPrefs.current;

  const [audioOnly, setAudioOnly] = useState(mp.audioOnly);
  const [enableMirror, setEnableMirror] = useState(mp.enableMirror);
  const [audioRoute, setAudioRoute] = useState<"pc" | "both" | "phone">(mp.audioRoute);
  const [encoder, setEncoder] = useState(mp.encoder);
  const [bitrate, setBitrate] = useState(mp.bitrate);
  const [enableCamera, setEnableCamera] = useState(mp.enableCamera);
  const [camSource, setCamSource] = useState(mp.camSource);
  const [camRes, setCamRes] = useState(mp.camRes);
  const [camFps, setCamFps] = useState(mp.camFps);
  const [noCamAudio, setNoCamAudio] = useState(mp.noCamAudio);
  const [camOrientation, setCamOrientation] = useState(mp.camOrientation);
  const [keepAwake, setKeepAwake] = useState(mp.keepAwake);
  const [screenOff, setScreenOff] = useState(mp.screenOff);
  const [hidKeyboard, setHidKeyboard] = useState(mp.hidKeyboard);
  const [hidMouse, setHidMouse] = useState(mp.hidMouse);
  const [hidGamepad, setHidGamepad] = useState(mp.hidGamepad);
  const [hwdec, setHwdec] = useState(mp.hwdec);
  const [alwaysOnTop, setAlwaysOnTop] = useState(mp.alwaysOnTop);
  const [borderless, setBorderless] = useState(mp.borderless);
  const [audioBuffer, setAudioBuffer] = useState(mp.audioBuffer);
  const [camTorch, setCamTorch] = useState(mp.camTorch);
  const [camZoom, setCamZoom] = useState(mp.camZoom);
  const [camHighSpeed, setCamHighSpeed] = useState(mp.camHighSpeed);
  const [tabletMode, setTabletMode] = useState(mp.tabletMode);
  const [tabletRes, setTabletRes] = useState(mp.tabletRes);
  const [tabletDpi, setTabletDpi] = useState(mp.tabletDpi);
  const [incognito, setIncognito] = useState(mp.incognito);
  const [activePreset, setActivePreset] = useState<PresetKey>(mp.activePreset);
  const [gpuAutoTuned, setGpuAutoTuned] = useState(mp.gpuAutoTuned);
  const [mirrorEngine, setMirrorEngine] = useState<"scrcpy" | "native">(mp.mirrorEngine);
  const [mirrorMaxSize, setMirrorMaxSize] = useState(mp.mirrorMaxSize);
  const [mirrorMaxFps, setMirrorMaxFps] = useState(mp.mirrorMaxFps);
  const [lowLatencyCodec, setLowLatencyCodec] = useState(mp.lowLatencyCodec);
  const [noMouseHover, setNoMouseHover] = useState(mp.noMouseHover);
  const [printFps, setPrintFps] = useState(mp.printFps);

  const wp = useWindPulse();
  const [mainSection, setMainSection] = useState<"mirror" | "virtual_webcam" | "creator_studio">("mirror");
  const gpuAutoTunedRef = useRef(mp.gpuAutoTuned);

  useEffect(() => {
    saveMirrorPrefs({
      audioOnly,
      enableMirror,
      enableCamera,
      tabletMode,
      incognito,
      audioRoute,
      encoder,
      bitrate,
      hwdec,
      camSource,
      camRes,
      camFps,
      noCamAudio,
      camOrientation,
      keepAwake,
      screenOff,
      hidKeyboard,
      hidMouse,
      hidGamepad,
      alwaysOnTop,
      borderless,
      audioBuffer,
      camTorch,
      camZoom,
      camHighSpeed,
      tabletRes,
      tabletDpi,
      activePreset,
      gpuAutoTuned,
      mirrorEngine,
      mirrorMaxSize,
      mirrorMaxFps,
      lowLatencyCodec,
      noMouseHover,
      printFps,
    });
  }, [
    audioOnly, enableMirror, enableCamera, tabletMode, incognito, audioRoute,
    encoder, bitrate, hwdec, camSource, camRes, camFps, noCamAudio, camOrientation,
    keepAwake, screenOff, hidKeyboard, hidMouse, hidGamepad, alwaysOnTop, borderless,
    audioBuffer, camTorch, camZoom, camHighSpeed, tabletRes, tabletDpi, activePreset,
    gpuAutoTuned, mirrorEngine, mirrorMaxSize, mirrorMaxFps, lowLatencyCodec,
    noMouseHover, printFps,
  ]);

  const applyGpuOptimization = useCallback(() => {
    if (!wp.gpuProfile) return;
    setEncoder(wp.gpuProfile.recommended_encoder);
    setHwdec(wp.gpuProfile.recommended_hwdec);
    setBitrate(wp.gpuProfile.recommended_bitrate_mbps);
    setGpuAutoTuned(true);
    wp.addLog(
      `Applied GPU tuning (${wp.gpuProfile.name}): ${wp.gpuProfile.recommended_encoder}, ${wp.gpuProfile.recommended_hwdec}, ${wp.gpuProfile.recommended_bitrate_mbps} Mbps`,
      "success"
    );
  }, [wp]);

  useEffect(() => {
    if (wp.gpuProfile && !gpuAutoTunedRef.current) {
      gpuAutoTunedRef.current = true;
      setEncoder(wp.gpuProfile.recommended_encoder);
      setHwdec(wp.gpuProfile.recommended_hwdec);
      setBitrate(wp.gpuProfile.recommended_bitrate_mbps);
      setGpuAutoTuned(true);
    }
  }, [wp.gpuProfile]);
  const vcam = useVirtualWebcam(wp.devices, wp.selectedDevice, wp.addLog, mainSection !== "mirror");
  const creator = useCreatorStudio(
    wp.devices,
    wp.selectedDevice,
    vcam.discoveredCameras,
    vcam.supportedSizes,
    vcam.supportedFps,
    Boolean(vcam.status?.streaming),
    Boolean(vcam.status?.creator_mode),
    wp.addLog,
    vcam.refreshStatus
  );

  useEffect(() => {
    const syncSaved = () => setSavedDevices(getSavedDevices());
    syncSaved();
    window.addEventListener("windpulse:saved-devices-changed", syncSaved);
    return () => window.removeEventListener("windpulse:saved-devices-changed", syncSaved);
  }, []);

  const handleConnectIp = useCallback((ip: string) => {
    wp.connectIp(ip);
    setTimeout(() => setSavedDevices(getSavedDevices()), 500);
  }, [wp]);

  const handleRemoveSaved = useCallback((ip: string) => {
    removeSavedDevice(ip);
    setSavedDevices(getSavedDevices());
  }, []);

  const handleLoadComplete = useCallback(() => {
    setLoading(false);
  }, []);

  const handleModeSwitch = useCallback((mode: "mirror" | "audioOnly" | "camera" | "tablet" | "none") => {
    setEnableMirror(mode === "mirror");
    setAudioOnly(mode === "audioOnly");
    setEnableCamera(mode === "camera");
    setTabletMode(mode === "tablet");
    if (mode !== "mirror") {
      setIncognito(false);
    }
  }, []);

  const toggleIncognito = useCallback(() => {
    setIncognito((prev) => {
      const next = !prev;
      if (next) {
        setEnableMirror(true);
        setAudioOnly(false);
        setEnableCamera(false);
        setTabletMode(false);
        // Incognito allows either No PC Audio ("phone") or Both ("both"), never "pc" (mute phone)
        setAudioRoute((cur) => (cur === "both" ? "both" : "phone"));
        setHidKeyboard(false);
        setHidMouse(false);
        setHidGamepad(false);
        setKeepAwake(false);
        setScreenOff(false);
      }
      return next;
    });
  }, []);

  const applyPreset = useCallback((preset: PresetKey) => {
    setActivePreset(preset);
    setIncognito(false);
    if (preset === "balanced") {
      handleModeSwitch("mirror");
      setEncoder("H.264 (AVC)");
      setBitrate(12);
      setHwdec("Auto (Hardware)");
      setMirrorMaxSize("Native");
      setMirrorMaxFps("60");
      setLowLatencyCodec(true);
      setNoMouseHover(false);
      setPrintFps(false);
      setAlwaysOnTop(false);
      setBorderless(false);
      setAudioBuffer(50);
      setAudioRoute("pc");
      setHidKeyboard(false);
      setHidMouse(false);
      setHidGamepad(false);
      setKeepAwake(false);
      setScreenOff(false);
    } else if (preset === "gaming") {
      handleModeSwitch("mirror");
      setEncoder("H.265 (HEVC)");
      setBitrate(24);
      setHwdec("D3D11VA (Direct3D 11)");
      setMirrorMaxSize("1920");
      setMirrorMaxFps("120");
      setLowLatencyCodec(true);
      setNoMouseHover(true);
      setPrintFps(true);
      setHidKeyboard(true);
      setHidMouse(true);
      setHidGamepad(true);
      setAudioBuffer(25);
      setAudioRoute("pc");
      setAlwaysOnTop(true);
      setBorderless(false);
      setScreenOff(false);
    } else if (preset === "low_wifi") {
      handleModeSwitch("mirror");
      setEncoder("H.264 (AVC)");
      setBitrate(6);
      setHwdec("Auto (Hardware)");
      setMirrorMaxSize("1280");
      setMirrorMaxFps("60");
      setLowLatencyCodec(true);
      setNoMouseHover(false);
      setAudioBuffer(80);
      setAlwaysOnTop(false);
      setBorderless(false);
      setHidKeyboard(false);
      setHidMouse(false);
      setHidGamepad(false);
    } else if (preset === "webcam") {
      handleModeSwitch("camera");
      setEncoder("H.264 (AVC)");
      setHwdec("Auto (Hardware)");
      setBitrate(12);
      setCamRes("1920x1080");
      setCamFps("30");
      setCamSource("back");
      setCamOrientation("Normal");
      setCamHighSpeed(false);
      setNoCamAudio(true);
      setCamTorch(false);
      setCamZoom(1);
      setAlwaysOnTop(false);
      setBorderless(false);
      setHidKeyboard(false);
      setHidMouse(false);
      setHidGamepad(false);
    } else if (preset === "tablet") {
      handleModeSwitch("tablet");
      setEncoder("H.264 (AVC)");
      setHwdec("Software (CPU)");
      setBitrate(12);
      setScreenOff(false);
      setHidKeyboard(true);
      setHidMouse(true);
      setHidGamepad(false);
      setAlwaysOnTop(false);
      setBorderless(false);
      setTabletRes("1920x1080");
      setTabletDpi("240 DPI");
    }
  }, [handleModeSwitch]);

  const handleStart = useCallback(() => {
    wp.startMirror({
      audioOnly, enableMirror, enableCamera, tabletMode, incognito,
      mirrorEngine, mirrorMaxSize, mirrorMaxFps, lowLatencyCodec, noMouseHover, printFps,
      encoder, bitrate, camSource, camRes, camFps, camOrientation,
      noCamAudio, audioRoute, keepAwake, screenOff,
      hidKeyboard, hidMouse, tabletRes, tabletDpi,
      hidGamepad, hwdec, alwaysOnTop, borderless, audioBuffer,
      camTorch, camZoom, camHighSpeed,
    });
  }, [
    wp, audioOnly, enableMirror, enableCamera, tabletMode, incognito,
    mirrorEngine, mirrorMaxSize, mirrorMaxFps, lowLatencyCodec, noMouseHover, printFps,
    encoder, bitrate, camSource, camRes, camFps, camOrientation, noCamAudio, audioRoute,
    keepAwake, screenOff, hidKeyboard, hidMouse, tabletRes, tabletDpi,
    hidGamepad, hwdec, alwaysOnTop, borderless, audioBuffer,
    camTorch, camZoom, camHighSpeed
  ]);

  // Keyboard shortcuts listener
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      // Toggle shortcuts modal: Ctrl + / or Cmd + /
      if ((e.ctrlKey || e.metaKey) && e.key === "/") {
        e.preventDefault();
        setShortcutsOpen((prev) => !prev);
      }
      // Start mirror: Ctrl + Shift + S (only active in Mirror section)
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && (e.key === "S" || e.key === "s")) {
        e.preventDefault();
        if (mainSection === "mirror" && wp.sessions.length === 0) {
          handleStart();
        }
      }
      // Stop all sessions: Ctrl + Shift + X
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && (e.key === "X" || e.key === "x")) {
        e.preventDefault();
        wp.stopAll();
      }
      // Refresh devices: Ctrl + Shift + R
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && (e.key === "R" || e.key === "r")) {
        e.preventDefault();
        wp.refreshDevices();
      }
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [handleStart, wp]);

  const handlePair = useCallback(async () => {
    if (!pairingAddress || !pairingCode) {
      wp.addLog("Enter pairing address and code from your phone", "warning");
      return;
    }
    wp.addLog(`Pairing with ${pairingAddress}...`, "info");
    if (wp.isElectron && window.windpulse?.adbPair) {
      const res = await window.windpulse.adbPair(pairingAddress, pairingCode);
      if (res.success) {
        wp.addLog("Pairing successful! Now connect using the wireless port.", "success");
        setPairingOpen(false);
        setPairingAddress("");
        setPairingCode("");
      } else {
        wp.addLog(`Pairing failed: ${res.error}`, "error");
      }
    } else {
      wp.addLog("[Preview] Would pair with " + pairingAddress, "info");
    }
  }, [pairingAddress, pairingCode, wp]);

  const handleTabSwitch = useCallback((tab: ActiveTab) => {
    prevTab.current = activeTab;
    setActiveTab(tab);
  }, [activeTab]);

  const handleSwitchToWireless = useCallback((serial: string) => {
    wp.activateWireless(serial);
  }, [wp]);

  const handleSelectHistoryDevice = useCallback(
    (entry: DeviceHistoryEntry) => {
      if (entry.transport === "Wi-Fi" && /^\d{1,3}(?:\.\d{1,3}){3}:\d+$/.test(entry.serial)) {
        wp.addLog(`Reconnecting to ${entry.name} (${entry.serial})...`, "info");
        handleConnectIp(entry.serial);
      } else {
        wp.addLog(
          `${entry.name} was connected via ${entry.transport} and is currently disconnected. Reconnect the device and click Scan.`,
          "warning"
        );
        wp.refreshDevices();
      }
    },
    [handleConnectIp, wp]
  );

  const slideDirection = activeTab === "settings" ? "right" : "left";
  const connectionType = wp.getConnectionType(wp.selectedDevice);

  const {
    options: deviceOptions,
    historyByOption,
    disconnectedCount,
  } = useDeviceSelectModel(wp.devices, wp.deviceHistory);

  /* ─── Sidebar Content ─── */
  const sidebarContent = (
    <div className="flex flex-col h-full gap-3">
      {/* Title + quick actions */}
      <div className="flex items-center justify-between gap-2 px-0.5">
        <h1 className="text-base font-bold text-foreground tracking-tight">WindPulse</h1>
        <div className="flex items-center gap-1.5">
          <button
            onClick={() => setShortcutsOpen(true)}
            className="p-1.5 rounded-lg bg-secondary/50 hover:bg-secondary transition-colors text-muted-foreground hover:text-primary"
            title="Keyboard Shortcuts (Ctrl + /)"
          >
            <Keyboard size={14} />
          </button>
          <button
            onClick={() => setHowToUseOpen(true)}
            className="p-1.5 rounded-lg bg-secondary/50 hover:bg-secondary transition-colors text-muted-foreground hover:text-primary"
            title="How to use"
          >
            <BookOpen size={14} />
          </button>
        </div>
      </div>

      {/* Tab Switcher */}
      <div className="flex bg-secondary/60 rounded-lg p-0.5 gap-0.5 relative">
        <motion.div
          className="absolute top-0.5 bottom-0.5 rounded-md bg-card shadow-sm"
          animate={{ x: activeTab === "mirror" ? 0 : "100%" }}
          style={{ width: "calc(50% - 2px)" }}
          transition={{ type: "spring", stiffness: 400, damping: 30 }}
        />
        <button
          onClick={() => handleTabSwitch("mirror")}
          className={`flex-1 py-1.5 rounded-md text-[11px] font-semibold transition-colors relative z-10 ${activeTab === "mirror" ? "text-foreground" : "text-muted-foreground hover:text-foreground"}`}
        >
          Mirror
        </button>
        <button
          onClick={() => handleTabSwitch("settings")}
          className={`flex-1 py-1.5 rounded-md text-[11px] font-semibold transition-colors flex items-center justify-center gap-1 relative z-10 ${activeTab === "settings" ? "text-foreground" : "text-muted-foreground hover:text-foreground"}`}
        >
          <Settings size={11} /> Settings
        </button>
      </div>

      {/* Tab Content */}
      <div className="flex-1 min-h-0 overflow-hidden relative">
        <AnimatePresence mode="wait" initial={false}>
          {activeTab === "mirror" ? (
            <motion.div
              key="mirror-tab"
              className="flex flex-col h-full gap-3"
              initial={slideDirection === "left" ? "enterFromLeft" : "enterFromRight"}
              animate="center"
              exit={slideDirection === "left" ? "exitToRight" : "exitToLeft"}
              variants={slideVariants}
              transition={{ duration: 0.2, ease: [0.25, 0.46, 0.45, 0.94] }}
            >
              {/* Mirror Tab */}
              <MirrorSidebarTab
                devices={wp.devices}
                selectedDevice={wp.selectedDevice}
                setSelectedDevice={wp.setSelectedDevice}
                deviceOptions={deviceOptions}
                historyByOption={historyByOption}
                disconnectedCount={disconnectedCount}
                connectionType={connectionType}
                refreshDevices={wp.refreshDevices}
                handleSelectHistoryDevice={handleSelectHistoryDevice}
                setHowToUseOpen={setHowToUseOpen}
                setQrModalOpen={setQrModalOpen}
                handleSwitchToWireless={handleSwitchToWireless}
                pairingOpen={pairingOpen}
                setPairingOpen={setPairingOpen}
                pairingCode={pairingCode}
                setPairingCode={setPairingCode}
                pairingAddress={pairingAddress}
                setPairingAddress={setPairingAddress}
                handlePair={handlePair}
                savedDevices={savedDevices}
                handleConnectIp={handleConnectIp}
                handleRemoveSaved={handleRemoveSaved}
                status={wp.status}
                sessionsCount={wp.sessions.length + (wp.nativeMirrorActive ? 1 : 0)}
                logs={wp.logs}
                mainSection={mainSection}
                handleStart={handleStart}
                stopAll={wp.stopAll}
              />
            </motion.div>
          ) : (
            /* Settings Tab */
            <motion.div
              key="settings-tab"
              className="h-full overflow-y-auto scrollbar-minimal space-y-3"
              initial={slideDirection === "right" ? "enterFromRight" : "enterFromLeft"}
              animate="center"
              exit={slideDirection === "right" ? "exitToLeft" : "exitToRight"}
              variants={slideVariants}
              transition={{ duration: 0.2, ease: [0.25, 0.46, 0.45, 0.94] }}
            >
              <AppSettingsTab
                gpuProfile={wp.gpuProfile}
                onApplyGpuOptimization={applyGpuOptimization}
                theme={themeCtx.theme}
                setTheme={themeCtx.setTheme}
                isReady={isReady}
                isDownloading={isDownloading}
                isCheckingUpdates={isCheckingUpdates}
                checkError={checkError}
                updateInfo={updateInfo}
                updateProgress={updateProgress}
                checkForUpdates={checkForUpdates}
                applyUpdateAndRestart={applyUpdateAndRestart}
                openDownloadedInstaller={openDownloadedInstaller}
                isElectron={wp.isElectron}
              />
            </motion.div>
          )}
        </AnimatePresence>
      </div>
    </div>
  );

  return (
    <>
      <AnimatePresence>{loading && <LoadingScreen onComplete={handleLoadComplete} />}</AnimatePresence>
      <ShortcutsModal open={shortcutsOpen} onClose={() => setShortcutsOpen(false)} />
      <HowToUseModal open={howToUseOpen} onClose={() => setHowToUseOpen(false)} />
      <QRCodeModal
        open={qrModalOpen}
        onClose={() => setQrModalOpen(false)}
        onDeviceConnected={(serial) => wp.selectAndSaveDevice(serial)}
        isElectron={wp.isElectron}
        addLog={wp.addLog}
        refreshDevices={wp.refreshDevices}
      />

      {/* Mobile Header */}
      <div className="lg:hidden sticky top-0 z-30 bg-card/90 backdrop-blur-md border-b border-border px-3 py-2 flex items-center justify-between">
        <h1 className="text-sm font-bold text-foreground">WindPulse</h1>
        <div className="flex items-center gap-2">
          <StatusBadge status={wp.status} count={wp.sessions.length} />
          <button
            onClick={() => setShortcutsOpen(true)}
            className="p-1.5 rounded-lg hover:bg-secondary transition-colors"
            title="Keyboard Shortcuts"
          >
            <Keyboard size={15} className="text-muted-foreground" />
          </button>
          <button onClick={() => setSidebarOpen(true)} className="p-1.5 rounded-lg hover:bg-secondary transition-colors">
            <Menu size={16} className="text-muted-foreground" />
          </button>
        </div>
      </div>

      {/* Mobile Sidebar Overlay */}
      <AnimatePresence>
        {sidebarOpen && (
          <motion.div
            className="fixed inset-0 z-40 lg:hidden"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
          >
            <div className="absolute inset-0 bg-foreground/10 backdrop-blur-sm" onClick={() => setSidebarOpen(false)} />
            <motion.div
              className="absolute right-0 top-0 bottom-0 w-[85%] max-w-sm bg-card p-4 overflow-y-auto scrollbar-minimal"
              initial={{ x: "100%" }}
              animate={{ x: 0 }}
              exit={{ x: "100%" }}
              transition={{ type: "spring", damping: 30, stiffness: 300 }}
              style={{ boxShadow: "-4px 0 30px -8px rgb(0 0 0 / 0.1)" }}
            >
              <button onClick={() => setSidebarOpen(false)} className="absolute top-3 right-3 p-1 rounded-lg hover:bg-secondary transition-colors">
                <X size={14} className="text-muted-foreground" />
              </button>
              {sidebarContent}
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>

      <div className="h-full flex flex-col lg:flex-row overflow-hidden">
        {/* Desktop Sidebar */}
        <aside className="hidden lg:flex w-72 shrink-0 bg-card p-4 flex-col border-r border-border h-full sticky top-0 overflow-y-auto scrollbar-minimal">
          {sidebarContent}
        </aside>

        {/* Main Content */}
        <main className="flex-1 overflow-y-auto scrollbar-minimal">
          <motion.div
            className={`${mainSection !== "mirror" ? "max-w-5xl" : "max-w-2xl"} mx-auto px-4 pb-4 space-y-2.5 pt-3 transition-[max-width] duration-200`}
            initial={{ opacity: 0, y: 10 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.3, delay: 0.1 }}
          >
            <div className="mb-1 flex items-center justify-between gap-2 flex-wrap">
              <div>
                <h2 className="text-base font-bold text-foreground">
                  {mainSection === "mirror"
                    ? "Mirror Settings"
                    : mainSection === "virtual_webcam"
                      ? "Virtual Webcam"
                      : "Creator Studio"}
                </h2>
                <p className="text-[11px] text-muted-foreground mt-0.5">
                  {mainSection === "mirror"
                    ? "Configure your mirror session"
                    : mainSection === "virtual_webcam"
                      ? "Expose your Android camera as a native Windows 11 webcam"
                      : "Screen mirror + customizable circular camera PiP overlay for tutorials"}
                </p>
              </div>
              <div className="flex bg-secondary/70 rounded-lg p-0.5 gap-0.5 border border-border shrink-0">
                <button
                  type="button"
                  onClick={() => setMainSection("mirror")}
                  className={`px-2.5 py-1 rounded-md text-[10px] font-semibold flex items-center gap-1 whitespace-nowrap shrink-0 transition-colors ${
                    mainSection === "mirror"
                      ? "bg-card text-foreground shadow-sm"
                      : "text-muted-foreground hover:text-foreground"
                  }`}
                >
                  <Monitor size={11} /> Mirror
                </button>
                <button
                  type="button"
                  onClick={() => setMainSection("virtual_webcam")}
                  className={`px-2.5 py-1 rounded-md text-[10px] font-semibold flex items-center gap-1 whitespace-nowrap shrink-0 transition-colors ${
                    mainSection === "virtual_webcam"
                      ? "bg-card text-foreground shadow-sm"
                      : "text-muted-foreground hover:text-foreground"
                  }`}
                >
                  <Video size={11} /> Virtual Webcam
                </button>
                <button
                  type="button"
                  onClick={() => setMainSection("creator_studio")}
                  className={`px-2.5 py-1 rounded-md text-[10px] font-semibold flex items-center gap-1 whitespace-nowrap shrink-0 transition-colors ${
                    mainSection === "creator_studio"
                      ? "bg-card text-foreground shadow-sm"
                      : "text-muted-foreground hover:text-foreground"
                  }`}
                >
                  <Clapperboard size={11} /> Creator Studio
                </button>
              </div>
            </div>

            <AnimatePresence mode="wait" initial={false}>
              {mainSection === "creator_studio" ? (
                <motion.div
                  key="main-creator-studio"
                  initial="enterFromRight"
                  animate="center"
                  exit="exitToRight"
                  variants={slideVariants}
                  transition={{ duration: 0.2, ease: [0.25, 0.46, 0.45, 0.94] }}
                  className="space-y-2.5"
                >
                  <CreatorStudioPanel
                    creator={creator}
                    vcam={vcam}
                    devices={wp.devices}
                    deviceHistory={wp.deviceHistory}
                    selectedDevice={wp.selectedDevice}
                    onSelectDevice={wp.setSelectedDevice}
                    onSelectHistoryDevice={handleSelectHistoryDevice}
                  />
                </motion.div>
              ) : mainSection === "virtual_webcam" ? (
                <motion.div
                  key="main-virtual-webcam"
                  initial="enterFromRight"
                  animate="center"
                  exit="exitToRight"
                  variants={slideVariants}
                  transition={{ duration: 0.2, ease: [0.25, 0.46, 0.45, 0.94] }}
                  className="space-y-2.5"
                >
                  <VirtualWebcamPanel
                    vcam={vcam}
                    devices={wp.devices}
                    deviceHistory={wp.deviceHistory}
                    selectedDevice={wp.selectedDevice}
                    onSelectDevice={wp.setSelectedDevice}
                    onSelectHistoryDevice={handleSelectHistoryDevice}
                  />
                </motion.div>
              ) : (
                <motion.div
                  key="main-mirror"
                  initial="enterFromLeft"
                  animate="center"
                  exit="exitToLeft"
                  variants={slideVariants}
                  transition={{ duration: 0.2, ease: [0.25, 0.46, 0.45, 0.94] }}
                  className="space-y-2.5"
                >
                  {wp.nativeMirrorActive && (
                    <div className="p-3 rounded-xl bg-card border border-primary/30 shadow-sm space-y-2">
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex items-center gap-2 min-w-0">
                          <span className="w-2 h-2 rounded-full bg-emerald-500 animate-pulse shrink-0" />
                          <span className="text-xs font-semibold text-foreground truncate">
                            Native D3D11 Mirror
                          </span>
                          {wp.nativeMirrorStatus && (
                            <span className="text-[10px] font-mono text-muted-foreground tabular-nums">
                              {wp.nativeMirrorStatus.width}×{wp.nativeMirrorStatus.height} • {wp.nativeMirrorStatus.fps} FPS • {wp.nativeMirrorStatus.frames_decoded} frames
                            </span>
                          )}
                        </div>
                        <button
                          type="button"
                          onClick={wp.stopAll}
                          className="px-2.5 py-1 rounded-lg bg-destructive/15 hover:bg-destructive/25 text-destructive text-[10px] font-semibold transition-colors"
                        >
                          Stop
                        </button>
                      </div>
                      <div className="rounded-lg overflow-hidden bg-black border border-border aspect-[9/16] max-h-[420px] mx-auto flex items-center justify-center">
                        {wp.nativePreviewBinaryUrl ? (
                          <Nv12PreviewCanvas
                            binaryUrl={wp.nativePreviewBinaryUrl}
                            active={wp.nativeMirrorActive}
                            onFallback={wp.onNativePreviewFallback}
                          />
                        ) : wp.nativePreviewFrame ? (
                          <img
                            src={`data:image/bmp;base64,${wp.nativePreviewFrame.data_base64}`}
                            alt="Native D3D11 Mirror"
                            className="w-full h-full object-contain"
                          />
                        ) : (
                          <span className="text-[11px] text-muted-foreground">
                            Initializing MFT D3D11 stream...
                          </span>
                        )}
                      </div>
                    </div>
                  )}
                  <MirrorSettingsSection
                    activePreset={activePreset}
                    applyPreset={applyPreset}
                    incognito={incognito}
                    toggleIncognito={toggleIncognito}
                    setIncognito={setIncognito}
                    audioOnly={audioOnly}
                    enableMirror={enableMirror}
                    audioRoute={audioRoute}
                    setAudioRoute={setAudioRoute}
                    mirrorEngine={mirrorEngine}
                    setMirrorEngine={setMirrorEngine}
                    mirrorMaxSize={mirrorMaxSize}
                    setMirrorMaxSize={setMirrorMaxSize}
                    mirrorMaxFps={mirrorMaxFps}
                    setMirrorMaxFps={setMirrorMaxFps}
                    lowLatencyCodec={lowLatencyCodec}
                    setLowLatencyCodec={setLowLatencyCodec}
                    noMouseHover={noMouseHover}
                    setNoMouseHover={setNoMouseHover}
                    printFps={printFps}
                    setPrintFps={setPrintFps}
                    encoder={encoder}
                    setEncoder={setEncoder}
                    hwdec={hwdec}
                    setHwdec={setHwdec}
                    alwaysOnTop={alwaysOnTop}
                    setAlwaysOnTop={setAlwaysOnTop}
                    borderless={borderless}
                    setBorderless={setBorderless}
                    bitrate={bitrate}
                    setBitrate={setBitrate}
                    audioBuffer={audioBuffer}
                    setAudioBuffer={setAudioBuffer}
                    enableCamera={enableCamera}
                    noCamAudio={noCamAudio}
                    setNoCamAudio={setNoCamAudio}
                    camTorch={camTorch}
                    setCamTorch={setCamTorch}
                    camHighSpeed={camHighSpeed}
                    setCamHighSpeed={setCamHighSpeed}
                    camSource={camSource}
                    setCamSource={setCamSource}
                    camRes={camRes}
                    setCamRes={setCamRes}
                    camFps={camFps}
                    setCamFps={setCamFps}
                    camOrientation={camOrientation}
                    setCamOrientation={setCamOrientation}
                    camZoom={camZoom}
                    setCamZoom={setCamZoom}
                    keepAwake={keepAwake}
                    setKeepAwake={setKeepAwake}
                    screenOff={screenOff}
                    setScreenOff={setScreenOff}
                    hidKeyboard={hidKeyboard}
                    setHidKeyboard={setHidKeyboard}
                    hidMouse={hidMouse}
                    setHidMouse={setHidMouse}
                    hidGamepad={hidGamepad}
                    setHidGamepad={setHidGamepad}
                    tabletMode={tabletMode}
                    tabletRes={tabletRes}
                    setTabletRes={setTabletRes}
                    tabletDpi={tabletDpi}
                    setTabletDpi={setTabletDpi}
                    handleModeSwitch={handleModeSwitch}
                  />
                </motion.div>
              )}
            </AnimatePresence>
          </motion.div>
        </main>
      </div>

      {/* Floating Update Ready Banner */}
      <AnimatePresence>
        {isReady && !updateBannerDismissed && (
          <motion.div
            initial={{ opacity: 0, y: 40, scale: 0.95 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 20, scale: 0.95 }}
            className="fixed bottom-4 right-4 z-50 px-3.5 py-2.5 rounded-xl bg-card border border-border shadow-xl flex items-center gap-3"
          >
            <div className="w-7 h-7 rounded-lg bg-success/10 text-success flex items-center justify-center shrink-0">
              <Check size={14} />
            </div>
            <div className="min-w-0">
              <p className="text-[11px] font-medium text-foreground whitespace-nowrap">
                {updateInfo?.latest_version ? `Update ${updateInfo.latest_version} ready` : "Update ready"}
              </p>
              <p className="text-[9px] text-muted-foreground whitespace-nowrap">
                Downloaded in background
              </p>
            </div>
            <div className="flex items-center gap-1.5 shrink-0 ml-1">
              <button
                type="button"
                onClick={() => applyUpdateAndRestart()}
                className="px-2.5 py-1.5 rounded-lg bg-primary hover:opacity-90 text-primary-foreground text-[10px] font-medium flex items-center gap-1.5 whitespace-nowrap shadow-sm transition-all"
              >
                <Download size={10} /> Update Now
              </button>
              <button
                type="button"
                onClick={() => setUpdateBannerDismissed(true)}
                className="text-muted-foreground hover:text-foreground p-1 rounded-lg hover:bg-secondary transition-colors"
                title="Later"
              >
                <X size={12} />
              </button>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </>
  );
};

export default Index;
