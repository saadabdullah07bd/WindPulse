import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import GpuProfileCard from "@/components/GpuProfileCard";
import MirrorSettingsSection from "@/components/MirrorSettingsSection";
import NativeMirrorStage from "@/components/NativeMirrorStage";
import CustomSelect from "@/components/CustomSelect";
import { loadSavedMirrorPrefs, saveMirrorPrefs, DEFAULT_MIRROR_PREFS } from "@/lib/mirrorPrefs";
import { saveDevice, getSavedDevices, removeSavedDevice } from "@/lib/savedDevices";
import type { GpuProfileInfo } from "@/types/windpulse";

function createMemoryStorage() {
  const store = new Map<string, string>();
  return {
    getItem: (key: string) => store.get(key) ?? null,
    setItem: (key: string, val: string) => { store.set(key, val); },
    removeItem: (key: string) => { store.delete(key); },
    clear: () => { store.clear(); },
  };
}

const RX6800_PROFILE: GpuProfileInfo = {
  name: "AMD Radeon RX 6800",
  vendor: "AMD",
  architecture: "AMD RDNA 2",
  tier: "amd_rdna_modern",
  dedicated_vram_mb: 16384,
  shared_mem_mb: 16384,
  is_integrated_apu: false,
  h264_hwdec: true,
  hevc_hwdec: true,
  av1_hwdec: true,
  h264_hwenc: true,
  hevc_hwenc: true,
  av1_hwenc: false,
  recommended_encoder: "H.265 (HEVC)",
  recommended_hwdec: "D3D11VA (Direct3D 11)",
  recommended_render_driver: "direct3d11",
  recommended_bitrate_mbps: 20,
  profile_note: "AMD RDNA 2 (RX 6000) — VCN 3.0 H.264 / HEVC / AV1 HW Decode (no AV1 HW Encoder)",
};

describe("GPU Profile Card, Mirror Prefs & UI Fixes", () => {
  beforeEach(() => {
    vi.stubGlobal("localStorage", createMemoryStorage());
  });

  it("shows AMD RDNA 2 architecture and separates AV1 HW Decode vs missing AV1 HW Encoder", () => {
    const onOptimize = vi.fn();
    render(
      <GpuProfileCard
        gpuProfile={RX6800_PROFILE}
        onApplyOptimization={onOptimize}
      />
    );

    expect(screen.getByText("AMD Radeon RX 6800")).toBeInTheDocument();
    expect(screen.getByText("AMD RDNA 2")).toBeInTheDocument();
    expect(screen.getByText("AV1 ✓")).toBeInTheDocument();
    expect(screen.getByText("AV1 —")).toBeInTheDocument();

    fireEvent.click(screen.getByText("Optimize"));
    expect(onOptimize).toHaveBeenCalledTimes(1);
  });

  it("persists Mirror settings cleanly across app restarts", () => {
    saveMirrorPrefs({
      ...DEFAULT_MIRROR_PREFS,
      encoder: "H.265 (HEVC)",
      bitrate: 24,
      audioRoute: "both",
      alwaysOnTop: true,
      gpuAutoTuned: true,
    });

    const restored = loadSavedMirrorPrefs();
    expect(restored.encoder).toBe("H.265 (HEVC)");
    expect(restored.bitrate).toBe(24);
    expect(restored.audioRoute).toBe("both");
    expect(restored.alwaysOnTop).toBe(true);
    expect(restored.gpuAutoTuned).toBe(true);
  });

  it("preserves friendly names across multiple saved TCP/IP devices", () => {
    saveDevice("192.168.1.10:5555", "Pixel 8 Pro");
    saveDevice("192.168.1.25:5555", "Galaxy S22 Ultra");
    saveDevice("192.168.1.25:5555");

    const saved = getSavedDevices();
    expect(saved).toHaveLength(2);
    expect(saved[0]).toMatchObject({ ip: "192.168.1.10:5555", name: "Pixel 8 Pro" });
    expect(saved[1]).toMatchObject({ ip: "192.168.1.25:5555", name: "Galaxy S22 Ultra" });

    removeSavedDevice("192.168.1.10:5555");
    expect(getSavedDevices()).toHaveLength(1);
  });

  it("capitalizes Camera Source (Back/Front/External) in Mirror Settings and hides suffix in narrow triggers", () => {
    const setCamSource = vi.fn();
    render(
      <MirrorSettingsSection
        activePreset="balanced"
        applyPreset={vi.fn()}
        incognito={false}
        toggleIncognito={vi.fn()}
        setIncognito={vi.fn()}
        audioOnly={false}
        enableMirror={true}
        audioRoute="pc"
        setAudioRoute={vi.fn()}
        encoder="H.264 (AVC)"
        setEncoder={vi.fn()}
        hwdec="Auto (Hardware)"
        setHwdec={vi.fn()}
        alwaysOnTop={false}
        setAlwaysOnTop={vi.fn()}
        borderless={false}
        setBorderless={vi.fn()}
        bitrate={12}
        setBitrate={vi.fn()}
        audioBuffer={50}
        setAudioBuffer={vi.fn()}
        enableCamera={false}
        noCamAudio={false}
        setNoCamAudio={vi.fn()}
        camTorch={false}
        setCamTorch={vi.fn()}
        camHighSpeed={false}
        setCamHighSpeed={vi.fn()}
        camSource="back"
        setCamSource={setCamSource}
        camRes="1280x720"
        setCamRes={vi.fn()}
        camFps="30"
        setCamFps={vi.fn()}
        camOrientation="Normal"
        setCamOrientation={vi.fn()}
        camZoom={1}
        setCamZoom={vi.fn()}
        keepAwake={false}
        setKeepAwake={vi.fn()}
        screenOff={false}
        setScreenOff={vi.fn()}
        hidKeyboard={false}
        setHidKeyboard={vi.fn()}
        hidMouse={false}
        setHidMouse={vi.fn()}
        hidGamepad={false}
        setHidGamepad={vi.fn()}
        tabletMode={false}
        tabletRes="1920x1080"
        setTabletRes={vi.fn()}
        tabletDpi="240 DPI"
        setTabletDpi={vi.fn()}
        handleModeSwitch={vi.fn()}
      />
    );

    expect(screen.getByText("Back")).toBeInTheDocument();
    fireEvent.click(screen.getByText("Back"));
    fireEvent.click(screen.getByText("Front"));
    expect(setCamSource).toHaveBeenCalledWith("front");

    const { container } = render(
      <CustomSelect
        label="Resolution"
        value="1280x720"
        onChange={vi.fn()}
        options={["1920x1080", "1280x720"]}
        hideTriggerSuffix
        renderSuffix={() => "16:9"}
      />
    );
    const triggerBtn = container.querySelector("button");
    expect(triggerBtn?.textContent).toBe("1280x720");
  });

  it("persists 2x Mirror Engine, Max Resolution, Max FPS, Low-Latency Codec & Mouse Hover prefs cleanly", () => {
    saveMirrorPrefs({
      ...DEFAULT_MIRROR_PREFS,
      mirrorEngine: "native",
      mirrorMaxSize: "1920",
      mirrorMaxFps: "120",
      lowLatencyCodec: true,
      noMouseHover: true,
      printFps: true,
    });
    const restored = loadSavedMirrorPrefs();
    expect(restored.mirrorEngine).toBe("native");
    expect(restored.mirrorMaxSize).toBe("1920");
    expect(restored.mirrorMaxFps).toBe("120");
    expect(restored.lowLatencyCodec).toBe(true);
    expect(restored.noMouseHover).toBe(true);
    expect(restored.printFps).toBe(true);

    const setMirrorEngine = vi.fn();
    render(
      <MirrorSettingsSection
        activePreset="gaming"
        applyPreset={vi.fn()}
        incognito={false}
        toggleIncognito={vi.fn()}
        setIncognito={vi.fn()}
        audioOnly={false}
        enableMirror={true}
        audioRoute="pc"
        setAudioRoute={vi.fn()}
        mirrorEngine="scrcpy"
        setMirrorEngine={setMirrorEngine}
        mirrorMaxSize="1920"
        setMirrorMaxSize={vi.fn()}
        mirrorMaxFps="120"
        setMirrorMaxFps={vi.fn()}
        lowLatencyCodec={true}
        setLowLatencyCodec={vi.fn()}
        noMouseHover={true}
        setNoMouseHover={vi.fn()}
        printFps={true}
        setPrintFps={vi.fn()}
        encoder="H.265 (HEVC)"
        setEncoder={vi.fn()}
        hwdec="D3D11VA (Direct3D 11)"
        setHwdec={vi.fn()}
        alwaysOnTop={true}
        setAlwaysOnTop={vi.fn()}
        borderless={false}
        setBorderless={vi.fn()}
        bitrate={24}
        setBitrate={vi.fn()}
        audioBuffer={25}
        setAudioBuffer={vi.fn()}
        enableCamera={false}
        noCamAudio={false}
        setNoCamAudio={vi.fn()}
        camTorch={false}
        setCamTorch={vi.fn()}
        camHighSpeed={false}
        setCamHighSpeed={vi.fn()}
        camSource="back"
        setCamSource={vi.fn()}
        camRes="1280x720"
        setCamRes={vi.fn()}
        camFps="30"
        setCamFps={vi.fn()}
        camOrientation="Normal"
        setCamOrientation={vi.fn()}
        camZoom={1}
        setCamZoom={vi.fn()}
        keepAwake={false}
        setKeepAwake={vi.fn()}
        screenOff={false}
        setScreenOff={vi.fn()}
        hidKeyboard={true}
        setHidKeyboard={vi.fn()}
        hidMouse={true}
        setHidMouse={vi.fn()}
        hidGamepad={true}
        setHidGamepad={vi.fn()}
        tabletMode={false}
        tabletRes="1920x1080"
        setTabletRes={vi.fn()}
        tabletDpi="240 DPI"
        setTabletDpi={vi.fn()}
        handleModeSwitch={vi.fn()}
      />
    );
    fireEvent.click(screen.getByRole("button", { name: "Native D3D11 (In-App)" }));
    expect(setMirrorEngine).toHaveBeenCalledWith("native");
    expect(screen.getByText("Low-latency encoder")).toBeInTheDocument();
    expect(screen.getByText("Skip mouse hover events (2x faster HID)")).toBeInTheDocument();
  });

  it("dispatches Android touch and Back keycode controls from NativeMirrorStage", () => {
    const onInput = vi.fn();
    render(
      <NativeMirrorStage
        active={true}
        status={{
          protocol_version: 1,
          service_pid: 123,
          state: "streaming",
          vcam_registered: false,
          dll_registered: true,
          vcam_supported: true,
          streaming: true,
          test_pattern_active: false,
          native_mirror_mode: true,
          consumer_count: 0,
          camera_facing: "back",
          width: 1080,
          height: 2340,
          fps: 120,
          background_mode: false,
          frames_decoded: 42,
          frames_dropped: 0,
          reconnect_attempts: 0,
          shm_path: "",
        }}
        previewFrame={null}
        onFallback={vi.fn()}
        onStop={vi.fn()}
        onInput={onInput}
      />
    );
    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    expect(onInput).toHaveBeenCalledWith({ kind: "keycode", action: 0, keycode: 4 });
    expect(onInput).toHaveBeenCalledWith({ kind: "keycode", action: 1, keycode: 4 });
  });
});
