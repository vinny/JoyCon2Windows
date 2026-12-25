# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.0.11] - 2026-12-25

### Security
- Added Trust-On-First-Use (TOFU) BLE controller approval (`approve_pending_device`, `dismiss_pending_devices`, `forget_trusted_devices`): newly discovered Joy-Con 2 controllers now require explicit user confirmation (**Trust & Connect**) before connecting and forwarding XInput, while previously trusted addresses reconnect automatically.
- Tightened WinRT BLE discovery to require Nintendo Company ID (`0x0553`) or the Joy-Con 2 GATT service UUID instead of trusting arbitrary device names alone.
- Removed cleartext GATT UUID logging from `winusb_hci.rs` (CodeQL `rust/cleartext-logging`).
- Restricted `.github/workflows/ci.yml` `GITHUB_TOKEN` scope with explicit `permissions: contents: read` (CodeQL `actions/missing-workflow-permissions`).

## [0.0.10] - 2026-12-16

### Changed
- Replaced the unsigned NSIS `.exe` installer with a Windows `.msi` installer and a portable `.zip` archive (`JoyCon2Windows_<version>_x64_portable.zip`) in `tauri.conf.json` and `.github/workflows/release.yml` to eliminate NSIS heuristic false positives on VirusTotal.

## [0.0.9] - 2026-12-16

### Added
- Strict WinUSB compatibility allowlist (`classify_winusb_dongle`) in `winusb_hci.rs` that permits verified on-chip firmware dongles (such as CSR8510 `0A12:0001`) and explicitly blocks built-in/host-firmware adapters (Intel, Realtek, TP-Link UB500, MediaTek, Qualcomm/Atheros, Barrot) and unverified chipsets.
- Per-adapter compatibility badges (`WinUSB Ready`, `Needs WinUSB`, `Incompatible`) with clear reasons in **Settings → Connection Transport → Scan USB**.
- Explicit warning in `README.md` and Settings never to bind a PC's built-in Bluetooth adapter to `WinUSB`.

### Changed
- Locked the **WinUSB Direct** toggle in Settings (and enforced the same guard in backend `set_transport_mode` / startup `apply_preferences`) unless a compatible WinUSB-ready dongle is detected.
- Scoped the Zadig setup helper to appear only when a compatible external USB dongle is connected, displaying its exact `VID:PID` to prevent accidental driver replacement on built-in Bluetooth adapters.

## [0.0.8] - 2026-12-16

### Added
- Made Bluetooth (BLE) requirement explicit in the main app status prompt and in `README.md` (intro and Requirements section).
- Clear error reporting when a WinUSB Bluetooth dongle rejects the second Joy-Con 2 with `HCI 0x09: Connection Limit Exceeded` (common on 1-link CSR8510 clones).

### Changed
- Updated WinUSB hardware compatibility guidance in `README.md` with empirical dongle findings (genuine CSR8510 A10 vs 1-link clones, Realtek/Intel host firmware, and Barrot `brbtusb` filter driver).

### Fixed
- Added 40 ms HCI control command pacing and a `0x0006`–`0x000C` (7.5–15 ms) dual-link connection interval window in `winusb_hci.rs` for improved stability on CSR8510 dongles.

## [0.0.7] - 2026-12-16

### Changed
- Replaced application icon and header icon with the new multi-resolution **Magnetic Rail Lock** hardware icon (`16/32/48/128/256 px` PNG & ICO).
- Centered the title, application icon, and status badges at the top of `README.md`.

## [0.0.6] - 2026-12-16

### Added
- Automatic `SHA256SUMS.txt` checksum generation and upload on every GitHub Release.
- Optional VirusTotal API v3 integration in `.github/workflows/release.yml` (via `VIRUSTOTAL_API_KEY` secret) attaching direct VirusTotal report links and SHA-256 hashes to release notes.
- CI, Release, and VirusTotal badges plus unsigned-installer / false-positive verification note in `README.md`.

## [0.0.5] - 2026-12-16

### Added
- Bidirectional Xbox 360 vibration (HD Rumble) forwarding from `ViGEmBus` to both Joy-Con 2 (L & R) controllers over BLE GATT (`289326cb-...` / `fa19b0fb-...`), plus an enable/disable toggle and **Test** button in Settings.
- Helpful deadzone explanation note beneath the Stick Deadzone slider in Settings.

### Fixed
- Resolved Clippy lints (`type_complexity` and `absurd_extreme_comparisons`) in `winusb_hci.rs` so GitHub Actions CI passes cleanly with `-D warnings`.

## [0.0.4] - 2026-12-16

### Added
- Confirmation warning when switching to **WinUSB Direct** in Settings explaining dedicated dongle behavior, chipset compatibility (on-chip firmware dongles like CSR8510 vs host-firmware dongles like Realtek/Intel), and that the change is safe and reversible.
- Step-by-step instructions to revert a WinUSB-bound Bluetooth dongle back to the default Windows Bluetooth driver (in both Settings and `README.md`).
- Live **Scan USB** feedback listing all detected USB Bluetooth adapters with `WinUSB Ready` vs `Needs WinUSB` badges.
- Built-in **Zadig** check and one-click official download/launch with explicit user confirmation inside Settings.
- Complete experimental WinUSB 133 Hz HCI → L2CAP → ATT/GATT stack (`LE Connection Complete`, `Exchange MTU 247`, dynamic GATT/CCCD discovery, `HCI_Write_LE_Host_Support`, and continuous Bulk-IN reader).

### Fixed
- Fixed WinUSB Interrupt-IN transfer buffer size (`256` bytes, multiple of `wMaxPacketSize = 16`) and tracked active claimed dongles so `Scan USB` continues reporting `WinUSB Ready` while in use.

## [0.0.3] - 2026-12-16

### Fixed
- Calibrated Joy-Con 2 battery percentage reading from BLE input report offset `31..=32` using empirically verified full-charge ADC bounds (`3100`–`3620`).

## [0.0.2] - 2026-12-16

### Added
- Installation section in `README.md` linking to the latest GitHub Release installers.

### Fixed
- Resolved Clippy lints (`derivable_impls` on `ButtonLayout` and `TransportMode`, `manual_contains` in `winrt_ble.rs`) so CI passes with `-D warnings`.

## [0.0.1] - 2026-12-16

### Added
- Initial repository setup, MIT license, and technical specification (`plano.md`).
- Tauri v2 desktop application scaffold with React, TypeScript, Tailwind CSS v4, and Lucide icons.
- Joy-Con 2 BLE GATT protocol parser (`core/protocol.rs`): 63-byte input report decoding, 12-bit stick unpacking, button bitmasks, battery parsing, and 8-byte subcommand builders (feature activation, player LED, sleep).
- Analog stick calibration and radial deadzone normalization (`core/calibration.rs`).
- Unified Left + Right controller merger (`core/merger.rs`) with Xbox (A↔B, X↔Y) and Nintendo layouts plus resilient single-side disconnect handling.
- Virtual Xbox 360 controller wrapper via `ViGEmBus` (`core/vigem.rs`) with startup driver detection.
- Modular `JoyConTransport` trait with Windows WinRT BLE Native implementation (`transport/winrt_ble.rs`) using `ThroughputOptimized` (~70 Hz).
- Direct WinUSB HCI transport (`transport/winusb_hci.rs`) using `nusb` for 133 Hz (7.5 ms connection interval) dongle detection and BLE control.
- Hardware-inspired dark desktop interface with dual Joy-Con 2 SVG bays, real-time status/battery events, layout switch, sleep control, settings drawer, WinUSB 3-step setup guide, system tray with dynamic tooltip, autostart, local preference persistence, and inactivity auto-sleep timer.
- GitHub Actions CI test workflow (`.github/workflows/ci.yml`) and automatic tag-based release workflow (`.github/workflows/release.yml`).
- Human-written English `README.md` with architecture notes, usage instructions, full third-party credits, Ko-fi support button, and AI-assistance disclosure note (Gemini Neon).
- Ko-fi support button in the desktop app footer bar.
- Authentic Nintendo Switch 2 Joy-Con Grip silhouette (`SwitchGripDock`) with vertical slide-in rail animations and magnetic rail flash on connect.
- Local offline fonts via `@fontsource` (`Space Grotesk`, `IBM Plex Sans`, `JetBrains Mono`) removing external CDN dependencies.
- Radial deadzone visual preview inside Settings drawer and single-instance enforcement (`tauri-plugin-single-instance`).

### Fixed
- Corrected Joy-Con 2 BLE command characteristic UUID (`649d4ac9-8eb7-4e6c-af44-1ea54fe5f005`), Player LED (8-byte) and Feature Select (4-byte two-step) subcommands, and `GattSession::SetMaintainConnection(true)` for stable unpaired Windows BLE sessions.
- Fixed analog stick Y-axis orientation for XInput on both Left and Right Joy-Con 2 controllers.
- Fixed `Sleep Controllers` to turn off Player LEDs and explicitly `Close()` WinRT GATT handles in parallel on both sides without triggering auto-reconnect.
- Eliminated synchronous `block_on` in `on_window_event`, handled `RecvError::Lagged` in the transport listener, added concurrent scan guard, honored `--minimized` autostart flag, sanitized `NaN` deadzone inputs, and fixed React StrictMode event listener cleanup.

### Security & Performance
- Enabled strict Content Security Policy (CSP) in `tauri.conf.json` and scoped `opener:allow-open-url` to ViGEmBus and Ko-fi URLs only.
- Replaced heap-allocated `Vec<u8>` BLE input buffers with stack-allocated `[u8; 64]` packets and swapped hot-path `tokio::sync::Mutex` locks for atomics and `std::sync::Mutex`.
- Added `ViGEmBus` state deduplication to skip redundant driver IOCTLs when controllers are idle, consolidated startup IPC into a single `apply_preferences` call, and debounced deadzone persistence writes.
