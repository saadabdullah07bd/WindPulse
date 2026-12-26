import { useRef } from "react";
import { ArrowLeft, Home, Layers, Power, Volume1, Volume2 } from "lucide-react";
import Nv12PreviewCanvas from "@/components/Nv12PreviewCanvas";
import type { NativeMirrorInput, PreviewFramePayload, VirtualCamStatus } from "@/types/windpulse";

interface NativeMirrorStageProps {
  active: boolean;
  status: VirtualCamStatus | null;
  binaryUrl?: string;
  previewFrame: PreviewFramePayload | null;
  onFallback: () => void;
  onStop: () => void;
  onInput: (input: NativeMirrorInput) => void;
}

export default function NativeMirrorStage({
  active,
  status,
  binaryUrl,
  previewFrame,
  onFallback,
  onStop,
  onInput,
}: NativeMirrorStageProps) {
  const boxRef = useRef<HTMLDivElement>(null);
  const pointerDownRef = useRef(false);
  const lastMoveSentRef = useRef(0);

  const devW = Math.max(2, status?.width || 1080);
  const devH = Math.max(2, status?.height || 2340);

  const mapPointerToDevice = (clientX: number, clientY: number) => {
    const el = boxRef.current;
    if (!el) return null;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return null;

    // Account for `object-contain` aspect ratio inside the canvas box
    const boxRatio = rect.width / rect.height;
    const vidRatio = devW / devH;
    let drawW = rect.width;
    let drawH = rect.height;
    let offX = 0;
    let offY = 0;
    if (vidRatio > boxRatio) {
      drawH = rect.width / vidRatio;
      offY = (rect.height - drawH) * 0.5;
    } else {
      drawW = rect.height * vidRatio;
      offX = (rect.width - drawW) * 0.5;
    }

    const nx = Math.min(1, Math.max(0, (clientX - rect.left - offX) / Math.max(1, drawW)));
    const ny = Math.min(1, Math.max(0, (clientY - rect.top - offY) / Math.max(1, drawH)));
    return {
      x: Math.round(nx * (devW - 1)),
      y: Math.round(ny * (devH - 1)),
    };
  };

  const sendKeyPress = (keycode: number) => {
    onInput({ kind: "keycode", action: 0, keycode });
    onInput({ kind: "keycode", action: 1, keycode });
  };

  return (
    <div className="p-3 rounded-xl bg-card border border-primary/30 shadow-sm space-y-2">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2 min-w-0">
          <span className="w-2 h-2 rounded-full bg-emerald-500 animate-pulse shrink-0" />
          <span className="text-xs font-semibold text-foreground truncate">
            Native D3D11 Mirror
          </span>
          {status && (
            <span className="text-[10px] font-mono text-muted-foreground tabular-nums">
              {status.width}×{status.height} • {status.fps} FPS • {status.frames_decoded} frames
            </span>
          )}
        </div>
        <button
          type="button"
          onClick={onStop}
          className="px-2.5 py-1 rounded-lg bg-destructive/15 hover:bg-destructive/25 text-destructive text-[10px] font-semibold transition-colors"
        >
          Stop
        </button>
      </div>

      {/* Interactive Touch / Mouse / Keyboard Stage */}
      <div
        ref={boxRef}
        tabIndex={0}
        aria-label="Interactive Native Mirror Stage"
        onPointerDown={(e) => {
          e.currentTarget.focus();
          e.currentTarget.setPointerCapture?.(e.pointerId);
          const pt = mapPointerToDevice(e.clientX, e.clientY);
          if (!pt) return;
          pointerDownRef.current = true;
          onInput({ kind: "touch", action: 0, x: pt.x, y: pt.y, width: devW, height: devH });
        }}
        onPointerMove={(e) => {
          if (!pointerDownRef.current) return;
          const now = performance.now();
          if (now - lastMoveSentRef.current < 14) return;
          lastMoveSentRef.current = now;
          const pt = mapPointerToDevice(e.clientX, e.clientY);
          if (!pt) return;
          onInput({ kind: "touch", action: 2, x: pt.x, y: pt.y, width: devW, height: devH });
        }}
        onPointerUp={(e) => {
          if (!pointerDownRef.current) return;
          pointerDownRef.current = false;
          const pt = mapPointerToDevice(e.clientX, e.clientY);
          if (!pt) return;
          onInput({ kind: "touch", action: 1, x: pt.x, y: pt.y, width: devW, height: devH });
        }}
        onPointerCancel={() => {
          pointerDownRef.current = false;
        }}
        onWheel={(e) => {
          const pt = mapPointerToDevice(e.clientX, e.clientY);
          if (!pt) return;
          const vscroll = Math.max(-4096, Math.min(4096, Math.round(-e.deltaY * 16)));
          const hscroll = Math.max(-4096, Math.min(4096, Math.round(-e.deltaX * 16)));
          onInput({
            kind: "scroll",
            x: pt.x,
            y: pt.y,
            width: devW,
            height: devH,
            hscroll,
            vscroll,
          });
        }}
        onKeyDown={(e) => {
          if (e.key === "Backspace") {
            e.preventDefault();
            sendKeyPress(67); // KEYCODE_DEL
          } else if (e.key === "Enter") {
            e.preventDefault();
            sendKeyPress(66); // KEYCODE_ENTER
          } else if (e.key === "Escape") {
            e.preventDefault();
            sendKeyPress(4); // KEYCODE_BACK
          } else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) {
            e.preventDefault();
            onInput({ kind: "text", text: e.key });
          }
        }}
        className="rounded-lg overflow-hidden bg-black border border-border aspect-[9/16] max-h-[420px] mx-auto flex items-center justify-center cursor-crosshair focus:outline-none focus:ring-2 focus:ring-primary/50 select-none"
      >
        {binaryUrl ? (
          <Nv12PreviewCanvas binaryUrl={binaryUrl} active={active} onFallback={onFallback} />
        ) : previewFrame ? (
          <img
            src={`data:image/bmp;base64,${previewFrame.data_base64}`}
            alt="Native D3D11 Mirror"
            className="w-full h-full object-contain pointer-events-none"
          />
        ) : (
          <span className="text-[11px] text-muted-foreground">
            Initializing MFT D3D11 stream...
          </span>
        )}
      </div>

      {/* Android Hardware Navigation Controls */}
      <div className="flex items-center justify-center gap-1.5 flex-wrap pt-0.5">
        <button
          type="button"
          onClick={() => sendKeyPress(4)}
          className="px-2 py-1 rounded-md bg-secondary/70 hover:bg-secondary text-[10px] font-medium text-foreground inline-flex items-center gap-1"
          title="Back"
        >
          <ArrowLeft size={10} /> Back
        </button>
        <button
          type="button"
          onClick={() => sendKeyPress(3)}
          className="px-2 py-1 rounded-md bg-secondary/70 hover:bg-secondary text-[10px] font-medium text-foreground inline-flex items-center gap-1"
          title="Home"
        >
          <Home size={10} /> Home
        </button>
        <button
          type="button"
          onClick={() => sendKeyPress(187)}
          className="px-2 py-1 rounded-md bg-secondary/70 hover:bg-secondary text-[10px] font-medium text-foreground inline-flex items-center gap-1"
          title="Recents"
        >
          <Layers size={10} /> Recents
        </button>
        <button
          type="button"
          onClick={() => sendKeyPress(25)}
          className="px-2 py-1 rounded-md bg-secondary/70 hover:bg-secondary text-[10px] font-medium text-foreground inline-flex items-center gap-1"
          title="Volume Down"
        >
          <Volume1 size={10} /> Vol-
        </button>
        <button
          type="button"
          onClick={() => sendKeyPress(24)}
          className="px-2 py-1 rounded-md bg-secondary/70 hover:bg-secondary text-[10px] font-medium text-foreground inline-flex items-center gap-1"
          title="Volume Up"
        >
          <Volume2 size={10} /> Vol+
        </button>
        <button
          type="button"
          onClick={() => sendKeyPress(26)}
          className="px-2 py-1 rounded-md bg-secondary/70 hover:bg-secondary text-[10px] font-medium text-foreground inline-flex items-center gap-1"
          title="Power / Screen"
        >
          <Power size={10} /> Power
        </button>
      </div>
    </div>
  );
}
