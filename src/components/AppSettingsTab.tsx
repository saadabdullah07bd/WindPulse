import { motion } from "framer-motion";
import { Check, Download, Palette } from "lucide-react";
import GpuProfileCard from "@/components/GpuProfileCard";
import { THEMES, type ThemeName } from "@/hooks/useTheme";
import type { DownloadProgress, GpuProfileInfo, UpdateInfo } from "@/types/windpulse";

interface AppSettingsTabProps {
  gpuProfile: GpuProfileInfo | null;
  onApplyGpuOptimization: () => void;
  theme: ThemeName;
  setTheme: (theme: ThemeName) => void;
  isReady: boolean;
  isDownloading: boolean;
  isCheckingUpdates: boolean;
  checkError: string | null;
  updateInfo: UpdateInfo | null;
  updateProgress: DownloadProgress | null;
  checkForUpdates: () => void;
  applyUpdateAndRestart: () => void;
  openDownloadedInstaller: () => void;
  isElectron: boolean;
}

export default function AppSettingsTab({
  gpuProfile,
  onApplyGpuOptimization,
  theme,
  setTheme,
  isReady,
  isDownloading,
  isCheckingUpdates,
  checkError,
  updateInfo,
  updateProgress,
  checkForUpdates,
  applyUpdateAndRestart,
  openDownloadedInstaller,
  isElectron,
}: AppSettingsTabProps) {
  return (
    <div className="space-y-3">
      {/* GPU Acceleration Card */}
      <GpuProfileCard
        gpuProfile={gpuProfile}
        onApplyOptimization={onApplyGpuOptimization}
      />

      {/* Theme Section */}
      <div className="space-y-2">
        <div className="flex items-center gap-2">
          <Palette size={13} className="text-primary" />
          <span className="text-[11px] font-semibold text-foreground">Theme</span>
        </div>
        <div className="grid grid-cols-4 gap-1.5">
          {THEMES.map((t) => (
            <button
              key={t.id}
              onClick={() => setTheme(t.id)}
              className={`relative flex flex-col items-center gap-1 p-1.5 rounded-lg border transition-colors ${
                theme === t.id
                  ? "border-primary bg-primary/5 shadow-sm"
                  : "border-transparent hover:bg-secondary"
              }`}
            >
              <div className={`w-6 h-6 rounded-md ${t.preview} border border-border`}>
                {theme === t.id && (
                  <motion.div
                    className="w-full h-full flex items-center justify-center"
                    initial={{ scale: 0 }}
                    animate={{ scale: 1 }}
                    transition={{ type: "spring", stiffness: 500, damping: 25 }}
                  >
                    <Check size={10} className="text-primary" />
                  </motion.div>
                )}
              </div>
              <span className="text-[8px] font-medium text-muted-foreground">{t.label}</span>
            </button>
          ))}
        </div>
      </div>

      {/* Updates Section */}
      <div className="space-y-2 pt-2 border-t border-border">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 shrink-0">
            <Download size={12} className="text-primary" />
            <span className="text-[11px] font-semibold text-foreground whitespace-nowrap">Updates</span>
          </div>
          {isReady ? (
            <span className="inline-flex items-center gap-1 text-[9px] px-2 py-0.5 rounded-md bg-success/10 text-success font-medium border border-success/25 whitespace-nowrap shrink-0">
              Ready to install
            </span>
          ) : isDownloading ? (
            <span className="text-[9px] px-2 py-0.5 rounded-md bg-primary/10 text-primary font-medium whitespace-nowrap shrink-0">
              Downloading {updateProgress?.percentage ? `${updateProgress.percentage}%` : "..."}
            </span>
          ) : (
            <span className="text-[9px] text-muted-foreground whitespace-nowrap shrink-0">Automatic</span>
          )}
        </div>

        {isReady ? (
          <div className="p-2.5 rounded-xl bg-secondary/40 border border-border space-y-2">
            <div className="flex items-center gap-2">
              <Check size={12} className="text-success shrink-0" />
              <div className="min-w-0 flex-1">
                <p className="text-[10px] font-medium text-foreground truncate">
                  {updateInfo?.latest_version ? `${updateInfo.latest_version} ` : ""}Ready to install
                </p>
                <p className="text-[9px] text-muted-foreground truncate">
                  Restart to apply update silently
                </p>
              </div>
            </div>
            <div className="flex items-center gap-1.5">
              <button
                type="button"
                onClick={applyUpdateAndRestart}
                className="flex-1 py-1.5 px-3 rounded-lg bg-primary hover:opacity-90 text-primary-foreground text-[10px] font-medium flex items-center justify-center gap-1.5 whitespace-nowrap shadow-sm transition-all"
              >
                <Download size={11} />
                <span>Update Now</span>
              </button>
              <button
                type="button"
                onClick={openDownloadedInstaller}
                className="py-1.5 px-2.5 rounded-lg bg-secondary hover:bg-secondary/80 text-muted-foreground hover:text-foreground border border-border text-[10px] font-medium transition-colors whitespace-nowrap"
                title="Run Setup Wizard directly"
              >
                Manual
              </button>
            </div>
          </div>
        ) : isDownloading ? (
          <div className="p-2.5 rounded-xl bg-secondary/40 border border-border space-y-1.5">
            <div className="flex justify-between items-center text-[10px] gap-2">
              <span className="text-muted-foreground truncate">Downloading update...</span>
              <span className="font-semibold text-primary tabular-nums whitespace-nowrap shrink-0">
                {updateProgress?.percentage || 0}%
              </span>
            </div>
            <div className="w-full h-1 bg-border rounded-full overflow-hidden">
              <div
                className="h-full bg-primary transition-all duration-300"
                style={{ width: `${updateProgress?.percentage || 0}%` }}
              />
            </div>
          </div>
        ) : (
          <div className="flex items-center justify-between gap-2 p-2.5 rounded-xl bg-secondary/40 border border-border">
            <div className="min-w-0 space-y-0.5">
              <p className="text-[10px] font-medium text-foreground truncate">
                {updateInfo && !updateInfo.available ? "You're up to date" : "Auto-update enabled"}
              </p>
              <p className="text-[9px] text-muted-foreground truncate">
                {checkError ? "Check failed — try again" : "Checks in background"}
              </p>
            </div>
            <button
              type="button"
              disabled={isCheckingUpdates}
              onClick={checkForUpdates}
              className="px-2.5 py-1.5 rounded-lg bg-primary/10 hover:bg-primary/15 text-primary border border-primary/20 text-[10px] font-medium transition-colors flex items-center gap-1 whitespace-nowrap shrink-0 disabled:opacity-50"
            >
              {isCheckingUpdates ? "Checking..." : "Check Now"}
            </button>
          </div>
        )}
      </div>

      {/* About */}
      <div className="space-y-1.5 pt-2 border-t border-border">
        <div className="flex items-center justify-between">
          <span className="text-[10px] text-muted-foreground">Version</span>
          <span className="text-[10px] font-semibold text-foreground">WindPulse V3.3.0</span>
        </div>
        <div className="flex items-center justify-between">
          <span className="text-[10px] text-muted-foreground">Platform</span>
          <span className="text-[10px] font-medium text-foreground">
            {isElectron ? "Windows (Version V3.3.0)" : "Web Preview"}
          </span>
        </div>
        <div className="pt-2 border-t border-border space-y-0.5">
          <p className="text-[9px] text-muted-foreground">Developed by Muhammad Saad Abdullah</p>
          <p className="text-[9px] text-muted-foreground">saadabdullah07bd@gmail.com</p>
          <p className="text-[9px] text-muted-foreground/60 mt-1">© 2026 WindPulse. All rights reserved.</p>
        </div>
      </div>
    </div>
  );
}
