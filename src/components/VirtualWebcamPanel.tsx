import {
  AlertCircle,
  CheckCircle2,
  Eye,
  EyeOff,
  Loader2,
  Play,
  Power,
  RefreshCw,
  ShieldCheck,
  Square,
  Video,
  Wrench,
} from "lucide-react";
import SettingsCard from "@/components/SettingsCard";
import CustomSelect from "@/components/CustomSelect";
import type { DeviceInfo, VirtualCamState } from "@/types/windpulse";
import type { useVirtualWebcam } from "@/hooks/useVirtualWebcam";

interface VirtualWebcamPanelProps {
  vcam: ReturnType<typeof useVirtualWebcam>;
  devices: DeviceInfo[];
  selectedDevice: string;
  onSelectDevice: (serial: string) => void;
}

const STATE_LABELS: Record<VirtualCamState, { label: string; badgeClass: string }> = {
  not_connected: { label: "Not Connected", badgeClass: "bg-secondary text-muted-foreground" },
  device_connected: { label: "Device Connected", badgeClass: "bg-primary/10 text-primary" },
  initializing: { label: "Initializing", badgeClass: "bg-primary/15 text-primary" },
  camera_ready: { label: "Camera Ready", badgeClass: "bg-success/10 text-success" },
  streaming: { label: "Streaming", badgeClass: "bg-success/15 text-success" },
  reconnecting: { label: "Reconnecting", badgeClass: "bg-warning/15 text-warning" },
  temporarily_unavailable: { label: "Temporarily Unavailable", badgeClass: "bg-warning/15 text-warning" },
  error: { label: "Error", badgeClass: "bg-destructive/10 text-destructive" },
};

export default function VirtualWebcamPanel({
  vcam,
  devices,
  selectedDevice,
  onSelectDevice,
}: VirtualWebcamPanelProps) {
  const st = vcam.status;
  const stateUi = STATE_LABELS[vcam.effectiveState];
  const isStreamingOrActive =
    vcam.effectiveState === "streaming" ||
    vcam.effectiveState === "reconnecting" ||
    vcam.effectiveState === "initializing" ||
    vcam.effectiveState === "temporarily_unavailable";

  const deviceNames = devices.length === 0 ? ["No ADB Device"] : devices.map((d) => d.name);
  const selectedName = devices.find((d) => d.serial === selectedDevice)?.name || "";

  return (
    <div className="space-y-2.5">
      {/* Status & Registration Summary */}
      <SettingsCard title="Virtual Webcam (Windows 11)" icon={Video} delay={0}>
        <div className="flex flex-wrap items-center justify-between gap-2 pb-1">
          <div className="flex items-center gap-2">
            <span className={`inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-[10px] font-semibold ${stateUi.badgeClass}`}>
              <span className="w-1.5 h-1.5 rounded-full bg-current" />
              {stateUi.label}
            </span>
            <span className="text-[10px] text-muted-foreground">
              {vcam.serviceRunning ? `Service PID ${st?.service_pid ?? "?"}` : "Background service idle"}
            </span>
          </div>

          <div className="flex items-center gap-1.5">
            {st?.dll_registered ? (
              <>
                <span className="inline-flex items-center gap-1 text-[10px] text-success bg-success/10 px-2 py-0.5 rounded-md font-medium">
                  <ShieldCheck size={11} /> Driver Registered
                </span>
                <button
                  type="button"
                  disabled={vcam.busy || !vcam.hasApi}
                  onClick={vcam.registerDll}
                  title="Update/Re-register Windows Virtual Camera COM DLL (Admin)"
                  className="inline-flex items-center gap-1 text-[10px] text-muted-foreground hover:text-primary bg-secondary/60 hover:bg-secondary border border-border/60 px-2 py-0.5 rounded-md font-medium transition-colors disabled:opacity-50"
                >
                  <RefreshCw size={10} /> Update
                </button>
              </>
            ) : (
              <button
                type="button"
                disabled={vcam.busy || !vcam.hasApi}
                onClick={vcam.registerDll}
                className="inline-flex items-center gap-1 text-[10px] text-primary bg-primary/10 hover:bg-primary/15 border border-primary/20 px-2 py-0.5 rounded-md font-medium transition-colors disabled:opacity-50"
              >
                <Wrench size={11} /> Register Driver (Admin)
              </button>
            )}
          </div>
        </div>

        {/* Distinct Registration vs Active Stream Indicators */}
        <div className="grid grid-cols-3 gap-1.5 text-[10px]">
          <div className="p-2 rounded-lg bg-secondary/40 border border-border/60">
            <div className="text-muted-foreground">Windows Device</div>
            <div className="font-semibold text-foreground mt-0.5 flex items-center gap-1">
              {st?.vcam_registered ? (
                <>
                  <CheckCircle2 size={11} className="text-success" /> Active
                </>
              ) : (
                "Unregistered"
              )}
            </div>
          </div>
          <div className="p-2 rounded-lg bg-secondary/40 border border-border/60">
            <div className="text-muted-foreground">Video Stream</div>
            <div className="font-semibold text-foreground mt-0.5">
              {st?.streaming
                ? st.test_pattern_active
                  ? "Test Pattern"
                  : `${st.width}x${st.height} @ ${st.fps}fps`
                : "Stopped"}
            </div>
          </div>
          <div className="p-2 rounded-lg bg-secondary/40 border border-border/60">
            <div className="text-muted-foreground">App Consumers</div>
            <div className="font-semibold text-foreground mt-0.5">
              {st?.consumer_count ?? 0} connected
            </div>
          </div>
        </div>

        {vcam.lastError && (
          <div className="p-2 rounded-lg bg-destructive/10 border border-destructive/20 flex items-start gap-2 text-[10px] text-destructive">
            <AlertCircle size={13} className="shrink-0 mt-0.5" />
            <span className="break-words">{vcam.lastError}</span>
          </div>
        )}
      </SettingsCard>

      {/* Configuration */}
      <SettingsCard title="Webcam Configuration" icon={RefreshCw} delay={0}>
        <div className="space-y-2">
          <CustomSelect
            label="Target Android Device"
            value={selectedName}
            onChange={(name) => {
              const found = devices.find((d) => d.name === name);
              if (found) onSelectDevice(found.serial);
            }}
            options={deviceNames}
            placeholder="Select device..."
          />

          <div className="grid grid-cols-3 gap-2">
            <CustomSelect
              label="Camera"
              value={vcam.facing}
              onChange={(val) => vcam.setFacing(val as "back" | "front" | "external")}
              options={["back", "front", "external"]}
            />
            <CustomSelect
              label="Resolution"
              value={vcam.resolution}
              onChange={vcam.setResolution}
              options={vcam.supportedSizes}
            />
            <CustomSelect
              label="FPS"
              value={vcam.fps}
              onChange={vcam.setFps}
              options={["15", "20", "24", "30", "60"]}
            />
          </div>

          <div className="grid grid-cols-2 gap-2">
            <CustomSelect
              label="Orientation"
              value={vcam.orientation}
              onChange={vcam.setOrientation}
              options={["Normal", "90° CW", "180°", "270° CW", "Flip"]}
            />
            {vcam.discoveredCameras.length > 0 ? (
              <CustomSelect
                label="Camera ID (Optional)"
                value={
                  vcam.cameraId
                    ? (() => {
                        const cam = vcam.discoveredCameras.find((c) => c.id === vcam.cameraId);
                        return cam ? `${cam.id} (${cam.facing})` : vcam.cameraId;
                      })()
                    : "Auto"
                }
                onChange={(val) => {
                  if (val === "Auto") {
                    vcam.setCameraId("");
                  } else {
                    const idOnly = val.split(" ")[0];
                    vcam.setCameraId(idOnly);
                  }
                }}
                options={["Auto", ...vcam.discoveredCameras.map((c) => `${c.id} (${c.facing})`)]}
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
              aria-checked={vcam.backgroundMode}
              onClick={() => vcam.updateBackgroundMode(!vcam.backgroundMode)}
              className={`relative w-9 h-5 rounded-full transition-colors duration-200 ${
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
                {vcam.busy ? <Loader2 size={13} className="animate-spin" /> : <Play size={13} />}
                Start Virtual Webcam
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

            <button
              type="button"
              disabled={vcam.busy || !vcam.hasApi}
              onClick={() => vcam.toggleTestPattern(!(st?.test_pattern_active ?? false))}
              className="px-3 py-2 rounded-lg text-[10px] font-medium border border-border bg-secondary/60 hover:bg-secondary text-foreground transition-colors disabled:opacity-50"
              title="Stream synthetic test pattern without a phone"
            >
              {st?.test_pattern_active ? "Stop Test" : "Test Pattern"}
            </button>

            {vcam.serviceRunning && (
              <button
                type="button"
                disabled={vcam.busy}
                onClick={vcam.shutdownService}
                className="p-2 rounded-lg border border-border hover:bg-destructive/10 text-muted-foreground hover:text-destructive transition-colors"
                title="Shut down background camera service completely"
              >
                <Power size={13} />
              </button>
            )}
          </div>
        </div>
      </SettingsCard>

      {/* Preview & Diagnostics */}
      <SettingsCard title="Preview & Diagnostics" icon={Eye} delay={0}>
        <div className="flex items-center justify-between">
          <span className="text-[10px] text-muted-foreground">
            Single-decode host preview (zero extra phone capture)
          </span>
          <button
            type="button"
            disabled={!st?.streaming}
            onClick={() => vcam.setPreviewEnabled(!vcam.previewEnabled)}
            className="inline-flex items-center gap-1 px-2.5 py-1 rounded-md text-[10px] font-medium bg-secondary hover:bg-secondary/80 text-foreground disabled:opacity-40"
          >
            {vcam.previewEnabled ? <EyeOff size={11} /> : <Eye size={11} />}
            {vcam.previewEnabled ? "Hide Preview" : "Show Preview"}
          </button>
        </div>

        {vcam.previewEnabled && (
          <div className="rounded-lg overflow-hidden bg-black/90 border border-border aspect-video flex items-center justify-center">
            {vcam.previewFrame ? (
              <img
                src={`data:image/bmp;base64,${vcam.previewFrame.data_base64}`}
                alt="Virtual Webcam Live Preview"
                decoding="sync"
                className="w-full h-full object-contain"
              />
            ) : (
              <span className="text-[10px] text-muted-foreground">Waiting for decoded frames...</span>
            )}
          </div>
        )}

        <div className="grid grid-cols-2 sm:grid-cols-4 gap-1.5 text-[10px] pt-1">
          <div className="p-1.5 rounded bg-secondary/30">
            <span className="text-muted-foreground block">Transport</span>
            <span className="font-mono font-semibold text-foreground">{st?.transport || "—"}</span>
          </div>
          <div className="p-1.5 rounded bg-secondary/30">
            <span className="text-muted-foreground block">Decoded</span>
            <span className="font-mono font-semibold text-foreground">{st?.frames_decoded ?? 0}</span>
          </div>
          <div className="p-1.5 rounded bg-secondary/30">
            <span className="text-muted-foreground block">Dropped</span>
            <span className="font-mono font-semibold text-foreground">{st?.frames_dropped ?? 0}</span>
          </div>
          <div className="p-1.5 rounded bg-secondary/30">
            <span className="text-muted-foreground block">Reconnects</span>
            <span className="font-mono font-semibold text-foreground">{st?.reconnect_attempts ?? 0}</span>
          </div>
        </div>

        {st?.dll_registered && (
          <div className="flex justify-end pt-1">
            <button
              type="button"
              disabled={vcam.busy}
              onClick={vcam.unregisterDll}
              className="text-[9px] text-muted-foreground hover:text-destructive underline"
            >
              Unregister Virtual Camera COM Driver
            </button>
          </div>
        )}
      </SettingsCard>
    </div>
  );
}
