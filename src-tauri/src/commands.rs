use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::{Arc, Mutex as StdMutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};
use tokio::sync::{watch, Mutex as AsyncMutex};

use crate::core::merger::{ButtonLayout, ControllerMerger};
use crate::core::protocol::{build_player_led_command, build_rumble_packet, JoyConSide};
use crate::core::vigem::{RumbleMotors, VirtualXbox360, VIGEMBUS_DOWNLOAD_URL};
use crate::transport::winrt_ble::WinRtBleTransport;
use crate::transport::winusb_hci::{detect_winusb_dongles, WinUsbDongleInfo, WinUsbHciTransport};
use crate::transport::{DiscoveredDevice, JoyConTransport, TransportMode};

pub const EVENT_STATUS_UPDATE: &str = "joycon-status-update";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SideStatusDto {
    pub connected: bool,
    pub battery_percent: Option<u8>,
    pub is_charging: bool,
    pub address: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppStatusDto {
    pub left: SideStatusDto,
    pub right: SideStatusDto,
    pub layout: ButtonLayout,
    pub transport_mode: TransportMode,
    pub nominal_hz: u16,
    pub deadzone_percent: f32,
    pub inactivity_minutes: u32,
    pub minimize_to_tray: bool,
    pub rumble_enabled: bool,
    pub vigem_installed: bool,
    pub vigem_download_url: String,
    pub scanning: bool,
    pub last_error: Option<String>,
    pub trusted_addresses: Vec<String>,
    pub pending_devices: Vec<DiscoveredDevice>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
pub struct PreferencesDto {
    pub layout: ButtonLayout,
    pub transport_mode: TransportMode,
    pub deadzone_percent: f32,
    pub inactivity_minutes: u32,
    pub minimize_to_tray: bool,
    #[serde(default = "default_true")]
    pub rumble_enabled: bool,
    #[serde(default)]
    pub trusted_addresses: Vec<String>,
}

pub struct SharedAppState {
    pub merger: StdMutex<ControllerMerger>,
    pub vigem: StdMutex<Option<VirtualXbox360>>,
    pub vigem_installed: AtomicBool,
    pub transport: AsyncMutex<Arc<dyn JoyConTransport>>,
    pub transport_mode: AtomicU8,
    pub known_devices: StdMutex<HashMap<JoyConSide, DiscoveredDevice>>,
    pub trusted_addresses: StdMutex<HashSet<String>>,
    pub pending_devices: StdMutex<Vec<DiscoveredDevice>>,
    pub inactivity_minutes: AtomicU32,
    pub minimize_to_tray: AtomicBool,
    pub rumble_enabled: AtomicBool,
    pub rumble_tx: watch::Sender<RumbleMotors>,
    pub scanning: AtomicBool,
    pub last_error: StdMutex<Option<String>>,
}

impl SharedAppState {
    pub fn new() -> (Self, watch::Receiver<RumbleMotors>) {
        let (rumble_tx, rumble_rx) = watch::channel(RumbleMotors::default());
        let (vigem, vigem_installed) = match VirtualXbox360::connect(rumble_tx.clone()) {
            Ok(v) => (Some(v), true),
            Err(_) => (None, VirtualXbox360::check_driver_installed()),
        };

        let transport: Arc<dyn JoyConTransport> = Arc::new(WinRtBleTransport::new());

        let state = Self {
            merger: StdMutex::new(ControllerMerger::default()),
            vigem: StdMutex::new(vigem),
            vigem_installed: AtomicBool::new(vigem_installed),
            transport: AsyncMutex::new(transport),
            transport_mode: AtomicU8::new(TransportMode::BleNative.to_u8()),
            known_devices: StdMutex::new(HashMap::new()),
            trusted_addresses: StdMutex::new(HashSet::new()),
            pending_devices: StdMutex::new(Vec::new()),
            inactivity_minutes: AtomicU32::new(15),
            minimize_to_tray: AtomicBool::new(true),
            rumble_enabled: AtomicBool::new(true),
            rumble_tx,
            scanning: AtomicBool::new(false),
            last_error: StdMutex::new(None),
        };
        (state, rumble_rx)
    }

    pub fn is_address_trusted(&self, address_formatted: &str) -> bool {
        let normalized = address_formatted.to_ascii_uppercase();
        self.trusted_addresses
            .lock()
            .map(|set| set.contains(&normalized))
            .unwrap_or(false)
    }

    pub fn trust_address(&self, address_formatted: &str) {
        let normalized = address_formatted.to_ascii_uppercase();
        if let Ok(mut set) = self.trusted_addresses.lock() {
            set.insert(normalized);
        }
    }

    pub fn current_transport_mode(&self) -> TransportMode {
        TransportMode::from_u8(self.transport_mode.load(Ordering::Acquire))
    }

    pub fn set_last_error(&self, err: Option<String>) {
        if let Ok(mut guard) = self.last_error.lock() {
            *guard = err;
        }
    }

    pub fn snapshot(&self) -> AppStatusDto {
        let transport_mode = self.current_transport_mode();
        let inactivity_minutes = self.inactivity_minutes.load(Ordering::Relaxed);
        let minimize_to_tray = self.minimize_to_tray.load(Ordering::Relaxed);
        let rumble_enabled = self.rumble_enabled.load(Ordering::Relaxed);
        let vigem_installed = self.vigem_installed.load(Ordering::Relaxed);
        let scanning = self.scanning.load(Ordering::Relaxed);
        let last_error = self.last_error.lock().ok().and_then(|g| g.clone());

        let (left_addr, right_addr) = self
            .known_devices
            .lock()
            .map(|known| {
                (
                    known
                        .get(&JoyConSide::Left)
                        .map(|d| d.address_formatted.clone()),
                    known
                        .get(&JoyConSide::Right)
                        .map(|d| d.address_formatted.clone()),
                )
            })
            .unwrap_or((None, None));

        let mut trusted_addresses: Vec<String> = self
            .trusted_addresses
            .lock()
            .map(|set| set.iter().cloned().collect())
            .unwrap_or_default();
        trusted_addresses.sort();

        let pending_devices = self
            .pending_devices
            .lock()
            .map(|list| list.clone())
            .unwrap_or_default();

        let merger = self.merger.lock().expect("merger mutex poisoned");
        AppStatusDto {
            left: SideStatusDto {
                connected: merger.is_connected(JoyConSide::Left),
                battery_percent: merger.battery(JoyConSide::Left),
                is_charging: merger.is_charging(JoyConSide::Left),
                address: left_addr,
            },
            right: SideStatusDto {
                connected: merger.is_connected(JoyConSide::Right),
                battery_percent: merger.battery(JoyConSide::Right),
                is_charging: merger.is_charging(JoyConSide::Right),
                address: right_addr,
            },
            layout: merger.layout(),
            transport_mode,
            nominal_hz: transport_mode.nominal_hz(),
            deadzone_percent: merger.deadzone(),
            inactivity_minutes,
            minimize_to_tray,
            rumble_enabled,
            vigem_installed,
            vigem_download_url: VIGEMBUS_DOWNLOAD_URL.to_string(),
            scanning,
            last_error,
            trusted_addresses,
            pending_devices,
        }
    }

    pub fn emit_status(&self, app: &AppHandle) {
        let dto = self.snapshot();
        update_tray_tooltip(app, &dto);
        let _ = app.emit(EVENT_STATUS_UPDATE, dto);
    }

    pub async fn sleep_all_controllers(&self, app: &AppHandle) -> Result<(), String> {
        let transport = self.transport.lock().await.clone();

        // Clear known_devices first so intentional sleep never triggers background auto-reconnect
        if let Ok(mut known) = self.known_devices.lock() {
            known.clear();
        }

        let sides_to_sleep: Vec<JoyConSide> = {
            let merger = self.merger.lock().expect("merger mutex poisoned");
            [JoyConSide::Left, JoyConSide::Right]
                .into_iter()
                .filter(|&side| merger.is_connected(side))
                .collect()
        };

        // Turn off Player LEDs on all connected sides before closing GATT handles
        let led_off = build_player_led_command(0x00);
        for &side in &sides_to_sleep {
            let _ = transport.send_command(side, &led_off).await;
        }
        if !sides_to_sleep.is_empty() {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }

        // Disconnect both sides in parallel so both WinRT Close() calls fire simultaneously
        let mut disconnect_handles = Vec::new();
        for side in sides_to_sleep {
            let t = Arc::clone(&transport);
            disconnect_handles.push(tokio::spawn(async move {
                let _ = t.disconnect(side).await;
            }));
            if let Ok(mut merger) = self.merger.lock() {
                merger.mark_disconnected(side);
            }
        }
        for h in disconnect_handles {
            let _ = h.await;
        }

        // Zero out virtual Xbox 360 state after sleeping both controllers
        let zero_state = self
            .merger
            .lock()
            .expect("merger mutex poisoned")
            .build_xinput_state();
        if let Ok(mut vigem_guard) = self.vigem.lock() {
            if let Some(vigem) = vigem_guard.as_mut() {
                let _ = vigem.update(&zero_state);
            }
        }
        self.emit_status(app);
        Ok(())
    }

    async fn swap_transport(&self, app: &AppHandle, mode: TransportMode) {
        if self.current_transport_mode() == mode {
            return;
        }

        // Disconnect active controllers cleanly before swapping transport implementation
        let old_transport = self.transport.lock().await.clone();
        for side in [JoyConSide::Left, JoyConSide::Right] {
            let _ = old_transport.disconnect(side).await;
            if let Ok(mut merger) = self.merger.lock() {
                merger.mark_disconnected(side);
            }
        }

        let new_transport: Arc<dyn JoyConTransport> = match mode {
            TransportMode::BleNative => Arc::new(WinRtBleTransport::new()),
            TransportMode::WinusbDirect => Arc::new(WinUsbHciTransport::new()),
        };

        *self.transport.lock().await = Arc::clone(&new_transport);
        self.transport_mode.store(mode.to_u8(), Ordering::Release);
        self.set_last_error(None);

        // Spawn listener on the new transport (requires Arc<SharedAppState> from caller)
        let _ = app;
    }
}

/// RAII guard ensuring `scanning` is always reset to `false` even on early return or panic.
struct ScanGuard<'a>(&'a AtomicBool);

impl Drop for ScanGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

pub fn update_tray_tooltip(app: &AppHandle, status: &AppStatusDto) {
    if let Some(tray) = app.tray_by_id("main-tray") {
        let left_str = match (status.left.connected, status.left.battery_percent) {
            (true, Some(b)) => format!("L: {b}%"),
            (true, None) => "L: On".to_string(),
            (false, _) => "L: --".to_string(),
        };
        let right_str = match (status.right.connected, status.right.battery_percent) {
            (true, Some(b)) => format!("R: {b}%"),
            (true, None) => "R: On".to_string(),
            (false, _) => "R: --".to_string(),
        };
        let tooltip = format!("JoyCon2Windows | Joy-Con {left_str} | {right_str}");
        let _ = tray.set_tooltip(Some(tooltip));
    }
}

#[tauri::command]
pub async fn get_status(state: State<'_, Arc<SharedAppState>>) -> Result<AppStatusDto, String> {
    Ok(state.snapshot())
}

#[tauri::command]
pub async fn apply_preferences(
    app: AppHandle,
    state: State<'_, Arc<SharedAppState>>,
    prefs: PreferencesDto,
) -> Result<AppStatusDto, String> {
    {
        let mut merger = state.merger.lock().expect("merger mutex poisoned");
        merger.set_layout(prefs.layout);
        merger.set_deadzone(prefs.deadzone_percent);
    }
    state
        .inactivity_minutes
        .store(prefs.inactivity_minutes, Ordering::Relaxed);
    state
        .minimize_to_tray
        .store(prefs.minimize_to_tray, Ordering::Relaxed);
    state
        .rumble_enabled
        .store(prefs.rumble_enabled, Ordering::Relaxed);
    if let Ok(mut trusted) = state.trusted_addresses.lock() {
        trusted.clear();
        for addr in prefs.trusted_addresses {
            let trimmed = addr.trim();
            if !trimmed.is_empty() {
                trusted.insert(trimmed.to_ascii_uppercase());
            }
        }
    }

    let target_mode = if prefs.transport_mode == TransportMode::WinusbDirect {
        let has_compatible_ready = tokio::task::spawn_blocking(detect_winusb_dongles)
            .await
            .unwrap_or_default()
            .into_iter()
            .any(|d| d.compatible && d.winusb_ready);
        if has_compatible_ready {
            TransportMode::WinusbDirect
        } else {
            TransportMode::BleNative
        }
    } else {
        prefs.transport_mode
    };

    if state.current_transport_mode() != target_mode {
        state.swap_transport(&app, target_mode).await;
        let active_transport = state.transport.lock().await.clone();
        crate::spawn_transport_listener(app.clone(), Arc::clone(&state), active_transport);
    }

    let dto = state.snapshot();
    state.emit_status(&app);
    Ok(dto)
}

#[tauri::command]
pub async fn scan_and_connect(
    app: AppHandle,
    state: State<'_, Arc<SharedAppState>>,
) -> Result<AppStatusDto, String> {
    if state
        .scanning
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Ok(state.snapshot());
    }
    let _guard = ScanGuard(&state.scanning);
    state.set_last_error(None);
    if let Ok(mut pending) = state.pending_devices.lock() {
        pending.clear();
    }
    state.emit_status(&app);

    let transport = state.transport.lock().await.clone();
    let scan_result = transport.scan(6000).await;

    match scan_result {
        Ok(devices) => {
            if devices.is_empty() {
                state.set_last_error(Some(
                    "No Joy-Con 2 found. Hold the SYNC button on the rail until the LEDs flash."
                        .to_string(),
                ));
            } else {
                let mut unapproved = Vec::new();
                for dev in devices {
                    let already_connected = state
                        .merger
                        .lock()
                        .expect("merger mutex poisoned")
                        .is_connected(dev.side);
                    if already_connected {
                        continue;
                    }
                    // Only auto-connect to previously user-approved (trusted) BLE addresses.
                    // New or unknown devices require explicit user confirmation (TOFU) before
                    // any BLE connection or XInput forwarding is permitted.
                    if state.is_address_trusted(&dev.address_formatted) {
                        if let Ok(mut known) = state.known_devices.lock() {
                            known.insert(dev.side, dev.clone());
                        }
                        if let Err(err) = transport.connect(&dev).await {
                            state.set_last_error(Some(err.to_string()));
                        }
                    } else {
                        unapproved.push(dev);
                    }
                }
                if !unapproved.is_empty() {
                    if let Ok(mut pending) = state.pending_devices.lock() {
                        *pending = unapproved;
                    }
                }
            }
        }
        Err(err) => {
            state.set_last_error(Some(err.to_string()));
        }
    }

    drop(_guard);
    let dto = state.snapshot();
    state.emit_status(&app);
    Ok(dto)
}

#[tauri::command]
pub async fn approve_pending_device(
    app: AppHandle,
    state: State<'_, Arc<SharedAppState>>,
    address: String,
) -> Result<AppStatusDto, String> {
    let normalized = address.trim().to_ascii_uppercase();
    let maybe_dev = {
        let mut pending = state
            .pending_devices
            .lock()
            .map_err(|_| "pending_devices mutex poisoned".to_string())?;
        pending
            .iter()
            .position(|d| d.address_formatted.eq_ignore_ascii_case(&normalized))
            .map(|pos| pending.remove(pos))
    };

    let Some(dev) = maybe_dev else {
        return Err("Selected controller is no longer pending approval. Scan again.".to_string());
    };

    state.trust_address(&dev.address_formatted);
    if let Ok(mut known) = state.known_devices.lock() {
        known.insert(dev.side, dev.clone());
    }
    state.set_last_error(None);

    let transport = state.transport.lock().await.clone();
    if let Err(err) = transport.connect(&dev).await {
        state.set_last_error(Some(err.to_string()));
    }

    let dto = state.snapshot();
    state.emit_status(&app);
    Ok(dto)
}

#[tauri::command]
pub async fn dismiss_pending_devices(
    app: AppHandle,
    state: State<'_, Arc<SharedAppState>>,
) -> Result<AppStatusDto, String> {
    if let Ok(mut pending) = state.pending_devices.lock() {
        pending.clear();
    }
    let dto = state.snapshot();
    state.emit_status(&app);
    Ok(dto)
}

#[tauri::command]
pub async fn forget_trusted_devices(
    app: AppHandle,
    state: State<'_, Arc<SharedAppState>>,
) -> Result<AppStatusDto, String> {
    if let Ok(mut trusted) = state.trusted_addresses.lock() {
        trusted.clear();
    }
    if let Ok(mut known) = state.known_devices.lock() {
        known.clear();
    }
    let dto = state.snapshot();
    state.emit_status(&app);
    Ok(dto)
}

#[tauri::command]
pub async fn set_button_layout(
    app: AppHandle,
    state: State<'_, Arc<SharedAppState>>,
    layout: ButtonLayout,
) -> Result<AppStatusDto, String> {
    let xinput = {
        let mut merger = state.merger.lock().expect("merger mutex poisoned");
        merger.set_layout(layout);
        merger.build_xinput_state()
    };
    if let Ok(mut vigem_guard) = state.vigem.lock() {
        if let Some(vigem) = vigem_guard.as_mut() {
            let _ = vigem.update(&xinput);
        }
    }
    let dto = state.snapshot();
    state.emit_status(&app);
    Ok(dto)
}

#[tauri::command]
pub async fn set_deadzone(
    app: AppHandle,
    state: State<'_, Arc<SharedAppState>>,
    deadzone_percent: f32,
) -> Result<AppStatusDto, String> {
    state
        .merger
        .lock()
        .expect("merger mutex poisoned")
        .set_deadzone(deadzone_percent);
    let dto = state.snapshot();
    state.emit_status(&app);
    Ok(dto)
}

#[tauri::command]
pub async fn set_inactivity_timeout(
    app: AppHandle,
    state: State<'_, Arc<SharedAppState>>,
    minutes: u32,
) -> Result<AppStatusDto, String> {
    state.inactivity_minutes.store(minutes, Ordering::Relaxed);
    let dto = state.snapshot();
    state.emit_status(&app);
    Ok(dto)
}

#[tauri::command]
pub async fn set_minimize_to_tray(
    app: AppHandle,
    state: State<'_, Arc<SharedAppState>>,
    enabled: bool,
) -> Result<AppStatusDto, String> {
    state.minimize_to_tray.store(enabled, Ordering::Relaxed);
    let dto = state.snapshot();
    state.emit_status(&app);
    Ok(dto)
}

#[tauri::command]
pub async fn set_rumble_enabled(
    app: AppHandle,
    state: State<'_, Arc<SharedAppState>>,
    enabled: bool,
) -> Result<AppStatusDto, String> {
    state.rumble_enabled.store(enabled, Ordering::Relaxed);
    if !enabled {
        let _ = state.rumble_tx.send(RumbleMotors::default());
    }
    let dto = state.snapshot();
    state.emit_status(&app);
    Ok(dto)
}

#[tauri::command]
pub async fn test_rumble(state: State<'_, Arc<SharedAppState>>) -> Result<(), String> {
    let transport = state.transport.lock().await.clone();
    let active_pkt = build_rumble_packet(180, 140, 1);
    let stop_pkt = build_rumble_packet(0, 0, 2);

    for side in [JoyConSide::Left, JoyConSide::Right] {
        let connected = state
            .merger
            .lock()
            .map(|m| m.is_connected(side))
            .unwrap_or(false);
        if connected {
            let _ = transport.send_rumble(side, &active_pkt).await;
        }
    }
    tokio::time::sleep(std::time::Duration::from_millis(280)).await;
    for side in [JoyConSide::Left, JoyConSide::Right] {
        let connected = state
            .merger
            .lock()
            .map(|m| m.is_connected(side))
            .unwrap_or(false);
        if connected {
            let _ = transport.send_rumble(side, &stop_pkt).await;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn set_transport_mode(
    app: AppHandle,
    state: State<'_, Arc<SharedAppState>>,
    mode: TransportMode,
) -> Result<AppStatusDto, String> {
    if state.current_transport_mode() == mode {
        return Ok(state.snapshot());
    }

    if mode == TransportMode::WinusbDirect {
        let has_compatible_ready = tokio::task::spawn_blocking(detect_winusb_dongles)
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .any(|d| d.compatible && d.winusb_ready);
        if !has_compatible_ready {
            return Err(
                "WinUSB Direct requires a compatible WinUSB-ready Bluetooth dongle (e.g. CSR8510 0A12:0001). Use BLE Native instead."
                    .to_string(),
            );
        }
    }

    state.swap_transport(&app, mode).await;
    let new_transport = state.transport.lock().await.clone();
    crate::spawn_transport_listener(app.clone(), Arc::clone(&state), new_transport);

    let dto = state.snapshot();
    state.emit_status(&app);
    Ok(dto)
}

#[tauri::command]
pub async fn sleep_controllers(
    app: AppHandle,
    state: State<'_, Arc<SharedAppState>>,
) -> Result<AppStatusDto, String> {
    state.sleep_all_controllers(&app).await?;
    Ok(state.snapshot())
}

#[tauri::command]
pub async fn list_winusb_dongles() -> Result<Vec<WinUsbDongleInfo>, String> {
    tokio::task::spawn_blocking(detect_winusb_dongles)
        .await
        .map_err(|e| e.to_string())
}

const ZADIG_DOWNLOAD_URL: &str =
    "https://github.com/pbatard/libwdi/releases/download/v1.5.1/zadig-2.9.exe";

fn zadig_local_path() -> Result<std::path::PathBuf, String> {
    let base = std::env::var("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .map_err(|_| "LOCALAPPDATA environment variable not found".to_string())?;
    Ok(base.join("JoyCon2Windows").join("tools").join("zadig-2.9.exe"))
}

#[tauri::command]
pub async fn check_zadig_installed() -> Result<bool, String> {
    let path = zadig_local_path()?;
    Ok(path.exists())
}

#[tauri::command]
pub async fn download_and_launch_zadig() -> Result<String, String> {
    #[cfg(windows)]
    {
        tokio::task::spawn_blocking(|| -> Result<String, String> {
            use std::process::Command;

            let exe_path = zadig_local_path()?;
            if let Some(parent) = exe_path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create tools directory: {e}"))?;
            }

            if !exe_path.exists() {
                let dest = exe_path.to_string_lossy().to_string();
                let ps_download = format!(
                    "[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; Invoke-WebRequest -Uri '{}' -OutFile '{}' -UseBasicParsing",
                    ZADIG_DOWNLOAD_URL,
                    dest.replace('\'', "''")
                );
                let output = Command::new("powershell")
                    .args(["-NoProfile", "-NonInteractive", "-Command", &ps_download])
                    .output()
                    .map_err(|e| format!("Failed to start PowerShell download: {e}"))?;

                if !output.status.success() || !exe_path.exists() {
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    return Err(format!("Failed to download Zadig: {}", stderr.trim()));
                }
            }

            // Launch Zadig via ShellExecute (Start-Process) so Windows prompts UAC cleanly
            let dest = exe_path.to_string_lossy().to_string();
            let ps_launch = format!("Start-Process -FilePath '{}'", dest.replace('\'', "''"));
            let status = Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-Command", &ps_launch])
                .status()
                .map_err(|e| format!("Failed to launch Zadig: {e}"))?;

            if !status.success() {
                return Err("Zadig launch was cancelled or failed.".to_string());
            }

            Ok("Zadig launched. Select your USB Bluetooth dongle, bind it to WinUSB, then click Scan USB.".to_string())
        })
        .await
        .map_err(|e| e.to_string())?
    }

    #[cfg(not(windows))]
    {
        Err("Zadig is only supported on Windows.".to_string())
    }
}

#[tauri::command]
pub async fn recheck_vigem(
    app: AppHandle,
    state: State<'_, Arc<SharedAppState>>,
) -> Result<AppStatusDto, String> {
    {
        let mut vigem_guard = state.vigem.lock().expect("vigem mutex poisoned");
        if vigem_guard.is_none() {
            match VirtualXbox360::connect(state.rumble_tx.clone()) {
                Ok(v) => {
                    *vigem_guard = Some(v);
                    state.vigem_installed.store(true, Ordering::Relaxed);
                }
                Err(_) => {
                    state
                        .vigem_installed
                        .store(VirtualXbox360::check_driver_installed(), Ordering::Relaxed);
                }
            }
        }
    }
    let dto = state.snapshot();
    state.emit_status(&app);
    Ok(dto)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trust_list_blocks_unknown_and_normalizes_approved_addresses() {
        let (state, _rx) = SharedAppState::new();
        assert!(!state.is_address_trusted("3c:a9:ab:c6:b5:75"));

        state.trust_address("3c:a9:ab:c6:b5:75");
        assert!(state.is_address_trusted("3C:A9:AB:C6:B5:75"));
        assert!(state.is_address_trusted("3c:a9:ab:c6:b5:75"));
        assert!(!state.is_address_trusted("AA:BB:CC:DD:EE:FF"));
    }
}
