import { useEffect, useState } from "react";
import {
  Cpu,
  Download,
  Focus,
  Image as ImageIcon,
  Mic,
  MicOff,
  Palette,
  SlidersHorizontal,
  Sparkles,
  Sun,
  Undo2,
  Upload,
} from "lucide-react";
import SettingsCard from "@/components/SettingsCard";
import CustomSelect from "@/components/CustomSelect";
import {
  DEFAULT_PHONE_MIC_CONFIG,
  DEFAULT_VIDEO_EFFECTS,
  STUDIO_LOOK_PRESETS,
} from "@/hooks/useVirtualWebcam";
import officeThumb from "@/assets/backgrounds/office.jpg";
import livingRoomThumb from "@/assets/backgrounds/living_room.jpg";
import studioThumb from "@/assets/backgrounds/studio.jpg";
import minimalLoftThumb from "@/assets/backgrounds/minimal_loft.jpg";
import type { AudioOutputDevice, PhoneMicConfig, PhoneMicStatus, VideoEffectsConfig } from "@/types/windpulse";

type StudioTab = "ai" | "exposure" | "color" | "detail" | "mic";

interface StudioSliderProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  defaultValue: number;
  formatValue: (v: number) => string;
  onChange: (val: number) => void;
}

function StudioSlider({
  label,
  value,
  min,
  max,
  step,
  defaultValue,
  formatValue,
  onChange,
}: StudioSliderProps) {
  const isModified = Math.abs(value - defaultValue) > step * 0.4;
  return (
    <div className="space-y-1">
      <div className="flex items-center justify-between gap-2">
        <span className="text-[10px] font-medium text-muted-foreground">{label}</span>
        <div className="flex items-center gap-1.5">
          {isModified && (
            <button
              type="button"
              onClick={() => onChange(defaultValue)}
              title={`Reset ${label}`}
              className="text-[9px] text-primary hover:underline font-medium"
            >
              Reset
            </button>
          )}
          <span
            className={`text-[10px] font-mono tabular-nums ${
              isModified ? "text-primary font-semibold" : "text-foreground"
            }`}
          >
            {formatValue(value)}
          </span>
        </div>
      </div>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        onDoubleClick={() => onChange(defaultValue)}
        onChange={(e) => onChange(Number(e.target.value))}
        className="w-full h-1 bg-border rounded-md appearance-none cursor-pointer [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:w-3 [&::-webkit-slider-thumb]:h-3 [&::-webkit-slider-thumb]:rounded-sm [&::-webkit-slider-thumb]:bg-primary [&::-webkit-slider-thumb]:shadow-sm"
      />
    </div>
  );
}

interface WebcamStudioControlsProps {
  effects: VideoEffectsConfig;
  aiReady?: boolean;
  gpuActive?: boolean;
  hasDevice?: boolean;
  screenRingLight?: boolean;
  onToggleScreenRingLight?: () => void;
  micConfig: PhoneMicConfig;
  micStatus?: PhoneMicStatus;
  audioOutputs: AudioOutputDevice[];
  micBusy: boolean;
  onUpdate: (patch: Partial<VideoEffectsConfig>, options?: { preset?: string; immediate?: boolean }) => void;
  onApplyPreset: (presetId: string) => void;
  onReset: () => void;
  onRefreshAudioOutputs: () => void;
  onUpdateMicConfig: (patch: Partial<PhoneMicConfig>, immediate?: boolean) => void;
  onStartMic: () => void;
  onStopMic: () => void;
  onInstallVbCable: () => void;
}

const BG_MODE_OPTIONS: Array<{ value: VideoEffectsConfig["bg_blur_mode"]; label: string }> = [
  { value: "off", label: "Off (Original)" },
  { value: "blur", label: "Portrait Bokeh Blur" },
  { value: "image", label: "Virtual Background Scene" },
  { value: "spotlight", label: "Studio Spotlight Dim" },
  { value: "desaturate", label: "Monochrome Backdrop" },
];

const BUILTIN_BACKGROUNDS: Array<{
  id: "office" | "living_room" | "studio" | "minimal_loft";
  label: string;
  thumb: string;
}> = [
  { id: "office", label: "Modern Office", thumb: officeThumb },
  { id: "living_room", label: "Living Room", thumb: livingRoomThumb },
  { id: "studio", label: "Creator Studio", thumb: studioThumb },
  { id: "minimal_loft", label: "Bright Study", thumb: minimalLoftThumb },
];

const LUT_PRESET_OPTIONS: Array<{ value: VideoEffectsConfig["lut_preset"]; label: string }> = [
  { value: "none", label: "None (Clean)" },
  { value: "kodak_warm", label: "Kodak Warm Film" },
  { value: "fuji_crisp", label: "Fuji Crisp Studio" },
  { value: "teal_orange", label: "Teal & Orange Cinema" },
  { value: "matte_film", label: "Matte Film Grade" },
  { value: "custom", label: "Custom (.cube)" },
];

const MIC_SOURCE_OPTIONS: Array<{ value: PhoneMicConfig["source_mode"]; label: string }> = [
  { value: "mic-unprocessed", label: "Unprocessed + AI Denoise" },
  { value: "mic", label: "Standard Phone Mic" },
  { value: "mic-voice-communication", label: "Voice Comm (Phone AEC)" },
  { value: "mic-camcorder", label: "Camcorder Mic" },
];

export default function WebcamStudioControls({
  effects,
  aiReady = true,
  gpuActive = false,
  hasDevice = false,
  screenRingLight = false,
  onToggleScreenRingLight,
  micConfig,
  micStatus,
  audioOutputs,
  micBusy,
  onUpdate,
  onApplyPreset,
  onReset,
  onRefreshAudioOutputs,
  onUpdateMicConfig,
  onStartMic,
  onStopMic,
  onInstallVbCable,
}: WebcamStudioControlsProps) {
  const [tab, setTab] = useState<StudioTab>("ai");

  useEffect(() => {
    if (tab === "mic" && audioOutputs.length === 0) {
      onRefreshAudioOutputs();
    }
  }, [tab, audioOutputs.length, onRefreshAudioOutputs]);

  const currentBgLabel =
    BG_MODE_OPTIONS.find((m) => m.value === effects.bg_blur_mode)?.label ?? "Off (Original)";
  const currentMicSrcLabel =
    MIC_SOURCE_OPTIONS.find((m) => m.value === micConfig.source_mode)?.label ??
    "Unprocessed + AI Denoise";

  const virtualCableAvailable =
    micStatus?.virtual_cable_detected || audioOutputs.some((o) => o.is_virtual_cable);
  const outputOptionLabels = [
    "Auto (Prefer Virtual Cable)",
    ...audioOutputs.map((o) => (o.is_virtual_cable ? `${o.name} [Virtual Mic]` : o.name)),
  ];
  const selectedOutputLabel = (() => {
    if (!micConfig.output_device_id) return "Auto (Prefer Virtual Cable)";
    const found = audioOutputs.find((o) => o.id === micConfig.output_device_id);
    if (!found) return "Auto (Prefer Virtual Cable)";
    return found.is_virtual_cable ? `${found.name} [Virtual Mic]` : found.name;
  })();

  const handlePickCustomBackground = async () => {
    const picked = await window.windpulse?.vcamPickImageFile?.();
    if (picked) {
      onUpdate(
        { bg_blur_mode: "image", bg_preset: "custom", bg_image_path: picked },
        { immediate: true }
      );
    }
  };

  const handlePickCustomLut = async () => {
    const picked = await window.windpulse?.vcamPickLutFile?.();
    if (picked) {
      onUpdate(
        { lut_preset: "custom", lut_path: picked, lut_intensity: effects.lut_intensity || 0.75 },
        { immediate: true }
      );
    }
  };

  const currentLutLabel =
    LUT_PRESET_OPTIONS.find((l) => l.value === (effects.lut_preset ?? "none"))?.label ?? "None (Clean)";

  return (
    <SettingsCard title="Pro GPU Studio" icon={Sparkles} delay={0}>
      {/* Top Status & Master Switch */}
      <div className="flex flex-wrap items-center justify-between gap-2 pb-1">
        <div className="flex items-center gap-1.5 flex-wrap">
          <span
            className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-md text-[10px] font-semibold ${
              effects.enabled
                ? gpuActive
                  ? "bg-success/15 text-success"
                  : "bg-primary/12 text-primary"
                : "bg-secondary text-muted-foreground"
            }`}
          >
            <Cpu size={10} />
            {effects.enabled ? (gpuActive ? "D3D11 GPU Active" : "Studio Armed") : "Studio Bypass"}
          </span>
          <span
            className={`inline-flex items-center px-2 py-0.5 rounded-md text-[10px] font-medium ${
              aiReady ? "bg-secondary text-foreground" : "bg-warning/15 text-warning"
            }`}
          >
            {aiReady ? "DirectML AI Ready" : "Color Shaders Only"}
          </span>
          {micStatus?.streaming && (
            <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-md text-[10px] font-semibold bg-success/15 text-success">
              <Mic size={10} />
              Mic Live
            </span>
          )}
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={onReset}
            className="inline-flex items-center gap-1 px-2 py-1 rounded-md text-[10px] font-medium bg-secondary hover:bg-secondary/80 text-muted-foreground hover:text-foreground transition-colors"
            title="Reset all Studio tweaks to default"
          >
            <Undo2 size={10} />
            Reset
          </button>

          <button
            type="button"
            role="switch"
            aria-label="Enable Pro GPU Studio"
            aria-checked={effects.enabled}
            onClick={() => onUpdate({ enabled: !effects.enabled }, { preset: effects.preset, immediate: true })}
            className={`relative w-9 h-5 rounded-full transition-colors duration-200 ${
              effects.enabled ? "bg-primary" : "bg-border"
            }`}
          >
            <span
              className={`block w-4 h-4 rounded-full bg-card shadow-sm transition-transform duration-200 ${
                effects.enabled ? "translate-x-[18px]" : "translate-x-[2px]"
              }`}
            />
          </button>
        </div>
      </div>

      {/* Instant Look Presets */}
      <div className="space-y-1.5">
        <span className="text-[10px] font-medium text-muted-foreground">Instant Studio Looks</span>
        <div className="grid grid-cols-3 sm:grid-cols-4 gap-1.5">
          {STUDIO_LOOK_PRESETS.map((preset) => {
            const active = effects.enabled ? effects.preset === preset.id : preset.id === "off";
            return (
              <button
                key={preset.id}
                type="button"
                onClick={() => onApplyPreset(preset.id)}
                className={`px-2 py-1.5 rounded-lg border text-[10px] font-semibold transition-all truncate ${
                  active
                    ? "bg-primary text-primary-foreground border-primary shadow-sm"
                    : "bg-secondary/60 hover:bg-secondary text-foreground border-border/60"
                }`}
              >
                {preset.label}
              </button>
            );
          })}
        </div>
      </div>

      {/* Sub-Tabs for Clean Pro Customization */}
      <div className="grid grid-cols-5 gap-1 bg-secondary/60 p-0.5 rounded-lg border border-border/60">
        {[
          { id: "ai" as StudioTab, label: "AI & Bg", icon: Focus },
          { id: "exposure" as StudioTab, label: "Exposure", icon: Sun },
          { id: "color" as StudioTab, label: "Color", icon: Palette },
          { id: "detail" as StudioTab, label: "Detail", icon: SlidersHorizontal },
          { id: "mic" as StudioTab, label: "Phone Mic", icon: Mic },
        ].map((item) => {
          const Icon = item.icon;
          const active = tab === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => setTab(item.id)}
              className={`py-1.5 px-1.5 rounded-md text-[10px] font-semibold flex items-center justify-center gap-1 transition-colors ${
                active
                  ? "bg-card text-foreground shadow-sm"
                  : "text-muted-foreground hover:text-foreground"
              }`}
            >
              <Icon size={11} />
              <span className="truncate">{item.label}</span>
            </button>
          );
        })}
      </div>

      {/* Tab Content */}
      {tab === "ai" && (
        <div className="space-y-2.5 pt-0.5">
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5 items-end">
            <CustomSelect
              label="AI Background Effect"
              value={currentBgLabel}
              onChange={(label) => {
                const match = BG_MODE_OPTIONS.find((m) => m.label === label);
                if (match) {
                  onUpdate({ bg_blur_mode: match.value }, { immediate: true });
                }
              }}
              options={BG_MODE_OPTIONS.map((m) => m.label)}
            />

            <StudioSlider
              label={
                effects.bg_blur_mode === "image"
                  ? "Scene Lens Depth Blur"
                  : "Blur / Spotlight Intensity"
              }
              value={effects.bg_blur_strength}
              min={0}
              max={1}
              step={0.05}
              defaultValue={DEFAULT_VIDEO_EFFECTS.bg_blur_strength}
              formatValue={(v) => `${Math.round(v * 100)}%`}
              onChange={(v) => onUpdate({ bg_blur_strength: v })}
            />
          </div>

          {/* Static & Custom Virtual Backgrounds */}
          {effects.bg_blur_mode === "image" && (
            <div className="space-y-1.5 p-2 rounded-xl bg-secondary/35 border border-border/60">
              <div className="flex items-center justify-between gap-2">
                <span className="text-[10px] font-semibold text-foreground flex items-center gap-1">
                  <ImageIcon size={11} className="text-primary" /> Virtual Background Scene
                </span>
                <button
                  type="button"
                  onClick={handlePickCustomBackground}
                  className="inline-flex items-center gap-1 px-2 py-0.5 rounded-md text-[10px] font-medium bg-primary/10 hover:bg-primary/15 text-primary border border-primary/20 transition-colors"
                >
                  <Upload size={10} />
                  {effects.bg_preset === "custom" ? "Change Custom Image" : "Upload Custom"}
                </button>
              </div>
              <div className="grid grid-cols-4 gap-1.5">
                {BUILTIN_BACKGROUNDS.map((bg) => {
                  const selected = effects.bg_preset === bg.id;
                  return (
                    <button
                      key={bg.id}
                      type="button"
                      onClick={() =>
                        onUpdate(
                          { bg_blur_mode: "image", bg_preset: bg.id },
                          { immediate: true }
                        )
                      }
                      className={`group relative rounded-lg overflow-hidden border text-left transition-all ${
                        selected
                          ? "border-primary ring-2 ring-primary/25"
                          : "border-border/70 hover:border-primary/40"
                      }`}
                    >
                      <img
                        src={bg.thumb}
                        alt={bg.label}
                        className="w-full aspect-video object-cover"
                      />
                      <div className="px-1.5 py-0.5 bg-card/90 text-[9px] font-semibold text-foreground truncate">
                        {bg.label}
                      </div>
                    </button>
                  );
                })}
              </div>
              {effects.bg_preset === "custom" && effects.bg_image_path && (
                <p className="text-[9px] text-muted-foreground truncate">
                  Custom: <span className="text-foreground font-mono">{effects.bg_image_path}</span>
                </p>
              )}
            </div>
          )}

          <div className="grid grid-cols-2 gap-2 pt-0.5">
            <label className="flex items-center justify-between gap-2 px-2.5 py-2 rounded-lg bg-secondary/40 border border-border/60 cursor-pointer">
              <div>
                <div className="text-[11px] font-medium text-foreground">Smart Auto-Frame</div>
                <div className="text-[9px] text-muted-foreground">AI keeps you centered</div>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={effects.auto_frame}
                onClick={() => onUpdate({ auto_frame: !effects.auto_frame }, { immediate: true })}
                className={`relative w-8 h-4 rounded-full transition-colors ${
                  effects.auto_frame ? "bg-primary" : "bg-border"
                }`}
              >
                <span
                  className={`block w-3 h-3 rounded-full bg-card transition-transform ${
                    effects.auto_frame ? "translate-x-[18px]" : "translate-x-[2px]"
                  }`}
                />
              </button>
            </label>

            <label className="flex items-center justify-between gap-2 px-2.5 py-2 rounded-lg bg-secondary/40 border border-border/60 cursor-pointer">
              <div>
                <div className="text-[11px] font-medium text-foreground">Mirror Flip</div>
                <div className="text-[9px] text-muted-foreground">Flip horizontally</div>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={effects.mirror_horizontal}
                onClick={() =>
                  onUpdate({ mirror_horizontal: !effects.mirror_horizontal }, { immediate: true })
                }
                className={`relative w-8 h-4 rounded-full transition-colors ${
                  effects.mirror_horizontal ? "bg-primary" : "bg-border"
                }`}
              >
                <span
                  className={`block w-3 h-3 rounded-full bg-card transition-transform ${
                    effects.mirror_horizontal ? "translate-x-[18px]" : "translate-x-[2px]"
                  }`}
                />
              </button>
            </label>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
            <StudioSlider
              label="Digital Zoom"
              value={effects.zoom}
              min={1}
              max={2.5}
              step={0.05}
              defaultValue={DEFAULT_VIDEO_EFFECTS.zoom}
              formatValue={(v) => `${v.toFixed(2)}x`}
              onChange={(v) => onUpdate({ zoom: v })}
            />
            <StudioSlider
              label="Pan Horizontal"
              value={effects.pan_x}
              min={-1}
              max={1}
              step={0.05}
              defaultValue={DEFAULT_VIDEO_EFFECTS.pan_x}
              formatValue={(v) => `${v >= 0 ? "+" : ""}${Math.round(v * 100)}%`}
              onChange={(v) => onUpdate({ pan_x: v })}
            />
            <StudioSlider
              label="Pan Vertical"
              value={effects.pan_y}
              min={-1}
              max={1}
              step={0.05}
              defaultValue={DEFAULT_VIDEO_EFFECTS.pan_y}
              formatValue={(v) => `${v >= 0 ? "+" : ""}${Math.round(v * 100)}%`}
              onChange={(v) => onUpdate({ pan_y: v })}
            />
          </div>
        </div>
      )}

      {tab === "exposure" && (
        <div className="space-y-3 pt-0.5">
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-x-3 gap-y-2.5">
            <StudioSlider
              label="Exposure (EV)"
              value={effects.exposure}
              min={-1.5}
              max={1.5}
              step={0.05}
              defaultValue={DEFAULT_VIDEO_EFFECTS.exposure}
              formatValue={(v) => `${v >= 0 ? "+" : ""}${v.toFixed(2)} EV`}
              onChange={(v) => onUpdate({ exposure: v })}
            />
            <StudioSlider
              label="Brightness"
              value={effects.brightness}
              min={-0.35}
              max={0.35}
              step={0.01}
              defaultValue={DEFAULT_VIDEO_EFFECTS.brightness}
              formatValue={(v) => `${v >= 0 ? "+" : ""}${Math.round(v * 100)}%`}
              onChange={(v) => onUpdate({ brightness: v })}
            />
            <StudioSlider
              label="Contrast"
              value={effects.contrast}
              min={0.6}
              max={1.6}
              step={0.02}
              defaultValue={DEFAULT_VIDEO_EFFECTS.contrast}
              formatValue={(v) => `${Math.round(v * 100)}%`}
              onChange={(v) => onUpdate({ contrast: v })}
            />
            <StudioSlider
              label="Gamma"
              value={effects.gamma}
              min={0.6}
              max={1.5}
              step={0.02}
              defaultValue={DEFAULT_VIDEO_EFFECTS.gamma}
              formatValue={(v) => v.toFixed(2)}
              onChange={(v) => onUpdate({ gamma: v })}
            />
            <StudioSlider
              label="Highlights"
              value={effects.highlights}
              min={-1}
              max={1}
              step={0.05}
              defaultValue={DEFAULT_VIDEO_EFFECTS.highlights}
              formatValue={(v) => `${v >= 0 ? "+" : ""}${Math.round(v * 100)}%`}
              onChange={(v) => onUpdate({ highlights: v })}
            />
            <StudioSlider
              label="Shadows"
              value={effects.shadows}
              min={-1}
              max={1}
              step={0.05}
              defaultValue={DEFAULT_VIDEO_EFFECTS.shadows}
              formatValue={(v) => `${v >= 0 ? "+" : ""}${Math.round(v * 100)}%`}
              onChange={(v) => onUpdate({ shadows: v })}
            />
          </div>

          {/* Virtual Studio Ring Light */}
          <div className="p-2.5 rounded-xl bg-secondary/35 border border-border/60 space-y-2">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="text-[10px] font-semibold text-foreground flex items-center gap-1">
                <Sun size={11} className="text-primary" /> Virtual Studio Ring Light
              </span>
              <button
                type="button"
                onClick={onToggleScreenRingLight}
                className={`px-2 py-0.5 rounded-md text-[10px] font-semibold border transition-colors ${
                  screenRingLight
                    ? "bg-primary text-primary-foreground border-primary"
                    : "bg-secondary hover:bg-secondary/80 text-foreground border-border/70"
                }`}
              >
                {screenRingLight ? "Screen Glow: ON" : "Screen Glow Overlay"}
              </button>
            </div>
            <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
              <StudioSlider
                label="Ring Light Fill"
                value={effects.ring_light_intensity ?? 0}
                min={0}
                max={1}
                step={0.05}
                defaultValue={DEFAULT_VIDEO_EFFECTS.ring_light_intensity}
                formatValue={(v) => `${Math.round(v * 100)}%`}
                onChange={(v) => onUpdate({ ring_light_intensity: v })}
              />
              <StudioSlider
                label="Light Warmth"
                value={effects.ring_light_warmth ?? 0.15}
                min={-1}
                max={1}
                step={0.05}
                defaultValue={DEFAULT_VIDEO_EFFECTS.ring_light_warmth}
                formatValue={(v) => `${v >= 0 ? "+" : ""}${Math.round(v * 100)}`}
                onChange={(v) => onUpdate({ ring_light_warmth: v })}
              />
              <StudioSlider
                label="Beam Spread"
                value={effects.ring_light_size ?? 0.65}
                min={0.2}
                max={1}
                step={0.05}
                defaultValue={DEFAULT_VIDEO_EFFECTS.ring_light_size}
                formatValue={(v) => `${Math.round(v * 100)}%`}
                onChange={(v) => onUpdate({ ring_light_size: v })}
              />
            </div>
          </div>
        </div>
      )}

      {tab === "color" && (
        <div className="space-y-3 pt-0.5">
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-x-3 gap-y-2.5">
            <StudioSlider
              label="White Balance (Cool ↔ Warm)"
              value={effects.temperature}
              min={-1}
              max={1}
              step={0.05}
              defaultValue={DEFAULT_VIDEO_EFFECTS.temperature}
              formatValue={(v) => `${v >= 0 ? "+" : ""}${Math.round(v * 100)}`}
              onChange={(v) => onUpdate({ temperature: v })}
            />
            <StudioSlider
              label="Tint (Green ↔ Magenta)"
              value={effects.tint}
              min={-1}
              max={1}
              step={0.05}
              defaultValue={DEFAULT_VIDEO_EFFECTS.tint}
              formatValue={(v) => `${v >= 0 ? "+" : ""}${Math.round(v * 100)}`}
              onChange={(v) => onUpdate({ tint: v })}
            />
            <StudioSlider
              label="Vibrance (Skin-Safe)"
              value={effects.vibrance}
              min={-0.5}
              max={1}
              step={0.05}
              defaultValue={DEFAULT_VIDEO_EFFECTS.vibrance}
              formatValue={(v) => `${v >= 0 ? "+" : ""}${Math.round(v * 100)}%`}
              onChange={(v) => onUpdate({ vibrance: v })}
            />
            <StudioSlider
              label="Saturation"
              value={effects.saturation}
              min={0}
              max={2}
              step={0.05}
              defaultValue={DEFAULT_VIDEO_EFFECTS.saturation}
              formatValue={(v) => `${Math.round(v * 100)}%`}
              onChange={(v) => onUpdate({ saturation: v })}
            />
          </div>

          {/* Custom .cube 3D LUT Color Grading */}
          <div className="p-2.5 rounded-xl bg-secondary/35 border border-border/60 space-y-2">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="text-[10px] font-semibold text-foreground">3D LUT Film Grading (.cube)</span>
              <button
                type="button"
                onClick={handlePickCustomLut}
                className="inline-flex items-center gap-1 px-2 py-0.5 rounded-md text-[10px] font-medium bg-primary/10 hover:bg-primary/15 text-primary border border-primary/20 transition-colors"
              >
                <Upload size={10} />
                {effects.lut_preset === "custom" ? "Change .cube LUT" : "Load .cube File"}
              </button>
            </div>
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5 items-end">
              <CustomSelect
                label="3D LUT Look"
                value={currentLutLabel}
                onChange={(label) => {
                  const found = LUT_PRESET_OPTIONS.find((l) => l.label === label);
                  if (found) onUpdate({ lut_preset: found.value }, { immediate: true });
                }}
                options={LUT_PRESET_OPTIONS.map((l) => l.label)}
              />
              <StudioSlider
                label="LUT Intensity"
                value={effects.lut_intensity ?? 0.75}
                min={0}
                max={1}
                step={0.05}
                defaultValue={DEFAULT_VIDEO_EFFECTS.lut_intensity}
                formatValue={(v) => `${Math.round(v * 100)}%`}
                onChange={(v) => onUpdate({ lut_intensity: v })}
              />
            </div>
            {effects.lut_preset === "custom" && effects.lut_path && (
              <p className="text-[9px] text-muted-foreground truncate">
                Loaded: <span className="text-foreground font-mono">{effects.lut_path}</span>
              </p>
            )}
          </div>
        </div>
      )}

      {tab === "detail" && (
        <div className="grid grid-cols-1 sm:grid-cols-3 gap-3 pt-0.5">
          <StudioSlider
            label="Sharpness"
            value={effects.sharpness}
            min={0}
            max={1.5}
            step={0.05}
            defaultValue={DEFAULT_VIDEO_EFFECTS.sharpness}
            formatValue={(v) => `${Math.round(v * 100)}%`}
            onChange={(v) => onUpdate({ sharpness: v })}
          />
          <StudioSlider
            label="Skin Smooth / Denoise"
            value={effects.skin_smooth}
            min={0}
            max={1}
            step={0.05}
            defaultValue={DEFAULT_VIDEO_EFFECTS.skin_smooth}
            formatValue={(v) => `${Math.round(v * 100)}%`}
            onChange={(v) => onUpdate({ skin_smooth: v })}
          />
          <StudioSlider
            label="Optical Vignette"
            value={effects.vignette}
            min={0}
            max={1}
            step={0.05}
            defaultValue={DEFAULT_VIDEO_EFFECTS.vignette}
            formatValue={(v) => `${Math.round(v * 100)}%`}
            onChange={(v) => onUpdate({ vignette: v })}
          />
        </div>
      )}

      {tab === "mic" && (
        <div className="space-y-2.5 pt-0.5">
          {/* Virtual Cable Info / One-Click Setup */}
          {!virtualCableAvailable ? (
            <div className="p-2.5 rounded-xl bg-warning/10 border border-warning/25 flex flex-wrap items-center justify-between gap-2 text-[10px]">
              <div className="min-w-0 flex-1 space-y-0.5">
                <p className="font-semibold text-foreground">
                  Optional: Install Free Virtual Audio Cable for Zoom / Meet / Discord
                </p>
                <p className="text-muted-foreground">
                  Windows 11 requires a signed audio cable driver to appear as a system Microphone input. Install free VB-Audio Cable or test live on your Speakers right now.
                </p>
              </div>
              <button
                type="button"
                disabled={micBusy}
                onClick={onInstallVbCable}
                className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-lg bg-primary text-primary-foreground text-[10px] font-semibold hover:opacity-90 disabled:opacity-50 whitespace-nowrap"
              >
                <Download size={11} />
                Install VB-Cable
              </button>
            </div>
          ) : (
            <div className="px-2.5 py-1.5 rounded-lg bg-success/10 border border-success/20 text-[10px] text-success font-medium flex items-center justify-between gap-2">
              <span>Virtual Cable detected — choose &quot;CABLE Output&quot; as Microphone in OBS / Zoom / Meet / Discord.</span>
            </div>
          )}

          {/* Live Mic Control + Level Meter */}
          <div className="flex flex-wrap items-center gap-2">
            {!micStatus?.running ? (
              <button
                type="button"
                disabled={micBusy || !hasDevice}
                onClick={onStartMic}
                className="btn-primary flex items-center gap-1.5 px-3 py-1.5 text-[11px] disabled:opacity-50"
              >
                <Mic size={12} />
                {micBusy ? "Starting Mic..." : "Start Phone Mic"}
              </button>
            ) : (
              <button
                type="button"
                disabled={micBusy}
                onClick={onStopMic}
                className="btn-outline flex items-center gap-1.5 px-3 py-1.5 text-[11px] border-destructive/30 text-destructive hover:bg-destructive/5"
              >
                <MicOff size={12} />
                Stop Phone Mic
              </button>
            )}

            <button
              type="button"
              onClick={() => onUpdateMicConfig({ muted: !micConfig.muted }, true)}
              className={`px-2.5 py-1.5 rounded-lg text-[10px] font-semibold border transition-colors ${
                micConfig.muted
                  ? "bg-destructive/15 border-destructive/30 text-destructive"
                  : "bg-secondary hover:bg-secondary/80 border-border text-foreground"
              }`}
            >
              {micConfig.muted ? "Muted" : "Mute"}
            </button>

            <button
              type="button"
              onClick={onRefreshAudioOutputs}
              className="px-2.5 py-1.5 rounded-lg text-[10px] font-medium bg-secondary hover:bg-secondary/80 text-muted-foreground hover:text-foreground border border-border/60"
            >
              Refresh Outputs
            </button>
          </div>

          {micStatus?.last_error && (
            <p className="text-[10px] text-destructive break-words">{micStatus.last_error}</p>
          )}

          {/* Voice Level Meter */}
          <div className="space-y-1">
            <div className="flex items-center justify-between text-[10px]">
              <span className="text-muted-foreground font-medium">
                Live Input Level {micStatus?.output_device_name ? `→ ${micStatus.output_device_name}` : ""}
              </span>
              <span className={micStatus?.voice_detected ? "text-success font-semibold" : "text-muted-foreground"}>
                {micStatus?.voice_detected ? "Voice Active" : micStatus?.streaming ? "Quiet / Gated" : "Idle"}
              </span>
            </div>
            <div className="w-full h-1.5 rounded-md bg-secondary overflow-hidden border border-border/50">
              <div
                className={`h-full transition-all duration-75 ${
                  micStatus?.voice_detected ? "bg-success" : "bg-primary/60"
                }`}
                style={{ width: `${Math.min(100, Math.round((micStatus?.peak_level ?? 0) * 100))}%` }}
              />
            </div>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
            <CustomSelect
              label="Phone Mic Mode"
              value={currentMicSrcLabel}
              onChange={(label) => {
                const match = MIC_SOURCE_OPTIONS.find((m) => m.label === label);
                if (match) onUpdateMicConfig({ source_mode: match.value }, true);
              }}
              options={MIC_SOURCE_OPTIONS.map((m) => m.label)}
            />

            <CustomSelect
              label="PC Audio Output Route"
              value={selectedOutputLabel}
              onChange={(label) => {
                if (label === "Auto (Prefer Virtual Cable)") {
                  onUpdateMicConfig({ output_device_id: null }, true);
                  return;
                }
                const clean = label.replace(/ \[Virtual Mic\]$/, "");
                const found = audioOutputs.find((o) => o.name === clean);
                onUpdateMicConfig({ output_device_id: found?.id ?? null }, true);
              }}
              options={outputOptionLabels}
            />
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
            <StudioSlider
              label="AI Noise Cancellation"
              value={micConfig.noise_suppression}
              min={0}
              max={1}
              step={0.05}
              defaultValue={DEFAULT_PHONE_MIC_CONFIG.noise_suppression}
              formatValue={(v) => `${Math.round(v * 100)}%`}
              onChange={(v) => onUpdateMicConfig({ noise_suppression: v })}
            />
            <StudioSlider
              label="Voice Gate"
              value={micConfig.noise_gate}
              min={0}
              max={1}
              step={0.05}
              defaultValue={DEFAULT_PHONE_MIC_CONFIG.noise_gate}
              formatValue={(v) => `${Math.round(v * 100)}%`}
              onChange={(v) => onUpdateMicConfig({ noise_gate: v })}
            />
            <StudioSlider
              label="Mic Gain"
              value={micConfig.gain}
              min={0.5}
              max={3}
              step={0.05}
              defaultValue={DEFAULT_PHONE_MIC_CONFIG.gain}
              formatValue={(v) => `${Math.round(v * 100)}%`}
              onChange={(v) => onUpdateMicConfig({ gain: v })}
            />
          </div>

          {/* Real-Time Audio-Video Lip Sync Lock */}
          <div className="p-2.5 rounded-xl bg-secondary/40 border border-border/60 space-y-2">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="space-y-0.5">
                <div className="flex items-center gap-1.5">
                  <span className="text-[11px] font-medium text-foreground">
                    Auto Sync Audio to Video Delay
                  </span>
                  {micStatus?.streaming && (
                    <span
                      className={`px-1.5 py-0.5 rounded text-[9px] font-semibold ${
                        micStatus.pts_sync_locked
                          ? "bg-success/15 text-success"
                          : "bg-primary/12 text-primary"
                      }`}
                    >
                      {micStatus.pts_sync_locked ? "PTS Sync Locked" : "Adaptive Delay"}
                    </span>
                  )}
                </div>
                <p className="text-[9px] text-muted-foreground">
                  Holds phone audio automatically to match video decode + AI delay so voice never leads lip movement
                  {micStatus?.streaming && typeof micStatus.measured_video_latency_ms === "number"
                    ? ` (Video: ${Math.round(micStatus.measured_video_latency_ms)} ms • Audio Total: ${micStatus.applied_audio_delay_ms ?? 0} ms)`
                    : ""}
                </p>
              </div>
              <button
                type="button"
                role="switch"
                aria-label="Auto Sync Audio to Video Delay"
                aria-checked={micConfig.auto_sync}
                onClick={() => onUpdateMicConfig({ auto_sync: !micConfig.auto_sync }, true)}
                className={`relative w-9 h-5 rounded-full transition-colors duration-200 ${
                  micConfig.auto_sync ? "bg-primary" : "bg-border"
                }`}
              >
                <span
                  className={`block w-4 h-4 rounded-full bg-card shadow-sm transition-transform duration-200 ${
                    micConfig.auto_sync ? "translate-x-[18px]" : "translate-x-[2px]"
                  }`}
                />
              </button>
            </div>
            <StudioSlider
              label="Manual AV Sync Fine-Tune (ms)"
              value={micConfig.sync_offset_ms}
              min={-150}
              max={350}
              step={10}
              defaultValue={DEFAULT_PHONE_MIC_CONFIG.sync_offset_ms}
              formatValue={(v) => `${v >= 0 ? `+${v}` : v} ms`}
              onChange={(v) => onUpdateMicConfig({ sync_offset_ms: v })}
            />
          </div>
        </div>
      )}
    </SettingsCard>
  );
}
