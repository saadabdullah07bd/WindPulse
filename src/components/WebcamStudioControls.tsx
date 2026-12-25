import { useState } from "react";
import { Cpu, Focus, Palette, SlidersHorizontal, Sparkles, Sun, Undo2 } from "lucide-react";
import SettingsCard from "@/components/SettingsCard";
import CustomSelect from "@/components/CustomSelect";
import {
  DEFAULT_VIDEO_EFFECTS,
  STUDIO_LOOK_PRESETS,
} from "@/hooks/useVirtualWebcam";
import type { VideoEffectsConfig } from "@/types/windpulse";

type StudioTab = "ai" | "exposure" | "color" | "detail";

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
  onUpdate: (patch: Partial<VideoEffectsConfig>, options?: { preset?: string; immediate?: boolean }) => void;
  onApplyPreset: (presetId: string) => void;
  onReset: () => void;
}

const BG_MODE_OPTIONS: Array<{ value: VideoEffectsConfig["bg_blur_mode"]; label: string }> = [
  { value: "off", label: "Off (Original)" },
  { value: "blur", label: "Portrait Bokeh Blur" },
  { value: "spotlight", label: "Studio Spotlight Dim" },
  { value: "desaturate", label: "Monochrome Backdrop" },
];

export default function WebcamStudioControls({
  effects,
  aiReady = true,
  gpuActive = false,
  onUpdate,
  onApplyPreset,
  onReset,
}: WebcamStudioControlsProps) {
  const [tab, setTab] = useState<StudioTab>("ai");

  const currentBgLabel =
    BG_MODE_OPTIONS.find((m) => m.value === effects.bg_blur_mode)?.label ?? "Off (Original)";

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
            title={
              aiReady
                ? "Windows 11 DirectML AI person segmentation ready"
                : "AI segmentation model unavailable — color & exposure shaders remain active"
            }
          >
            {aiReady ? "DirectML AI Ready" : "Color Shaders Only"}
          </span>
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
        <div className="grid grid-cols-3 sm:grid-cols-6 gap-1.5">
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
      <div className="grid grid-cols-4 gap-1 bg-secondary/60 p-0.5 rounded-lg border border-border/60">
        {[
          { id: "ai" as StudioTab, label: "AI & Frame", icon: Focus },
          { id: "exposure" as StudioTab, label: "Exposure", icon: Sun },
          { id: "color" as StudioTab, label: "Color", icon: Palette },
          { id: "detail" as StudioTab, label: "Detail", icon: SlidersHorizontal },
        ].map((item) => {
          const Icon = item.icon;
          const active = tab === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => setTab(item.id)}
              className={`py-1.5 px-2 rounded-md text-[10px] font-semibold flex items-center justify-center gap-1 transition-colors ${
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
              label="Blur / Spotlight Intensity"
              value={effects.bg_blur_strength}
              min={0}
              max={1}
              step={0.05}
              defaultValue={DEFAULT_VIDEO_EFFECTS.bg_blur_strength}
              formatValue={(v) => `${Math.round(v * 100)}%`}
              onChange={(v) => onUpdate({ bg_blur_strength: v })}
            />
          </div>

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
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-x-3 gap-y-2.5 pt-0.5">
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
      )}

      {tab === "color" && (
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-x-3 gap-y-2.5 pt-0.5">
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
    </SettingsCard>
  );
}
