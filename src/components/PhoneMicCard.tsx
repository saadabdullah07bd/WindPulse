import { useEffect } from "react";
import { Download, Mic, MicOff, RefreshCw } from "lucide-react";
import SettingsCard from "@/components/SettingsCard";
import CustomSelect from "@/components/CustomSelect";
import StudioSlider from "@/components/StudioSlider";
import { DEFAULT_PHONE_MIC_CONFIG } from "@/lib/vcamPrefs";
import type { AudioOutputDevice, PhoneMicConfig, PhoneMicStatus } from "@/types/windpulse";

const MIC_SOURCE_OPTIONS: Array<{ value: PhoneMicConfig["source_mode"]; label: string }> = [
  { value: "mic-unprocessed", label: "Unprocessed + AI Denoise" },
  { value: "mic", label: "Standard Phone Mic" },
  { value: "mic-voice-communication", label: "Voice Comm (Phone AEC)" },
  { value: "mic-camcorder", label: "Camcorder Mic" },
];

interface PhoneMicCardProps {
  hasDevice: boolean;
  linkMicWithWebcam: boolean;
  onToggleLinkMic: (enabled: boolean) => void;
  micConfig: PhoneMicConfig;
  micStatus?: PhoneMicStatus;
  audioOutputs: AudioOutputDevice[];
  micBusy: boolean;
  onRefreshAudioOutputs: () => void;
  onUpdateMicConfig: (patch: Partial<PhoneMicConfig>, immediate?: boolean) => void;
  onStartMic: () => void;
  onStopMic: () => void;
  onInstallVbCable: () => void;
}

export default function PhoneMicCard({
  hasDevice,
  linkMicWithWebcam,
  onToggleLinkMic,
  micConfig,
  micStatus,
  audioOutputs,
  micBusy,
  onRefreshAudioOutputs,
  onUpdateMicConfig,
  onStartMic,
  onStopMic,
  onInstallVbCable,
}: PhoneMicCardProps) {
  useEffect(() => {
    if (audioOutputs.length === 0) {
      onRefreshAudioOutputs();
    }
  }, [audioOutputs.length, onRefreshAudioOutputs]);

  const currentMicSrcLabel =
    MIC_SOURCE_OPTIONS.find((m) => m.value === micConfig.source_mode)?.label ??
    "Unprocessed + AI Denoise";

  const virtualCableAvailable =
    micStatus?.virtual_cable_detected || audioOutputs.some((o) => o.is_virtual_cable);

  const outputOptionLabels = [
    "Auto (Prefer Virtual Cable)",
    ...audioOutputs.map((o) => (o.is_virtual_cable ? `${o.name} [Virtual Mic]` : o.name)),
  ];

  const selectedOutputLabel = (() => {
    if (!micConfig.output_device_id) return "Auto (Prefer Virtual Cable)";
    const found = audioOutputs.find((o) => o.id === micConfig.output_device_id);
    if (!found) return "Auto (Prefer Virtual Cable)";
    return found.is_virtual_cable ? `${found.name} [Virtual Mic]` : found.name;
  })();

  return (
    <SettingsCard title="Phone Microphone & AI Noise Cancellation" icon={Mic} delay={0}>
      <div className="space-y-2.5">
        {/* Pull mic automatically with webcam + status badges */}
        <label className="flex items-center justify-between gap-2 cursor-pointer p-2 rounded-xl bg-secondary/40 border border-border/60">
          <div className="space-y-0.5">
            <div className="flex items-center gap-1.5 flex-wrap">
              <span className="text-[11px] font-semibold text-foreground">
                Use Phone Microphone with Virtual Webcam
              </span>
              {micStatus?.streaming && (
                <span className="px-1.5 py-0.5 rounded bg-success/15 text-success text-[9px] font-semibold">
                  Mic Live
                </span>
              )}
            </div>
            <p className="text-[9px] text-muted-foreground">
              Automatically pulls &amp; syncs your phone mic with RNNoise AI noise cancellation whenever Virtual Webcam runs
            </p>
          </div>
          <button
            type="button"
            role="switch"
            aria-label="Use Phone Microphone with Virtual Webcam"
            aria-checked={linkMicWithWebcam}
            onClick={() => onToggleLinkMic(!linkMicWithWebcam)}
            className={`relative w-9 h-5 rounded-full transition-colors duration-200 shrink-0 ${
              linkMicWithWebcam ? "bg-primary" : "bg-border"
            }`}
          >
            <span
              className={`block w-4 h-4 rounded-full bg-card shadow-sm transition-transform duration-200 ${
                linkMicWithWebcam ? "translate-x-[18px]" : "translate-x-[2px]"
              }`}
            />
          </button>
        </label>

        {/* Virtual Cable Info / One-Click Setup */}
        {!virtualCableAvailable ? (
          <div className="p-2.5 rounded-xl bg-warning/10 border border-warning/25 flex flex-wrap items-center justify-between gap-2 text-[10px]">
            <div className="min-w-0 flex-1 space-y-0.5">
              <p className="font-semibold text-foreground">
                Install Free Virtual Audio Cable to use as Microphone in Zoom / Meet / OBS
              </p>
              <p className="text-muted-foreground">
                Windows 11 requires a virtual audio cable driver for apps to select it as a mic input (or test live on Speakers right now).
              </p>
            </div>
            <button
              type="button"
              disabled={micBusy}
              onClick={onInstallVbCable}
              className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-lg bg-primary text-primary-foreground text-[10px] font-semibold hover:opacity-90 disabled:opacity-50 whitespace-nowrap"
            >
              <Download size={11} />
              Install VB-Cable
            </button>
          </div>
        ) : (
          <div className="px-2.5 py-1.5 rounded-lg bg-success/10 border border-success/20 text-[10px] text-success font-medium">
            Virtual Cable ready — select &quot;CABLE Output&quot; as Microphone in Zoom, Google Meet, Discord &amp; OBS.
          </div>
        )}

        {/* Standalone Start/Stop, Mute, Refresh */}
        <div className="flex flex-wrap items-center gap-2">
          {!micStatus?.running ? (
            <button
              type="button"
              disabled={micBusy || !hasDevice}
              onClick={onStartMic}
              className="btn-primary flex items-center gap-1.5 px-3 py-1.5 text-[11px] disabled:opacity-50"
            >
              <Mic size={12} />
              {micBusy ? "Starting Mic..." : "Start Phone Mic"}
            </button>
          ) : (
            <button
              type="button"
              disabled={micBusy}
              onClick={onStopMic}
              className="btn-outline flex items-center gap-1.5 px-3 py-1.5 text-[11px] border-destructive/30 text-destructive hover:bg-destructive/5"
            >
              <MicOff size={12} />
              Stop Phone Mic
            </button>
          )}

          <button
            type="button"
            onClick={() => onUpdateMicConfig({ muted: !micConfig.muted }, true)}
            className={`px-2.5 py-1.5 rounded-lg text-[10px] font-semibold border transition-colors ${
              micConfig.muted
                ? "bg-destructive/15 border-destructive/30 text-destructive"
                : "bg-secondary hover:bg-secondary/80 border-border text-foreground"
            }`}
          >
            {micConfig.muted ? "Muted" : "Mute"}
          </button>

          <button
            type="button"
            onClick={onRefreshAudioOutputs}
            className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-lg text-[10px] font-medium bg-secondary hover:bg-secondary/80 text-muted-foreground hover:text-foreground border border-border/60"
          >
            <RefreshCw size={10} />
            Refresh Outputs
          </button>
        </div>

        {micStatus?.last_error && (
          <p className="text-[10px] text-destructive break-words">{micStatus.last_error}</p>
        )}

        {/* Voice Level Meter */}
        <div className="space-y-1">
          <div className="flex items-center justify-between text-[10px]">
            <span className="text-muted-foreground font-medium">
              Live Input Level {micStatus?.output_device_name ? `→ ${micStatus.output_device_name}` : ""}
            </span>
            <span className={micStatus?.voice_detected ? "text-success font-semibold" : "text-muted-foreground"}>
              {micStatus?.voice_detected ? "Voice Active" : micStatus?.streaming ? "Quiet / Gated" : "Idle"}
            </span>
          </div>
          <div className="w-full h-1.5 rounded-md bg-secondary overflow-hidden border border-border/50">
            <div
              className={`h-full transition-all duration-75 ${
                micStatus?.voice_detected ? "bg-success" : "bg-primary/60"
              }`}
              style={{ width: `${Math.min(100, Math.round((micStatus?.peak_level ?? 0) * 100))}%` }}
            />
          </div>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
          <CustomSelect
            label="Phone Mic Mode"
            value={currentMicSrcLabel}
            onChange={(label) => {
              const match = MIC_SOURCE_OPTIONS.find((m) => m.label === label);
              if (match) onUpdateMicConfig({ source_mode: match.value }, true);
            }}
            options={MIC_SOURCE_OPTIONS.map((m) => m.label)}
          />

          <CustomSelect
            label="PC Audio Output Route"
            value={selectedOutputLabel}
            onChange={(label) => {
              if (label === "Auto (Prefer Virtual Cable)") {
                onUpdateMicConfig({ output_device_id: null }, true);
                return;
              }
              const clean = label.replace(/ \[Virtual Mic\]$/, "");
              const found = audioOutputs.find((o) => o.name === clean);
              onUpdateMicConfig({ output_device_id: found?.id ?? null }, true);
            }}
            options={outputOptionLabels}
          />
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
          <StudioSlider
            label="AI Noise Cancellation"
            value={micConfig.noise_suppression}
            min={0}
            max={1}
            step={0.05}
            defaultValue={DEFAULT_PHONE_MIC_CONFIG.noise_suppression}
            formatValue={(v) => `${Math.round(v * 100)}%`}
            onChange={(v) => onUpdateMicConfig({ noise_suppression: v })}
          />
          <StudioSlider
            label="Voice Gate"
            value={micConfig.noise_gate}
            min={0}
            max={1}
            step={0.05}
            defaultValue={DEFAULT_PHONE_MIC_CONFIG.noise_gate}
            formatValue={(v) => `${Math.round(v * 100)}%`}
            onChange={(v) => onUpdateMicConfig({ noise_gate: v })}
          />
          <StudioSlider
            label="Mic Gain"
            value={micConfig.gain}
            min={0.5}
            max={3}
            step={0.05}
            defaultValue={DEFAULT_PHONE_MIC_CONFIG.gain}
            formatValue={(v) => `${Math.round(v * 100)}%`}
            onChange={(v) => onUpdateMicConfig({ gain: v })}
          />
        </div>

        {/* Real-Time Audio-Video Lip Sync Lock */}
        <div className="p-2.5 rounded-xl bg-secondary/40 border border-border/60 space-y-2">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="space-y-0.5">
              <div className="flex items-center gap-1.5">
                <span className="text-[11px] font-medium text-foreground">
                  Auto Sync Audio to Video Delay
                </span>
                {micStatus?.streaming && (
                  <span
                    className={`px-1.5 py-0.5 rounded text-[9px] font-semibold ${
                      micStatus.pts_sync_locked
                        ? "bg-success/15 text-success"
                        : "bg-primary/12 text-primary"
                    }`}
                  >
                    {micStatus.pts_sync_locked ? "PTS Sync Locked" : "Adaptive Delay"}
                  </span>
                )}
              </div>
              <p className="text-[9px] text-muted-foreground">
                Holds phone audio automatically to match video decode + AI delay so voice never leads lip movement
                {micStatus?.streaming && typeof micStatus.measured_video_latency_ms === "number"
                  ? ` (Video: ${Math.round(micStatus.measured_video_latency_ms)} ms • Audio Total: ${micStatus.applied_audio_delay_ms ?? 0} ms)`
                  : ""}
              </p>
            </div>
            <button
              type="button"
              role="switch"
              aria-label="Auto Sync Audio to Video Delay"
              aria-checked={micConfig.auto_sync}
              onClick={() => onUpdateMicConfig({ auto_sync: !micConfig.auto_sync }, true)}
              className={`relative w-9 h-5 rounded-full transition-colors duration-200 ${
                micConfig.auto_sync ? "bg-primary" : "bg-border"
              }`}
            >
              <span
                className={`block w-4 h-4 rounded-full bg-card shadow-sm transition-transform duration-200 ${
                  micConfig.auto_sync ? "translate-x-[18px]" : "translate-x-[2px]"
                }`}
              />
            </button>
          </div>
          <StudioSlider
            label="Manual AV Sync Fine-Tune (ms)"
            value={micConfig.sync_offset_ms}
            min={-150}
            max={350}
            step={10}
            defaultValue={DEFAULT_PHONE_MIC_CONFIG.sync_offset_ms}
            formatValue={(v) => `${v >= 0 ? `+${v}` : v} ms`}
            onChange={(v) => onUpdateMicConfig({ sync_offset_ms: v })}
          />
        </div>
      </div>
    </SettingsCard>
  );
}
