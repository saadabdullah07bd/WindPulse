import { useRef, useState } from "react";
import { Crosshair, FlipHorizontal2, RotateCw, User } from "lucide-react";
import type { CreatorPipConfig } from "@/types/windpulse";

interface PiPLayoutEditorProps {
  pip: CreatorPipConfig;
  stagePreset: "landscape_1080" | "landscape_720" | "portrait_1080";
  onChange: (patch: Partial<CreatorPipConfig>, immediate?: boolean) => void;
}

type DragMode = "move" | "resize" | null;

const RESIZE_CORNERS: Array<{
  id: "nw" | "ne" | "sw" | "se";
  label: string;
  posClass: string;
  cursorClass: string;
}> = [
  { id: "nw", label: "Resize top-left", posClass: "-top-1.5 -left-1.5", cursorClass: "cursor-nwse-resize" },
  { id: "ne", label: "Resize top-right", posClass: "-top-1.5 -right-1.5", cursorClass: "cursor-nesw-resize" },
  { id: "sw", label: "Resize bottom-left", posClass: "-bottom-1.5 -left-1.5", cursorClass: "cursor-nesw-resize" },
  { id: "se", label: "Resize bottom-right", posClass: "-bottom-1.5 -right-1.5", cursorClass: "cursor-nwse-resize" },
];

export default function PiPLayoutEditor({
  pip,
  stagePreset,
  onChange,
}: PiPLayoutEditorProps) {
  const stageRef = useRef<HTMLDivElement>(null);
  const [dragMode, setDragMode] = useState<DragMode>(null);

  const isPortrait = stagePreset === "portrait_1080";
  const stageDimLabel =
    stagePreset === "portrait_1080"
      ? "1080×1920 · 9:16"
      : stagePreset === "landscape_720"
        ? "1280×720 · 16:9"
        : "1920×1080 · 16:9";

  const snapCenter = (val: number) => (Math.abs(val - 0.5) <= 0.025 ? 0.5 : val);

  const updateMoveFromPointer = (clientX: number, clientY: number, immediate: boolean) => {
    const el = stageRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const rawX = Math.min(0.94, Math.max(0.06, (clientX - rect.left) / rect.width));
    const rawY = Math.min(0.94, Math.max(0.06, (clientY - rect.top) / rect.height));
    const nx = snapCenter(rawX);
    const ny = snapCenter(rawY);
    onChange(
      {
        pos_x: Math.round(nx * 1000) / 1000,
        pos_y: Math.round(ny * 1000) / 1000,
      },
      immediate
    );
  };

  const updateScaleFromCorner = (clientX: number, clientY: number, immediate: boolean) => {
    const el = stageRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const centerX = rect.left + pip.pos_x * rect.width;
    const centerY = rect.top + pip.pos_y * rect.height;
    const dx = Math.abs(clientX - centerX);
    const dy = Math.abs(clientY - centerY);
    const aspect = pip.shape === "wide" ? 16 / 9 : pip.shape === "rounded" ? 4 / 3 : 1;
    const desiredWidthPx = Math.max(2 * dx, 2 * dy * aspect);
    const desiredWidthPct = (desiredWidthPx / rect.width) * 100;
    const divisor =
      pip.shape === "wide"
        ? isPortrait
          ? 116
          : 66
        : isPortrait
          ? 100
          : 56.25;
    const clampedScale = Math.min(0.5, Math.max(0.14, Math.round((desiredWidthPct / divisor) * 100) / 100));
    onChange({ scale: clampedScale }, immediate);
  };

  const snapCenterX = dragMode === "move" && Math.abs(pip.pos_x - 0.5) < 0.015;
  const snapCenterY = dragMode === "move" && Math.abs(pip.pos_y - 0.5) < 0.015;

  // Exact shape & ratio parity with creator_studio.rs D3D11 compute shader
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
    <div className="space-y-2">
      {/* Compact Stage Telemetry Strip */}
      <div className="flex items-center justify-between gap-2 flex-wrap bg-secondary/50 border border-border/70 rounded-xl px-2.5 py-1.5">
        <div className="flex items-center gap-1.5 min-w-0">
          <Crosshair size={12} className="text-primary shrink-0" />
          <span className="text-[10px] font-semibold text-foreground">{stageDimLabel}</span>
        </div>
        <div className="flex items-center gap-1.5">
          <span className="text-[9px] font-mono text-muted-foreground tabular-nums bg-card px-1.5 py-0.5 rounded border border-border/60">
            X:{Math.round(pip.pos_x * 100)}% Y:{Math.round(pip.pos_y * 100)}%
          </span>
          <span className="text-[9px] font-mono text-primary tabular-nums bg-primary/10 px-1.5 py-0.5 rounded border border-primary/20">
            Size:{Math.round(pip.scale * 100)}%
          </span>
        </div>
      </div>

      {/* Studio Compositor Stage Canvas */}
      <div className="flex justify-center">
        <div
          ref={stageRef}
          data-testid="creator-pip-stage"
          onPointerMove={(e) => {
            if (dragMode === "move") {
              updateMoveFromPointer(e.clientX, e.clientY, false);
            } else if (dragMode === "resize") {
              updateScaleFromCorner(e.clientX, e.clientY, false);
            }
          }}
          onPointerUp={(e) => {
            if (!dragMode) return;
            const currentMode = dragMode;
            setDragMode(null);
            if (currentMode === "move") {
              updateMoveFromPointer(e.clientX, e.clientY, true);
            } else if (currentMode === "resize") {
              updateScaleFromCorner(e.clientX, e.clientY, true);
            }
          }}
          onPointerLeave={() => {
            if (dragMode) setDragMode(null);
          }}
          className={`relative select-none overflow-hidden rounded-xl border border-border/90 shadow-md ${
            isPortrait ? "w-52 aspect-[9/16]" : "w-full aspect-video"
          }`}
          style={{
            backgroundColor: pip.bg_color,
            backgroundImage:
              "radial-gradient(circle at 50% 35%, rgba(255,255,255,0.04) 0%, transparent 70%), linear-gradient(rgba(255,255,255,0.025) 1px, transparent 1px), linear-gradient(90deg, rgba(255,255,255,0.025) 1px, transparent 1px)",
            backgroundSize: "100% 100%, 24px 24px, 24px 24px",
          }}
        >
          {/* Subtle Center Alignment Guides while moving near center */}
          {snapCenterX && (
            <div className="pointer-events-none absolute left-1/2 top-0 bottom-0 w-px bg-primary/80 shadow-[0_0_8px_rgba(56,189,248,0.6)]" />
          )}
          {snapCenterY && (
            <div className="pointer-events-none absolute top-1/2 left-0 right-0 h-px bg-primary/80 shadow-[0_0_8px_rgba(56,189,248,0.6)]" />
          )}

          {/* Realistic Android Screen Layer Wireframe */}
          <div
            className="absolute inset-0 flex items-center justify-center pointer-events-none"
            style={{ padding: `${Math.round(pip.screen_margin * 100)}%` }}
          >
            <div
              className="h-full aspect-[9/19.5] max-w-full bg-[#0d1117] border border-white/15 shadow-[0_14px_38px_rgba(0,0,0,0.6)] flex flex-col overflow-hidden p-2 gap-1.5"
              style={{ borderRadius: `${pip.screen_radius}px` }}
            >
              {/* Phone Status & Camera Punch-Hole */}
              <div className="flex items-center justify-between px-1 pt-0.5">
                <span className="text-[7px] font-semibold text-white/45 font-mono">12:30</span>
                <span className="w-1.5 h-1.5 rounded-full bg-black border border-white/20" />
                <div className="flex items-center gap-0.5">
                  <span className="w-2 h-1 rounded-sm bg-white/35" />
                </div>
              </div>
              {/* Simulated App UI Wireframe */}
              <div className="flex-1 rounded-md bg-white/[0.04] border border-white/[0.06] p-1.5 flex flex-col gap-1.5">
                <div className="h-3 w-3/4 rounded bg-white/[0.09]" />
                <div className="flex-1 rounded bg-white/[0.05] border border-white/[0.05]" />
                <div className="grid grid-cols-2 gap-1 h-7">
                  <div className="rounded bg-white/[0.06]" />
                  <div className="rounded bg-white/[0.06]" />
                </div>
              </div>
              {/* Gesture Pill */}
              <div className="mx-auto w-8 h-0.5 rounded-full bg-white/25" />
            </div>
          </div>

          {/* Draggable & Corner-Resizable Studio Camera PiP Overlay */}
          <div
            role="slider"
            aria-label="Camera PiP Position"
            aria-valuetext={`${Math.round(pip.pos_x * 100)}%, ${Math.round(pip.pos_y * 100)}%`}
            tabIndex={0}
            onPointerDown={(e) => {
              e.currentTarget.setPointerCapture?.(e.pointerId);
              setDragMode("move");
            }}
            className={`group absolute -translate-x-1/2 -translate-y-1/2 cursor-grab active:cursor-grabbing ${aspectClass}`}
            style={{
              left: `${pip.pos_x * 100}%`,
              top: `${pip.pos_y * 100}%`,
              width: `${widthPct}%`,
              minWidth: `${Math.max(44, minStageFactor * 140)}px`,
            }}
          >
            {/* Bounding Transform Frame (visible on hover/drag so circle bubbles show their corner handles clearly) */}
            <div
              className={`pointer-events-none absolute -inset-0.5 rounded-md border transition-opacity ${
                dragMode ? "opacity-100 border-primary/80" : "opacity-0 group-hover:opacity-100 border-white/35 border-dashed"
              }`}
            />

            {/* Clipped Bubble Surface */}
            <div
              className={`w-full h-full flex items-center justify-center overflow-hidden bg-slate-900/95 transition-shadow ${
                dragMode ? "ring-2 ring-primary/70" : "group-hover:ring-1 group-hover:ring-white/40"
              }`}
              style={{
                borderRadius: borderRadiusStyle,
                border: `${pip.border_width}px solid ${pip.border_color}`,
                boxShadow:
                  pip.shadow_strength > 0
                    ? `0 10px 28px rgba(0, 0, 0, ${0.8 * pip.shadow_strength})`
                    : undefined,
              }}
            >
              {/* Inner Lens Framing & Portrait Silhouette */}
              <div
                className="w-full h-full flex items-center justify-center transition-transform bg-[radial-gradient(circle_at_50%_38%,rgba(148,163,184,0.22),rgba(15,23,42,0.95))]"
                style={{
                  transform: `scaleX(${pip.cam_flip_h ? -1 : 1}) rotate(${pip.cam_rotation_deg}deg) scale(${pip.cam_zoom})`,
                }}
              >
                <User size={22} className="text-slate-300/65 stroke-[1.5]" />
              </div>

              {/* Subtle Live Size / Transform Telemetry */}
              {(pip.cam_rotation_deg !== 0 || pip.cam_flip_h || dragMode !== null) && (
                <div className="pointer-events-none absolute bottom-1 inset-x-1 flex items-center justify-center">
                  <span className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded bg-black/70 text-[8px] font-mono text-white/85 backdrop-blur-sm">
                    {dragMode !== null && `${Math.round(pip.scale * 100)}%`}
                    {pip.cam_rotation_deg !== 0 && (
                      <span className="inline-flex items-center">
                        <RotateCw size={7} className="mr-0.5" />
                        {pip.cam_rotation_deg}°
                      </span>
                    )}
                    {pip.cam_flip_h && <FlipHorizontal2 size={8} />}
                  </span>
                </div>
              )}
            </div>

            {/* 4 Interactive Corner Resize Handles */}
            {RESIZE_CORNERS.map((corner) => (
              <button
                key={corner.id}
                type="button"
                aria-label={corner.label}
                title="Drag corner to resize camera bubble"
                onPointerDown={(e) => {
                  e.stopPropagation();
                  (stageRef.current ?? e.currentTarget).setPointerCapture?.(e.pointerId);
                  setDragMode("resize");
                }}
                className={`absolute ${corner.posClass} ${corner.cursorClass} z-10 w-3 h-3 rounded-full bg-primary border-2 border-background shadow-md transition-transform hover:scale-125 ${
                  dragMode === "resize" ? "scale-110 opacity-100" : "opacity-80 group-hover:opacity-100"
                }`}
              />
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}
