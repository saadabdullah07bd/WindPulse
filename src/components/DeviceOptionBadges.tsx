import { useMemo } from "react";
import { getDisconnectedHistory, type DeviceHistoryEntry } from "@/lib/savedDevices";
import type { DeviceInfo } from "@/types/windpulse";

export function useDeviceSelectModel(devices: DeviceInfo[], deviceHistory: DeviceHistoryEntry[]) {
  return useMemo(() => {
    const liveNames = devices.map((d) => d.name);
    const disconnected = getDisconnectedHistory(devices, deviceHistory);
    const historyByOption = new Map<string, DeviceHistoryEntry>();
    const historyKeys = disconnected.map((h) => {
      const key = `hist:${h.serial}`;
      historyByOption.set(key, h);
      return key;
    });
    const options =
      liveNames.length === 0 && historyKeys.length === 0
        ? ["No devices yet"]
        : [...liveNames, ...historyKeys];
    return {
      options,
      historyByOption,
      disconnectedCount: historyKeys.length,
    };
  }, [devices, deviceHistory]);
}

export function renderDeviceOptionSuffix(
  option: string,
  devices: DeviceInfo[],
  historyByOption: Map<string, DeviceHistoryEntry>
) {
  const hist = historyByOption.get(option);
  if (hist) {
    return (
      <span className="inline-flex items-center gap-1">
        <span className="px-1.5 py-0.5 rounded bg-secondary text-muted-foreground text-[9px] font-medium">
          {hist.transport}
        </span>
        <span className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded bg-red-500/15 border border-red-500/35 text-red-500 text-[9px] font-semibold">
          <span className="w-1.5 h-1.5 rounded-full bg-red-500 shrink-0" aria-hidden="true" />
          Disconnected
        </span>
      </span>
    );
  }

  const dev = devices.find((d) => d.name === option);
  if (!dev) return undefined;

  const isWifi = dev.serial.includes(":") || dev.serial.includes(".") || dev.serial.startsWith("adb-");
  const transport = isWifi ? "Wi-Fi" : "USB";

  if (dev.state === "offline") {
    return (
      <span className="inline-flex items-center gap-1">
        <span className="px-1.5 py-0.5 rounded bg-secondary text-muted-foreground text-[9px] font-medium">
          {transport}
        </span>
        <span className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded bg-red-500/15 border border-red-500/35 text-red-500 text-[9px] font-semibold">
          <span className="w-1.5 h-1.5 rounded-full bg-red-500 shrink-0" aria-hidden="true" />
          Disconnected
        </span>
      </span>
    );
  }

  if (dev.state === "unauthorized") {
    return (
      <span className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded bg-amber-500/15 border border-amber-500/35 text-amber-500 text-[9px] font-semibold">
        Unauth
      </span>
    );
  }

  if (option.endsWith(" (USB)") || option.endsWith(" (Wi-Fi)")) {
    return (
      <span className="inline-flex items-center gap-1 text-[9px] text-emerald-500 font-medium">
        <span className="w-1.5 h-1.5 rounded-full bg-emerald-500 shrink-0" aria-hidden="true" />
        Live
      </span>
    );
  }

  return (
    <span className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded bg-emerald-500/10 border border-emerald-500/25 text-emerald-500 text-[9px] font-medium">
      <span className="w-1.5 h-1.5 rounded-full bg-emerald-500 shrink-0" aria-hidden="true" />
      {transport}
    </span>
  );
}
