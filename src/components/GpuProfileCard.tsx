import { Cpu, Zap } from "lucide-react";
import type { GpuProfileInfo } from "@/types/windpulse";

interface GpuProfileCardProps {
  gpuProfile: GpuProfileInfo | null;
  onApplyOptimization?: () => void;
}

export default function GpuProfileCard({ gpuProfile, onApplyOptimization }: GpuProfileCardProps) {
  if (!gpuProfile) return null;

  const vramLabel =
    gpuProfile.dedicated_vram_mb > 0
      ? gpuProfile.is_integrated_apu
        ? `${gpuProfile.dedicated_vram_mb}MB UMA`
        : `${Math.round(gpuProfile.dedicated_vram_mb / 1024)}GB VRAM`
      : "Shared";

  return (
    <div className="p-2.5 rounded-xl bg-secondary/40 border border-border space-y-2">
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0 flex-1 space-y-0.5">
          <div className="flex items-center gap-1.5">
            <Cpu size={12} className="text-primary shrink-0" />
            <span className="text-[11px] font-semibold text-foreground">GPU Acceleration</span>
          </div>
          <p className="text-[10px] font-medium text-foreground truncate" title={gpuProfile.name}>
            {gpuProfile.name}
          </p>
          <div className="flex items-center gap-1.5 flex-wrap">
            <span className="px-1.5 py-0.5 rounded bg-primary/10 text-primary border border-primary/20 text-[8px] font-semibold">
              {gpuProfile.architecture}
            </span>
            <span className="text-[8px] text-muted-foreground tabular-nums">{vramLabel}</span>
          </div>
        </div>
        {onApplyOptimization && (
          <button
            type="button"
            onClick={onApplyOptimization}
            title={`Apply ${gpuProfile.recommended_encoder} + ${gpuProfile.recommended_hwdec}`}
            className="inline-flex items-center gap-1 px-2 py-1 rounded-lg bg-primary/10 hover:bg-primary/15 text-primary border border-primary/20 text-[9px] font-semibold transition-colors shrink-0"
          >
            <Zap size={10} />
            <span>Optimize</span>
          </button>
        )}
      </div>

      <div className="space-y-1 pt-0.5 border-t border-border/50">
        <div className="flex items-center justify-between gap-1">
          <span className="text-[8px] font-medium text-muted-foreground uppercase tracking-wider">
            HW Decode
          </span>
          <div className="flex items-center gap-1">
            {(
              [
                { label: "H.264", ok: gpuProfile.h264_hwdec },
                { label: "H.265", ok: gpuProfile.hevc_hwdec },
                { label: "AV1", ok: gpuProfile.av1_hwdec },
              ] as const
            ).map((c) => (
              <span
                key={`dec-${c.label}`}
                className={`px-1.5 py-0.5 rounded text-[8px] font-semibold border ${
                  c.ok
                    ? "bg-emerald-500/10 text-emerald-500 border-emerald-500/25"
                    : "bg-secondary text-muted-foreground/60 border-border/50"
                }`}
              >
                {c.label} {c.ok ? "✓" : "SW"}
              </span>
            ))}
          </div>
        </div>

        <div className="flex items-center justify-between gap-1">
          <span className="text-[8px] font-medium text-muted-foreground uppercase tracking-wider">
            HW Encode
          </span>
          <div className="flex items-center gap-1">
            {(
              [
                { label: "H.264", ok: gpuProfile.h264_hwenc },
                { label: "H.265", ok: gpuProfile.hevc_hwenc },
                { label: "AV1", ok: gpuProfile.av1_hwenc },
              ] as const
            ).map((c) => (
              <span
                key={`enc-${c.label}`}
                className={`px-1.5 py-0.5 rounded text-[8px] font-semibold border ${
                  c.ok
                    ? "bg-emerald-500/10 text-emerald-500 border-emerald-500/25"
                    : "bg-secondary text-muted-foreground/50 border-border/40"
                }`}
              >
                {c.label} {c.ok ? "✓" : "—"}
              </span>
            ))}
          </div>
        </div>
      </div>

      <p className="text-[9px] text-muted-foreground leading-snug">{gpuProfile.profile_note}</p>
    </div>
  );
}
