import { useRef, useState } from "react";
import { Move, RotateCw, FlipHorizontal2 } from "lucide-react";
import type { CreatorPipConfig } from "@/types/windpulse";

interface PiPLayoutEditorProps {
  pip: CreatorPipConfig;
  stagePreset: "landscape_1080" | "landscape_720" | "portrait_1080";
  onChange: (patch: Partial<CreatorPipConfig>, immediate?: boolean) => void;
}

const CORNERS: Array<{ label: string; pos_x: number; pos_y: number }> = [
  { label: "Top Left", pos_x: 0.16, pos_y: 0.22 },
  { label: "Top Right", pos_x: 0.84, pos_y: 0.22 },
  { label: "Bottom Left", pos_x: 0.16, pos_y: 0.78 },
  { label: "Bottom Right", pos_x: 0.84, pos_y: 0.78 },
];

export default function PiPLayoutEditor({
  pip,
  stagePreset,
  onChange,
}: PiPLayoutEditorProps) {
  const stageRef = useRef<HTMLDivElement>(null);
  const [dragging, setDragging] = useState(false);

  const isPortrait = stagePreset === "portrait_1080";

  const updateFromPointer = (clientX: number, clientY: number, immediate: boolean) => {
    const el = stageRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const nx = Math.min(0.95, Math.max(0.05, (clientX - rect.left) / rect.width));
    const ny = Math.min(0.95, Math.max(0.05, (clientY - rect.top) / rect.height));
    onChange(
      {
        pos_x: Math.round(nx * 1000) / 1000,
        pos_y: Math.round(ny * 1000) / 1000,
      },
      immediate
    );
  };

  // Exact shape styling matching the D3D11 compute shader
  const minStageFactor = isPortrait ? pip.scale : pip.scale * (9 / 16);
  const widthPct =
    pip.shape === "wide"
      ? Math.min(58, pip.scale * (isPortrait ? 116 : 66))
      : pip.scale * (isPortrait ? 100 : 56.25);

  const aspectClass =
    pip.shape === "circle" || pip.shape === "square"
      ? "aspect-square"
      : pip.shape === "wide"
        ? "aspect-video"
        : "aspect-[4/3]";

  const borderRadiusStyle =
    pip.shape === "circle"
      ? "9999px"
      : pip.shape === "square"
        ? "6px"
        : "14px";

  return (
    <div className="space-y-2.5">
      <div className="flex items-center justify-between gap-2 flex-wrap">
        <span className="text-[11px] font-medium text-muted-foreground flex items-center gap-1.5">
          <Move size={12} className="text-primary" />
          Drag Camera Bubble Anywhere (Custom HUD Editor)
        </span>
        <div className="flex items-center gap-1 flex-wrap">
          {CORNERS.map((c) => {
            const active =
              Math.abs(pip.pos_x - c.pos_x) < 0.03 &&
              Math.abs(pip.pos_y - c.pos_y) < 0.03;
            return (
              <button
                key={c.label}
                type="button"
                onClick={() => onChange({ pos_x: c.pos_x, pos_y: c.pos_y }, true)}
                className={`px-2 py-0.5 rounded-md text-[9px] font-semibold transition-colors ${
                  active
                    ? "bg-primary text-primary-foreground"
                    : "bg-secondary hover:bg-secondary/80 text-muted-foreground hover:text-foreground"
                }`}
              >
                {c.label}
              </button>
            );
          })}
        </div>
      </div>

      {/* Interactive Stage Box */}
      <div className="flex justify-center">
        <div
          ref={stageRef}
          data-testid="creator-pip-stage"
          onPointerMove={(e) => {
            if (!dragging) return;
            updateFromPointer(e.clientX, e.clientY, false);
          }}
          onPointerUp={(e) => {
            if (!dragging) return;
            setDragging(false);
            updateFromPointer(e.clientX, e.clientY, true);
          }}
          onPointerLeave={() => {
            if (dragging) setDragging(false);
          }}
          className={`relative select-none overflow-hidden rounded-xl border border-border shadow-inner ${
            isPortrait ? "w-52 aspect-[9/16]" : "w-full aspect-video"
          }`}
          style={{
            backgroundColor: pip.bg_color,
          }}
        >
          {/* Phone Screen Mock Frame inside stage */}
          <div
            className="absolute inset-0 flex items-center justify-center pointer-events-none"
            style={{ padding: `${Math.round(pip.screen_margin * 100)}%` }}
          >
            <div
              className="h-full aspect-[9/19.5] max-w-full bg-gradient-to-b from-slate-800/80 to-slate-900/90 border border-white/10 flex flex-col items-center justify-center gap-1 shadow-2xl"
              style={{ borderRadius: `${pip.screen_radius}px` }}
            >
              <span className="text-[10px] font-semibold text-white/75">
                Phone Screen
              </span>
              <span className="text-[9px] text-white/45 font-mono">
                {Math.round(pip.pos_x * 100)}% · {Math.round(pip.pos_y * 100)}%
              </span>
            </div>
          </div>

          {/* Draggable Camera PiP Bubble */}
          <div
            role="slider"
            aria-label="Camera PiP Position"
            aria-valuetext={`${Math.round(pip.pos_x * 100)}%, ${Math.round(pip.pos_y * 100)}%`}
            tabIndex={0}
            onPointerDown={(e) => {
              e.currentTarget.setPointerCapture?.(e.pointerId);
              setDragging(true);
            }}
            className={`absolute -translate-x-1/2 -translate-y-1/2 cursor-grab active:cursor-grabbing flex flex-col items-center justify-center overflow-hidden bg-gradient-to-br from-sky-500/25 to-indigo-600/35 backdrop-blur-sm ${aspectClass}`}
            style={{
              left: `${pip.pos_x * 100}%`,
              top: `${pip.pos_y * 100}%`,
              width: `${widthPct}%`,
              minWidth: `${Math.max(40, minStageFactor * 140)}px`,
              borderRadius: borderRadiusStyle,
              border: `${pip.border_width}px solid ${pip.border_color}`,
              boxShadow:
                pip.shadow_strength > 0
                  ? `0 8px 24px rgba(0, 0, 0, ${0.75 * pip.shadow_strength})`
                  : undefined,
            }}
          >
            <div
              className="flex flex-col items-center justify-center text-white/90 text-[9px] font-semibold leading-tight transition-transform"
              style={{
                transform: `scaleX(${pip.cam_flip_h ? -1 : 1}) rotate(${pip.cam_rotation_deg}deg) scale(${pip.cam_zoom})`,
              }}
            >
              <span>CAM</span>
            </div>
            <div className="pointer-events-none absolute bottom-1 right-1.5 flex items-center gap-0.5 text-[8px] text-white/75 font-mono">
              {pip.cam_rotation_deg !== 0 && (
                <span className="inline-flex items-center">
                  <RotateCw size={8} className="mr-0.5" />
                  {pip.cam_rotation_deg}°
                </span>
              )}
              {pip.cam_flip_h && <FlipHorizontal2 size={8} />}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
