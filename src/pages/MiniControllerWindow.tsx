import { useCallback, useEffect, useState } from "react";
import { Mic, MicOff, Sparkles, Square, Sun, Video, X } from "lucide-react";
import type { VirtualCamStatus } from "@/types/windpulse";

export default function MiniControllerWindow() {
  const [status, setStatus] = useState<VirtualCamStatus | null>(null);
  const [ringOn, setRingOn] = useState(false);

  const poll = useCallback(async () => {
    try {
      const res = await window.windpulse?.vcamGetStatus?.();
      if (res?.status) setStatus(res.status);
    } catch {
      // Ignore transient polls
    }
  }, []);

  useEffect(() => {
    void poll();
    const id = setInterval(() => void poll(), 900);
    return () => clearInterval(id);
  }, [poll]);

  const toggleBlur = async () => {
    if (!status?.effects || !window.windpulse?.vcamSetVideoEffects) return;
    const isBlur = status.effects.enabled && status.effects.bg_blur_mode !== "off";
    const next = {
      ...status.effects,
      enabled: true,
      bg_blur_mode: isBlur ? ("off" as const) : ("blur" as const),
    };
    const res = await window.windpulse.vcamSetVideoEffects(next);
    if (res?.status) setStatus(res.status);
  };

  const toggleMicMute = async () => {
    if (!status?.mic?.config || !window.windpulse?.vcamUpdateMicConfig) return;
    const next = { ...status.mic.config, muted: !status.mic.config.muted };
    const res = await window.windpulse.vcamUpdateMicConfig(next);
    if (res?.status) setStatus(res.status);
  };

  const toggleRing = async () => {
    if (!window.windpulse?.vcamToggleRingLightWindow) return;
    const next = await window.windpulse.vcamToggleRingLightWindow(!ringOn);
    setRingOn(next);
  };

  const stopCam = async () => {
    await window.windpulse?.vcamStop?.();
    await poll();
  };

  const micMuted = status?.mic?.config?.muted ?? false;
  const blurOn = !!(status?.effects?.enabled && status.effects.bg_blur_mode !== "off");

  return (
    <div
      onMouseDown={(e) => {
        if (!(e.target as HTMLElement).closest("button")) {
          void window.windpulse?.windowStartDragging?.();
        }
      }}
      className="h-screen w-screen bg-card border border-border rounded-xl p-3 flex flex-col justify-between select-none"
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-1.5">
          <Video size={13} className="text-primary" />
          <span className="text-[11px] font-bold text-foreground">WindPulse Mini Studio</span>
          <span
            className={`px-1.5 py-0.5 rounded text-[9px] font-semibold ${
              status?.streaming ? "bg-success/15 text-success" : "bg-secondary text-muted-foreground"
            }`}
          >
            {status?.streaming ? "LIVE" : "READY"}
          </span>
        </div>
        <button
          type="button"
          onClick={() => void window.windpulse?.windowClose?.()}
          className="p-1 rounded-md hover:bg-secondary text-muted-foreground hover:text-foreground"
          title="Close Mini Controller"
        >
          <X size={12} />
        </button>
      </div>

      <div className="grid grid-cols-4 gap-1.5">
        <button
          type="button"
          disabled={!status?.mic?.running}
          onClick={toggleMicMute}
          title="Toggle Mic Mute (Alt+Shift+M)"
          className={`flex flex-col items-center justify-center gap-1 py-2 rounded-lg border text-[10px] font-semibold transition-colors disabled:opacity-40 ${
            micMuted
              ? "bg-destructive/15 border-destructive/30 text-destructive"
              : "bg-secondary/70 border-border text-foreground hover:bg-secondary"
          }`}
        >
          {micMuted ? <MicOff size={13} /> : <Mic size={13} />}
          <span>{micMuted ? "Muted" : "Mic"}</span>
        </button>

        <button
          type="button"
          onClick={toggleBlur}
          title="Toggle AI Blur (Alt+Shift+B)"
          className={`flex flex-col items-center justify-center gap-1 py-2 rounded-lg border text-[10px] font-semibold transition-colors ${
            blurOn
              ? "bg-primary text-primary-foreground border-primary"
              : "bg-secondary/70 border-border text-foreground hover:bg-secondary"
          }`}
        >
          <Sparkles size={13} />
          <span>AI Blur</span>
        </button>

        <button
          type="button"
          onClick={toggleRing}
          title="Screen Glow Ring Light"
          className={`flex flex-col items-center justify-center gap-1 py-2 rounded-lg border text-[10px] font-semibold transition-colors ${
            ringOn
              ? "bg-primary text-primary-foreground border-primary"
              : "bg-secondary/70 border-border text-foreground hover:bg-secondary"
          }`}
        >
          <Sun size={13} />
          <span>Ring Light</span>
        </button>

        <button
          type="button"
          disabled={!status?.streaming}
          onClick={stopCam}
          title="Pause Virtual Camera (Alt+Shift+V)"
          className="flex flex-col items-center justify-center gap-1 py-2 rounded-lg border border-destructive/30 bg-destructive/10 text-destructive hover:bg-destructive/15 text-[10px] font-semibold disabled:opacity-40"
        >
          <Square size={12} />
          <span>Stop Cam</span>
        </button>
      </div>

      <div className="flex items-center justify-between text-[9px] text-muted-foreground">
        <span>Alt+Shift+M Mute · Alt+Shift+B Blur</span>
        <span>{status?.streaming ? `${status.width}x${status.height} @ ${status.fps}fps` : "Idle"}</span>
      </div>
    </div>
  );
}
