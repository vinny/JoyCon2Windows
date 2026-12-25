<div align="center">

<h1>JoyCon2Windows</h1>

<img src="src-tauri/icons/128x128.png" alt="JoyCon2Windows" width="96" height="96" />

<p>
  <a href="https://github.com/vinny/JoyCon2Windows/actions/workflows/ci.yml">
    <img src="https://github.com/vinny/JoyCon2Windows/actions/workflows/ci.yml/badge.svg" alt="CI" />
  </a>
  <a href="https://github.com/vinny/JoyCon2Windows/releases/latest">
    <img src="https://img.shields.io/github/v/release/vinny/JoyCon2Windows" alt="Release" />
  </a>
  <a href="https://github.com/vinny/JoyCon2Windows/releases/latest">
    <img src="https://img.shields.io/badge/VirusTotal-Release%20Scans-394EFF?logo=virustotal&logoColor=white" alt="VirusTotal" />
  </a>
</p>

</div>

JoyCon2Windows connects a pair of Nintendo Switch 2 Joy-Con 2 controllers (Left and Right) to a Windows PC over **Bluetooth (BLE)** and combines them into a single virtual Xbox 360 (XInput) controller.

<p align="center">
  <img src="docs/joycon2windows-preview.png" alt="JoyCon2Windows interface preview" width="720" />
</p>

> [!NOTE]
> This app focuses strictly on XInput gamepad emulation. Optical mouse mode, motion sensors (gyroscope, accelerometer, magnetometer), ESP32-S3 bridges, and DualShock/DualSense emulation are intentionally out of scope. If you need those features, check out these community projects:
> - [Switch2Connect](https://github.com/TommyWabg/Switch2Connect) — Windows app with gyro/optical mouse support, Cemuhook UDP, and optional ESP32-S3 bridge
> - [Switch2NativeControllerDriver](https://github.com/SmokeyMcGames/Switch2NativeControllerDriver) — Windows driver with motion sensors and optical/gyro mouse modes
> - [joycon2-connector](https://github.com/Misaka10571/joycon2-connector) — optical mouse mode and DualShock 4 / Xbox emulation
> - [joycon2-dongle](https://github.com/MukiEX/joycon2-dongle) — ESP32-S3 dongle firmware with optical mouse, DualShock 4, DualSense, and XInput modes

> [!NOTE]
> This is a personal hobby project built for my own use, created with AI assistance using Gemini Neon and Gemini Helium and reviewed by me. It is provided as-is with no warranty, and I take no responsibility for any issues or damage resulting from its use.

## Features

- **Combined L + R emulation:** Merges Joy-Con 2 (L) and Joy-Con 2 (R) inputs into one virtual Xbox 360 gamepad through `ViGEmBus`.
- **Two BLE transport modes:**
  - **BLE Native (Windows WinRT):** Connects directly to Joy-Con 2 controllers without Windows Bluetooth pairing, using `ThroughputOptimized` parameters (~70 Hz on Windows 11).
  - **WinUSB Direct (HCI):** Uses a dedicated USB Bluetooth dongle bound to the `WinUSB` driver to request a 7.5 ms connection interval (133 Hz).
- **Face button layout switch:** Toggle between Xbox physical layout (A↔B, X↔Y swapped) and Nintendo labels at any time.
- **Single-side disconnect recovery:** If one Joy-Con drops out, only its inputs are zeroed while the virtual Xbox 360 controller stays active and attempts to reconnect in the background.
- **System tray and power controls:** Runs in the Windows system tray with battery tooltips, supports launching at Windows startup, includes an inactivity sleep timer, and can put both controllers to sleep from the app or tray menu.
- **Stick calibration and deadzone:** Automatic center capture on connect, dynamic travel bounds, and an adjustable 0%–20% radial deadzone.
- **Vibration (HD Rumble):** Forwards Xbox 360 vibration from games via `ViGEmBus` to both Joy-Con 2 controllers, with an on/off toggle and built-in test pulse in Settings.

## Requirements

- **Bluetooth (required):** A PC with built-in Bluetooth (BLE 4.0 or newer) or a USB Bluetooth dongle. Joy-Con 2 controllers only connect wirelessly over Bluetooth Low Energy — wired USB is not supported.
- **Windows 10 or Windows 11 (64-bit)**
- **[ViGEmBus driver](https://github.com/nefarius/ViGEmBus/releases/latest)** installed on the system (the app checks for it on startup and links to the installer if missing)
- *(Optional, for experimental 133 Hz WinUSB mode)* A spare, dedicated USB Bluetooth dongle bound to `WinUSB` via [Zadig](https://zadig.akeo.ie/)

## Installation

1. Install the [ViGEmBus driver](https://github.com/nefarius/ViGEmBus/releases/latest) if you do not already have it installed.
2. Download the latest Windows installer (`.msi`) or portable archive (`.zip`) from the [Releases page](https://github.com/vinny/JoyCon2Windows/releases/latest).
3. Run the `.msi` installer (or extract the portable `.zip`) and launch `JoyCon2Windows`.

> [!NOTE]
> **Browser / SmartScreen warnings:** Release binaries are built automatically by GitHub Actions and are not yet signed with a commercial code-signing certificate, so browsers (Edge/Chrome) and Windows SmartScreen may warn that the file is unrecognized.
>
> Every release ships as a standard Windows `.msi` installer and a portable `.zip`, along with a `SHA256SUMS.txt` file and direct VirusTotal links in the release notes so you can verify file integrity (`Get-FileHash <file> -Algorithm SHA256` in PowerShell), or build the app directly from source.

## Usage

1. Install `ViGEmBus` if it is not already on your PC.
2. Launch `JoyCon2Windows`.
3. Hold the `SYNC` button on the inner rail of each Joy-Con 2 until the rail LEDs flash.
4. Click **Scan Controllers**. Once connected, both sides show their battery level and appear to Windows games as one Xbox 360 controller.
5. Use the bottom bar to switch between **Xbox (A↔B, X↔Y)** and **Nintendo** layouts, or put the controllers to sleep when finished.

### Using WinUSB Direct (133 Hz, experimental)

> [!IMPORTANT]
> **Never bind your PC's built-in Bluetooth adapter to `WinUSB`.** Built-in adapters (Intel, Realtek, MediaTek, Qualcomm) rely on Windows to upload firmware into RAM and will not work under raw WinUSB — replacing their driver will also disable regular Windows Bluetooth across your entire PC. JoyCon2Windows automatically blocks incompatible and built-in adapters from enabling WinUSB Direct.
>
> Switching a dedicated external USB Bluetooth dongle to `WinUSB` does not modify its firmware or harm the hardware, and it is completely reversible. While `WinUSB` is active on that dongle, Windows cannot use it for regular Bluetooth devices (headphones, mice, keyboards), so keep a spare external dongle for this mode.
>
> **Hardware compatibility:** Raw WinUSB HCI requires a USB Bluetooth dongle with self-contained on-chip firmware and multi-link BLE support (such as a genuine **TP-Link UB400 / CSR8510 A10 `0A12:0001`**). Note that some cheap unbranded CSR8510 clones (`0A12:0001`) only allow **1 simultaneous BLE connection** in firmware and will reject the second Joy-Con (`HCI 0x09: Connection Limit Exceeded`). Dongles that rely on host-side RAM firmware uploads (such as **Realtek RTL8761BU / TP-Link UB500**, **Intel**, **MediaTek**, or **Qualcomm** adapters) or persistent vendor filter drivers (such as **Barrot `33FA:0001`**) are blocked in WinUSB mode — use **BLE Native** with those adapters instead.

1. Plug in a spare USB Bluetooth dongle that you do not need for normal Windows Bluetooth devices.
2. Open Zadig, pick the dongle, and replace its driver with `WinUSB`.
3. Open **Settings** in JoyCon2Windows, click **Scan USB** to confirm detection, and switch the transport mode to **WinUSB Direct**.

#### Reverting a dongle back to normal Windows Bluetooth

1. Open **Device Manager** and expand **Universal Serial Bus devices**.
2. Right-click the dongle, select **Uninstall device**, and check **Attempt to remove the driver for this device** if shown.
3. Unplug the dongle and plug it back in. Windows will automatically reinstall the default Bluetooth driver.

## How it works

Joy-Con 2 controllers communicate over Bluetooth Low Energy using a proprietary GATT service (`ab7de9be-89fe-49ad-828f-118f09df7fd0`) rather than classic Bluetooth HID. Both transports implement the same `JoyConTransport` trait in Rust and emit raw 63-byte input reports into a shared pipeline:

1. `src-tauri/src/core/protocol.rs` parses the 63-byte packets (button bitmasks, 12-bit packed analog sticks, battery byte) and builds 8-byte initialization and sleep subcommands. Only buttons (`0x01`), analog sticks (`0x02`), and rumble (`0x20`) are enabled; IMU (`0x04`) and optical mouse (`0x10`) stay off to save battery and BLE bandwidth.
2. `src-tauri/src/core/calibration.rs` handles stick centering, dynamic range expansion, Y-axis inversion, and radial deadzone scaling into 16-bit XInput axes.
3. `src-tauri/src/core/merger.rs` merges Left and Right states into a single `XInputState` with either Xbox or Nintendo face-button mapping.
4. `src-tauri/src/core/vigem.rs` forwards that state to `ViGEmBus` as a wired Xbox 360 controller.

## Directory structure

```text
├── .github/workflows/       # GitHub Actions CI tests and release builds
├── src/                     # React + TypeScript + Tailwind frontend
│   ├── components/          # Controller bay, Joy-Con SVGs, settings drawer
│   └── lib/                 # Tauri store and autostart helpers
└── src-tauri/src/
    ├── core/                # Protocol parser, stick calibration, merger, ViGEm
    ├── transport/           # JoyConTransport trait, WinRT BLE, WinUSB HCI
    ├── commands.rs          # Tauri IPC commands and shared state
    ├── lib.rs               # App setup, event loop, tray icon, inactivity timer
    └── main.rs              # Windows desktop entry point
```

## Development

Prerequisites: [Node.js](https://nodejs.org/) (20+) and the [Rust toolchain](https://rustup.rs/).

```bash
npm install
npm run tauri dev
```

Run checks and unit tests locally:

```bash
npm run typecheck
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
```

### Releases

Pushing a tag matching `v*` (for example `v0.1.0`) triggers `.github/workflows/release.yml`, which runs tests, builds the Windows `.msi` installer and portable `.zip`, and publishes a GitHub Release with `SHA256SUMS.txt` and VirusTotal links.

## Support

If you find this project useful, you can support its development on Ko-fi:

[![ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/J3J51IS0BE)

## License

MIT. See [LICENSE](LICENSE) for details.

## Credits

This project builds on work from the following open-source projects and communities:

- [Tauri](https://tauri.app/) and official Tauri v2 plugins (`tauri-plugin-autostart`, `tauri-plugin-store`, `tauri-plugin-opener`)
- [ViGEmBus](https://github.com/nefarius/ViGEmBus) by Nefarius and [vigem-client](https://crates.io/crates/vigem-client) for virtual Xbox 360 emulation
- [windows-rs](https://github.com/microsoft/windows-rs) for WinRT Bluetooth Low Energy APIs
- [nusb](https://github.com/kevinmehall/nusb) for direct USB / WinUSB access
- [Tokio](https://tokio.rs/), [Serde](https://serde.rs/), [thiserror](https://github.com/dtolnay/thiserror), and [uuid](https://github.com/uuid-rs/uuid)
- [React](https://react.dev/), [Vite](https://vite.dev/), [TypeScript](https://www.typescriptlang.org/), and [Tailwind CSS](https://tailwindcss.com/)
- [Lucide](https://lucide.dev/) (`lucide-react`) for interface icons
- [Zadig](https://zadig.akeo.ie/) for binding USB Bluetooth dongles to WinUSB
- The Joy-Con 2 reverse-engineering community for documenting the BLE GATT UUIDs, 63-byte input report layout, and subcommand format
