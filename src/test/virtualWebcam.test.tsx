import { describe, it, expect, vi, beforeEach } from "vitest";
import { fireEvent, render, renderHook, screen, waitFor } from "@testing-library/react";
import VirtualWebcamPanel from "@/components/VirtualWebcamPanel";
import CustomSelect from "@/components/CustomSelect";
import Nv12PreviewCanvas, { parseNv12BinaryFrame } from "@/components/Nv12PreviewCanvas";
import {
  DEFAULT_PHONE_MIC_CONFIG,
  DEFAULT_VIDEO_EFFECTS,
  formatAspectRatio,
  sortResolutionsDesc,
  useVirtualWebcam,
} from "@/hooks/useVirtualWebcam";

function makeMockVcam(overrides: Partial<ReturnType<typeof useVirtualWebcam>> = {}): ReturnType<typeof useVirtualWebcam> {
  return {
    hasApi: true,
    status: {
      protocol_version: 1,
      service_pid: 4242,
      state: "not_connected",
      vcam_registered: false,
      dll_registered: false,
      dll_path: null,
      vcam_supported: true,
      streaming: false,
      test_pattern_active: false,
      consumer_count: 0,
      device_serial: null,
      device_model: null,
      transport: null,
      camera_facing: "back",
      camera_id: null,
      width: 1280,
      height: 720,
      fps: 30,
      background_mode: true,
      frames_decoded: 0,
      frames_dropped: 0,
      reconnect_attempts: 0,
      shm_path: "C:\\ProgramData\\WindPulse\\shm\\frames.bin",
      last_error: null,
    },
    serviceRunning: true,
    effectiveState: "device_connected",
    busy: false,
    lastError: null,
    previewEnabled: false,
    setPreviewEnabled: vi.fn(),
    previewFrame: null,
    previewBinaryUrl: undefined,
    onPreviewFallback: vi.fn(),
    discoveredCameras: [],
    supportedSizes: ["1280x720", "1920x1080"],
    supportedFps: ["15", "20", "24", "30", "60"],
    facing: "back",
    setFacing: vi.fn(),
    cameraId: "",
    setCameraId: vi.fn(),
    resolution: "1280x720",
    setResolution: vi.fn(),
    fps: "30",
    setFps: vi.fn(),
    orientation: "Normal",
    setOrientation: vi.fn(),
    bitrateMbps: 8,
    setBitrateMbps: vi.fn(),
    backgroundMode: false,
    updateBackgroundMode: vi.fn(),
    linkMicWithWebcam: false,
    toggleLinkMicWithWebcam: vi.fn(),
    effects: { ...DEFAULT_VIDEO_EFFECTS },
    updateEffects: vi.fn(),
    applyStudioPreset: vi.fn(),
    resetEffects: vi.fn(),
    micConfig: { ...DEFAULT_PHONE_MIC_CONFIG },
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
    ...overrides,
  };
}

describe("VirtualWebcamPanel", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("renders driver registration prompt when COM DLL is not registered", () => {
    render(
      <VirtualWebcamPanel
        vcam={makeMockVcam()}
        devices={[{ serial: "ABC123", model: "Pixel_8", name: "Pixel 8", state: "device" }]}
        selectedDevice="ABC123"
        onSelectDevice={vi.fn()}
      />
    );
    expect(screen.getByText("Device Connected")).toBeInTheDocument();
    expect(screen.getByText("Register Driver (Admin)")).toBeInTheDocument();
    expect(screen.getByText("Start Virtual Webcam")).toBeInTheDocument();
    expect(screen.getByText("Back")).toBeInTheDocument();
  });

  it("hides driver card when registered and shows active streaming preview info", () => {
    const base = makeMockVcam();
    render(
      <VirtualWebcamPanel
        vcam={makeMockVcam({
          effectiveState: "streaming",
          status: {
            ...base.status!,
            state: "streaming",
            dll_registered: true,
            vcam_registered: true,
            streaming: true,
            consumer_count: 2,
            transport: "Wireless",
            frames_decoded: 150,
          },
        })}
        devices={[{ serial: "192.168.1.50:5555", model: "Pixel_8", name: "Pixel 8", state: "device" }]}
        selectedDevice="192.168.1.50:5555"
        onSelectDevice={vi.fn()}
      />
    );
    expect(screen.getByText("Streaming")).toBeInTheDocument();
    expect(screen.queryByText("Driver Registered")).not.toBeInTheDocument();
    expect(screen.queryByText("Test Pattern")).not.toBeInTheDocument();
    expect(screen.getByText(/1280x720 · 30 FPS · 2 app active/)).toBeInTheDocument();
  });

  it("sorts resolutions descending and computes clean aspect ratios", () => {
    expect(sortResolutionsDesc(["640x480", "1920x1080", "1280x720", "1440x1080"])).toEqual([
      "1920x1080",
      "1440x1080",
      "1280x720",
      "640x480",
    ]);
    expect(formatAspectRatio("1920x1080")).toBe("16:9");
    expect(formatAspectRatio("1440x1080")).toBe("4:3");
    expect(formatAspectRatio("1088x1088")).toBe("1:1");
  });

  it("parses WPNV binary NV12 preview packets and rejects malformed headers", () => {
    const width = 4;
    const height = 2;
    const total = 20 + (width * height * 3) / 2;
    const buf = new ArrayBuffer(total);
    const bytes = new Uint8Array(buf);
    bytes.set([0x57, 0x50, 0x4e, 0x56], 0); // "WPNV"
    const dv = new DataView(buf);
    dv.setUint32(4, width, true);
    dv.setUint32(8, height, true);
    dv.setBigUint64(12, 42n, true);
    bytes.fill(200, 20, 20 + 8); // Y
    bytes.fill(128, 28, 32); // UV

    const parsed = parseNv12BinaryFrame(buf);
    expect(parsed).not.toBeNull();
    expect(parsed?.width).toBe(4);
    expect(parsed?.height).toBe(2);
    expect(parsed?.seq).toBe("42");
    expect(parsed?.yPlane.length).toBe(8);
    expect(parsed?.uvPlane.length).toBe(4);

    bytes[0] = 0x00;
    expect(parseNv12BinaryFrame(buf)).toBeNull();
  });

  it("invokes onFallback gracefully when WebGL context is unavailable", () => {
    const onFallback = vi.fn();
    render(
      <Nv12PreviewCanvas
        binaryUrl="https://wpreview.localhost/frame"
        active={true}
        onFallback={onFallback}
      />
    );
    expect(onFallback).toHaveBeenCalledTimes(1);
  });

  it("shows windpulse-cam-service.exe SafeCam diagnostic hint on 0x80070005", () => {
    render(
      <VirtualWebcamPanel
        vcam={makeMockVcam({
          lastError: "IMFVirtualCamera::Start failed (0x80070005)",
        })}
        devices={[]}
        selectedDevice=""
        onSelectDevice={vi.fn()}
      />
    );
    expect(screen.getByText(/Why no popup appeared in Antivirus \/ SafeCam/i)).toBeInTheDocument();
    expect(screen.getAllByText(/windpulse-cam-service\.exe/).length).toBeGreaterThanOrEqual(1);
  });

  it("opens resizable preview window when pop-out button is clicked and displays Wi-Fi suffix", () => {
    const openPreviewSpy = vi.fn().mockResolvedValue(undefined);
    (window as unknown as { windpulse?: { vcamOpenPreviewWindow?: () => Promise<void> } }).windpulse = {
      vcamOpenPreviewWindow: openPreviewSpy,
    };

    render(
      <VirtualWebcamPanel
        vcam={makeMockVcam({ orientation: "90° CW" })}
        devices={[{ serial: "192.168.1.50:5555", model: "Pixel_8", name: "Pixel 8", state: "device" }]}
        selectedDevice="192.168.1.50:5555"
        onSelectDevice={vi.fn()}
      />
    );

    expect(screen.getByText("Wi-Fi")).toBeInTheDocument();
    expect(screen.getByText("Portrait 9:16")).toBeInTheDocument();
    const popoutBtn = screen.getByRole("button", { name: "Open Resizable Preview Window" });
    fireEvent.click(popoutBtn);
    expect(openPreviewSpy).toHaveBeenCalledTimes(1);
  });

  it("displays disconnected historical devices with connection mode and Disconnected badge", () => {
    render(
      <VirtualWebcamPanel
        vcam={makeMockVcam({ backgroundMode: false })}
        devices={[]}
        deviceHistory={[
          {
            serial: "192.168.68.51:5555",
            name: "Galaxy A35",
            transport: "Wi-Fi",
            lastConnected: new Date().toISOString(),
          },
        ]}
        selectedDevice=""
        onSelectDevice={vi.fn()}
      />
    );

    const trigger = screen.getByRole("button", { name: /Select or view device history/i });
    fireEvent.click(trigger);

    expect(screen.getByText("Galaxy A35")).toBeInTheDocument();
    expect(screen.getByText("Wi-Fi")).toBeInTheDocument();
    expect(screen.getByText("Disconnected")).toBeInTheDocument();
    expect(
      screen.getByRole("switch", { name: "Run in background when WindPulse closes" })
    ).toHaveAttribute("aria-checked", "false");
  });

  it("renders Pro GPU Studio controls, look presets, and switches cleanly between Studio tabs", () => {
    const applyPresetSpy = vi.fn();
    render(
      <VirtualWebcamPanel
        vcam={makeMockVcam({
          applyStudioPreset: applyPresetSpy,
        })}
        devices={[{ serial: "ABC", model: "Phone", name: "Phone", state: "device" }]}
        selectedDevice="ABC"
        onSelectDevice={vi.fn()}
      />
    );

    expect(screen.getByText("Pro GPU Studio")).toBeInTheDocument();
    expect(screen.getByText("DirectML AI Ready")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "DSLR Portrait" }));
    expect(applyPresetSpy).toHaveBeenCalledWith("portrait_bokeh");

    fireEvent.click(screen.getByRole("button", { name: "Exposure" }));
    expect(screen.getByText("Exposure (EV)")).toBeInTheDocument();
    expect(screen.getByText("Highlights")).toBeInTheDocument();
    expect(screen.getByText("Virtual Studio Ring Light")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Color" }));
    expect(screen.getByText("Vibrance (Skin-Safe)")).toBeInTheDocument();
    expect(screen.getByText("3D LUT Film Grading (.cube)")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Detail" }));
    expect(screen.getByText("Skin Smooth / Denoise")).toBeInTheDocument();

    // Phone Microphone & AI Noise Cancellation controls are always directly visible (no separate Start Phone Mic button)
    expect(screen.getByText("Phone Microphone & AI Noise Cancellation")).toBeInTheDocument();
    expect(screen.getByRole("switch", { name: "Use Phone Microphone with Webcam" })).toBeInTheDocument();
    expect(screen.queryByText("Start Phone Mic")).not.toBeInTheDocument();
    expect(screen.getByText("Phone Mic Mode")).toBeInTheDocument();
    expect(screen.getByText("PC Audio Output Route")).toBeInTheDocument();
    expect(screen.getByText("AI Noise Cancellation")).toBeInTheDocument();
    expect(screen.getByText("Auto Sync Audio to Video Delay")).toBeInTheDocument();
    expect(screen.getByText("Manual AV Sync Fine-Tune (ms)")).toBeInTheDocument();
  });

  it("displays Office and Living Room virtual background scenes when image background mode is active", () => {
    render(
      <VirtualWebcamPanel
        vcam={makeMockVcam({
          effects: {
            ...DEFAULT_VIDEO_EFFECTS,
            enabled: true,
            bg_blur_mode: "image",
            bg_preset: "office",
          },
        })}
        devices={[{ serial: "ABC", model: "Phone", name: "Phone", state: "device" }]}
        selectedDevice="ABC"
        onSelectDevice={vi.fn()}
      />
    );

    expect(screen.getAllByText("Virtual Background Scene").length).toBeGreaterThanOrEqual(2);
    expect(screen.getAllByText("Modern Office").length).toBeGreaterThanOrEqual(2);
    expect(screen.getAllByText("Living Room").length).toBeGreaterThanOrEqual(2);
    expect(screen.getByText("Creator Studio")).toBeInTheDocument();
    expect(screen.getByText("Bright Study")).toBeInTheDocument();
  });

  it("renders unique past devices with last transport and red Disconnected badge", () => {
    render(
      <VirtualWebcamPanel
        vcam={makeMockVcam({ effectiveState: "not_connected" })}
        devices={[]}
        deviceHistory={[
          {
            serial: "192.168.1.50:5555",
            name: "Samsung Galaxy S24",
            transport: "Wi-Fi",
            lastConnected: "2026-12-25T12:00:00.000Z",
          },
          {
            serial: "192.168.1.50:5555",
            name: "Samsung Galaxy S24",
            transport: "USB",
            lastConnected: "2026-12-24T12:00:00.000Z",
          },
          {
            serial: "OLDPHONE",
            name: "Pixel 6",
            transport: "USB",
            lastConnected: "2026-12-23T12:00:00.000Z",
          },
        ]}
        selectedDevice=""
        onSelectDevice={vi.fn()}
      />
    );

    const trigger = screen.getByRole("button", { name: /Select or view device history/i });
    fireEvent.click(trigger);

    expect(screen.getAllByText("Samsung Galaxy S24")).toHaveLength(1);
    expect(screen.getByText("Pixel 6")).toBeInTheDocument();
    expect(screen.getByText("Wi-Fi")).toBeInTheDocument();
    expect(screen.getByText("USB")).toBeInTheDocument();
    expect(screen.getAllByText("Disconnected")).toHaveLength(2);
  });

  it("flips CustomSelect upward (drop-up) when near bottom of viewport and renders in portal", () => {
    const origInnerHeight = window.innerHeight;
    Object.defineProperty(window, "innerHeight", { value: 720, configurable: true });
    const spyRect = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue({
      top: 640,
      bottom: 682,
      left: 24,
      right: 224,
      width: 200,
      height: 42,
      x: 24,
      y: 640,
      toJSON: () => ({}),
    });

    try {
      render(
        <CustomSelect
          label="Resolution"
          value="1920x1080"
          onChange={vi.fn()}
          options={["3840x2160", "2560x1440", "1920x1080", "1280x720"]}
          renderSuffix={(opt) => formatAspectRatio(opt)}
        />
      );

      fireEvent.click(screen.getByRole("button"));
      const menu = document.body.querySelector("[data-placement]") as HTMLElement | null;
      expect(menu).not.toBeNull();
      expect(menu?.getAttribute("data-placement")).toBe("up");
      expect(screen.getByText("3840x2160")).toBeInTheDocument();
      expect(screen.getByText("1280x720")).toBeInTheDocument();
    } finally {
      spyRect.mockRestore();
      Object.defineProperty(window, "innerHeight", { value: origInnerHeight, configurable: true });
    }
  });

  it("highlights best per-camera resolution (Best 4K) when phone cameras are discovered", () => {
    render(
      <VirtualWebcamPanel
        vcam={makeMockVcam({
          discoveredCameras: [
            {
              id: "0",
              facing: "back",
              description: "(back, 4000x3000, fps={10, 15, 24, 30})",
              sizes: ["3840x2160", "1920x1080", "1280x720"],
              fps_list: [10, 15, 24, 30],
            },
          ],
          supportedSizes: ["3840x2160", "1920x1080", "1280x720"],
          supportedFps: ["10", "15", "24", "30"],
          resolution: "3840x2160",
        })}
        devices={[{ serial: "S22U", model: "SM_S908U1", name: "Galaxy S22 Ultra", state: "device" }]}
        selectedDevice="S22U"
        onSelectDevice={vi.fn()}
      />
    );

    fireEvent.click(screen.getByText("3840x2160"));
    expect(screen.getByText("Best 4K · 16:9")).toBeInTheDocument();
  });

  it("preserves discovered per-camera sizes across periodic ADB device polling updates", async () => {
    const listCameras = vi.fn().mockResolvedValue({
      success: true,
      cameras: [
        {
          id: "0",
          facing: "back",
          description: "(back, 4000x3000, fps={15, 24, 30})",
          sizes: ["3840x2160", "2400x1080", "1920x1080", "1280x720"],
          fps_list: [15, 24, 30],
        },
      ],
      sizes: ["3840x2160", "2400x1080", "1920x1080", "1280x720"],
    });

    Object.defineProperty(window, "windpulse", {
      configurable: true,
      value: {
        vcamListCameras: listCameras,
      },
    });

    try {
      const { result, rerender } = renderHook(
        ({ devices }) => useVirtualWebcam(devices, "S22U", vi.fn(), false),
        {
          initialProps: {
            devices: [{ serial: "S22U", model: "SM_S908U1", name: "Galaxy S22 Ultra", state: "device" as const }],
          },
        }
      );

      await waitFor(() => {
        expect(result.current.supportedSizes).toContain("3840x2160");
        expect(result.current.supportedSizes).toContain("2400x1080");
      });

      // Simulate periodic adbDevices() poll returning a fresh array instance
      rerender({
        devices: [{ serial: "S22U", model: "SM_S908U1", name: "Galaxy S22 Ultra", state: "device" as const }],
      });

      expect(result.current.supportedSizes).toContain("3840x2160");
      expect(result.current.supportedSizes).toContain("2400x1080");
      expect(result.current.supportedFps).toEqual(["15", "24", "30"]);
      expect(listCameras).toHaveBeenCalledTimes(1);
    } finally {
      delete (window as unknown as { windpulse?: unknown }).windpulse;
    }
  });
});
