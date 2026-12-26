import type { DeviceInfo } from "@/types/windpulse";

const STORAGE_KEY = "windpulse-saved-devices";
const HISTORY_KEY = "windpulse-device-history-v1";

export interface SavedDevice {
  ip: string;
  name: string;
  lastConnected: string;
}

export interface DeviceHistoryEntry {
  serial: string;
  name: string;
  transport: "USB" | "Wi-Fi";
  lastConnected: string;
}

export function cleanDeviceDisplayName(rawName: string): string {
  return rawName
    .replace(/\s+\((?:USB|Wi-Fi|Offline|Unauthorized|Unauth|preview)\)$/i, "")
    .trim();
}

export function isWirelessSerial(serial: string): boolean {
  return serial.includes(":") || serial.includes(".") || serial.startsWith("adb-");
}

function normalizeDeviceKey(name: string, serial: string): string {
  const cleaned = cleanDeviceDisplayName(name);
  if (cleaned && cleaned !== serial) {
    return `name:${cleaned.toLowerCase()}`;
  }
  if (serial.startsWith("adb-")) {
    const instance = serial.split(".")[0];
    return `mdns:${instance.toLowerCase()}`;
  }
  return `serial:${serial.toLowerCase()}`;
}

export function deduplicateHistoryEntries(entries: DeviceHistoryEntry[]): DeviceHistoryEntry[] {
  const sorted = [...entries].sort((a, b) => {
    const ta = Date.parse(a.lastConnected) || 0;
    const tb = Date.parse(b.lastConnected) || 0;
    return tb - ta;
  });

  const seenKeys = new Set<string>();
  const seenSerials = new Set<string>();
  const result: DeviceHistoryEntry[] = [];

  for (const raw of sorted) {
    if (!raw?.serial) continue;
    const cleanedName = cleanDeviceDisplayName(raw.name || raw.serial) || raw.serial;
    const key = normalizeDeviceKey(cleanedName, raw.serial);
    const serialKey = raw.serial.toLowerCase();
    if (seenSerials.has(serialKey) || seenKeys.has(key)) {
      continue;
    }
    seenSerials.add(serialKey);
    seenKeys.add(key);
    result.push({
      serial: raw.serial,
      name: cleanedName,
      transport: raw.transport === "USB" ? "USB" : "Wi-Fi",
      lastConnected: raw.lastConnected || new Date().toISOString(),
    });
    if (result.length >= 10) break;
  }

  return result;
}

export function getSavedDevices(): SavedDevice[] {
  try {
    return JSON.parse(localStorage.getItem(STORAGE_KEY) || "[]");
  } catch {
    return [];
  }
}

export function saveDevice(ip: string, name?: string) {
  const devices = getSavedDevices();
  const normalized = ip.includes(":") ? ip : `${ip}:5555`;
  let existing = devices.findIndex((d) => d.ip === normalized);
  // If DHCP gave an existing TCP/IP phone a new IP, update its saved IP instead of keeping two rows.
  if (
    existing < 0 &&
    name &&
    name !== normalized &&
    normalized.endsWith(":5555")
  ) {
    const cleanTarget = cleanDeviceDisplayName(name).toLowerCase();
    existing = devices.findIndex(
      (d) =>
        d.ip.endsWith(":5555") &&
        cleanDeviceDisplayName(d.name).toLowerCase() === cleanTarget
    );
  }
  const existingName = existing >= 0 ? devices[existing].name : undefined;
  const preservedName =
    name || (existingName && existingName !== normalized ? existingName : normalized);
  const entry: SavedDevice = {
    ip: normalized,
    name: preservedName,
    lastConnected: new Date().toISOString(),
  };
  if (existing >= 0) devices[existing] = entry;
  else devices.push(entry);
  localStorage.setItem(STORAGE_KEY, JSON.stringify(devices));
  if (typeof window !== "undefined") {
    window.dispatchEvent(new Event("windpulse:saved-devices-changed"));
  }
}

export function removeSavedDevice(ip: string) {
  const devices = getSavedDevices().filter((d) => d.ip !== ip);
  localStorage.setItem(STORAGE_KEY, JSON.stringify(devices));
  if (typeof window !== "undefined") {
    window.dispatchEvent(new Event("windpulse:saved-devices-changed"));
  }
}

export function getDeviceHistory(): DeviceHistoryEntry[] {
  try {
    if (typeof localStorage === "undefined") return [];
    const parsed = JSON.parse(localStorage.getItem(HISTORY_KEY) || "[]");
    if (Array.isArray(parsed) && parsed.length > 0) {
      return deduplicateHistoryEntries(parsed);
    }
    // Seed initial history from legacy saved Wi-Fi devices if present
    return deduplicateHistoryEntries(
      getSavedDevices().map((d) => ({
        serial: d.ip,
        name: cleanDeviceDisplayName(d.name || d.ip),
        transport: "Wi-Fi" as const,
        lastConnected: d.lastConnected,
      }))
    );
  } catch {
    return [];
  }
}

export function recordDeviceHistory(entry: {
  serial: string;
  name: string;
  transport: "USB" | "Wi-Fi";
}): DeviceHistoryEntry[] {
  const cleanedName = cleanDeviceDisplayName(entry.name) || entry.serial;
  const current = getDeviceHistory();

  // Skip redundant storage writes if the exact same device+transport is already most recent
  if (
    current.length > 0 &&
    current[0].serial === entry.serial &&
    current[0].name === cleanedName &&
    current[0].transport === entry.transport
  ) {
    return current;
  }

  const targetKey = normalizeDeviceKey(cleanedName, entry.serial);
  const targetSerial = entry.serial.toLowerCase();

  const remaining = current.filter((item) => {
    if (item.serial.toLowerCase() === targetSerial) return false;
    if (normalizeDeviceKey(item.name, item.serial) === targetKey) return false;
    return true;
  });

  const next = deduplicateHistoryEntries([
    {
      serial: entry.serial,
      name: cleanedName,
      transport: entry.transport,
      lastConnected: new Date().toISOString(),
    },
    ...remaining,
  ]);

  try {
    if (typeof localStorage !== "undefined") {
      localStorage.setItem(HISTORY_KEY, JSON.stringify(next));
    }
  } catch {
    // Ignore storage quota errors
  }
  return next;
}

export function getDisconnectedHistory(
  devices: DeviceInfo[],
  history: DeviceHistoryEntry[]
): DeviceHistoryEntry[] {
  const deduped = deduplicateHistoryEntries(history);
  return deduped.filter((h) => {
    const hKey = normalizeDeviceKey(h.name, h.serial);
    const hSerial = h.serial.toLowerCase();
    return !devices.some((d) => {
      if (d.serial.toLowerCase() === hSerial) return true;
      const dClean = cleanDeviceDisplayName(d.name || d.model || d.serial);
      return normalizeDeviceKey(dClean, d.serial) === hKey;
    });
  });
}
