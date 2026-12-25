# WindPulse Native Windows 11 Virtual Webcam — Architecture & Protocol Design

## 1. System Overview

WindPulse exposes a connected Android phone's camera (USB or Wireless ADB) as a native Windows 11 webcam without OBS or any third-party virtual camera driver.

```text
+-----------------------------------------------------------------------+
|  WindPulse Desktop App (Tauri v1 + React UI)                          |
|  - Existing Mirror / Camera / Tablet / Audio-Only modes (preserved)   |
|  - Virtual Webcam tab/controls, device/camera/res/FPS selection       |
|  - Communicates over Named Pipe: \\.\pipe\WindPulseCamCtrl_<UserSID>  |
+-----------------------------------+-----------------------------------+
                                    | JSON-line RPC over Named Pipe
                                    | (User SID only, non-blocking)
                                    v
+-----------------------------------------------------------------------+
|  WindPulse Background Camera Service (windpulse-cam-service.exe)      |
|  - Per-user detached process (outlives UI minimize & window close)    |
|  - Single-instance mutex: Local\WindPulseCamServiceMutex              |
|  - ADB monitor + auto-reconnect (USB <-> Wireless failover)           |
|  - Reuses bin/scrcpy-server (v5.0.1) via adb forward TCP socket       |
|  - Single decode via Windows 11 H.264 MFT (CLSID_CMSH264DecoderMFT)   |
|  - Writes NV12 frames into 3-slot SHM ring buffer + preview snapshot  |
|  - Hosts MFCreateVirtualCamera (Session lifetime, CurrentUser access) |
+-----------------------------------+-----------------------------------+
         |                                           |
         | VCam Pipe: \\.\pipe\WindPulseVCam         | File-backed SHM (NV12)
         | (User SID + LOCAL SERVICE DACL)           | %ProgramData%\WindPulse\shm\frames.bin
         v                                           v
+-----------------------------------------------------------------------+
|  Windows Camera Frame Server (svchost.exe -k Camera / LOCAL SERVICE)  |
|  +-----------------------------------------------------------------+  |
|  | windpulse_vcam.dll (C++20 COM Media Foundation Source)          |  |
|  | - CLSID: {8F4B9E2A-7C31-4D88-9A1E-5B2C7F4D1024} (HKLM)          |  |
|  | - IMFMediaSourceEx / IMFMediaStream / IMFSampleAllocatorControl |  |
|  | - Non-blocking paced delivery at negotiated FPS (NV12)          |  |
|  | - Fallback slate / last-frame hold on disconnect or stall       |  |
|  +-----------------------------------------------------------------+  |
+-----------------------------------------------------------------------+
                                    |
                                    v
    Windows Camera  |  OBS Studio  |  Zoom  |  Teams  |  Meet  |  Discord
```

---

## 2. Process & Lifecycle Boundaries

| Component | Identity / Session | Lifetime | Rationale |
|---|---|---|---|
| `WindPulse.exe` | Interactive User (Session 1+) | UI open/minimized | Closing UI **never** kills `windpulse-cam-service.exe` when background mode is active. |
| `windpulse-cam-service.exe` | Interactive User (Session 1+) | Independent detached daemon | Shares user's `%USERPROFILE%\.android\adbkey`, mDNS, and `MFVirtualCameraAccess_CurrentUser`. Shuts down cleanly on explicit user Stop, `ShutdownService` RPC, or `WM_QUERYENDSESSION`/`CTRL_SHUTDOWN_EVENT`. |
| `windpulse_vcam.dll` | `LOCAL SERVICE` (Session 0, inside `CameraFrameServer`) | Loaded on demand by FrameServer | Registered once in `HKLM\SOFTWARE\Classes\CLSID\{8F4B9E2A-7C31-4D88-9A1E-5B2C7F4D1024}` (`ThreadingModel = Both`). |

### Virtual Camera vs. Video Stream Lifecycle
1. **Virtual Camera Registration (`IMFVirtualCamera::Start`):** Held by `windpulse-cam-service.exe` using `MFVirtualCameraType_SoftwareCameraSource`, `MFVirtualCameraLifetime_Session`, `MFVirtualCameraAccess_CurrentUser`, friendly name `"WindPulse Virtual Camera"`.
2. **Phone Disconnects / Transport Switch (USB ↔ Wireless):**
   - `windpulse-cam-service.exe` detects socket EOF / ADB device loss.
   - `IMFVirtualCamera` stays registered and started.
   - SHM header flag `stream_state` transitions to `StreamState::Reconnecting` / `TemporarilyUnavailable`.
   - `windpulse_vcam.dll` stops delivering stale invalid frames and emits a clean "Camera Temporarily Unavailable" NV12 status slate without blocking `RequestSample`.
   - `adb_monitor` reconnects (reusing USB or Wireless transport for the same phone) and restarts `scrcpy-server` automatically.
3. **UI Closed with Background Operation Enabled:**
   - `WindPulse.exe` exits; `windpulse-cam-service.exe` keeps streaming.
   - Reopening `WindPulse.exe` connects to `\\.\pipe\WindPulseCamCtrl_<UserSID>`, queries `GetStatus`, and immediately displays live state and Stop controls.

---

## 3. Shared Memory Ring Buffer Specification

Because `CameraFrameServer` runs in Session 0 (`LOCAL SERVICE`) and `windpulse-cam-service.exe` runs in Session 1+ without admin privileges (`SeCreateGlobalPrivilege` is absent), shared memory uses a **local file-backed mapping** (`CreateFileW` + unnamed `CreateFileMappingW`):
- Path: `%ProgramData%\WindPulse\shm\frames.bin` (with fallback if needed).
- Directory & file DACL: `CurrentUser` = `GENERIC_ALL`, `NT AUTHORITY\LOCAL SERVICE` = `GENERIC_READ`, `SYSTEM` & `Administrators` = `GENERIC_ALL`.
- Producer (`windpulse-cam-service.exe`) opens with `GENERIC_READ | GENERIC_WRITE`; consumer (`windpulse_vcam.dll`) opens with `GENERIC_READ` (`FILE_SHARE_READ | FILE_SHARE_WRITE`) and `PAGE_READONLY` mapping.

### Binary Layout (`#[repr(C)]` / `#pragma pack(push, 4)`)

- **Magic:** `0x57505643` (`"WPVC"`)
- **Version:** `1`
- **Ring Buffer Slots:** `3` (triple-buffered NV12 frames, max frame capacity `1920 * 1080 * 3 / 2 = 3,110,400` bytes per slot, aligned to `4096` bytes; or dynamic up to `3840x2160` if needed — fixed `MAX_SLOT_BYTES = 3840 * 2160 * 3 / 2 = 12,441,600` bytes per slot = ~37.3 MB total mapping, supporting up to 4K NV12 without remapping!).
  - Wait: 37.3 MB virtual mapping backed by a sparse/temp file, or **4,194,304 bytes/slot (4 MiB × 3 = 12 MiB)** covering up to `1920x1080` NV12 (`3,110,400` bytes) + `2560x1440`? (`2560*1440*1.5 = 5,529,600`). Let's use `MAX_FRAME_WIDTH = 1920`, `MAX_FRAME_HEIGHT = 1080`, `MAX_SLOT_PAYLOAD = 4 * 1024 * 1024` (4 MiB per slot, 12 MiB total) so memory footprint is tiny (~12 MiB) and 720p/1080p NV12 fit comfortably with room to spare!

```c
// Shared between C++ (vcam-dll/shared/shm_layout.h) and Rust (src-cam-service/src/shm_ring.rs)
static constexpr uint32_t WP_SHM_MAGIC = 0x57505643u; // "WPVC"
static constexpr uint32_t WP_SHM_VERSION = 1u;
static constexpr uint32_t WP_RING_SLOTS = 3u;
static constexpr uint32_t WP_MAX_SLOT_BYTES = 4u * 1024u * 1024u; // 4 MiB (supports up to 1080p NV12 = 3,110,400 B)
static constexpr uint32_t WP_PIXFMT_NV12 = 1u;

enum WPStreamState : uint32_t {
    WP_STREAM_IDLE = 0,
    WP_STREAM_INITIALIZING = 1,
    WP_STREAM_STREAMING = 2,
    WP_STREAM_RECONNECTING = 3,
    WP_STREAM_UNAVAILABLE = 4,
    WP_STREAM_ERROR = 5,
    WP_STREAM_TEST_PATTERN = 6,
};

struct alignas(64) WPShmSlot {
    volatile uint64_t seq;           // Odd = write in progress; Even = stable complete frame
    uint64_t timestamp_100ns;        // Media Foundation / QPC timestamp in 100ns units
    uint32_t width;
    uint32_t height;
    uint32_t stride;                 // Packed NV12 stride (== width)
    uint32_t data_size;              // width * height * 3 / 2 (validated <= WP_MAX_SLOT_BYTES)
    uint32_t pixel_format;           // WP_PIXFMT_NV12 (1)
    uint32_t flags;                  // Bit 0: valid frame
    uint8_t  reserved[24];
    uint8_t  data[WP_MAX_SLOT_BYTES];
};

struct alignas(64) WPShmHeader {
    uint32_t magic;                  // WP_SHM_MAGIC
    uint32_t version;                // WP_SHM_VERSION
    uint32_t slot_count;             // WP_RING_SLOTS (3)
    uint32_t slot_stride;            // sizeof(WPShmSlot)
    volatile uint64_t write_counter; // Monotonic frame counter
    volatile uint32_t active_slot;   // Latest completed slot index (0..2)
    volatile uint32_t stream_state;  // WPStreamState
    volatile uint32_t target_width;  // Active stream width
    volatile uint32_t target_height; // Active stream height
    volatile uint32_t target_fps_num;// Active FPS numerator (e.g. 30)
    volatile uint32_t target_fps_den;// Active FPS denominator (e.g. 1)
    volatile uint64_t producer_heartbeat_ms; // Epoch/QPC ms updated by producer
    uint8_t  reserved[8];
};
```

### Lock-Free Reader Synchronization (Zero Blocking)
1. Producer writes to `next_slot = (active_slot + 1) % 3`:
   - Stores `slot.seq = next_even_seq + 1` (odd = dirty) with Release fence.
   - Copies NV12 planes (`width * height * 3 / 2` bytes) and metadata (`width`, `height`, `stride`, `data_size`, `timestamp_100ns`).
   - Stores `slot.seq = next_even_seq + 2` (even = clean) with Release fence.
   - Updates `header.active_slot = next_slot` and `header.write_counter += 1`.
2. Consumer (`windpulse_vcam.dll`) never blocks waiting for a lock or event:
   - Reads `header.stream_state`, `header.active_slot`, `slot.seq` (`s1`, Acquire).
   - Validates `s1` is even, `width`/`height` are sane, `data_size == width * height * 3 / 2 <= WP_MAX_SLOT_BYTES`.
   - Copies NV12 bytes into the Media Foundation `IMFMediaBuffer` (rescaling/cropping or padding if consumer negotiated a different resolution, or matching negotiated size).
   - Re-reads `slot.seq` (`s2`, Acquire); if `s1 != s2`, retries another slot or reuses last good frame.
   - If `stream_state != WP_STREAM_STREAMING` or `producer_heartbeat_ms` is stale (> 2000 ms), renders a clean NV12 status frame ("Temporarily Unavailable" / "Reconnecting") instead of freezing or blocking.

---

## 4. Named Pipe IPC Protocols

### A. App Control Pipe (`\\.\pipe\WindPulseCamCtrl_<UserSID>`)
- **Security:** `FILE_FLAG_FIRST_PIPE_INSTANCE | PIPE_REJECT_REMOTE_CLIENTS`; DACL restricted to `CurrentUser SID` only.
- **Framing:** UTF-8 newline-delimited JSON (`\n` terminated), max message size 64 KiB (validated before parsing; no shell command execution).
- **Commands (`Request` → `Response`):**
  - `ping` → `{ ok, pid, version }`
  - `get_status` → `{ ok, status: VirtualCamStatus }` (state, vcam_registered, dll_registered, streaming, device_serial, device_name, transport, camera_facing, width, height, fps, frames_written, frames_dropped, last_error)
  - `start_camera { serial, camera_facing, camera_id?, width, height, fps, orientation?, torch? }` → `{ ok, status }`
  - `update_config { serial?, camera_facing?, width?, height?, fps?, orientation?, torch? }` → `{ ok, status }`
  - `stop_camera` → `{ ok, status }`
  - `set_test_pattern { enabled, width, height, fps }` → `{ ok, status }`
  - `get_preview_frame` → `{ ok, width, height, jpeg_base64? }` (or raw downscaled base64 JPEG/PPM when UI preview is open)
  - `shutdown_service` → `{ ok }`

### B. VCam Helper Pipe (`\\.\pipe\WindPulseVCam`)
- **Security:** `FILE_FLAG_FIRST_PIPE_INSTANCE | PIPE_REJECT_REMOTE_CLIENTS`; DACL restricted to `CurrentUser SID` + `NT AUTHORITY\LOCAL SERVICE`.
- **Purpose:** Lets `windpulse_vcam.dll` (inside Session 0 `CameraFrameServer`) query the active SHM file path (`%ProgramData%\WindPulse\shm\frames.bin`) and report consumer open/close count (`consumer_count`) back to `windpulse-cam-service.exe`.
- **Fallback:** If the pipe is unavailable (e.g., Stage 1 test without service running), `windpulse_vcam.dll` still probes `%ProgramData%\WindPulse\shm\frames.bin` or generates a built-in NV12 test pattern.

---

## 5. SCRCPY 5.0.1 Stream & Single-Decode Pipeline

1. **Camera Discovery:** `scrcpy.exe --serial <serial> --list-cameras` and `--list-camera-sizes` (verified supported in bundled `scrcpy 5.0.1`).
2. **Capture Reuse:** `windpulse-cam-service.exe` pushes bundled `bin/scrcpy-server` (`5.0.1`) to `/data/local/tmp/scrcpy-server`, sets up `adb forward tcp:<port> localabstract:scrcpy_<scid>`, and starts `com.genymobile.scrcpy.Server 5.0.1` with:
   - `video_source=camera`
   - `camera_facing=<front|back|external>` (or `camera_id=<id>`)
   - `camera_size=<W>x<H>`
   - `camera_fps=<FPS>`
   - `video_codec=h264`
   - `video_bit_rate=12000000`
   - `tunnel_forward=true`
   - `audio=false`
   - `control=false`
   - `send_dummy_byte=true`
   - `send_device_meta=true`
   - `send_codec_meta=true`
   - `send_frame_meta=true`
3. **Single Decode:**
   - Reads the 1-byte dummy, 64-byte device name, 12-byte codec header (`codec_id`, `width`, `height`), and per-packet headers (`u64 pts_and_flags`, `u32 size`).
   - Feeds H.264 packets into Windows 11's native **`CLSID_CMSH264DecoderMFT`** (`IMFTransform`) configured with `CODECAPI_AVLowLatencyMode = TRUE` and output `MFVideoFormat_NV12`.
   - Outputs decoded `NV12` frames directly to `shm_ring.rs` (and optionally downscales Y-plane/NV12 to a preview JPEG/image when the UI preview panel is active), avoiding double capture and double decoding.

---

## 6. Supported Pixel Formats, Resolutions & Frame Pacing

- **Pixel Format:** `MFVideoFormat_NV12` (negotiated with `MF_MT_DEFAULT_STRIDE = width`, `MF_MT_INTERLACE_MODE = MFVideoInterlace_Progressive`, `MF_MT_ALL_SAMPLES_INDEPENDENT = TRUE`, `MF_MT_PIXEL_ASPECT_RATIO = 1:1`).
- **Advertised Media Types:** `1280x720 @ 30fps`, `1920x1080 @ 30fps`, `1280x720 @ 60fps`, `1920x1080 @ 60fps` (with `1280x720 @ 30fps` and `1920x1080 @ 30fps` as primary defaults; if the phone outputs a different aspect/size, host crops/scales NV12 cleanly into the negotiated stream dimensions or matches exact stream dimensions).
- **Frame Pacing:** `WindPulseMediaStream` runs a dedicated Media Foundation work-queue / multimedia timer loop at `1000 / fps` ms, stamping sequential `100ns` MF sample timestamps (`llSampleTime`) and `llSampleDuration`, never stalling `RequestSample`.
