import { describe, it, expect, beforeEach } from "vitest";
import {
  deduplicateHistoryEntries,
  getDeviceHistory,
  getDisconnectedHistory,
  getSavedDevices,
  recordDeviceHistory,
  removeSavedDevice,
  saveDevice,
} from "@/lib/savedDevices";

describe("savedDevices library", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it("returns an empty array when no devices are saved", () => {
    expect(getSavedDevices()).toEqual([]);
  });

  it("saves a device and normalizes the port to 5555 when omitted", () => {
    saveDevice("192.168.1.100", "Pixel 7");
    const devices = getSavedDevices();
    expect(devices).toHaveLength(1);
    expect(devices[0].ip).toBe("192.168.1.100:5555");
    expect(devices[0].name).toBe("Pixel 7");
  });

  it("preserves explicit custom port when provided", () => {
    saveDevice("192.168.1.100:39845", "Pixel 7 Wireless");
    const devices = getSavedDevices();
    expect(devices).toHaveLength(1);
    expect(devices[0].ip).toBe("192.168.1.100:39845");
  });

  it("updates existing device when saving same IP", () => {
    saveDevice("192.168.1.50:5555", "Old Name");
    saveDevice("192.168.1.50:5555", "New Name");
    const devices = getSavedDevices();
    expect(devices).toHaveLength(1);
    expect(devices[0].name).toBe("New Name");
  });

  it("removes a saved device correctly", () => {
    saveDevice("192.168.1.10:5555", "Device A");
    saveDevice("192.168.1.20:5555", "Device B");
    removeSavedDevice("192.168.1.10:5555");
    const devices = getSavedDevices();
    expect(devices).toHaveLength(1);
    expect(devices[0].ip).toBe("192.168.1.20:5555");
  });

  it("replaces an existing saved :5555 entry when the same friendly-named device changes DHCP IP", () => {
    saveDevice("192.168.68.50:5555", "Mariam's S22 Ultra");
    saveDevice("192.168.68.51:5555", "Mariam's S22 Ultra");
    const devices = getSavedDevices();
    expect(devices).toHaveLength(1);
    expect(devices[0]).toMatchObject({
      ip: "192.168.68.51:5555",
      name: "Mariam's S22 Ultra",
    });
  });

  it("collapses multiple connections of the same phone into one latest history entry with last transport", () => {
    recordDeviceHistory({ serial: "R5CT12345AB", name: "Galaxy S24", transport: "USB" });
    recordDeviceHistory({ serial: "192.168.1.50:5555", name: "Galaxy S24", transport: "Wi-Fi" });
    recordDeviceHistory({
      serial: "adb-R5CT12345AB-xyz._adb-tls-connect._tcp",
      name: "Galaxy S24 (Wi-Fi)",
      transport: "Wi-Fi",
    });
    recordDeviceHistory({ serial: "PIXEL7SER", name: "Pixel 7", transport: "USB" });

    const history = getDeviceHistory();
    expect(history).toHaveLength(2);
    expect(history[0].name).toBe("Pixel 7");
    expect(history[0].transport).toBe("USB");
    expect(history[1].name).toBe("Galaxy S24");
    expect(history[1].transport).toBe("Wi-Fi");
    expect(history[1].serial).toBe("adb-R5CT12345AB-xyz._adb-tls-connect._tcp");
  });

  it("cleans legacy duplicate entries on load and omits currently connected phones from disconnected history", () => {
    const legacy = [
      {
        serial: "R5CT123",
        name: "OnePlus 12",
        transport: "USB" as const,
        lastConnected: "2026-12-25T10:00:00.000Z",
      },
      {
        serial: "192.168.1.88:5555",
        name: "OnePlus 12",
        transport: "Wi-Fi" as const,
        lastConnected: "2026-12-25T12:00:00.000Z",
      },
      {
        serial: "OLDUSB",
        name: "Redmi Note 11",
        transport: "USB" as const,
        lastConnected: "2026-12-24T08:00:00.000Z",
      },
    ];
    const deduped = deduplicateHistoryEntries(legacy);
    expect(deduped).toHaveLength(2);
    expect(deduped[0].name).toBe("OnePlus 12");
    expect(deduped[0].transport).toBe("Wi-Fi");

    // If OnePlus 12 is now plugged in via USB (different serial), do not show it again as Disconnected
    const disconnected = getDisconnectedHistory(
      [{ serial: "R5CT123", model: "OnePlus_12", name: "OnePlus 12", state: "device" }],
      deduped
    );
    expect(disconnected).toHaveLength(1);
    expect(disconnected[0].name).toBe("Redmi Note 11");
    expect(disconnected[0].transport).toBe("USB");
  });
});
