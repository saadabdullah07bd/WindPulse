import {
  Camera,
  EyeOff,
  Monitor,
  Smartphone,
  Tablet,
  Volume2,
  Wifi,
  Gamepad2,
  Zap,
} from "lucide-react";
import CustomSelect from "@/components/CustomSelect";
import SettingsCard from "@/components/SettingsCard";
import { memo } from "react";
import { motion } from "framer-motion";

export type PresetKey = "balanced" | "gaming" | "low_wifi" | "webcam" | "tablet" | "custom";

interface PresetItem {
  id: PresetKey;
  label: string;
  icon: typeof Monitor;
  desc: string;
}

const PRESETS: PresetItem[] = [
  { id: "balanced", label: "Balanced", icon: Monitor, desc: "1080p • 12M • Auto HW" },
  { id: "gaming", label: "Pro Gaming", icon: Gamepad2, desc: "H.265 • 24M • D3D11 • HID" },
  { id: "low_wifi", label: "Wi-Fi Saver", icon: Wifi, desc: "H.264 • 6M • Smooth Buffer" },
  { id: "webcam", label: "Webcam HD", icon: Camera, desc: "1080p 30FPS • H.264 • Mute" },
  { id: "tablet", label: "Virtual Tab", icon: Tablet, desc: "Secondary Desktop Screen" },
];

const Toggle = ({
  checked,
  onChange,
  label,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label: string;
}) => (
  <label className="flex items-center justify-between cursor-pointer group py-1">
    <span className="text-[12px] text-muted-foreground group-hover:text-foreground transition-colors">
      {label}
    </span>
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      onClick={() => onChange(!checked)}
      className={`relative w-9 h-5 rounded-full transition-colors duration-200 ${
        checked ? "bg-primary" : "bg-border"
      }`}
    >
      <motion.div
        className="absolute top-[2px] w-4 h-4 rounded-full bg-card shadow-sm"
        animate={{ x: checked ? 18 : 2 }}
        transition={{ type: "spring", stiffness: 500, damping: 35 }}
      />
    </button>
  </label>
);

export interface MirrorSettingsSectionProps {
  activePreset: PresetKey;
  applyPreset: (p: PresetKey) => void;
  incognito: boolean;
  toggleIncognito: () => void;
  setIncognito: (v: boolean) => void;
  audioOnly: boolean;
  enableMirror: boolean;
  audioRoute: "pc" | "both" | "phone";
  setAudioRoute: (v: "pc" | "both" | "phone") => void;
  encoder: string;
  setEncoder: (v: string) => void;
  hwdec: string;
  setHwdec: (v: string) => void;
  alwaysOnTop: boolean;
  setAlwaysOnTop: (v: boolean) => void;
  borderless: boolean;
  setBorderless: (v: boolean) => void;
  bitrate: number;
  setBitrate: (v: number) => void;
  audioBuffer: number;
  setAudioBuffer: (v: number) => void;
  mirrorEngine?: "scrcpy" | "native";
  setMirrorEngine?: (v: "scrcpy" | "native") => void;
  mirrorMaxSize?: string;
  setMirrorMaxSize?: (v: string) => void;
  mirrorMaxFps?: string;
  setMirrorMaxFps?: (v: string) => void;
  lowLatencyCodec?: boolean;
  setLowLatencyCodec?: (v: boolean) => void;
  noMouseHover?: boolean;
  setNoMouseHover?: (v: boolean) => void;
  printFps?: boolean;
  setPrintFps?: (v: boolean) => void;
  enableCamera: boolean;
  noCamAudio: boolean;
  setNoCamAudio: (v: boolean) => void;
  camTorch: boolean;
  setCamTorch: (v: boolean) => void;
  camHighSpeed: boolean;
  setCamHighSpeed: (v: boolean) => void;
  camSource: string;
  setCamSource: (v: string) => void;
  camRes: string;
  setCamRes: (v: string) => void;
  camFps: string;
  setCamFps: (v: string) => void;
  camOrientation: string;
  setCamOrientation: (v: string) => void;
  camZoom: number;
  setCamZoom: (v: number) => void;
  keepAwake: boolean;
  setKeepAwake: (v: boolean) => void;
  screenOff: boolean;
  setScreenOff: (v: boolean) => void;
  hidKeyboard: boolean;
  setHidKeyboard: (v: boolean) => void;
  hidMouse: boolean;
  setHidMouse: (v: boolean) => void;
  hidGamepad: boolean;
  setHidGamepad: (v: boolean) => void;
  tabletMode: boolean;
  tabletRes: string;
  setTabletRes: (v: string) => void;
  tabletDpi: string;
  setTabletDpi: (v: string) => void;
  handleModeSwitch: (mode: "mirror" | "audioOnly" | "camera" | "tablet" | "none") => void;
}

function MirrorSettingsSection(props: MirrorSettingsSectionProps) {
  const {
    activePreset,
    applyPreset,
    incognito,
    toggleIncognito,
    setIncognito,
    audioOnly,
    enableMirror,
    audioRoute,
    setAudioRoute,
    encoder,
    setEncoder,
    hwdec,
    setHwdec,
    alwaysOnTop,
    setAlwaysOnTop,
    borderless,
    setBorderless,
    bitrate,
    setBitrate,
    audioBuffer,
    setAudioBuffer,
    mirrorEngine = "scrcpy",
    setMirrorEngine,
    mirrorMaxSize = "Native",
    setMirrorMaxSize,
    mirrorMaxFps = "Auto",
    setMirrorMaxFps,
    lowLatencyCodec = true,
    setLowLatencyCodec,
    noMouseHover = false,
    setNoMouseHover,
    printFps = false,
    setPrintFps,
    enableCamera,
    noCamAudio,
    setNoCamAudio,
    camTorch,
    setCamTorch,
    camHighSpeed,
    setCamHighSpeed,
    camSource,
    setCamSource,
    camRes,
    setCamRes,
    camFps,
    setCamFps,
    camOrientation,
    setCamOrientation,
    camZoom,
    setCamZoom,
    keepAwake,
    setKeepAwake,
    screenOff,
    setScreenOff,
    hidKeyboard,
    setHidKeyboard,
    hidMouse,
    setHidMouse,
    hidGamepad,
    setHidGamepad,
    tabletMode,
    tabletRes,
    setTabletRes,
    tabletDpi,
    setTabletDpi,
    handleModeSwitch,
  } = props;

  return (
    <>
      {/* Quick Presets Bar */}
      <div className="p-2.5 rounded-xl bg-card border border-border space-y-1.5">
        <div className="flex items-center justify-between gap-2">
          <span className="text-[11px] font-semibold text-foreground flex items-center gap-1.5">
            <Zap size={12} className="text-primary" /> Quick Presets
          </span>
          <button
            type="button"
            role="switch"
            aria-checked={incognito}
            onClick={toggleIncognito}
            title="View phone screen only — disables audio, HID keyboard/mouse/gamepad, prevent sleep & screen-off"
            className={`inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg text-[10px] font-semibold border transition-all ${
              incognito
                ? "bg-primary text-primary-foreground border-primary shadow-sm"
                : "bg-secondary/60 text-muted-foreground hover:text-foreground border-border/60 hover:bg-secondary"
            }`}
          >
            <EyeOff size={11} />
            <span>Incognito</span>
          </button>
        </div>
        {incognito && (
          <p className="text-[10px] text-primary bg-primary/8 border border-primary/15 rounded-lg px-2.5 py-1">
            Incognito active — view-only screen mirror (audio, HID &amp; wake controls disabled)
          </p>
        )}
        <div className="grid grid-cols-2 sm:grid-cols-5 gap-1.5">
          {PRESETS.map((p) => {
            const Icon = p.icon;
            const isActive = activePreset === p.id;
            return (
              <button
                key={p.id}
                type="button"
                onClick={() => applyPreset(p.id)}
                className={`flex flex-col items-start p-2 rounded-lg border text-left transition-all ${
                  isActive
                    ? "bg-primary/10 border-primary text-foreground shadow-sm"
                    : "bg-secondary/40 border-transparent hover:bg-secondary text-muted-foreground hover:text-foreground"
                }`}
              >
                <div className="flex items-center gap-1.5 mb-1">
                  <Icon size={12} className={isActive ? "text-primary" : "text-muted-foreground"} />
                  <span className="text-[10px] font-semibold truncate">{p.label}</span>
                </div>
                <span className="text-[8px] leading-tight text-muted-foreground line-clamp-1">
                  {p.desc}
                </span>
              </button>
            );
          })}
        </div>
      </div>

      <SettingsCard title="Audio Only" icon={Volume2} delay={0}>
        <Toggle
          checked={audioOnly}
          onChange={(checked) => handleModeSwitch(checked ? "audioOnly" : "mirror")}
          label="Audio stream only"
        />
        <p className="text-[10px] text-muted-foreground/60">Disables all visual interaction</p>
      </SettingsCard>

      <SettingsCard title="Video" icon={Monitor} delay={0}>
        <Toggle
          checked={enableMirror}
          onChange={(checked) => handleModeSwitch(checked ? "mirror" : "none")}
          label="Screen mirroring"
        />
        {setMirrorEngine && (
          <div className="space-y-1.5 py-0.5">
            <div className="flex items-center justify-between gap-2">
              <span className="text-[11px] font-medium text-muted-foreground">Mirror Engine</span>
              <span className="text-[9px] text-muted-foreground">
                {mirrorEngine === "native" ? "In-App WebGL2 + MFT D3D11" : "External SDL3 + D3D11VA"}
              </span>
            </div>
            <div className="grid grid-cols-2 gap-1 bg-secondary/60 p-1 rounded-xl border border-border/60">
              {(
                [
                  { id: "scrcpy", label: "scrcpy Window (DX11)", title: "Interactive mirror window with mouse/keyboard/HID control" },
                  { id: "native", label: "Native D3D11 (In-App)", title: "Zero-spawn Rust Media Foundation D3D11 decoder + WebGL2 stage inside WindPulse" },
                ] as const
              ).map((eng) => {
                const active = mirrorEngine === eng.id;
                return (
                  <button
                    key={eng.id}
                    type="button"
                    title={eng.title}
                    onClick={() => setMirrorEngine(eng.id)}
                    className={`py-1.5 px-2 rounded-lg text-[10px] font-semibold transition-all whitespace-nowrap ${
                      active
                        ? "bg-card text-primary shadow-sm border border-primary/25"
                        : "text-muted-foreground hover:text-foreground"
                    }`}
                  >
                    {eng.label}
                  </button>
                );
              })}
            </div>
          </div>
        )}
        <div className="space-y-1.5 py-0.5">
          <div className="flex items-center justify-between gap-2">
            <span className="text-[11px] font-medium text-muted-foreground">Audio Output</span>
            {incognito && (
              <span className="text-[9px] text-amber-500 font-medium">
                Incognito: No PC Audio or Both
              </span>
            )}
          </div>
          <div className="grid grid-cols-3 gap-1 bg-secondary/60 p-1 rounded-xl border border-border/60">
            {(
              [
                { id: "pc", label: "PC Only", title: "Play audio on PC (mute phone)" },
                { id: "both", label: "Phone + PC", title: "Duplicate audio to both Phone & PC (Android 13+)" },
                { id: "phone", label: "Phone Only", title: "Mute PC audio (keep audio on phone)" },
              ] as const
            ).map((opt) => {
              const disabledInIncog = incognito && opt.id === "pc";
              const active = audioRoute === opt.id;
              return (
                <button
                  key={opt.id}
                  type="button"
                  disabled={disabledInIncog}
                  title={opt.title}
                  onClick={() => {
                    setAudioRoute(opt.id);
                    if (opt.id === "pc") setIncognito(false);
                  }}
                  className={`py-1.5 px-2 rounded-lg text-[10px] font-semibold transition-all whitespace-nowrap ${
                    active
                      ? "bg-card text-primary shadow-sm border border-primary/25"
                      : "text-muted-foreground hover:text-foreground"
                  } ${disabledInIncog ? "opacity-35 cursor-not-allowed" : ""}`}
                >
                  {opt.label}
                </button>
              );
            })}
          </div>
        </div>
        <div className="grid grid-cols-2 gap-2">
          <CustomSelect
            value={encoder}
            onChange={setEncoder}
            options={["H.264 (AVC)", "H.265 (HEVC)", "AV1"]}
            label="Encoder"
          />
          <CustomSelect
            value={hwdec}
            onChange={setHwdec}
            options={["Auto (Hardware)", "D3D11VA (Direct3D 11)", "Software (CPU)"]}
            label="Hardware Dec (GPU)"
          />
          {setMirrorMaxSize && (
            <CustomSelect
              value={mirrorMaxSize}
              onChange={setMirrorMaxSize}
              options={["Native", "1920", "1600", "1280", "1024"]}
              label="Max Resolution"
            />
          )}
          {setMirrorMaxFps && (
            <CustomSelect
              value={mirrorMaxFps}
              onChange={setMirrorMaxFps}
              options={["Auto", "60", "90", "120"]}
              label="Max FPS"
            />
          )}
        </div>
        {setLowLatencyCodec && (
          <div className="grid grid-cols-2 gap-2 pt-0.5">
            <Toggle
              checked={lowLatencyCodec}
              onChange={setLowLatencyCodec}
              label="Low-latency encoder"
            />
            {setPrintFps ? (
              <Toggle checked={printFps} onChange={setPrintFps} label="Live FPS log" />
            ) : (
              <div />
            )}
          </div>
        )}
        <div className="grid grid-cols-2 gap-2 pt-0.5">
          <Toggle checked={alwaysOnTop} onChange={setAlwaysOnTop} label="Always on top" />
          <Toggle checked={borderless} onChange={setBorderless} label="Borderless window" />
        </div>
        <div className="space-y-1.5 pt-1">
          <div className="flex justify-between items-center">
            <span className="text-[10px] font-medium text-muted-foreground">Bitrate</span>
            <span className="text-[11px] font-semibold text-foreground tabular-nums">
              {bitrate} Mbps
            </span>
          </div>
          <input
            type="range"
            min={2}
            max={60}
            value={bitrate}
            onChange={(e) => setBitrate(+e.target.value)}
            className="w-full h-1 bg-border rounded-full appearance-none cursor-pointer [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:w-3 [&::-webkit-slider-thumb]:h-3 [&::-webkit-slider-thumb]:rounded-full [&::-webkit-slider-thumb]:bg-primary [&::-webkit-slider-thumb]:shadow-sm [&::-webkit-slider-thumb]:transition-transform [&::-webkit-slider-thumb]:hover:scale-110"
          />
        </div>
        <div className="space-y-1.5 pt-1">
          <div className="flex justify-between items-center">
            <span className="text-[10px] font-medium text-muted-foreground">
              Audio Buffer (Low Latency)
            </span>
            <span className="text-[11px] font-semibold text-foreground tabular-nums">
              {audioBuffer} ms
            </span>
          </div>
          <input
            type="range"
            min={20}
            max={150}
            step={5}
            value={audioBuffer}
            onChange={(e) => setAudioBuffer(+e.target.value)}
            className="w-full h-1 bg-border rounded-full appearance-none cursor-pointer [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:w-3 [&::-webkit-slider-thumb]:h-3 [&::-webkit-slider-thumb]:rounded-full [&::-webkit-slider-thumb]:bg-primary [&::-webkit-slider-thumb]:shadow-sm [&::-webkit-slider-thumb]:transition-transform [&::-webkit-slider-thumb]:hover:scale-110"
          />
        </div>
      </SettingsCard>

      <SettingsCard title="Camera" icon={Camera} delay={0}>
        <Toggle
          checked={enableCamera}
          onChange={(checked) => handleModeSwitch(checked ? "camera" : "mirror")}
          label="Camera mirroring"
        />
        <Toggle checked={noCamAudio} onChange={setNoCamAudio} label="Mute camera mic" />
        <div className="grid grid-cols-2 gap-2">
          <Toggle checked={camTorch} onChange={setCamTorch} label="Flashlight / Torch" />
          <Toggle checked={camHighSpeed} onChange={setCamHighSpeed} label="High-speed (60fps+)" />
        </div>
        <div className="grid grid-cols-1 sm:grid-cols-[minmax(0,0.9fr)_minmax(0,1.4fr)_minmax(0,0.75fr)] gap-2">
          <CustomSelect
            value={camSource ? camSource.charAt(0).toUpperCase() + camSource.slice(1) : "Back"}
            onChange={(val) => setCamSource(val.toLowerCase())}
            options={["Back", "Front", "External"]}
            label="Source"
          />
          <CustomSelect
            value={camRes}
            onChange={setCamRes}
            options={["3840x2160", "2560x1440", "1920x1080", "1600x900", "1280x720", "960x540", "640x480"]}
            label="Resolution"
          />
          <CustomSelect
            value={camFps}
            onChange={setCamFps}
            options={["15", "24", "30", "60", "120"]}
            label="FPS"
          />
        </div>
        <CustomSelect
          value={camOrientation}
          onChange={setCamOrientation}
          options={["Normal", "90° CW", "180°", "270° CW", "Flip"]}
          label="Orientation"
        />
        <div className="space-y-1.5 pt-1">
          <div className="flex justify-between items-center">
            <span className="text-[10px] font-medium text-muted-foreground">Camera Zoom</span>
            <span className="text-[11px] font-semibold text-foreground tabular-nums">
              {camZoom}x
            </span>
          </div>
          <input
            type="range"
            min={1}
            max={8}
            step={0.5}
            value={camZoom}
            onChange={(e) => setCamZoom(+e.target.value)}
            className="w-full h-1 bg-border rounded-full appearance-none cursor-pointer [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:w-3 [&::-webkit-slider-thumb]:h-3 [&::-webkit-slider-thumb]:rounded-full [&::-webkit-slider-thumb]:bg-primary [&::-webkit-slider-thumb]:shadow-sm [&::-webkit-slider-thumb]:transition-transform [&::-webkit-slider-thumb]:hover:scale-110"
          />
        </div>
      </SettingsCard>

      <SettingsCard title="Device Control" icon={Smartphone} delay={0}>
        <Toggle
          checked={keepAwake}
          onChange={(v) => {
            setKeepAwake(v);
            if (v) {
              setScreenOff(false);
              setIncognito(false);
            }
          }}
          label="Prevent sleep"
        />
        <Toggle
          checked={screenOff}
          onChange={(v) => {
            setScreenOff(v);
            if (v) {
              setKeepAwake(false);
              setIncognito(false);
            }
          }}
          label="Screen off while mirroring"
        />
        <div className="grid grid-cols-3 gap-2">
          <Toggle
            checked={hidKeyboard}
            onChange={(v) => {
              setHidKeyboard(v);
              if (v) setIncognito(false);
            }}
            label="HID Keyboard"
          />
          <Toggle
            checked={hidMouse}
            onChange={(v) => {
              setHidMouse(v);
              if (v) setIncognito(false);
            }}
            label="HID Mouse"
          />
          <Toggle
            checked={hidGamepad}
            onChange={(v) => {
              setHidGamepad(v);
              if (v) setIncognito(false);
            }}
            label="HID Gamepad"
          />
        </div>
        {setNoMouseHover && (
          <Toggle
            checked={noMouseHover}
            onChange={setNoMouseHover}
            label="Skip mouse hover events (2x faster HID)"
          />
        )}
      </SettingsCard>

      <SettingsCard title="Tablet Mode" icon={Tablet} delay={0}>
        <Toggle
          checked={tabletMode}
          onChange={(checked) => handleModeSwitch(checked ? "tablet" : "mirror")}
          label="Virtual display"
        />
        <div className="grid grid-cols-2 gap-2">
          <CustomSelect
            value={tabletRes}
            onChange={setTabletRes}
            options={["3840x2160", "2560x1440", "1920x1080"]}
            label="Resolution"
          />
          <CustomSelect
            value={tabletDpi}
            onChange={setTabletDpi}
            options={["140 DPI", "240 DPI", "360 DPI", "480 DPI"]}
            label="Density"
          />
        </div>
      </SettingsCard>
    </>
  );
}

export default memo(MirrorSettingsSection);
