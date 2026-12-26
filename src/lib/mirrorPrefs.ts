import type { PresetKey } from "@/components/MirrorSettingsSection";

const MIRROR_PREFS_KEY = "windpulse-mirror-prefs-v1";

export interface MirrorSavedPrefs {
  audioOnly: boolean;
  enableMirror: boolean;
  enableCamera: boolean;
  tabletMode: boolean;
  incognito: boolean;
  audioRoute: "pc" | "both" | "phone";
  encoder: string;
  bitrate: number;
  hwdec: string;
  camSource: string;
  camRes: string;
  camFps: string;
  noCamAudio: boolean;
  camOrientation: string;
  keepAwake: boolean;
  screenOff: boolean;
  hidKeyboard: boolean;
  hidMouse: boolean;
  hidGamepad: boolean;
  alwaysOnTop: boolean;
  borderless: boolean;
  audioBuffer: number;
  camTorch: boolean;
  camZoom: number;
  camHighSpeed: boolean;
  tabletRes: string;
  tabletDpi: string;
  activePreset: PresetKey;
  gpuAutoTuned: boolean;
  mirrorEngine: "scrcpy" | "native";
  mirrorMaxSize: string;
  mirrorMaxFps: string;
  lowLatencyCodec: boolean;
  noMouseHover: boolean;
  printFps: boolean;
}

export const DEFAULT_MIRROR_PREFS: MirrorSavedPrefs = {
  audioOnly: false,
  enableMirror: true,
  enableCamera: false,
  tabletMode: false,
  incognito: false,
  audioRoute: "pc",
  encoder: "H.264 (AVC)",
  bitrate: 12,
  hwdec: "Auto (Hardware)",
  camSource: "back",
  camRes: "1920x1080",
  camFps: "30",
  noCamAudio: false,
  camOrientation: "Normal",
  keepAwake: false,
  screenOff: false,
  hidKeyboard: false,
  hidMouse: false,
  hidGamepad: false,
  alwaysOnTop: false,
  borderless: false,
  audioBuffer: 50,
  camTorch: false,
  camZoom: 1,
  camHighSpeed: false,
  tabletRes: "1920x1080",
  tabletDpi: "240 DPI",
  activePreset: "balanced",
  gpuAutoTuned: false,
  mirrorEngine: "scrcpy",
  mirrorMaxSize: "Native",
  mirrorMaxFps: "Auto",
  lowLatencyCodec: true,
  noMouseHover: false,
  printFps: false,
};

export function loadSavedMirrorPrefs(): MirrorSavedPrefs {
  try {
    if (typeof localStorage === "undefined") return { ...DEFAULT_MIRROR_PREFS };
    const raw = localStorage.getItem(MIRROR_PREFS_KEY);
    if (!raw) return { ...DEFAULT_MIRROR_PREFS };
    const parsed = JSON.parse(raw) as Partial<MirrorSavedPrefs>;
    return {
      ...DEFAULT_MIRROR_PREFS,
      ...parsed,
      bitrate: typeof parsed.bitrate === "number" ? Math.min(60, Math.max(2, parsed.bitrate)) : DEFAULT_MIRROR_PREFS.bitrate,
      audioBuffer: typeof parsed.audioBuffer === "number" ? Math.min(150, Math.max(20, parsed.audioBuffer)) : DEFAULT_MIRROR_PREFS.audioBuffer,
      camZoom: typeof parsed.camZoom === "number" ? Math.min(8, Math.max(1, parsed.camZoom)) : DEFAULT_MIRROR_PREFS.camZoom,
      audioRoute: parsed.audioRoute === "both" || parsed.audioRoute === "phone" ? parsed.audioRoute : "pc",
      mirrorEngine: parsed.mirrorEngine === "native" ? "native" : "scrcpy",
    };
  } catch {
    return { ...DEFAULT_MIRROR_PREFS };
  }
}

export function saveMirrorPrefs(prefs: MirrorSavedPrefs): void {
  try {
    if (typeof localStorage === "undefined") return;
    localStorage.setItem(MIRROR_PREFS_KEY, JSON.stringify(prefs));
  } catch {
    // Ignore storage quota / security errors
  }
}
