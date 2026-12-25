import { useEffect, useMemo, useState } from "react";
import { Video, Wifi, RefreshCw } from "lucide-react";
import Nv12PreviewCanvas from "@/components/Nv12PreviewCanvas";
import { initTauriBridge } from "@/lib/tauriBridge";
import type { PreviewFramePayload, VirtualCamStatus } from "@/types/windpulse";

export default function PreviewWindow() {
  const [status, setStatus] = useState<VirtualCamStatus | null>(null);
  const [previewFrame, setPreviewFrame] = useState<PreviewFramePayload | null>(null);
  const [useBmpFallback, setUseBmpFallback] = useState(false);

  useEffect(() => {
    initTauriBridge();
  }, []);

  const binaryPreviewUrl = useMemo(() => {
    return window.windpulse?.vcamGetPreviewBinaryUrl?.() || null;
  }, []);

  useEffect(() => {
    let cancelled = false;
    const pollStatus = async () => {
      if (cancelled || !window.windpulse?.vcamGetStatus) return;
      try {
        const res = await window.windpulse.vcamGetStatus();
        if (!cancelled && res.status) {
          setStatus(res.status);
          if (res.status.streaming || res.status.test_pattern_active) {
            setUseBmpFallback(false);
          }
        }
      } catch {
        // Ignore transient IPC failure
      }
    };

    pollStatus();
    const timer = setInterval(pollStatus, 1000);
    return () => {
      cancelled = true;
      clearInterval(timer);
    };
  }, []);

  const isStreaming = Boolean(status?.streaming || status?.test_pattern_active);
  const isReconnecting = status?.state === "reconnecting" || status?.state === "initializing";
  const shouldShowCanvas = isStreaming;

  useEffect(() => {
    if (!shouldShowCanvas || (binaryPreviewUrl && !useBmpFallback)) {
      return;
    }
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout> | undefined;

    const pollBmp = async () => {
      if (cancelled || !window.windpulse?.vcamGetPreviewFrame) return;
      try {
        const res = await window.windpulse.vcamGetPreviewFrame();
        if (!cancelled && res.ok && res.preview) {
          setPreviewFrame(res.preview);
        }
      } catch {
        // Ignore
      }
      if (!cancelled) {
        timer = setTimeout(pollBmp, 33);
      }
    };

    pollBmp();
    return () => {
      cancelled = true;
      if (timer) clearTimeout(timer);
    };
  }, [shouldShowCanvas, binaryPreviewUrl, useBmpFallback]);

  const previewDataUrl = previewFrame?.data_base64
    ? `data:image/bmp;base64,${previewFrame.data_base64}`
    : null;

  return (
    <div className="flex flex-col h-screen w-screen bg-black text-foreground select-none overflow-hidden">
      <div className="flex items-center justify-between px-3 py-1.5 bg-zinc-950/90 border-b border-white/10 text-[11px] shrink-0">
        <div className="flex items-center gap-2">
          <span className={`w-2 h-2 rounded-full ${isStreaming ? "bg-emerald-500 animate-pulse" : "bg-amber-500"}`} />
          <span className="font-semibold text-white">WindPulse Virtual Camera Preview</span>
          {status && (
            <span className="text-[10px] font-mono text-zinc-400">
              {status.width}x{status.height} @ {status.fps}fps
            </span>
          )}
        </div>
        {status && (
          <div className="flex items-center gap-3 text-[10px] font-mono text-zinc-400">
            <span>Decoded: <strong className="text-zinc-200">{status.frames_decoded}</strong></span>
            <span>Dropped: <strong className="text-zinc-200">{status.frames_dropped}</strong></span>
          </div>
        )}
      </div>

      <div className="relative flex-1 w-full h-full flex items-center justify-center bg-black overflow-hidden">
        {shouldShowCanvas ? (
          binaryPreviewUrl && !useBmpFallback ? (
            <Nv12PreviewCanvas
              binaryUrl={binaryPreviewUrl}
              active={shouldShowCanvas}
              onFallback={() => setUseBmpFallback(true)}
            />
          ) : previewDataUrl ? (
            <img
              src={previewDataUrl}
              alt="Virtual Webcam Live Preview"
              className="w-full h-full object-contain"
            />
          ) : (
            <div className="flex flex-col items-center gap-2 text-zinc-400">
              <RefreshCw className="w-6 h-6 animate-spin text-primary" />
              <span className="text-xs font-medium">Loading live video feed...</span>
            </div>
          )
        ) : (
          <div className="flex flex-col items-center gap-2 text-center px-6">
            {isReconnecting ? (
              <>
                <RefreshCw className="w-7 h-7 text-amber-400 animate-spin" />
                <p className="text-xs font-semibold text-zinc-200">Connecting camera stream...</p>
              </>
            ) : !status?.device_serial ? (
              <>
                <Wifi className="w-7 h-7 text-zinc-500" />
                <p className="text-xs font-semibold text-zinc-200">Please connect your Android device</p>
                <p className="text-[11px] text-zinc-500">Start Virtual Webcam in the main WindPulse window</p>
              </>
            ) : (
              <>
                <Video className="w-7 h-7 text-zinc-500" />
                <p className="text-xs font-semibold text-zinc-200">Camera Paused</p>
                <p className="text-[11px] text-zinc-500">Click Start Virtual Webcam in WindPulse to resume</p>
              </>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
