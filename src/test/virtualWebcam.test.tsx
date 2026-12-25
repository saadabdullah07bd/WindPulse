import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen } from "@testing-library/react";
import VirtualWebcamPanel from "@/components/VirtualWebcamPanel";
import type { useVirtualWebcam } from "@/hooks/useVirtualWebcam";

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
    discoveredCameras: [],
    supportedSizes: ["1280x720", "1920x1080"],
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
    bitrateMbps: 12,
    setBitrateMbps: vi.fn(),
    backgroundMode: true,
    updateBackgroundMode: vi.fn(),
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
  });

  it("distinguishes registered virtual device from active streaming state", () => {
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
    expect(screen.getByText("Driver Registered")).toBeInTheDocument();
    expect(screen.getByText("2 connected")).toBeInTheDocument();
    expect(screen.getByText("Wireless")).toBeInTheDocument();
    expect(screen.getByText("150")).toBeInTheDocument();
  });
});
