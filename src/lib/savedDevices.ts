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
    .replace(/\s+\((?:USB|Wi-Fi|Offline|Unauthorized)\)$/i, "")
    .trim();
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
  const existing = devices.findIndex(d => d.ip === normalized);
  const entry: SavedDevice = {
    ip: normalized,
    name: name || normalized,
    lastConnected: new Date().toISOString(),
  };
  if (existing >= 0) devices[existing] = entry;
  else devices.push(entry);
  localStorage.setItem(STORAGE_KEY, JSON.stringify(devices));
}

export function removeSavedDevice(ip: string) {
  const devices = getSavedDevices().filter(d => d.ip !== ip);
  localStorage.setItem(STORAGE_KEY, JSON.stringify(devices));
}

export function getDeviceHistory(): DeviceHistoryEntry[] {
  try {
    if (typeof localStorage === "undefined") return [];
    const parsed = JSON.parse(localStorage.getItem(HISTORY_KEY) || "[]");
    if (Array.isArray(parsed) && parsed.length > 0) {
      return parsed;
    }
    // Seed initial history from legacy saved Wi-Fi devices if present
    return getSavedDevices().map((d) => ({
      serial: d.ip,
      name: cleanDeviceDisplayName(d.name || d.ip),
      transport: "Wi-Fi" as const,
      lastConnected: d.lastConnected,
    }));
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
  const now = new Date().toISOString();
  const existing = getDeviceHistory().filter((item) => {
    if (item.serial === entry.serial) return false;
    // Collapse previous rotating mDNS TLS entries for the same device name
    if (
      entry.serial.startsWith("adb-") &&
      item.serial.startsWith("adb-") &&
      item.name === cleanedName
    ) {
      return false;
    }
    return true;
  });

  const next: DeviceHistoryEntry[] = [
    {
      serial: entry.serial,
      name: cleanedName,
      transport: entry.transport,
      lastConnected: now,
    },
    ...existing,
  ].slice(0, 10);

  try {
    if (typeof localStorage !== "undefined") {
      localStorage.setItem(HISTORY_KEY, JSON.stringify(next));
    }
  } catch {
    // Ignore storage quota errors
  }
  return next;
}
