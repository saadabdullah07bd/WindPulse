import { describe, it, expect, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import CreatorStudioPanel from "@/components/CreatorStudioPanel";
import MirrorSettingsSection from "@/components/MirrorSettingsSection";
import { DEFAULT_CREATOR_PIP } from "@/lib/vcamPrefs";
import type { useCreatorStudio } from "@/hooks/useCreatorStudio";
import type { useVirtualWebcam } from "@/hooks/useVirtualWebcam";
import { DEFAULT_PHONE_MIC_CONFIG, DEFAULT_VIDEO_EFFECTS } from "@/hooks/useVirtualWebcam";

function makeCreatorMock(
  overrides: Partial<ReturnType<typeof useCreatorStudio>> = {}
): ReturnType<typeof useCreatorStudio> {
  return {
    stagePreset: "landscape_1080",
    setStagePreset: vi.fn(),
    screenMaxSize: 1920,
    setScreenMaxSize: vi.fn(),
    screenFps: "30",
    setScreenFps: vi.fn(),
    screenBitrateMbps: 12,
    setScreenBitrateMbps: vi.fn(),
    screenOrientation: "Normal",
    setScreenOrientation: vi.fn(),
    audioRoute: "both",
    setAudioRoute: vi.fn(),
    hidControl: true,
    setHidControl: vi.fn(),
    cameraFacing: "front",
    setCameraFacing: vi.fn(),
    cameraId: "",
    setCameraId: vi.fn(),
    cameraRes: "1280x720",
    setCameraRes: vi.fn(),
    cameraFps: "30",
    setCameraFps: vi.fn(),
    camSizesForLens: ["1920x1080", "1280x720"],
    camFpsForLens: ["15", "24", "30"],
    exposeToVcam: true,
    setExposeToVcam: vi.fn(),
    applyCamStudioFx: false,
    setApplyCamStudioFx: vi.fn(),
    pip: DEFAULT_CREATOR_PIP,
    updatePip: vi.fn(),
    resetPip: vi.fn(),
    busy: false,
    error: null,
    startCreatorStudio: vi.fn(),
    stopCreatorStudio: vi.fn(),
    ...overrides,
  };
}

function makeVcamMock(): ReturnType<typeof useVirtualWebcam> {
  return {
    hasApi: true,
    status: {
      protocol_version: 1,
      service_pid: 99,
      state: "camera_ready",
      vcam_registered: true,
      dll_registered: true,
      dll_path: null,
      vcam_supported: true,
      streaming: false,
      test_pattern_active: false,
      creator_mode: false,
      consumer_count: 0,
      device_serial: "S22U",
      device_model: "SM_S908U1",
      transport: "usb",
      camera_facing: "front",
      camera_id: null,
      width: 1920,
      height: 1080,
      fps: 30,
      background_mode: false,
      frames_decoded: 0,
      frames_dropped: 0,
      reconnect_attempts: 0,
      shm_path: "",
      last_error: null,
      effects: DEFAULT_VIDEO_EFFECTS,
      ai_segmentation_ready: true,
      gpu_effects_active: false,
    },
    serviceRunning: true,
    effectiveState: "camera_ready",
    busy: false,
    lastError: null,
    previewEnabled: false,
    setPreviewEnabled: vi.fn(),
    previewFrame: null,
    previewBinaryUrl: undefined,
    onPreviewFallback: vi.fn(),
    discoveredCameras: [],
    supportedSizes: ["1920x1080", "1280x720"],
    supportedFps: ["15", "24", "30"],
    facing: "front",
    setFacing: vi.fn(),
    cameraId: "",
    setCameraId: vi.fn(),
    resolution: "1920x1080",
    setResolution: vi.fn(),
    fps: "30",
    setFps: vi.fn(),
    orientation: "Normal",
    setOrientation: vi.fn(),
    bitrateMbps: 12,
    setBitrateMbps: vi.fn(),
    backgroundMode: false,
    updateBackgroundMode: vi.fn(),
    linkMicWithWebcam: false,
    toggleLinkMicWithWebcam: vi.fn(),
    effects: DEFAULT_VIDEO_EFFECTS,
    updateEffects: vi.fn(),
    applyStudioPreset: vi.fn(),
    resetEffects: vi.fn(),
    micConfig: DEFAULT_PHONE_MIC_CONFIG,
    audioOutputs: [],
    micBusy: false,
    refreshAudioOutputs: vi.fn(),
    updateMicConfig: vi.fn(),
    startPhoneMic: vi.fn(),
    stopPhoneMic: vi.fn(),
    installVbCable: vi.fn(),
    previewGrid: false,
    setPreviewGrid: vi.fn(),
    screenRingLight: false,
    toggleScreenRingLight: vi.fn(),
    openMiniController: vi.fn(),
    startVirtualWebcam: vi.fn(),
    stopVirtualWebcam: vi.fn(),
    toggleTestPattern: vi.fn(),
    shutdownService: vi.fn(),
    registerDll: vi.fn(),
    unregisterDll: vi.fn(),
    refreshStatus: vi.fn(),
    probeCameras: vi.fn(),
  };
}

describe("Creator Studio & 3-Way Audio Routing", () => {
  it("renders CreatorStudioPanel with custom PiP HUD editor, bubble shapes, angle presets, and 3-way audio", () => {
    const updatePipSpy = vi.fn();
    render(
      <CreatorStudioPanel
        creator={makeCreatorMock({ updatePip: updatePipSpy })}
        vcam={makeVcamMock()}
        devices={[{ serial: "S22U", model: "SM_S908U1", name: "Galaxy S22 Ultra", state: "device" }]}
        selectedDevice="S22U"
        onSelectDevice={vi.fn()}
      />
    );

    expect(screen.getByText("Tutorial Stage & Custom PiP Canvas")).toBeInTheDocument();
    const stage = screen.getByTestId("creator-pip-stage");
    expect(stage).toBeInTheDocument();

    // Header Snap/Guides/TL/TR/C/BL buttons removed per UX feedback; corner resize handle present
    expect(screen.queryByRole("button", { name: "Bottom Left" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Guides" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Snap" })).not.toBeInTheDocument();

    vi.spyOn(stage, "getBoundingClientRect").mockReturnValue({
      x: 0,
      y: 0,
      left: 0,
      top: 0,
      width: 400,
      height: 225,
      right: 400,
      bottom: 225,
      toJSON: () => ({}),
    });
    const seHandle = screen.getByRole("button", { name: "Resize bottom-right" });
    fireEvent.pointerDown(seHandle, { clientX: 300, clientY: 180 });
    fireEvent.pointerUp(stage, { clientX: 380, clientY: 220 });
    expect(updatePipSpy).toHaveBeenCalledWith(
      expect.objectContaining({ scale: expect.any(Number) }),
      true
    );

    fireEvent.click(screen.getByRole("button", { name: "Rounded" }));
    expect(updatePipSpy).toHaveBeenCalledWith({ shape: "rounded" }, true);

    fireEvent.click(screen.getByRole("button", { name: "90°" }));
    expect(updatePipSpy).toHaveBeenCalledWith({ cam_rotation_deg: 90 }, true);

    expect(screen.getByText("Phone + PC")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Start Creator Studio" })).toBeInTheDocument();
  });

  it("allows Phone + PC or Phone Only in Incognito mode while disabling PC Only", () => {
    const setAudioRoute = vi.fn();
    render(
      <MirrorSettingsSection
        activePreset="balanced"
        applyPreset={vi.fn()}
        incognito={true}
        toggleIncognito={vi.fn()}
        setIncognito={vi.fn()}
        audioOnly={false}
        enableMirror={true}
        audioRoute="phone"
        setAudioRoute={setAudioRoute}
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
      />
    );

    const pcOnly = screen.getByRole("button", { name: "PC Only" });
    const both = screen.getByRole("button", { name: "Phone + PC" });
    const phoneOnly = screen.getByRole("button", { name: "Phone Only" });

    expect(pcOnly).toBeDisabled();
    expect(both).not.toBeDisabled();
    expect(phoneOnly).not.toBeDisabled();

    fireEvent.click(both);
    expect(setAudioRoute).toHaveBeenCalledWith("both");
  });
});
