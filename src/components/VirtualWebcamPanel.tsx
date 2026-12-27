import {
  AlertTriangle,
  ExternalLink,
  Eye,
  EyeOff,
  Grid3X3,
  PanelTop,
  Play,
  Power,
  SlidersHorizontal,
  Smartphone,
  Square,
  Video,
  Wrench,
} from "lucide-react";
import SettingsCard from "@/components/SettingsCard";
import CustomSelect from "@/components/CustomSelect";
import { renderDeviceOptionSuffix, useDeviceSelectModel } from "@/components/DeviceOptionBadges";
import Nv12PreviewCanvas from "@/components/Nv12PreviewCanvas";
import PhoneMicCard from "@/components/PhoneMicCard";
import WebcamStudioControls from "@/components/WebcamStudioControls";
import type { DeviceHistoryEntry } from "@/lib/savedDevices";
import type { DeviceInfo, VirtualCamState } from "@/types/windpulse";
import { formatAspectRatio, sortResolutionsDesc, type useVirtualWebcam } from "@/hooks/useVirtualWebcam";

interface VirtualWebcamPanelProps {
  vcam: ReturnType<typeof useVirtualWebcam>;
  devices: DeviceInfo[];
  deviceHistory?: DeviceHistoryEntry[];
  selectedDevice: string;
  onSelectDevice: (serial: string) => void;
  onSelectHistoryDevice?: (entry: DeviceHistoryEntry) => void;
}

const STATE_LABELS: Record<VirtualCamState, { label: string; badgeClass: string }> = {
  not_connected: { label: "Not Connected", badgeClass: "bg-secondary text-muted-foreground" },
  device_connected: { label: "Device Connected", badgeClass: "bg-primary/10 text-primary" },
  initializing: { label: "Initializing", badgeClass: "bg-primary/15 text-primary" },
  camera_ready: { label: "Camera Ready", badgeClass: "bg-success/10 text-success" },
  streaming: { label: "Streaming", badgeClass: "bg-success/15 text-success" },
  reconnecting: { label: "Reconnecting", badgeClass: "bg-warning/15 text-warning" },
  temporarily_unavailable: { label: "Disconnected", badgeClass: "bg-warning/15 text-warning" },
  error: { label: "Error", badgeClass: "bg-destructive/10 text-destructive" },
};

function capitalizeFacing(facing: string): "Back" | "Front" | "External" {
  const f = facing.toLowerCase();
  if (f === "front") return "Front";
  if (f === "external") return "External";
  return "Back";
}

export default function VirtualWebcamPanel({
  vcam,
  devices,
  deviceHistory = [],
  selectedDevice,
  onSelectDevice,
  onSelectHistoryDevice,
}: VirtualWebcamPanelProps) {
  const st = vcam.status;
  const stateUi = STATE_LABELS[vcam.effectiveState];
  const isStreamingOrActive =
    vcam.effectiveState === "streaming" ||
    vcam.effectiveState === "reconnecting" ||
    vcam.effectiveState === "initializing" ||
    vcam.effectiveState === "temporarily_unavailable";

  const {
    options: deviceNames,
    historyByOption,
    disconnectedCount,
  } = useDeviceSelectModel(devices, deviceHistory);
  const selectedName = devices.find((d) => d.serial === selectedDevice)?.name || "";
  const sortedResolutions = sortResolutionsDesc(vcam.supportedSizes);
  const hasConnectedDevice = devices.some((d) => d.serial === selectedDevice && d.state === "device");

  return (
    <div className="space-y-3">
      {/* Compact Broadcast Status Bar */}
      <div className="rounded-xl bg-card border border-border px-3 py-2 flex flex-wrap items-center justify-between gap-2 shadow-sm">
        <div className="flex items-center gap-2 flex-wrap min-w-0">
          <span className={`inline-flex items-center px-2.5 py-0.5 rounded-md text-[10px] font-semibold whitespace-nowrap ${stateUi.badgeClass}`}>
            {stateUi.label}
          </span>
          {st?.streaming ? (
            <span className="text-[11px] text-muted-foreground font-medium">
              {st.width}x{st.height} · {st.fps} FPS
              {st.consumer_count > 0 ? ` · ${st.consumer_count} app active` : " · Ready for OBS / Meet / Zoom"}
            </span>
          ) : (
            <span className="text-[11px] text-muted-foreground truncate">
              {st?.dll_registered
                ? st?.vcam_backend === "win10_directshow"
                  ? "WindPulse Virtual Camera registered (Windows 10 DirectShow)"
                  : "WindPulse Virtual Camera registered on Windows 11"
                : "Register driver once to expose WindPulse Virtual Camera"}
            </span>
          )}
        </div>

        <div className="flex items-center gap-1.5 shrink-0">
          <button
            type="button"
            disabled={!vcam.hasApi}
            onClick={vcam.openMiniController}
            aria-label="Open Floating Mini Controller"
            title="Open always-on-top mini controller"
            className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg text-[10px] font-medium bg-secondary hover:bg-secondary/80 text-foreground disabled:opacity-40 whitespace-nowrap"
          >
            <PanelTop size={11} />
            Mini Widget
          </button>
          <button
            type="button"
            disabled={!vcam.hasApi}
            onClick={() => window.windpulse?.vcamOpenPreviewWindow?.()}
            aria-label="Open Resizable Preview Window"
            title="Open preview in new resizable window"
            className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg text-[10px] font-medium bg-secondary hover:bg-secondary/80 text-foreground disabled:opacity-40 whitespace-nowrap"
          >
            <ExternalLink size={11} />
            Pop-out
          </button>
          {vcam.serviceRunning && (
            <button
              type="button"
              disabled={vcam.busy}
              onClick={vcam.shutdownService}
              className="p-1.5 rounded-lg border border-border hover:bg-destructive/10 text-muted-foreground hover:text-destructive transition-colors"
              title="Shut down background camera service"
            >
              <Power size={12} />
            </button>
          )}
        </div>
      </div>

      {/* Driver setup card — shown only when COM driver is not yet registered */}
      {!st?.dll_registered && (
        <SettingsCard
          title={
            st?.vcam_backend === "win10_directshow"
              ? "Virtual Camera Setup (Windows 10 DirectShow)"
              : "Virtual Camera Setup (Windows 10 / 11)"
          }
          icon={Video}
          delay={0}
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="text-[11px] text-muted-foreground">
              Register the WindPulse Virtual Camera COM driver once to expose &quot;WindPulse Virtual Camera&quot; in OBS, Zoom, Meet &amp; Teams.
            </span>
            <button
              type="button"
              disabled={vcam.busy || !vcam.hasApi}
              onClick={vcam.registerDll}
              className="inline-flex items-center gap-1.5 text-[11px] text-primary bg-primary/10 hover:bg-primary/15 border border-primary/20 px-3 py-1.5 rounded-lg font-medium transition-colors disabled:opacity-50"
            >
              <Wrench size={12} /> Register Driver (Admin)
            </button>
          </div>
        </SettingsCard>
      )}

      {vcam.lastError && (
        <div className="p-2.5 rounded-xl bg-destructive/10 border border-destructive/20 flex items-start gap-2 text-[11px] text-destructive">
          <AlertTriangle size={14} className="shrink-0 mt-0.5" />
          <div className="space-y-1 min-w-0">
            <span className="break-words block">{vcam.lastError}</span>
            {(vcam.lastError.includes("0x80070005") || vcam.lastError.includes("Norton")) && (
              <div className="text-[10px] text-muted-foreground pt-1 border-t border-destructive/15 space-y-0.5">
                <p className="font-medium text-foreground">Why no popup appeared in Antivirus / SafeCam:</p>
                <p>
                  Virtual Camera runs inside the background service <code className="text-foreground">windpulse-cam-service.exe</code> (no window), so Norton SafeCam often blocks it silently instead of prompting. Allow both{" "}
                  <code className="text-foreground">windpulse-cam-service.exe</code> and <code className="text-foreground">WindPulse.exe</code> in SafeCam &amp; Windows Camera Privacy.
                </p>
              </div>
            )}
          </div>
        </div>
      )}

      {/* 2-Column Studio Cockpit Grid */}
      <div className="grid grid-cols-1 lg:grid-cols-[1.08fr_0.92fr] gap-3 items-start">
        {/* Left Column: Live Preview + Pro GPU Studio */}
        <div className="space-y-3 min-w-0">
          <SettingsCard title="Live Camera Preview" icon={Eye} delay={0}>
            <div className="flex items-center justify-between gap-2">
              <span className="text-[10px] text-muted-foreground font-medium truncate">
                {st?.streaming
                  ? "Hardware-accelerated GPU preview"
                  : "Real-time monitor (zero OBS impact)"}
              </span>

              <div className="flex items-center gap-1.5 shrink-0">
                <button
                  type="button"
                  disabled={!st?.streaming}
                  onClick={() => vcam.setPreviewGrid(!vcam.previewGrid)}
                  aria-label="Toggle Framing Grid"
                  title="Rule-of-thirds framing grid (Preview only)"
                  className={`inline-flex items-center justify-center p-1.5 rounded-md disabled:opacity-40 shrink-0 transition-colors ${
                    vcam.previewGrid
                      ? "bg-primary text-primary-foreground"
                      : "bg-secondary hover:bg-secondary/80 text-foreground"
                  }`}
                >
                  <Grid3X3 size={11} />
                </button>
                <button
                  type="button"
                  disabled={!st?.streaming}
                  onClick={() => vcam.setPreviewEnabled(!vcam.previewEnabled)}
                  className="inline-flex items-center gap-1 px-2.5 py-1 rounded-md text-[10px] font-medium bg-secondary hover:bg-secondary/80 text-foreground disabled:opacity-40 whitespace-nowrap shrink-0"
                >
                  {vcam.previewEnabled ? <EyeOff size={11} /> : <Eye size={11} />}
                  {vcam.previewEnabled ? "Hide Preview" : "Show Preview"}
                </button>
              </div>
            </div>

            <div className="rounded-xl overflow-hidden bg-secondary/40 border border-border aspect-video flex items-center justify-center relative">
              {st?.streaming && vcam.previewEnabled ? (
                <>
                  {vcam.previewBinaryUrl ? (
                    <Nv12PreviewCanvas
                      binaryUrl={vcam.previewBinaryUrl}
                      active={st.streaming && vcam.previewEnabled}
                      onFallback={vcam.onPreviewFallback}
                    />
                  ) : vcam.previewFrame ? (
                    <img
                      src={`data:image/bmp;base64,${vcam.previewFrame.data_base64}`}
                      alt="Virtual Webcam Live Preview"
                      decoding="sync"
                      className="w-full h-full object-contain bg-black"
                    />
                  ) : (
                    <div className="flex flex-col items-center gap-1.5 text-muted-foreground">
                      <Video size={18} className="text-primary/80 animate-pulse" />
                      <span className="text-[11px]">Starting camera preview...</span>
                    </div>
                  )}
                  {vcam.previewGrid && (
                    <div className="pointer-events-none absolute inset-0 z-10">
                      <div className="absolute left-1/3 top-0 bottom-0 w-px bg-white/25" />
                      <div className="absolute left-2/3 top-0 bottom-0 w-px bg-white/25" />
                      <div className="absolute top-1/3 left-0 right-0 h-px bg-white/25" />
                      <div className="absolute top-2/3 left-0 right-0 h-px bg-white/25" />
                    </div>
                  )}
                </>
              ) : (
                <div className="flex flex-col items-center text-center px-4 gap-1.5">
                  <Smartphone size={22} className="text-muted-foreground/70" />
                  <p className="text-xs font-medium text-foreground">
                    {vcam.effectiveState === "reconnecting" || vcam.effectiveState === "temporarily_unavailable"
                      ? "Device disconnected — waiting to reconnect"
                      : !hasConnectedDevice
                        ? "Please connect your device to WindPulse"
                        : st?.streaming
                          ? "Preview paused (Virtual Webcam is streaming)"
                          : "Ready to stream — click Start Virtual Webcam"}
                  </p>
                  <p className="text-[10px] text-muted-foreground max-w-xs">
                    {!hasConnectedDevice
                      ? "Connect your Android phone via USB or Wireless ADB to expose it in OBS, Zoom, Google Meet & Teams."
                      : st?.streaming
                        ? "Click Show Preview above to monitor the live feed without affecting OBS."
                        : "Your saved camera, resolution and FPS settings will be used automatically."}
                  </p>
                </div>
              )}
            </div>
          </SettingsCard>

          <WebcamStudioControls
            effects={vcam.effects}
            aiReady={st?.ai_segmentation_ready ?? true}
            gpuActive={st?.gpu_effects_active ?? false}
            screenRingLight={vcam.screenRingLight}
            onToggleScreenRingLight={vcam.toggleScreenRingLight}
            onUpdate={vcam.updateEffects}
            onApplyPreset={vcam.applyStudioPreset}
            onReset={vcam.resetEffects}
          />
        </div>

        {/* Right Column: Webcam Configuration + Phone Mic & AI Noise Cancellation */}
        <div className="space-y-3 min-w-0">
          <SettingsCard title="Webcam Configuration" icon={SlidersHorizontal} delay={0}>
            <div className="space-y-2.5">
              <CustomSelect
                label="Target Android Device"
                value={selectedName}
                onChange={(name) => {
                  const hist = historyByOption.get(name);
                  if (hist) {
                    onSelectHistoryDevice?.(hist);
                    return;
                  }
                  const found = devices.find((d) => d.name === name);
                  if (found) onSelectDevice(found.serial);
                }}
                options={deviceNames}
                placeholder={disconnectedCount > 0 ? "Select or view device history..." : "Select device..."}
                renderLabel={(opt) => historyByOption.get(opt)?.name ?? opt}
                renderSuffix={(opt) => renderDeviceOptionSuffix(opt, devices, historyByOption)}
              />

              <div className="grid grid-cols-1 sm:grid-cols-[minmax(0,0.9fr)_minmax(0,1.45fr)_minmax(0,0.75fr)] gap-2">
                <CustomSelect
                  label="Camera"
                  value={capitalizeFacing(vcam.facing)}
                  onChange={(val) => vcam.setFacing(val.toLowerCase() as "back" | "front" | "external")}
                  options={["Back", "Front", "External"]}
                />
                <CustomSelect
                  label="Resolution"
                  value={vcam.resolution}
                  onChange={vcam.setResolution}
                  options={sortedResolutions}
                  hideTriggerSuffix
                  renderSuffix={(opt) => {
                    const ar = formatAspectRatio(opt);
                    if (opt === sortedResolutions[0] && vcam.discoveredCameras.length > 0) {
                      const [w] = opt.split("x").map(Number);
                      const tag = w >= 3840 ? "Best 4K" : w >= 2560 ? "Best QHD" : w >= 1920 ? "Best FHD" : "Best";
                      return ar ? `${tag} · ${ar}` : tag;
                    }
                    return ar;
                  }}
                />
                <CustomSelect
                  label="FPS"
                  value={vcam.fps}
                  onChange={vcam.setFps}
                  options={vcam.supportedFps}
                />
              </div>

              <div className="grid grid-cols-2 gap-2">
                <CustomSelect
                  label="Orientation"
                  value={vcam.orientation}
                  onChange={vcam.setOrientation}
                  options={["Normal", "90° CW", "180°", "270° CW", "Flip"]}
                  renderSuffix={(opt) => (opt === "90° CW" || opt === "270° CW" ? "Portrait 9:16" : undefined)}
                />
                {vcam.discoveredCameras.length > 0 ? (
                  <CustomSelect
                    label="Camera ID (Optional)"
                    value={
                      vcam.cameraId
                        ? (() => {
                            const cam = vcam.discoveredCameras.find((c) => c.id === vcam.cameraId);
                            return cam ? `${cam.id} (${capitalizeFacing(cam.facing)})` : vcam.cameraId;
                          })()
                        : "Auto"
                    }
                    onChange={(val) => {
                      if (val === "Auto") {
                        vcam.setCameraId("");
                      } else {
                        vcam.setCameraId(val.split(" ")[0]);
                      }
                    }}
                    options={[
                      "Auto",
                      ...vcam.discoveredCameras.map((c) => `${c.id} (${capitalizeFacing(c.facing)})`),
                    ]}
                  />
                ) : (
                  <div className="space-y-1">
                    <div className="flex justify-between items-center">
                      <span className="text-[10px] font-medium text-muted-foreground">Bitrate</span>
                      <span className="text-[10px] font-semibold text-foreground">{vcam.bitrateMbps} Mbps</span>
                    </div>
                    <input
                      type="range"
                      min={4}
                      max={30}
                      value={vcam.bitrateMbps}
                      onChange={(e) => vcam.setBitrateMbps(Number(e.target.value))}
                      className="w-full h-1 bg-border rounded-full appearance-none cursor-pointer [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:w-3 [&::-webkit-slider-thumb]:h-3 [&::-webkit-slider-thumb]:rounded-full [&::-webkit-slider-thumb]:bg-primary"
                    />
                  </div>
                )}
              </div>

              {vcam.discoveredCameras.length > 0 && (
                <div className="space-y-1 pt-0.5">
                  <div className="flex justify-between items-center">
                    <span className="text-[10px] font-medium text-muted-foreground">Stream Bitrate (lower = less Wi-Fi delay)</span>
                    <span className="text-[10px] font-semibold text-foreground">{vcam.bitrateMbps} Mbps</span>
                  </div>
                  <input
                    type="range"
                    min={4}
                    max={30}
                    value={vcam.bitrateMbps}
                    onChange={(e) => vcam.setBitrateMbps(Number(e.target.value))}
                    className="w-full h-1 bg-border rounded-full appearance-none cursor-pointer [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:w-3 [&::-webkit-slider-thumb]:h-3 [&::-webkit-slider-thumb]:rounded-full [&::-webkit-slider-thumb]:bg-primary"
                  />
                </div>
              )}

              {/* Link Phone Microphone with Webcam toggle (no extra subtext clutter) */}
              <label className="flex items-center justify-between cursor-pointer py-1">
                <span className="text-[11px] font-medium text-foreground">
                  Use Phone Microphone with Webcam
                </span>
                <button
                  type="button"
                  role="switch"
                  aria-label="Use Phone Microphone with Webcam"
                  aria-checked={vcam.linkMicWithWebcam}
                  onClick={() => vcam.toggleLinkMicWithWebcam(!vcam.linkMicWithWebcam)}
                  className={`relative w-9 h-5 rounded-full transition-colors duration-200 shrink-0 ${
                    vcam.linkMicWithWebcam ? "bg-primary" : "bg-border"
                  }`}
                >
                  <span
                    className={`block w-4 h-4 rounded-full bg-card shadow-sm transition-transform duration-200 ${
                      vcam.linkMicWithWebcam ? "translate-x-[18px]" : "translate-x-[2px]"
                    }`}
                  />
                </button>
              </label>

              {/* Background persistence toggle */}
              <label className="flex items-center justify-between cursor-pointer py-1">
                <div>
                  <div className="text-[11px] font-medium text-foreground">Run in background when WindPulse closes</div>
                  <div className="text-[9px] text-muted-foreground">
                    Keeps &quot;WindPulse Virtual Camera&quot; streaming in OBS, Zoom, Teams, Meet &amp; Discord
                  </div>
                </div>
                <button
                  type="button"
                  role="switch"
                  aria-label="Run in background when WindPulse closes"
                  aria-checked={vcam.backgroundMode}
                  onClick={() => vcam.updateBackgroundMode(!vcam.backgroundMode)}
                  className={`relative w-9 h-5 rounded-full transition-colors duration-200 shrink-0 ${
                    vcam.backgroundMode ? "bg-primary" : "bg-border"
                  }`}
                >
                  <span
                    className={`block w-4 h-4 rounded-full bg-card shadow-sm transition-transform duration-200 ${
                      vcam.backgroundMode ? "translate-x-[18px]" : "translate-x-[2px]"
                    }`}
                  />
                </button>
              </label>

              {/* Primary Actions */}
              <div className="flex items-center gap-2 pt-1">
                {!isStreamingOrActive ? (
                  <button
                    type="button"
                    disabled={vcam.busy || !vcam.hasApi}
                    onClick={vcam.startVirtualWebcam}
                    className="btn-primary flex-1 flex items-center justify-center gap-1.5 py-2 text-[11px] disabled:opacity-50"
                  >
                    <Play size={13} />
                    {vcam.busy ? "Starting..." : "Start Virtual Webcam"}
                  </button>
                ) : (
                  <button
                    type="button"
                    disabled={vcam.busy}
                    onClick={vcam.stopVirtualWebcam}
                    className="btn-outline flex-1 flex items-center justify-center gap-1.5 py-2 text-[11px] border-destructive/30 text-destructive hover:bg-destructive/5"
                  >
                    <Square size={12} />
                    Stop Virtual Webcam
                  </button>
                )}
              </div>
            </div>
          </SettingsCard>

          <PhoneMicCard
            linkActive={vcam.linkMicWithWebcam}
            micConfig={vcam.micConfig}
            micStatus={st?.mic}
            audioOutputs={vcam.audioOutputs}
            micBusy={vcam.micBusy}
            onRefreshAudioOutputs={vcam.refreshAudioOutputs}
            onUpdateMicConfig={vcam.updateMicConfig}
            onInstallVbCable={vcam.installVbCable}
          />
        </div>
      </div>
    </div>
  );
}
