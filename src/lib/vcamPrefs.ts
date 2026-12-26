import type { CreatorPipConfig, PhoneMicConfig, VideoEffectsConfig } from "@/types/windpulse";

const VCAM_PREFS_KEY = "windpulse_vcam_prefs_v1";
const CREATOR_PREFS_KEY = "windpulse_creator_prefs_v1";

export const DEFAULT_CREATOR_PIP: CreatorPipConfig = {
  shape: "circle",
  pos_x: 0.84,
  pos_y: 0.78,
  scale: 0.26,
  cam_zoom: 1.0,
  cam_rotation_deg: 0,
  cam_flip_h: true,
  border_width: 3.5,
  border_color: "#00B4D8",
  shadow_strength: 0.65,
  bg_color: "#0B0E14",
  screen_margin: 0.025,
  screen_radius: 18,
};

export interface CreatorSavedPrefs {
  stagePreset?: "landscape_1080" | "landscape_720" | "portrait_1080";
  screenMaxSize?: number;
  screenFps?: string;
  screenBitrateMbps?: number;
  screenOrientation?: string;
  audioRoute?: "pc" | "both" | "phone";
  hidControl?: boolean;
  cameraFacing?: "front" | "back" | "external";
  cameraId?: string;
  cameraRes?: string;
  cameraFps?: string;
  exposeToVcam?: boolean;
  applyCamStudioFx?: boolean;
  pip?: Partial<CreatorPipConfig>;
}

export function loadSavedCreatorPrefs(): CreatorSavedPrefs {
  try {
    if (typeof localStorage === "undefined") return {};
    const raw = localStorage.getItem(CREATOR_PREFS_KEY);
    if (!raw) return {};
    return JSON.parse(raw) as CreatorSavedPrefs;
  } catch {
    return {};
  }
}

export function saveCreatorPrefs(prefs: CreatorSavedPrefs) {
  try {
    if (typeof localStorage === "undefined") return;
    localStorage.setItem(CREATOR_PREFS_KEY, JSON.stringify(prefs));
  } catch {
    // Ignore storage errors
  }
}

export const DEFAULT_VIDEO_EFFECTS: VideoEffectsConfig = {
  enabled: false,
  preset: "off",
  exposure: 0,
  brightness: 0,
  contrast: 1,
  highlights: 0,
  shadows: 0,
  gamma: 1,
  temperature: 0,
  tint: 0,
  saturation: 1,
  vibrance: 0,
  sharpness: 0,
  skin_smooth: 0,
  vignette: 0,
  mirror_horizontal: false,
  zoom: 1,
  pan_x: 0,
  pan_y: 0,
  bg_blur_mode: "off",
  bg_blur_strength: 0.55,
  bg_preset: "office",
  bg_image_path: null,
  auto_frame: false,
  lut_preset: "none",
  lut_path: null,
  lut_intensity: 0.75,
  ring_light_intensity: 0,
  ring_light_warmth: 0.15,
  ring_light_size: 0.65,
};

export const DEFAULT_PHONE_MIC_CONFIG: PhoneMicConfig = {
  enabled: false,
  serial: "",
  source_mode: "mic-voice-communication",
  output_device_id: null,
  noise_suppression: 0.85,
  gain: 1.25,
  noise_gate: 0.25,
  muted: false,
  auto_sync: true,
  sync_offset_ms: 0,
};

export interface StudioLookPreset {
  id: string;
  label: string;
  patch: Partial<VideoEffectsConfig>;
}

export const STUDIO_LOOK_PRESETS: StudioLookPreset[] = [
  {
    id: "off",
    label: "Natural",
    patch: { ...DEFAULT_VIDEO_EFFECTS, enabled: false, preset: "off" },
  },
  {
    id: "studio_pro",
    label: "Studio Pro",
    patch: {
      ...DEFAULT_VIDEO_EFFECTS,
      enabled: true,
      preset: "studio_pro",
      exposure: 0.12,
      contrast: 1.1,
      highlights: -0.12,
      shadows: 0.18,
      temperature: 0.08,
      vibrance: 0.16,
      sharpness: 0.35,
      skin_smooth: 0.18,
      vignette: 0.16,
      ring_light_intensity: 0.22,
    },
  },
  {
    id: "portrait_bokeh",
    label: "DSLR Portrait",
    patch: {
      ...DEFAULT_VIDEO_EFFECTS,
      enabled: true,
      preset: "portrait_bokeh",
      exposure: 0.1,
      contrast: 1.08,
      highlights: -0.08,
      shadows: 0.14,
      temperature: 0.06,
      vibrance: 0.14,
      sharpness: 0.28,
      skin_smooth: 0.22,
      vignette: 0.22,
      bg_blur_mode: "blur",
      bg_blur_strength: 0.65,
    },
  },
  {
    id: "office_bg",
    label: "Modern Office",
    patch: {
      ...DEFAULT_VIDEO_EFFECTS,
      enabled: true,
      preset: "office_bg",
      exposure: 0.08,
      contrast: 1.08,
      shadows: 0.15,
      temperature: 0.05,
      vibrance: 0.12,
      sharpness: 0.25,
      bg_blur_mode: "image",
      bg_preset: "office",
      bg_blur_strength: 0.2,
    },
  },
  {
    id: "living_bg",
    label: "Living Room",
    patch: {
      ...DEFAULT_VIDEO_EFFECTS,
      enabled: true,
      preset: "living_bg",
      exposure: 0.1,
      contrast: 1.06,
      shadows: 0.16,
      temperature: 0.12,
      vibrance: 0.1,
      skin_smooth: 0.15,
      bg_blur_mode: "image",
      bg_preset: "living_room",
      bg_blur_strength: 0.2,
    },
  },
  {
    id: "studio_bg",
    label: "Creator Loft",
    patch: {
      ...DEFAULT_VIDEO_EFFECTS,
      enabled: true,
      preset: "studio_bg",
      exposure: 0.06,
      contrast: 1.14,
      highlights: -0.1,
      shadows: 0.12,
      vibrance: 0.18,
      sharpness: 0.35,
      vignette: 0.2,
      bg_blur_mode: "image",
      bg_preset: "studio",
      bg_blur_strength: 0.15,
      lut_preset: "teal_orange",
      lut_intensity: 0.45,
    },
  },
  {
    id: "warm_golden",
    label: "Warm Golden",
    patch: {
      ...DEFAULT_VIDEO_EFFECTS,
      enabled: true,
      preset: "warm_golden",
      exposure: 0.14,
      contrast: 1.06,
      shadows: 0.22,
      temperature: 0.24,
      tint: 0.04,
      vibrance: 0.18,
      skin_smooth: 0.25,
      vignette: 0.15,
      lut_preset: "kodak_warm",
      lut_intensity: 0.65,
    },
  },
  {
    id: "crisp_meeting",
    label: "Crisp Meeting",
    patch: {
      ...DEFAULT_VIDEO_EFFECTS,
      enabled: true,
      preset: "crisp_meeting",
      exposure: 0.08,
      contrast: 1.14,
      highlights: -0.15,
      shadows: 0.2,
      temperature: -0.04,
      sharpness: 0.45,
      lut_preset: "fuji_crisp",
      lut_intensity: 0.45,
    },
  },
  {
    id: "low_light",
    label: "Low Light",
    patch: {
      ...DEFAULT_VIDEO_EFFECTS,
      enabled: true,
      preset: "low_light",
      exposure: 0.45,
      brightness: 0.04,
      contrast: 1.06,
      highlights: -0.18,
      shadows: 0.38,
      gamma: 1.12,
      skin_smooth: 0.32,
      sharpness: 0.2,
      ring_light_intensity: 0.45,
      ring_light_warmth: 0.2,
    },
  },
  {
    id: "spotlight",
    label: "Spotlight",
    patch: {
      ...DEFAULT_VIDEO_EFFECTS,
      enabled: true,
      preset: "spotlight",
      exposure: 0.08,
      contrast: 1.14,
      highlights: -0.1,
      shadows: 0.12,
      sharpness: 0.3,
      bg_blur_mode: "spotlight",
      bg_blur_strength: 0.62,
    },
  },
  {
    id: "cinema",
    label: "Cinema",
    patch: {
      ...DEFAULT_VIDEO_EFFECTS,
      enabled: true,
      preset: "cinema",
      exposure: -0.05,
      contrast: 1.22,
      highlights: -0.2,
      shadows: -0.08,
      temperature: 0.14,
      vibrance: 0.18,
      sharpness: 0.24,
      vignette: 0.34,
      bg_blur_mode: "blur",
      bg_blur_strength: 0.38,
      lut_preset: "matte_film",
      lut_intensity: 0.65,
    },
  },
  {
    id: "bw_noir",
    label: "B&W Noir",
    patch: {
      ...DEFAULT_VIDEO_EFFECTS,
      enabled: true,
      preset: "bw_noir",
      exposure: 0.05,
      contrast: 1.3,
      highlights: -0.12,
      shadows: -0.1,
      saturation: 0,
      sharpness: 0.35,
      vignette: 0.4,
    },
  },
];

export interface VcamSavedPrefs {
  prefsVersion?: number;
  facing?: "back" | "front" | "external";
  cameraId?: string;
  resolution?: string;
  fps?: string;
  orientation?: string;
  bitrateMbps?: number;
  backgroundMode?: boolean;
  linkMicWithWebcam?: boolean;
  previewGrid?: boolean;
  effects?: Partial<VideoEffectsConfig>;
  mic?: Partial<PhoneMicConfig>;
}

export function loadSavedVcamPrefs(): VcamSavedPrefs {
  try {
    if (typeof localStorage === "undefined") return {};
    const raw = localStorage.getItem(VCAM_PREFS_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as VcamSavedPrefs;
    if ((parsed.prefsVersion ?? 1) < 2) {
      parsed.backgroundMode = false;
      parsed.prefsVersion = 2;
    }
    return parsed;
  } catch {
    return {};
  }
}

export function saveVcamPrefs(prefs: VcamSavedPrefs) {
  try {
    if (typeof localStorage === "undefined") return;
    localStorage.setItem(VCAM_PREFS_KEY, JSON.stringify({ ...prefs, prefsVersion: 3 }));
  } catch {
    // Ignore storage errors
  }
}

export function sortResolutionsDesc(sizes: string[]): string[] {
  const unique = Array.from(new Set(sizes)).filter((s) => /^\d+x\d+$/.test(s));
  return unique.sort((a, b) => {
    const [aw, ah] = a.split("x").map(Number);
    const [bw, bh] = b.split("x").map(Number);
    const areaDiff = bw * bh - aw * ah;
    if (areaDiff !== 0) return areaDiff;
    return bw - aw;
  });
}

export function formatAspectRatio(resolution: string): string {
  const [wStr, hStr] = resolution.split("x");
  const w = Number(wStr);
  const h = Number(hStr);
  if (!w || !h) return "";

  const ratio = w / h;
  const known: Array<[number, string]> = [
    [16 / 9, "16:9"],
    [4 / 3, "4:3"],
    [3 / 2, "3:2"],
    [1, "1:1"],
    [16 / 10, "16:10"],
    [21 / 9, "21:9"],
    [19.5 / 9, "19.5:9"],
    [20 / 9, "20:9"],
    [18 / 9, "18:9"],
    [11 / 9, "11:9"],
    [9 / 16, "9:16"],
  ];
  for (const [val, label] of known) {
    if (Math.abs(ratio - val) < 0.03) return label;
  }

  const gcd = (a: number, b: number): number => (b === 0 ? a : gcd(b, a % b));
  const d = gcd(w, h);
  const rw = w / d;
  const rh = h / d;
  if (rw <= 32 && rh <= 32) return `${rw}:${rh}`;
  return `${ratio.toFixed(2)}:1`;
}
