import { AnimatePresence, motion } from "framer-motion";
import { X } from "lucide-react";
import windpulseIcon from "@/assets/windpulse-icon.png";

interface HowToUseModalProps {
  open: boolean;
  onClose: () => void;
}

const setupSteps = [
  {
    num: "01",
    title: "USB Connection",
    detail: "Enable Developer Options & USB Debugging on your Android phone, plug in the USB cable, and tap Allow on the RSA prompt.",
  },
  {
    num: "02",
    title: "QR Wireless Pairing",
    detail: "Turn on Wireless Debugging (Android 11+), open Wireless Pairing → Pair with QR Code, and scan to pair & connect automatically.",
  },
  {
    num: "03",
    title: "Windows 11 Virtual Webcam",
    detail: "Open the Virtual Webcam tab, select your camera, resolution, and FPS, then pick WindPulse Virtual Camera inside OBS, Zoom, Meet, or Teams.",
  },
  {
    num: "04",
    title: "Background Mode",
    detail: "Virtual Webcam keeps streaming independently when you minimize or close WindPulse if background operation is enabled.",
  },
];

const modes = [
  {
    title: "Screen Mirror",
    desc: "Mirror your Android display with low-latency hardware decoding (D3D11VA) and optional HID keyboard/mouse.",
  },
  {
    title: "Incognito Mode",
    desc: "View-only display — watches your phone screen silently with audio, HID devices, stay-awake, and screen-off disabled.",
  },
  {
    title: "Camera & Audio",
    desc: "Mirror front/rear camera feeds directly or stream device audio without rendering video.",
  },
  {
    title: "Tablet Virtual Display",
    desc: "Create a standalone virtual secondary screen at custom resolution and DPI density.",
  },
];

const HowToUseModal = ({ open, onClose }: HowToUseModalProps) => {
  return (
    <AnimatePresence>
      {open && (
        <motion.div
          className="fixed inset-0 z-50 flex items-center justify-center p-4"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
        >
          <div className="absolute inset-0 bg-foreground/20 backdrop-blur-sm" onClick={onClose} />
          <motion.div
            className="relative bg-card border border-border rounded-2xl shadow-2xl w-full max-w-lg max-h-[82vh] flex flex-col overflow-hidden"
            initial={{ scale: 0.94, opacity: 0, y: 16 }}
            animate={{ scale: 1, opacity: 1, y: 0 }}
            exit={{ scale: 0.94, opacity: 0, y: 16 }}
            transition={{ type: "spring", stiffness: 420, damping: 30 }}
          >
            {/* Header */}
            <div className="flex items-center justify-between px-5 py-4 border-b border-border shrink-0">
              <div className="flex items-center gap-3">
                <img src={windpulseIcon} alt="WindPulse" width={26} height={26} className="rounded-md" />
                <div>
                  <h2 className="text-sm font-bold text-foreground">How to Use WindPulse</h2>
                  <p className="text-[10px] text-muted-foreground">Setup guide, modes & shortcuts</p>
                </div>
              </div>
              <button
                onClick={onClose}
                className="p-1.5 rounded-lg hover:bg-secondary transition-colors text-muted-foreground hover:text-foreground"
              >
                <X size={16} />
              </button>
            </div>

            {/* Content */}
            <div className="flex-1 overflow-y-auto scrollbar-minimal px-5 py-4 space-y-4">
              {/* Quick Start */}
              <div className="bg-primary/5 border border-primary/15 rounded-xl p-3.5">
                <p className="text-[10px] font-semibold uppercase tracking-wider text-primary mb-1">Quick Start</p>
                <p className="text-[11px] text-foreground/85 leading-relaxed">
                  Connect via USB or Wireless QR Code, pick your device in the sidebar, and click <strong className="text-foreground">Start Mirror</strong> — or switch to <strong className="text-foreground">Virtual Webcam</strong> to stream into OBS and video calls.
                </p>
              </div>

              {/* Connection & Workflow */}
              <div className="space-y-2">
                <p className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground">Workflow</p>
                <div className="space-y-2">
                  {setupSteps.map((step) => (
                    <div
                      key={step.num}
                      className="flex items-start gap-3 p-3 rounded-xl bg-secondary/40 border border-border/60"
                    >
                      <span className="text-[11px] font-mono font-bold text-primary bg-primary/10 px-2 py-0.5 rounded-md shrink-0">
                        {step.num}
                      </span>
                      <div className="min-w-0">
                        <p className="text-[11px] font-semibold text-foreground">{step.title}</p>
                        <p className="text-[10px] text-muted-foreground leading-relaxed mt-0.5">{step.detail}</p>
                      </div>
                    </div>
                  ))}
                </div>
              </div>

              {/* Modes */}
              <div className="space-y-2">
                <p className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground">Modes</p>
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                  {modes.map((m) => (
                    <div key={m.title} className="p-3 rounded-xl bg-secondary/40 border border-border/60">
                      <p className="text-[11px] font-semibold text-foreground">{m.title}</p>
                      <p className="text-[10px] text-muted-foreground leading-relaxed mt-0.5">{m.desc}</p>
                    </div>
                  ))}
                </div>
              </div>

              {/* Keyboard Shortcuts */}
              <div className="bg-secondary/40 border border-border/60 rounded-xl p-3 space-y-2">
                <p className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground">Keyboard Shortcuts</p>
                <div className="grid grid-cols-2 gap-1.5">
                  {[
                    ["Ctrl + Shift + S", "Start mirror"],
                    ["Ctrl + Shift + X", "Stop all"],
                    ["Ctrl + Shift + R", "Refresh devices"],
                    ["Ctrl + /", "All shortcuts"],
                  ].map(([key, desc]) => (
                    <div key={key} className="flex items-center justify-between gap-2 text-[10px] bg-card/70 px-2 py-1 rounded-md border border-border/50">
                      <span className="text-muted-foreground truncate">{desc}</span>
                      <kbd className="text-[9px] font-mono text-foreground shrink-0">{key}</kbd>
                    </div>
                  ))}
                </div>
              </div>
            </div>

            {/* Footer */}
            <div className="px-5 py-3 border-t border-border shrink-0 flex items-center justify-between">
              <span className="text-[9px] text-muted-foreground">WindPulse V2.8.1</span>
              <button
                onClick={onClose}
                className="px-4 py-1.5 rounded-lg bg-primary text-primary-foreground text-[11px] font-medium hover:opacity-90 transition-opacity"
              >
                Got it
              </button>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};

export default HowToUseModal;
