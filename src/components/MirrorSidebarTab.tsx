import { AnimatePresence, motion } from "framer-motion";
import { ArrowRightLeft, Play, Plus, QrCode, Search, Square, Trash2, Wifi } from "lucide-react";
import CustomSelect from "@/components/CustomSelect";
import StatusBadge from "@/components/StatusBadge";
import ConsoleLog from "@/components/ConsoleLog";
import { renderDeviceOptionSuffix } from "@/components/DeviceOptionBadges";
import type { ConnectionStatus, LogEntry } from "@/hooks/useWindPulse";
import type { DeviceHistoryEntry, SavedDevice } from "@/lib/savedDevices";
import type { DeviceInfo } from "@/types/windpulse";

interface MirrorSidebarTabProps {
  devices: DeviceInfo[];
  selectedDevice: string;
  setSelectedDevice: (serial: string) => void;
  deviceOptions: string[];
  historyByOption: Map<string, DeviceHistoryEntry>;
  disconnectedCount: number;
  connectionType: string;
  refreshDevices: (force?: boolean) => void;
  handleSelectHistoryDevice: (entry: DeviceHistoryEntry) => void;
  setHowToUseOpen: (open: boolean) => void;
  setQrModalOpen: (open: boolean) => void;
  handleSwitchToWireless: (serial: string) => void;
  pairingOpen: boolean;
  setPairingOpen: (open: boolean) => void;
  pairingCode: string;
  setPairingCode: (val: string) => void;
  pairingAddress: string;
  setPairingAddress: (val: string) => void;
  handlePair: () => void;
  savedDevices: SavedDevice[];
  handleConnectIp: (ip: string) => void;
  handleRemoveSaved: (ip: string) => void;
  status: ConnectionStatus;
  sessionsCount: number;
  logs: LogEntry[];
  mainSection: "mirror" | "virtual_webcam" | "creator_studio";
  handleStart: () => void;
  stopAll: () => void;
}

export default function MirrorSidebarTab({
  devices,
  selectedDevice,
  setSelectedDevice,
  deviceOptions,
  historyByOption,
  disconnectedCount,
  connectionType,
  refreshDevices,
  handleSelectHistoryDevice,
  setHowToUseOpen,
  setQrModalOpen,
  handleSwitchToWireless,
  pairingOpen,
  setPairingOpen,
  pairingCode,
  setPairingCode,
  pairingAddress,
  setPairingAddress,
  handlePair,
  savedDevices,
  handleConnectIp,
  handleRemoveSaved,
  status,
  sessionsCount,
  logs,
  mainSection,
  handleStart,
  stopAll,
}: MirrorSidebarTabProps) {
  return (
    <div className="flex flex-col h-full gap-3">
      {/* Device selector */}
      <div className="space-y-1.5">
        <div className="flex items-center justify-between">
          <label className="text-[10px] font-medium text-muted-foreground">Device</label>
          <button
            type="button"
            onClick={() => refreshDevices(true)}
            className="text-[10px] text-primary hover:text-primary/80 flex items-center gap-1 transition-colors font-medium px-1.5 py-0.5 rounded hover:bg-primary/5"
            title="Scan & reconnect saved Wi-Fi devices"
          >
            <Search size={10} /> Scan
          </button>
        </div>
        <CustomSelect
          value={devices.find((d) => d.serial === selectedDevice)?.name || ""}
          onChange={(name) => {
            const hist = historyByOption.get(name);
            if (hist) {
              handleSelectHistoryDevice(hist);
              return;
            }
            const device = devices.find((d) => d.name === name);
            if (device) setSelectedDevice(device.serial);
          }}
          options={deviceOptions}
          placeholder={disconnectedCount > 0 ? `Device history (${disconnectedCount})` : "No active device"}
          renderLabel={(opt) => historyByOption.get(opt)?.name ?? opt}
          renderSuffix={(opt) => renderDeviceOptionSuffix(opt, devices, historyByOption)}
        />

        {devices.length === 0 && (
          <div className="p-2 rounded-lg bg-secondary/30 border border-border/60 text-center space-y-1">
            <p className="text-[10px] text-muted-foreground">No device detected</p>
            <div className="flex items-center justify-center gap-2 pt-0.5">
              <button
                type="button"
                onClick={() => setHowToUseOpen(true)}
                className="text-[9px] text-primary hover:underline font-medium"
              >
                USB Guide
              </button>
              <span className="text-[8px] text-muted-foreground/40">•</span>
              <button
                type="button"
                onClick={() => setQrModalOpen(true)}
                className="text-[9px] text-primary hover:underline font-medium"
              >
                Pair with QR
              </button>
            </div>
          </div>
        )}

        {/* USB -> Wireless switch button */}
        {connectionType === "USB" && selectedDevice && (
          <motion.button
            initial={{ opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: "auto" }}
            exit={{ opacity: 0, height: 0 }}
            onClick={() => handleSwitchToWireless(selectedDevice)}
            className="w-full flex items-center justify-center gap-2 py-1.5 rounded-lg text-[10px] font-medium text-primary border border-primary/20 hover:bg-primary/5 transition-colors"
          >
            <ArrowRightLeft size={12} />
            Switch to Wireless (TCP/IP)
          </motion.button>
        )}
      </div>

      {/* Wireless Pairing */}
      <div className="space-y-1.5">
        <button
          onClick={() => setPairingOpen(!pairingOpen)}
          className="flex items-center justify-between w-full group"
        >
          <span className="text-[10px] font-medium text-muted-foreground group-hover:text-foreground transition-colors">
            Wireless Pairing
          </span>
          <motion.div
            animate={{ rotate: pairingOpen ? 45 : 0 }}
            transition={{ duration: 0.2 }}
            className="w-5 h-5 rounded-md flex items-center justify-center bg-secondary/80 text-muted-foreground group-hover:bg-primary/10 group-hover:text-primary transition-colors"
          >
            <Plus size={12} />
          </motion.div>
        </button>

        <AnimatePresence>
          {pairingOpen && (
            <motion.div
              initial={{ height: 0, opacity: 0 }}
              animate={{ height: "auto", opacity: 1 }}
              exit={{ height: 0, opacity: 0 }}
              transition={{ duration: 0.2, ease: "easeInOut" }}
              className="overflow-hidden"
            >
              <div className="space-y-2 pt-1.5">
                <motion.button
                  onClick={() => setQrModalOpen(true)}
                  className="w-full flex items-center justify-center gap-1.5 py-1.5 rounded-lg text-[10px] font-medium text-foreground bg-secondary/80 hover:bg-secondary border border-border/40 transition-colors"
                  whileHover={{ scale: 1.01 }}
                  whileTap={{ scale: 0.98 }}
                >
                  <QrCode size={13} className="text-primary" />
                  <span>Pair with QR Code</span>
                </motion.button>

                <div className="space-y-1.5 pt-0.5">
                  <p className="text-[9px] text-muted-foreground/50">Or enter pairing details manually:</p>
                  <input
                    type="text"
                    value={pairingCode}
                    onChange={(e) => setPairingCode(e.target.value)}
                    placeholder="Pairing code (e.g. 482956)"
                    className="input-minimal font-mono text-[11px]"
                  />
                  <input
                    type="text"
                    value={pairingAddress}
                    onChange={(e) => setPairingAddress(e.target.value)}
                    placeholder="IP:Port (e.g. 192.168.1.5:37123)"
                    className="input-minimal font-mono text-[11px]"
                  />
                  <motion.button
                    onClick={handlePair}
                    className="w-full py-1.5 rounded-lg text-[10px] font-medium text-primary border border-primary/20 hover:bg-primary/5 transition-colors"
                    whileHover={{ scale: 1.01 }}
                    whileTap={{ scale: 0.98 }}
                  >
                    Pair Device
                  </motion.button>
                </div>
              </div>
            </motion.div>
          )}
        </AnimatePresence>
      </div>

      {/* Saved Wireless Devices (only show offline saved entries so active Wi-Fi phones aren't listed twice) */}
      {(() => {
        const offlineSaved = savedDevices.filter((d) => {
          const cleanSaved = d.name
            .replace(/\s+\((?:USB|Wi-Fi|Offline|Unauthorized|Unauth|preview)\)$/i, "")
            .trim()
            .toLowerCase();
          return !devices.some(
            (dev) =>
              dev.state === "device" &&
              (dev.serial === d.ip ||
                ((dev.serial.includes(":") || dev.serial.startsWith("adb-")) &&
                  cleanSaved !== "" &&
                  dev.name
                    .replace(/\s+\((?:USB|Wi-Fi(?:\s+[^)]+)?)\)$/i, "")
                    .trim()
                    .toLowerCase() === cleanSaved))
          );
        });
        if (offlineSaved.length === 0) return null;
        return (
          <div className="space-y-1.5">
            <label className="text-[10px] font-medium text-muted-foreground">Saved Devices</label>
            <div className="space-y-1">
              {offlineSaved.map((d) => (
                <div
                  key={d.ip}
                  className="flex items-center gap-2 px-2.5 py-1.5 rounded-lg bg-secondary/50 hover:bg-secondary transition-colors group"
                >
                  <Wifi size={11} className="text-primary shrink-0" />
                  <button
                    onClick={() => handleConnectIp(d.ip)}
                    className="flex-1 text-left text-[11px] text-foreground truncate"
                    title={`Click to reconnect ${d.ip}`}
                  >
                    <span className="font-medium">{d.name !== d.ip ? d.name : ""}</span>
                    <span className="font-mono text-muted-foreground ml-1">{d.ip}</span>
                  </button>
                  <button
                    onClick={() => handleRemoveSaved(d.ip)}
                    className="opacity-0 group-hover:opacity-100 p-0.5 rounded hover:bg-destructive/10 text-muted-foreground hover:text-destructive transition-opacity"
                  >
                    <Trash2 size={11} />
                  </button>
                </div>
              ))}
            </div>
          </div>
        );
      })()}

      {/* Activity Log + Start Button */}
      <div className="mt-auto space-y-1.5">
        <div className="flex items-center justify-between gap-2">
          <label className="text-[10px] font-medium text-muted-foreground">Activity Log</label>
          <StatusBadge status={status} count={sessionsCount} compact />
        </div>
        <ConsoleLog logs={logs} />
        {sessionsCount === 0 ? (
          <button
            onClick={handleStart}
            disabled={mainSection !== "mirror"}
            title={
              mainSection !== "mirror"
                ? "Switch to the Mirror tab to start screen mirroring"
                : "Start screen mirroring (Ctrl + Shift + S)"
            }
            className={`btn-primary flex items-center justify-center gap-2 py-2.5 text-[12px] w-full transition-opacity ${
              mainSection !== "mirror" ? "opacity-40 grayscale cursor-not-allowed pointer-events-none" : ""
            }`}
          >
            <Play size={14} /> Start Mirror
          </button>
        ) : (
          <button
            onClick={stopAll}
            className="btn-outline flex items-center justify-center gap-2 border-destructive/30 text-destructive hover:bg-destructive/5 py-2.5 text-[12px] w-full"
          >
            <Square size={13} /> Stop Sessions ({sessionsCount})
          </button>
        )}
      </div>
    </div>
  );
}
