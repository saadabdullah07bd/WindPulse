import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import MirrorSettingsSection from "@/components/MirrorSettingsSection";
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

const RX580_PROFILE: GpuProfileInfo = {
  name: "Radeon RX 580 Series",
  vendor: "AMD",
  tier: "amd_polaris",
  dedicated_vram_mb: 8192,
  shared_mem_mb: 8192,
  is_integrated_apu: false,
  h264_hwdec: true,
  hevc_hwdec: true,
  av1_hwdec: false,
  recommended_encoder: "H.264 (AVC)",
  recommended_hwdec: "D3D11VA (Direct3D 11)",
  recommended_render_driver: "direct3d",
  recommended_bitrate_mbps: 12,
  profile_note: "AMD Polaris (RX 500/580) tuned — D3D11VA H.264/HEVC, balanced AI cadence",
};

describe("GPU Optimization & Multi-Device Persistence", () => {
  beforeEach(() => {
    vi.stubGlobal("localStorage", createMemoryStorage());
  });

  it("displays GPU hardware codec badges and invokes Auto-Optimize callback", () => {
    const onOptimize = vi.fn();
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
        hwdec="D3D11VA (Direct3D 11)"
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
        setCamSource={vi.fn()}
        camRes="1920x1080"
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
        gpuProfile={RX580_PROFILE}
        onApplyGpuOptimization={onOptimize}
      />
    );

    expect(screen.getByText("Radeon RX 580 Series")).toBeInTheDocument();
    expect(screen.getByText("H.264 HW")).toBeInTheDocument();
    expect(screen.getByText("H.265 HW")).toBeInTheDocument();
    expect(screen.getByText("AV1 SW")).toBeInTheDocument();

    fireEvent.click(screen.getByText("Auto-Optimize"));
    expect(onOptimize).toHaveBeenCalledTimes(1);
  });

  it("preserves friendly names across multiple saved TCP/IP devices", () => {
    saveDevice("192.168.1.10:5555", "Pixel 8 Pro");
    saveDevice("192.168.1.25:5555", "Galaxy S22 Ultra");
    // Re-selecting without explicit name must keep the friendly name intact
    saveDevice("192.168.1.25:5555");

    const saved = getSavedDevices();
    expect(saved).toHaveLength(2);
    expect(saved[0]).toMatchObject({ ip: "192.168.1.10:5555", name: "Pixel 8 Pro" });
    expect(saved[1]).toMatchObject({ ip: "192.168.1.25:5555", name: "Galaxy S22 Ultra" });

    removeSavedDevice("192.168.1.10:5555");
    expect(getSavedDevices()).toHaveLength(1);
  });
});
