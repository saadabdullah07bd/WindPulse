import { useState } from "react";
import {
  AlertTriangle,
  Camera,
  ExternalLink,
  Eye,
  EyeOff,
  LayoutGrid,
  Monitor,
  Play,
  RotateCcw,
  SlidersHorizontal,
  Sparkles,
  Square,
  Video,
} from "lucide-react";
import SettingsCard from "@/components/SettingsCard";
import CustomSelect from "@/components/CustomSelect";
import StudioSlider from "@/components/StudioSlider";
import Nv12PreviewCanvas from "@/components/Nv12PreviewCanvas";
import PiPLayoutEditor from "@/components/PiPLayoutEditor";
import { renderDeviceOptionSuffix, useDeviceSelectModel } from "@/components/DeviceOptionBadges";
import { DEFAULT_CREATOR_PIP } from "@/lib/vcamPrefs";
import { formatAspectRatio, type useVirtualWebcam } from "@/hooks/useVirtualWebcam";
import type { StagePreset, useCreatorStudio } from "@/hooks/useCreatorStudio";
import type { DeviceHistoryEntry } from "@/lib/savedDevices";
import type { CreatorPipConfig, DeviceInfo } from "@/types/windpulse";

interface CreatorStudioPanelProps {
  creator: ReturnType<typeof useCreatorStudio>;
  vcam: ReturnType<typeof useVirtualWebcam>;
  devices: DeviceInfo[];
  deviceHistory?: DeviceHistoryEntry[];
  selectedDevice: string;
  onSelectDevice: (serial: string) => void;
  onSelectHistoryDevice?: (entry: DeviceHistoryEntry) => void;
}

const SHAPE_OPTIONS: Array<{ id: CreatorPipConfig["shape"]; label: string }> = [
  { id: "circle", label: "Circle" },
  { id: "rounded", label: "Rounded" },
  { id: "square", label: "Square" },
  { id: "wide", label: "16:9 Wide" },
];

const BORDER_COLORS = ["#00B4D8", "#FFFFFF", "#F43F5E", "#22C55E", "#F59E0B", "#A855F7"];

const STAGE_LABELS: Record<StagePreset, string> = {
  landscape_1080: "1920x1080 (YouTube 16:9)",
  landscape_720: "1280x720 (Fast 16:9)",
  portrait_1080: "1080x1920 (Shorts / Reels 9:16)",
};

function capitalizeFacing(facing: string): "Back" | "Front" | "External" {
  const f = facing.toLowerCase();
  if (f === "front") return "Front";
  if (f === "external") return "External";
  return "Back";
}

export default function CreatorStudioPanel({
  creator,
  vcam,
  devices,
  deviceHistory = [],
  selectedDevice,
  onSelectDevice,
  onSelectHistoryDevice,
}: CreatorStudioPanelProps) {
  const [stageView, setStageView] = useState<"editor" | "live">("editor");
  const isLiveCreator = Boolean(vcam.status?.streaming && vcam.status?.creator_mode);
  const {
    options: deviceNames,
    historyByOption,
    disconnectedCount,
  } = useDeviceSelectModel(devices, deviceHistory);
  const selectedName = devices.find((d) => d.serial === selectedDevice)?.name || "";

  const currentStageLabel = STAGE_LABELS[creator.stagePreset];
  const currentScrResLabel =
    creator.screenMaxSize === 0 ? "Native" : `${creator.screenMaxSize}p`;

  return (
    <div className="space-y-3">
      {/* Top Broadcast Control Strip */}
      <div className="rounded-xl bg-card border border-border px-3 py-2 flex flex-wrap items-center justify-between gap-2 shadow-sm">
        <div className="flex items-center gap-2 flex-wrap min-w-0">
          <span
            className={`inline-flex items-center px-2.5 py-0.5 rounded-md text-[10px] font-semibold whitespace-nowrap ${
              isLiveCreator
                ? "bg-success/15 text-success"
                : "bg-secondary text-muted-foreground"
            }`}
          >
            {isLiveCreator ? "Creator PiP Live" : "Creator Studio Ready"}
          </span>
          <span className="text-[11px] text-muted-foreground truncate">
            {isLiveCreator
              ? `${vcam.status?.width}x${vcam.status?.height} · Screen + ${capitalizeFacing(creator.cameraFacing)} Cam`
              : "Screen Mirror + Custom Circular Camera Overlay"}
          </span>
        </div>

        <div className="flex items-center gap-1.5 shrink-0">
          <button
            type="button"
            disabled={!vcam.hasApi}
            onClick={() => window.windpulse?.vcamOpenPreviewWindow?.()}
            className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg text-[10px] font-medium bg-secondary hover:bg-secondary/80 text-foreground disabled:opacity-40 whitespace-nowrap"
            title="Open clean Pop-out Studio Window for OBS Window Capture"
          >
            <ExternalLink size={11} />
            Pop-out Studio
          </button>
          <button
            type="button"
            onClick={creator.resetPip}
            className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg text-[10px] font-medium bg-secondary hover:bg-secondary/80 text-muted-foreground hover:text-foreground whitespace-nowrap"
            title="Reset PiP layout to default"
          >
            <RotateCcw size={11} />
            Reset Layout
          </button>
        </div>
      </div>

      {(creator.error || (vcam.lastError && isLiveCreator)) && (
        <div className="p-2.5 rounded-xl bg-destructive/10 border border-destructive/20 flex items-start gap-2 text-[11px] text-destructive">
          <AlertTriangle size={14} className="shrink-0 mt-0.5" />
          <span className="break-words">{creator.error || vcam.lastError}</span>
        </div>
      )}

      {/* 2-Column Studio Grid */}
      <div className="grid grid-cols-1 lg:grid-cols-[1.08fr_0.92fr] gap-3 items-start">
        {/* Left Column: Stage Editor / Live Output + Bubble Styling */}
        <div className="space-y-3 min-w-0">
          <SettingsCard title="Tutorial Stage & Custom PiP Canvas" icon={LayoutGrid} delay={0}>
            <div className="flex items-center justify-between gap-2 flex-wrap">
              <div className="flex bg-secondary/70 rounded-lg p-0.5 gap-0.5 border border-border">
                <button
                  type="button"
                  onClick={() => setStageView("editor")}
                  className={`px-2.5 py-1 rounded-md text-[10px] font-semibold transition-colors ${
                    stageView === "editor"
                      ? "bg-card text-foreground shadow-sm"
                      : "text-muted-foreground hover:text-foreground"
                  }`}
                >
                  Edit HUD Layout
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setStageView("live");
                    if (!vcam.previewEnabled && isLiveCreator) {
                      vcam.setPreviewEnabled(true);
                    }
                  }}
                  className={`px-2.5 py-1 rounded-md text-[10px] font-semibold inline-flex items-center gap-1 transition-colors ${
                    stageView === "live"
                      ? "bg-card text-foreground shadow-sm"
                      : "text-muted-foreground hover:text-foreground"
                  }`}
                >
                  {vcam.previewEnabled && stageView === "live" ? (
                    <Eye size={10} />
                  ) : (
                    <EyeOff size={10} />
                  )}
                  Live Output
                </button>
              </div>
              <span className="text-[10px] text-muted-foreground">
                {isLiveCreator
                  ? "Edits update live stream instantly"
                  : "Drag bubble to move · Drag corners to resize"}
              </span>
            </div>

            {stageView === "live" ? (
              <div className="rounded-xl overflow-hidden bg-secondary/40 border border-border aspect-video flex items-center justify-center relative">
                {isLiveCreator ? (
                  vcam.previewBinaryUrl ? (
                    <Nv12PreviewCanvas
                      binaryUrl={vcam.previewBinaryUrl}
                      active={isLiveCreator}
                      onFallback={vcam.onPreviewFallback}
                    />
                  ) : vcam.previewFrame ? (
                    <img
                      src={`data:image/bmp;base64,${vcam.previewFrame.data_base64}`}
                      alt="Creator Studio Live Output"
                      className="w-full h-full object-contain bg-black"
                    />
                  ) : (
                    <span className="text-[11px] text-muted-foreground">
                      Initializing GPU dual-stream output...
                    </span>
                  )
                ) : (
                  <div className="text-center px-4 space-y-1">
                    <Video size={20} className="mx-auto text-muted-foreground/70" />
                    <p className="text-xs font-medium text-foreground">
                      Click Start Creator Studio to see live output
                    </p>
                    <p className="text-[10px] text-muted-foreground">
                      Or switch to Edit HUD Layout to position your camera bubble first.
                    </p>
                  </div>
                )}
              </div>
            ) : (
              <PiPLayoutEditor
                pip={creator.pip}
                stagePreset={creator.stagePreset}
                onChange={creator.updatePip}
              />
            )}
          </SettingsCard>

          <SettingsCard title="Camera Bubble Design & Angle" icon={Sparkles} delay={0}>
            <div className="space-y-2.5">
              {/* Bubble Shape Picker */}
              <div className="space-y-1">
                <span className="text-[10px] font-medium text-muted-foreground">Bubble Shape</span>
                <div className="grid grid-cols-4 gap-1.5">
                  {SHAPE_OPTIONS.map((sh) => (
                    <button
                      key={sh.id}
                      type="button"
                      onClick={() => creator.updatePip({ shape: sh.id }, true)}
                      className={`py-1.5 px-2 rounded-lg text-[10px] font-semibold border transition-colors ${
                        creator.pip.shape === sh.id
                          ? "border-primary bg-primary/10 text-primary"
                          : "border-border bg-secondary/40 text-muted-foreground hover:text-foreground"
                      }`}
                    >
                      {sh.label}
                    </button>
                  ))}
                </div>
              </div>

              <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                <StudioSlider
                  label="Bubble Size"
                  value={creator.pip.scale}
                  min={0.14}
                  max={0.5}
                  step={0.01}
                  defaultValue={DEFAULT_CREATOR_PIP.scale}
                  formatValue={(v) => `${Math.round(v * 100)}%`}
                  onChange={(v) => creator.updatePip({ scale: v })}
                />
                <StudioSlider
                  label="Camera Crop Zoom"
                  value={creator.pip.cam_zoom}
                  min={1}
                  max={2.4}
                  step={0.05}
                  defaultValue={DEFAULT_CREATOR_PIP.cam_zoom}
                  formatValue={(v) => `${v.toFixed(2)}x`}
                  onChange={(v) => creator.updatePip({ cam_zoom: v })}
                />
              </div>

              {/* Camera Angle / Rotation */}
              <div className="space-y-1.5">
                <StudioSlider
                  label="Camera Angle / Rotation"
                  value={creator.pip.cam_rotation_deg}
                  min={-180}
                  max={180}
                  step={5}
                  defaultValue={DEFAULT_CREATOR_PIP.cam_rotation_deg}
                  formatValue={(v) => `${Math.round(v)}°`}
                  onChange={(v) => creator.updatePip({ cam_rotation_deg: v })}
                />
                <div className="flex items-center gap-1 flex-wrap">
                  {[0, 90, 180, -90].map((deg) => (
                    <button
                      key={deg}
                      type="button"
                      onClick={() => creator.updatePip({ cam_rotation_deg: deg }, true)}
                      className={`px-2 py-0.5 rounded-md text-[9px] font-semibold ${
                        creator.pip.cam_rotation_deg === deg
                          ? "bg-primary text-primary-foreground"
                          : "bg-secondary hover:bg-secondary/80 text-muted-foreground"
                      }`}
                    >
                      {deg === -90 ? "270°" : `${deg}°`}
                    </button>
                  ))}
                  <button
                    type="button"
                    onClick={() =>
                      creator.updatePip({ cam_flip_h: !creator.pip.cam_flip_h }, true)
                    }
                    className={`ml-auto px-2 py-0.5 rounded-md text-[9px] font-semibold border ${
                      creator.pip.cam_flip_h
                        ? "border-primary/40 bg-primary/10 text-primary"
                        : "border-border bg-secondary text-muted-foreground"
                    }`}
                  >
                    Mirror Flip: {creator.pip.cam_flip_h ? "ON" : "OFF"}
                  </button>
                </div>
              </div>

              <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                <StudioSlider
                  label="Ring Border Width"
                  value={creator.pip.border_width}
                  min={0}
                  max={10}
                  step={0.5}
                  defaultValue={DEFAULT_CREATOR_PIP.border_width}
                  formatValue={(v) => `${v.toFixed(1)} px`}
                  onChange={(v) => creator.updatePip({ border_width: v })}
                />
                <StudioSlider
                  label="Drop Shadow"
                  value={creator.pip.shadow_strength}
                  min={0}
                  max={1}
                  step={0.05}
                  defaultValue={DEFAULT_CREATOR_PIP.shadow_strength}
                  formatValue={(v) => `${Math.round(v * 100)}%`}
                  onChange={(v) => creator.updatePip({ shadow_strength: v })}
                />
              </div>

              {/* Border Accent Color */}
              <div className="flex items-center justify-between gap-2 pt-0.5">
                <span className="text-[10px] font-medium text-muted-foreground">
                  Ring Accent Color
                </span>
                <div className="flex items-center gap-1.5">
                  {BORDER_COLORS.map((hex) => (
                    <button
                      key={hex}
                      type="button"
                      onClick={() => creator.updatePip({ border_color: hex }, true)}
                      aria-label={`Border color ${hex}`}
                      className={`w-4 h-4 rounded-full border transition-transform ${
                        creator.pip.border_color.toUpperCase() === hex
                          ? "scale-125 border-foreground ring-2 ring-primary/30"
                          : "border-white/20 hover:scale-110"
                      }`}
                      style={{ backgroundColor: hex }}
                    />
                  ))}
                </div>
              </div>
            </div>
          </SettingsCard>
        </div>

        {/* Right Column: Screen Mirror Settings + Camera Overlay Settings */}
        <div className="space-y-3 min-w-0">
          <SettingsCard title="Screen Mirror Settings" icon={Monitor} delay={0}>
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
                placeholder={
                  disconnectedCount > 0
                    ? "Select or view device history..."
                    : "Select device..."
                }
                renderLabel={(opt) => historyByOption.get(opt)?.name ?? opt}
                renderSuffix={(opt) =>
                  renderDeviceOptionSuffix(opt, devices, historyByOption)
                }
              />

              <CustomSelect
                label="Output Canvas Format"
                value={currentStageLabel}
                onChange={(label) => {
                  const found = (Object.entries(STAGE_LABELS) as Array<[StagePreset, string]>).find(
                    ([, l]) => l === label
                  );
                  if (found) creator.setStagePreset(found[0]);
                }}
                options={Object.values(STAGE_LABELS)}
              />

              <div className="grid grid-cols-3 gap-2">
                <CustomSelect
                  label="Screen Cap"
                  value={currentScrResLabel}
                  onChange={(v) =>
                    creator.setScreenMaxSize(v === "Native" ? 0 : parseInt(v, 10))
                  }
                  options={["Native", "1920p", "1280p", "1080p", "720p"]}
                />
                <CustomSelect
                  label="Screen FPS"
                  value={creator.screenFps}
                  onChange={creator.setScreenFps}
                  options={["30", "60"]}
                />
                <CustomSelect
                  label="Orientation"
                  value={creator.screenOrientation}
                  onChange={creator.setScreenOrientation}
                  options={["Normal", "90° CW", "180°", "270° CW"]}
                />
              </div>

              {/* 3-way Audio Routing (Phone + PC, PC Only, Phone Only) */}
              <div className="space-y-1">
                <span className="text-[10px] font-medium text-muted-foreground">
                  Screen Audio Output
                </span>
                <div className="grid grid-cols-3 gap-1 bg-secondary/60 p-1 rounded-xl border border-border/60">
                  {(
                    [
                      { id: "both", label: "Phone + PC" },
                      { id: "pc", label: "PC Only" },
                      { id: "phone", label: "Phone Only" },
                    ] as const
                  ).map((opt) => (
                    <button
                      key={opt.id}
                      type="button"
                      onClick={() => creator.setAudioRoute(opt.id)}
                      className={`py-1.5 px-2 rounded-lg text-[10px] font-semibold transition-all whitespace-nowrap ${
                        creator.audioRoute === opt.id
                          ? "bg-card text-primary shadow-sm border border-primary/25"
                          : "text-muted-foreground hover:text-foreground"
                      }`}
                    >
                      {opt.label}
                    </button>
                  ))}
                </div>
              </div>

              <label className="flex items-center justify-between cursor-pointer py-0.5">
                <span className="text-[11px] font-medium text-foreground">
                  PC Mouse &amp; Keyboard Control (HID)
                </span>
                <button
                  type="button"
                  role="switch"
                  aria-label="PC Mouse & Keyboard Control"
                  aria-checked={creator.hidControl}
                  onClick={() => creator.setHidControl(!creator.hidControl)}
                  className={`relative w-9 h-5 rounded-full transition-colors duration-200 shrink-0 ${
                    creator.hidControl ? "bg-primary" : "bg-border"
                  }`}
                >
                  <span
                    className={`block w-4 h-4 rounded-full bg-card shadow-sm transition-transform duration-200 ${
                      creator.hidControl ? "translate-x-[18px]" : "translate-x-[2px]"
                    }`}
                  />
                </button>
              </label>
            </div>
          </SettingsCard>

          <SettingsCard title="Camera PiP Overlay Settings" icon={Camera} delay={0}>
            <div className="space-y-2.5">
              <div className="grid grid-cols-1 sm:grid-cols-[minmax(0,0.9fr)_minmax(0,1.45fr)_minmax(0,0.75fr)] gap-2">
                <CustomSelect
                  label="Camera"
                  value={capitalizeFacing(creator.cameraFacing)}
                  onChange={(val) => {
                    creator.setCameraId("");
                    creator.setCameraFacing(
                      val.toLowerCase() as "front" | "back" | "external"
                    );
                  }}
                  options={["Front", "Back", "External"]}
                />
                <CustomSelect
                  label="Resolution"
                  value={creator.cameraRes}
                  onChange={creator.setCameraRes}
                  options={creator.camSizesForLens}
                  hideTriggerSuffix
                  renderSuffix={(opt) => formatAspectRatio(opt)}
                />
                <CustomSelect
                  label="Cam FPS"
                  value={creator.cameraFps}
                  onChange={creator.setCameraFps}
                  options={creator.camFpsForLens}
                />
              </div>

              {vcam.discoveredCameras.length > 0 && (
                <CustomSelect
                  label="Camera Lens ID"
                  value={
                    creator.cameraId
                      ? (() => {
                          const c = vcam.discoveredCameras.find(
                            (x) => x.id === creator.cameraId
                          );
                          return c ? `${c.id} (${capitalizeFacing(c.facing)})` : creator.cameraId;
                        })()
                      : "Auto"
                  }
                  onChange={(val) => {
                    creator.setCameraId(val === "Auto" ? "" : val.split(" ")[0]);
                  }}
                  options={[
                    "Auto",
                    ...vcam.discoveredCameras.map(
                      (c) => `${c.id} (${capitalizeFacing(c.facing)})`
                    ),
                  ]}
                />
              )}

              <label className="flex items-center justify-between cursor-pointer py-0.5">
                <span className="text-[11px] font-medium text-foreground">
                  Send Composite to WindPulse Virtual Camera
                </span>
                <button
                  type="button"
                  role="switch"
                  aria-label="Send Composite to WindPulse Virtual Camera"
                  aria-checked={creator.exposeToVcam}
                  onClick={() => creator.setExposeToVcam(!creator.exposeToVcam)}
                  className={`relative w-9 h-5 rounded-full transition-colors duration-200 shrink-0 ${
                    creator.exposeToVcam ? "bg-primary" : "bg-border"
                  }`}
                >
                  <span
                    className={`block w-4 h-4 rounded-full bg-card shadow-sm transition-transform duration-200 ${
                      creator.exposeToVcam ? "translate-x-[18px]" : "translate-x-[2px]"
                    }`}
                  />
                </button>
              </label>

              <label className="flex items-center justify-between cursor-pointer py-0.5">
                <span className="text-[11px] font-medium text-foreground">
                  Apply Pro GPU Studio AI Effects to Camera Bubble
                </span>
                <button
                  type="button"
                  role="switch"
                  aria-label="Apply Pro GPU Studio AI Effects to Camera Bubble"
                  aria-checked={creator.applyCamStudioFx}
                  onClick={() => creator.setApplyCamStudioFx(!creator.applyCamStudioFx)}
                  className={`relative w-9 h-5 rounded-full transition-colors duration-200 shrink-0 ${
                    creator.applyCamStudioFx ? "bg-primary" : "bg-border"
                  }`}
                >
                  <span
                    className={`block w-4 h-4 rounded-full bg-card shadow-sm transition-transform duration-200 ${
                      creator.applyCamStudioFx ? "translate-x-[18px]" : "translate-x-[2px]"
                    }`}
                  />
                </button>
              </label>

              {/* Primary Action CTA */}
              <div className="pt-1">
                {!isLiveCreator ? (
                  <button
                    type="button"
                    disabled={creator.busy || !vcam.hasApi}
                    onClick={creator.startCreatorStudio}
                    className="btn-primary w-full flex items-center justify-center gap-1.5 py-2.5 text-[11px] disabled:opacity-50"
                  >
                    <Play size={13} />
                    {creator.busy ? "Starting Dual Streams..." : "Start Creator Studio"}
                  </button>
                ) : (
                  <button
                    type="button"
                    disabled={creator.busy}
                    onClick={creator.stopCreatorStudio}
                    className="btn-outline w-full flex items-center justify-center gap-1.5 py-2.5 text-[11px] border-destructive/30 text-destructive hover:bg-destructive/5"
                  >
                    <Square size={12} />
                    Stop Creator Studio
                  </button>
                )}
              </div>
            </div>
          </SettingsCard>
        </div>
      </div>
    </div>
  );
}
