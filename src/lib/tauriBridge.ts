import type {
  CameraCapabilitiesResponse,
  CreatorPipConfig,
  CreatorStudioConfig,
  DownloadProgress,
  GpuProfileInfo,
  NativeMirrorConfig,
  NativeMirrorInput,
  PhoneMicConfig,
  ScrcpyEvent,
  UpdateInfo,
  UpdaterStatus,
  VcamServiceResponse,
  VideoEffectsConfig,
  VirtualCamConfig,
  WindPulseAPI,
} from "@/types/windpulse";

declare global {
  interface Window {
    __TAURI__?: {
      invoke: <T = unknown>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
      tauri?: {
        convertFileSrc?: (filePath: string, protocol?: string) => string;
      };
      convertFileSrc?: (filePath: string, protocol?: string) => string;
      event: {
        listen: <T = unknown>(event: string, handler: (e: { payload: T }) => void) => Promise<() => void>;
      };
      window: {
        appWindow: {
          minimize: () => Promise<void>;
          toggleMaximize: () => Promise<void>;
          close: () => Promise<void>;
          setAlwaysOnTop: (alwaysOnTop: boolean) => Promise<void>;
          startDragging: () => Promise<void>;
        };
      };
      dialog?: {
        open: (options?: {
          multiple?: boolean;
          filters?: Array<{ name: string; extensions: string[] }>;
        }) => Promise<string | string[] | null>;
      };
    };
  }
}

export function isTauri(): boolean {
  return typeof window !== "undefined" && !!window.__TAURI__;
}

export function initTauriBridge(): boolean {
  if (typeof window === "undefined") return false;
  const tauri = window.__TAURI__;
  if (!tauri) return false;

  const tauriApi: WindPulseAPI = {
    adbStartServer: () => tauri.invoke("adb_start_server"),
    adbDevices: () => tauri.invoke("adb_devices"),
    adbConnect: (ip: string) => tauri.invoke("adb_connect", { ip }),
    adbTcpip: (serial: string) => tauri.invoke("adb_tcpip", { serial }),
    adbReconnectSaved: (ips: string[], force?: boolean) =>
      tauri.invoke("adb_reconnect_saved", { ips, force: !!force }),
    adbDisconnect: (serial: string) => tauri.invoke("adb_disconnect", { serial }),
    adbGetDeviceName: (serial: string) => tauri.invoke("adb_device_name", { serial }),
    adbPair: (address: string, code: string) => tauri.invoke("adb_pair", { address, code }),
    adbWakeUp: (serial: string) => tauri.invoke("adb_wake_up", { serial }),
    adbMdndServices: () => tauri.invoke("adb_mdns_services"),

    scrcpyStart: (args: string[]) => tauri.invoke("scrcpy_start", { args }),
    scrcpyStop: (id: number) =>
      tauri.invoke<boolean>("scrcpy_stop", { id }).then((res) => ({ success: res })),
    scrcpyStopAll: () =>
      tauri.invoke<boolean>("scrcpy_stop_all").then((res) => ({ success: res })),
    scrcpyActiveCount: () =>
      tauri.invoke<number>("scrcpy_active_count").then((count) => ({ count })),

    onScrcpyStdout: (cb: (data: ScrcpyEvent) => void) => {
      let unlisten: (() => void) | undefined;
      let active = true;
      tauri.event.listen<ScrcpyEvent>("scrcpy:stdout", (e) => {
        if (active) cb(e.payload);
      }).then((u) => {
        unlisten = u;
        if (!active && unlisten) unlisten();
      });
      return () => {
        active = false;
        if (unlisten) unlisten();
      };
    },
    onScrcpyStderr: (cb: (data: ScrcpyEvent) => void) => {
      let unlisten: (() => void) | undefined;
      let active = true;
      tauri.event.listen<ScrcpyEvent>("scrcpy:stderr", (e) => {
        if (active) cb(e.payload);
      }).then((u) => {
        unlisten = u;
        if (!active && unlisten) unlisten();
      });
      return () => {
        active = false;
        if (unlisten) unlisten();
      };
    },
    onScrcpyClosed: (cb: (data: ScrcpyEvent) => void) => {
      let unlisten: (() => void) | undefined;
      let active = true;
      tauri.event.listen<ScrcpyEvent>("scrcpy:closed", (e) => {
        if (active) cb(e.payload);
      }).then((u) => {
        unlisten = u;
        if (!active && unlisten) unlisten();
      });
      return () => {
        active = false;
        if (unlisten) unlisten();
      };
    },
    onScrcpyError: (cb: (data: ScrcpyEvent) => void) => {
      let unlisten: (() => void) | undefined;
      let active = true;
      tauri.event.listen<ScrcpyEvent>("scrcpy:error", (e) => {
        if (active) cb(e.payload);
      }).then((u) => {
        unlisten = u;
        if (!active && unlisten) unlisten();
      });
      return () => {
        active = false;
        if (unlisten) unlisten();
      };
    },

    checkBinaries: () => tauri.invoke("check_binaries"),
    getGpuProfile: () => tauri.invoke<GpuProfileInfo>("get_gpu_profile"),

    updaterCheck: () => tauri.invoke<UpdateInfo>("updater_check"),
    updaterStatus: () => tauri.invoke<UpdaterStatus>("updater_status"),
    updaterDownload: (downloadUrl: string, fileName: string) =>
      tauri.invoke<string>("updater_download", { downloadUrl, fileName }),
    updaterApplyAndRestart: () => tauri.invoke<void>("updater_apply_and_restart"),
    updaterOpenInstaller: () => tauri.invoke<void>("updater_open_installer"),

    onUpdaterAvailable: (cb: (info: UpdateInfo) => void) => {
      let unlisten: (() => void) | undefined;
      let active = true;
      tauri.event.listen<UpdateInfo>("updater:available", (e) => {
        if (active) cb(e.payload);
      }).then((u) => {
        unlisten = u;
        if (!active && unlisten) unlisten();
      });
      return () => {
        active = false;
        if (unlisten) unlisten();
      };
    },

    onUpdaterProgress: (cb: (progress: DownloadProgress) => void) => {
      let unlisten: (() => void) | undefined;
      let active = true;
      tauri.event.listen<DownloadProgress>("updater:progress", (e) => {
        if (active) cb(e.payload);
      }).then((u) => {
        unlisten = u;
        if (!active && unlisten) unlisten();
      });
      return () => {
        active = false;
        if (unlisten) unlisten();
      };
    },

    onUpdaterReady: (cb: (data: { version?: string; installer_path?: string }) => void) => {
      let unlisten: (() => void) | undefined;
      let active = true;
      tauri.event.listen<{ version?: string; installer_path?: string }>("updater:ready", (e) => {
        if (active) cb(e.payload);
      }).then((u) => {
        unlisten = u;
        if (!active && unlisten) unlisten();
      });
      return () => {
        active = false;
        if (unlisten) unlisten();
      };
    },

    windowMinimize: () => tauri.window.appWindow.minimize(),
    windowMaximize: () => tauri.window.appWindow.toggleMaximize(),
    windowClose: () => tauri.window.appWindow.close(),
    windowPin: (pin: boolean) => tauri.window.appWindow.setAlwaysOnTop(pin),
    windowStartDragging: () => tauri.window.appWindow.startDragging(),

    vcamGetStatus: () => tauri.invoke<VcamServiceResponse>("vcam_get_status"),
    vcamStart: (config: VirtualCamConfig) => tauri.invoke<VcamServiceResponse>("vcam_start", { config }),
    vcamUpdateConfig: (config: VirtualCamConfig) => tauri.invoke<VcamServiceResponse>("vcam_update_config", { config }),
    vcamStop: () => tauri.invoke<VcamServiceResponse>("vcam_stop"),
    vcamSetTestPattern: (enabled: boolean, width: number, height: number, fps: number) =>
      tauri.invoke<VcamServiceResponse>("vcam_set_test_pattern", { enabled, width, height, fps }),
    vcamSetBackgroundMode: (enabled: boolean) =>
      tauri.invoke<VcamServiceResponse>("vcam_set_background_mode", { enabled }),
    vcamSetVideoEffects: (effects: VideoEffectsConfig) =>
      tauri.invoke<VcamServiceResponse>("vcam_set_video_effects", { effects }),
    vcamStartCreatorStudio: (config: CreatorStudioConfig) =>
      tauri.invoke<VcamServiceResponse>("vcam_start_creator_studio", { config }),
    vcamUpdateCreatorPip: (pip: CreatorPipConfig) =>
      tauri.invoke<VcamServiceResponse>("vcam_update_creator_pip", { pip }),
    vcamStopCreatorStudio: () => tauri.invoke<VcamServiceResponse>("vcam_stop_creator_studio"),
    vcamStartNativeMirror: (config: NativeMirrorConfig) =>
      tauri.invoke<VcamServiceResponse>("vcam_start_native_mirror", { config }),
    vcamSendMirrorInput: (input: NativeMirrorInput) =>
      tauri.invoke<VcamServiceResponse>("vcam_send_mirror_input", { input }),
    vcamStopNativeMirror: () => tauri.invoke<VcamServiceResponse>("vcam_stop_native_mirror"),
    vcamStartMic: (config: PhoneMicConfig) =>
      tauri.invoke<VcamServiceResponse>("vcam_start_mic", { config }),
    vcamUpdateMicConfig: (config: PhoneMicConfig) =>
      tauri.invoke<VcamServiceResponse>("vcam_update_mic_config", { config }),
    vcamStopMic: () => tauri.invoke<VcamServiceResponse>("vcam_stop_mic"),
    vcamListAudioOutputs: () => tauri.invoke<VcamServiceResponse>("vcam_list_audio_outputs"),
    vcamInstallVbCable: () => tauri.invoke<VcamServiceResponse>("vcam_install_vb_cable"),
    vcamPickImageFile: async () => {
      if (!tauri.dialog?.open) return null;
      const res = await tauri.dialog.open({
        multiple: false,
        filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg", "webp", "bmp"] }],
      });
      return typeof res === "string" ? res : null;
    },
    vcamPickLutFile: async () => {
      if (!tauri.dialog?.open) return null;
      const res = await tauri.dialog.open({
        multiple: false,
        filters: [{ name: "3D LUT (.cube)", extensions: ["cube"] }],
      });
      return typeof res === "string" ? res : null;
    },
    vcamGetPreviewFrame: () => tauri.invoke<VcamServiceResponse>("vcam_get_preview_frame"),
    vcamGetPreviewBinaryUrl: () => {
      if (typeof tauri.tauri?.convertFileSrc === "function") {
        return tauri.tauri.convertFileSrc("frame", "wpreview");
      }
      if (typeof tauri.convertFileSrc === "function") {
        return tauri.convertFileSrc("frame", "wpreview");
      }
      return "https://wpreview.localhost/frame";
    },
    vcamShutdownService: () => tauri.invoke<VcamServiceResponse>("vcam_shutdown_service"),
    vcamRegisterDll: () => tauri.invoke<VcamServiceResponse>("vcam_register_dll"),
    vcamUnregisterDll: () => tauri.invoke<VcamServiceResponse>("vcam_unregister_dll"),
    vcamListCameras: (serial: string) =>
      tauri.invoke<CameraCapabilitiesResponse>("vcam_list_cameras", { serial }),
    vcamOpenPreviewWindow: () => tauri.invoke<void>("vcam_open_preview_window"),
    vcamOpenMiniWindow: () => tauri.invoke<void>("vcam_open_mini_window"),
    vcamToggleRingLightWindow: (enabled: boolean) =>
      tauri.invoke<boolean>("vcam_toggle_ring_light_window", { enabled }),
    onVcamHotkey: (cb: (action: string) => void) => {
      let unlisten: (() => void) | undefined;
      let active = true;
      tauri.event.listen<string>("vcam:hotkey", (e) => {
        if (active) cb(e.payload);
      }).then((u) => {
        unlisten = u;
        if (!active && unlisten) unlisten();
      });
      return () => {
        active = false;
        if (unlisten) unlisten();
      };
    },
  };

  window.windpulse = tauriApi;
  return true;
}
