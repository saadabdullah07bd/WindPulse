<div align="center">

<img src="https://raw.githubusercontent.com/saadabdullah07bd/WindPulse/main/src/assets/windpulse-icon.png" alt="WindPulse Logo" width="112" />

<h1>WindPulse</h1>

<p><strong>Native Rust Android Screen Mirroring &amp; Windows 11 Virtual Webcam Suite</strong></p>

<p>
  <a href="https://github.com/saadabdullah07bd/WindPulse/releases/latest"><img src="https://img.shields.io/github/v/release/saadabdullah07bd/WindPulse?style=flat-square&color=00b4d8&label=Version" alt="Release" /></a>
  <a href="https://github.com/saadabdullah07bd/WindPulse/blob/main/MIT%20License"><img src="https://img.shields.io/badge/license-MIT-38b000?style=flat-square" alt="License" /></a>
  <a href="https://github.com/saadabdullah07bd/WindPulse/stargazers"><img src="https://img.shields.io/github/stars/saadabdullah07bd/WindPulse?style=flat-square&color=ffd60a" alt="Stars" /></a>
  <a href="https://github.com/saadabdullah07bd/WindPulse/releases"><img src="https://img.shields.io/github/downloads/saadabdullah07bd/WindPulse/total?style=flat-square&color=9b5de5" alt="Downloads" /></a>
  <a href="https://github.com/saadabdullah07bd/WindPulse/issues"><img src="https://img.shields.io/github/issues/saadabdullah07bd/WindPulse?style=flat-square&color=ef476f" alt="Issues" /></a>
</p>

<p>
  <a href="https://github.com/saadabdullah07bd/WindPulse/releases/latest">
    <img src="https://img.shields.io/badge/⬇_Download_WindPulse_v2.8.3-00b4d8?style=for-the-badge&logoColor=white" alt="Download WindPulse v2.8.3" />
  </a>
</p>

<p><em>Mirror your Android screen or turn your phone into a hardware-accelerated Windows 11 webcam — over USB or Wi-Fi, with zero OBS dependency and zero telemetry.</em></p>

</div>

---

## Highlights

- **Native Windows 11 Virtual Webcam (`MFCreateVirtualCamera`)** — Exposes your Android phone's **Back**, **Front**, or external camera as a real Windows camera device (**WindPulse Virtual Camera**) in **OBS Studio**, **Zoom**, **Google Meet**, **Microsoft Teams**, **Discord**, and **Windows Camera** without installing OBS or third-party virtual camera drivers.
- **Hardware-Accelerated Decoding & GPU Preview** — Decodes H.264 camera streams on your discrete/high-performance GPU via DXGI/D3D11 + Windows Media Foundation (`CLSID_CMSH264DecoderMFT`), transfers zero-copy NV12 frames across shared memory (`frames.bin`), and renders the in-app preview directly on a **WebGL2/WebGL canvas** without BMP/Base64 overhead.
- **Pro GPU Studio (Direct3D 11 + DirectML AI)** — Real-time zero-restart GPU effects powered by HLSL Compute Shaders and Windows 11 DirectML (`selfie_segmentation.onnx`): **Portrait Bokeh Blur**, **Studio Spotlight Dim**, **Monochrome Backdrop**, **Smart Auto-Frame**, **Exposure/Highlights/Shadows/Contrast/Gamma**, **White Balance & Vibrance**, **Unsharp Sharpening**, **Edge-Preserving Skin Smooth**, and instant **Studio Look Presets**.
- **Independent Background Streaming** — Powered by a dedicated detached Rust service (`windpulse-cam-service.exe`), so minimizing or closing the WindPulse UI keeps your webcam live and automatically recovers across temporary USB/Wi-Fi disconnects.
- **Zero-Spawn TCP ADB Engine & Non-Blocking UI** — Queries the ADB daemon directly over localhost TCP (`127.0.0.1:5037`) with cooldown-cached mDNS discovery and async Tauri commands for instant device polling and lag-free controls.
- **USB & Wireless (QR Code) Pairing** — One-click USB connection or Android 11+ Wireless Debugging QR code pairing with automatic mDNS discovery and saved wireless devices.
- **Multi-Mode Display & Audio** — **Screen Mirror** (display + mouse/keyboard control), **Camera Passthrough**, **Audio Only**, and **Virtual Tablet Display**, powered by bundled `scrcpy`.
- **Built-In Auto-Updater & Dual Distribution** — Ships with an automated GitHub release checker, UAC-aware installer, and portable ZIP build.

---

## Installation

### Quick Install (Windows 11 / Windows 10)

1. Download [**WindPulseV2.0.Setupx64.exe**](https://github.com/saadabdullah07bd/WindPulse/releases/download/v2.8.3/WindPulseV2.0.Setupx64.exe) (or the portable archive [**WindPulseV2.portablex64.zip**](https://github.com/saadabdullah07bd/WindPulse/releases/download/v2.8.3/WindPulseV2.portablex64.zip)) from the [Latest Release](https://github.com/saadabdullah07bd/WindPulse/releases/latest).
2. Run the installer *(if using the Windows 11 Virtual Webcam, allow administrator elevation during setup or click **Register Driver (Admin)** in the Virtual Webcam tab)*.
3. Launch **WindPulse** from the Start Menu or Desktop shortcut.
4. Connect your Android device via USB or Wireless Debugging.

### System Requirements

| Component | Requirement |
| :--- | :--- |
| **Operating System** | **Windows 11 (64-bit, build 22000+)** for Native Virtual Webcam (`MFCreateVirtualCamera`); Windows 10 / 11 (64-bit) for screen mirroring |
| **Android Version** | **Android 11+** (API 30+) for Wireless Debugging & QR pairing; **Android 12+** recommended for `scrcpy` camera passthrough |
| **USB Connection** | Developer Options + **USB Debugging** enabled |
| **Wireless Connection** | Both PC and Android device on the same Wi-Fi/LAN subnet |

---

## How to Connect & Use Virtual Webcam

### 1. Connect Your Phone

- **USB:** Enable **Developer Options → USB Debugging**, plug in your USB cable, and accept the RSA prompt on your phone.
- **Wireless (QR Code):** Enable **Developer Options → Wireless Debugging** (Android 11+), open **Wireless Pairing → Pair with QR Code** in WindPulse, and scan the QR code from your phone (**Pair device with QR code**). WindPulse pairs and connects automatically via mDNS.

### 2. Start Virtual Webcam (Windows 11)

1. Open the **Virtual Webcam** tab in WindPulse.
2. Select your connected device, choose **Back** or **Front** camera, pick a resolution (sorted highest to lowest with aspect ratios such as `16:9`, `4:3`, `1:1`), and set your target **FPS**. Your preferences are saved automatically.
3. Click **Start Virtual Webcam**.
4. Open **OBS Studio**, **Zoom**, **Google Meet**, **Microsoft Teams**, **Discord**, or **Windows Camera** and select **WindPulse Virtual Camera**.

> **Note:** When no phone is connected or a phone temporarily disconnects, **WindPulse Virtual Camera** stays registered and displays a clean status slate instead of dropping out of your meeting app. If you run strict webcam privacy software (such as Norton SafeCam or Windows Camera Privacy settings), make sure `windpulse-cam-service.exe` and desktop apps are allowed camera access.

---

## Architecture

WindPulse separates the desktop UI, camera pipeline, and Media Foundation COM source into three focused components:

1. **Desktop App (`src-tauri` + React/TypeScript)** — Tauri v1 runtime + React/Tailwind UI, custom `wpreview` binary shared-memory protocol, WebGL NV12→RGB live preview (`Nv12PreviewCanvas.tsx`), and direct TCP `127.0.0.1:5037` ADB control.
2. **Background Camera Service (`src-cam-service`)** — Standalone Rust process (`windpulse-cam-service.exe`) managing the `scrcpy-server` camera TCP stream, D3D11/DXVA hardware H.264 decoding, `MFCreateVirtualCamera`, JSON Named Pipe RPC, and lock-free 3-slot NV12 ring buffer in `%ProgramData%\WindPulse\shm\frames.bin`.
3. **Media Foundation COM Source (`vcam-dll`)** — C++20 DLL (`windpulse_vcam.dll`) loaded by Windows Camera Frame Server (`svchost.exe`), reading directly from shared memory into locked 2D Media Foundation video surfaces (`ReadOrGenerateNv12To2D`).

For detailed wire protocols, security ACLs, and memory layouts, see [docs/VIRTUAL_WEBCAM_ARCHITECTURE.md](docs/VIRTUAL_WEBCAM_ARCHITECTURE.md).

---

## Building from Source

### Prerequisites

- **Windows 11 SDK** (`10.0.22000.0` or newer, tested with `10.0.26100.0`) + **Visual Studio 2022 C++ Build Tools** + **CMake**
- **Rust** (`stable-x86_64-pc-windows-msvc`)
- **Node.js 18+** & **npm**
- **Inno Setup 6** *(optional — only needed to build `WindPulseV2.0.Setupx64.exe`)*

### One-Click Full Build (DLL + Service + Tauri EXE + Portable ZIP + Installer)

```cmd
npm install
build-exe.bat
```

Build outputs are placed in `rust-release/WindPulse/` (portable app) and `output-release/` (`WindPulseV2.0.Setupx64.exe` and `WindPulseV2.portablex64.zip`).

### Individual Component Commands

```bash
# Run frontend unit tests & typecheck
npx tsc --noEmit
npm test

# Build & test Virtual Camera COM DLL (vcam-dll)
npm run vcam:build
vcam-dll\build\Release\windpulse_vcam_test.exe

# Build & test Background Camera Service (src-cam-service)
npm run service:test
npm run service:build

# Build Desktop App (React + Tauri)
npm run tauri:build
```

---

## Contributing

Contributions are welcome! Please read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request.

## License

This project is licensed under the [MIT License](MIT%20License).

<div align="center">
  <p>Built by <a href="https://github.com/saadabdullah07bd">Muhammad Saad Abdullah</a></p>
</div>
