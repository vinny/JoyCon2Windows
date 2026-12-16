use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};
use tokio::sync::Mutex;

use crate::core::merger::{ButtonLayout, ControllerMerger};
use crate::core::protocol::{build_sleep_command, JoyConSide};
use crate::core::vigem::{VirtualXbox360, VIGEMBUS_DOWNLOAD_URL};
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
    pub vigem_installed: bool,
    pub vigem_download_url: String,
    pub scanning: bool,
    pub last_error: Option<String>,
}

pub struct SharedAppState {
    pub merger: Mutex<ControllerMerger>,
    pub vigem: Mutex<Option<VirtualXbox360>>,
    pub vigem_installed: Mutex<bool>,
    pub transport: Mutex<Arc<dyn JoyConTransport>>,
    pub transport_mode: Mutex<TransportMode>,
    pub known_devices: Mutex<HashMap<JoyConSide, DiscoveredDevice>>,
    pub inactivity_minutes: Mutex<u32>,
    pub minimize_to_tray: Mutex<bool>,
    pub scanning: Mutex<bool>,
    pub last_error: Mutex<Option<String>>,
}

impl SharedAppState {
    pub fn new() -> Self {
        let (vigem, vigem_installed) = match VirtualXbox360::connect() {
            Ok(v) => (Some(v), true),
            Err(_) => (None, VirtualXbox360::check_driver_installed()),
        };

        let transport: Arc<dyn JoyConTransport> = Arc::new(WinRtBleTransport::new());

        Self {
            merger: Mutex::new(ControllerMerger::default()),
            vigem: Mutex::new(vigem),
            vigem_installed: Mutex::new(vigem_installed),
            transport: Mutex::new(transport),
            transport_mode: Mutex::new(TransportMode::BleNative),
            known_devices: Mutex::new(HashMap::new()),
            inactivity_minutes: Mutex::new(15),
            minimize_to_tray: Mutex::new(true),
            scanning: Mutex::new(false),
            last_error: Mutex::new(None),
        }
    }

    pub async fn snapshot(&self) -> AppStatusDto {
        let merger = self.merger.lock().await;
        let known = self.known_devices.lock().await;
        let transport_mode = *self.transport_mode.lock().await;
        let inactivity_minutes = *self.inactivity_minutes.lock().await;
        let minimize_to_tray = *self.minimize_to_tray.lock().await;
        let vigem_installed = *self.vigem_installed.lock().await;
        let scanning = *self.scanning.lock().await;
        let last_error = self.last_error.lock().await.clone();

        AppStatusDto {
            left: SideStatusDto {
                connected: merger.is_connected(JoyConSide::Left),
                battery_percent: merger.battery(JoyConSide::Left),
                is_charging: merger.is_charging(JoyConSide::Left),
                address: known
                    .get(&JoyConSide::Left)
                    .map(|d| d.address_formatted.clone()),
            },
            right: SideStatusDto {
                connected: merger.is_connected(JoyConSide::Right),
                battery_percent: merger.battery(JoyConSide::Right),
                is_charging: merger.is_charging(JoyConSide::Right),
                address: known
                    .get(&JoyConSide::Right)
                    .map(|d| d.address_formatted.clone()),
            },
            layout: merger.layout(),
            transport_mode,
            nominal_hz: transport_mode.nominal_hz(),
            deadzone_percent: merger.deadzone(),
            inactivity_minutes,
            minimize_to_tray,
            vigem_installed,
            vigem_download_url: VIGEMBUS_DOWNLOAD_URL.to_string(),
            scanning,
            last_error,
        }
    }

    pub async fn emit_status(&self, app: &AppHandle) {
        let dto = self.snapshot().await;
        update_tray_tooltip(app, &dto);
        let _ = app.emit(EVENT_STATUS_UPDATE, dto);
    }

    pub async fn sleep_all_controllers(&self, app: &AppHandle) -> Result<(), String> {
        let transport = self.transport.lock().await.clone();
        let sleep_cmd = build_sleep_command();
        for side in [JoyConSide::Left, JoyConSide::Right] {
            let connected = self.merger.lock().await.is_connected(side);
            if connected {
                let _ = transport.send_command(side, &sleep_cmd).await;
                let _ = transport.disconnect(side).await;
                self.merger.lock().await.mark_disconnected(side);
            }
        }
        // Zero out virtual Xbox 360 state after sleeping both controllers
        let zero_state = self.merger.lock().await.build_xinput_state();
        if let Some(vigem) = self.vigem.lock().await.as_mut() {
            let _ = vigem.update(&zero_state);
        }
        self.emit_status(app).await;
        Ok(())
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
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn scan_and_connect(
    app: AppHandle,
    state: State<'_, Arc<SharedAppState>>,
) -> Result<AppStatusDto, String> {
    {
        *state.scanning.lock().await = true;
        *state.last_error.lock().await = None;
    }
    state.emit_status(&app).await;

    let transport = state.transport.lock().await.clone();
    let scan_result = transport.scan(4500).await;

    match scan_result {
        Ok(devices) => {
            if devices.is_empty() {
                *state.last_error.lock().await = Some(
                    "No Joy-Con 2 found. Hold the SYNC button on the rail until the LEDs flash."
                        .to_string(),
                );
            } else {
                for dev in devices {
                    state.known_devices.lock().await.insert(dev.side, dev.clone());
                    if let Err(err) = transport.connect(&dev).await {
                        *state.last_error.lock().await = Some(err.to_string());
                    }
                }
            }
        }
        Err(err) => {
            *state.last_error.lock().await = Some(err.to_string());
        }
    }

    *state.scanning.lock().await = false;
    let dto = state.snapshot().await;
    state.emit_status(&app).await;
    Ok(dto)
}

#[tauri::command]
pub async fn set_button_layout(
    app: AppHandle,
    state: State<'_, Arc<SharedAppState>>,
    layout: ButtonLayout,
) -> Result<AppStatusDto, String> {
    state.merger.lock().await.set_layout(layout);
    let xinput = state.merger.lock().await.build_xinput_state();
    if let Some(vigem) = state.vigem.lock().await.as_mut() {
        let _ = vigem.update(&xinput);
    }
    let dto = state.snapshot().await;
    state.emit_status(&app).await;
    Ok(dto)
}

#[tauri::command]
pub async fn set_deadzone(
    app: AppHandle,
    state: State<'_, Arc<SharedAppState>>,
    deadzone_percent: f32,
) -> Result<AppStatusDto, String> {
    state.merger.lock().await.set_deadzone(deadzone_percent);
    let dto = state.snapshot().await;
    state.emit_status(&app).await;
    Ok(dto)
}

#[tauri::command]
pub async fn set_inactivity_timeout(
    app: AppHandle,
    state: State<'_, Arc<SharedAppState>>,
    minutes: u32,
) -> Result<AppStatusDto, String> {
    *state.inactivity_minutes.lock().await = minutes;
    let dto = state.snapshot().await;
    state.emit_status(&app).await;
    Ok(dto)
}

#[tauri::command]
pub async fn set_minimize_to_tray(
    app: AppHandle,
    state: State<'_, Arc<SharedAppState>>,
    enabled: bool,
) -> Result<AppStatusDto, String> {
    *state.minimize_to_tray.lock().await = enabled;
    let dto = state.snapshot().await;
    state.emit_status(&app).await;
    Ok(dto)
}

#[tauri::command]
pub async fn set_transport_mode(
    app: AppHandle,
    state: State<'_, Arc<SharedAppState>>,
    mode: TransportMode,
) -> Result<AppStatusDto, String> {
    let current = *state.transport_mode.lock().await;
    if current == mode {
        return Ok(state.snapshot().await);
    }

    // Disconnect active controllers cleanly before swapping transport implementation
    let old_transport = state.transport.lock().await.clone();
    for side in [JoyConSide::Left, JoyConSide::Right] {
        let _ = old_transport.disconnect(side).await;
        state.merger.lock().await.mark_disconnected(side);
    }

    let new_transport: Arc<dyn JoyConTransport> = match mode {
        TransportMode::BleNative => Arc::new(WinRtBleTransport::new()),
        TransportMode::WinusbDirect => Arc::new(WinUsbHciTransport::new()),
    };

    *state.transport.lock().await = Arc::clone(&new_transport);
    *state.transport_mode.lock().await = mode;
    *state.last_error.lock().await = None;

    crate::spawn_transport_listener(app.clone(), Arc::clone(&state), new_transport);

    let dto = state.snapshot().await;
    state.emit_status(&app).await;
    Ok(dto)
}

#[tauri::command]
pub async fn sleep_controllers(
    app: AppHandle,
    state: State<'_, Arc<SharedAppState>>,
) -> Result<AppStatusDto, String> {
    state.sleep_all_controllers(&app).await?;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn list_winusb_dongles() -> Result<Vec<WinUsbDongleInfo>, String> {
    Ok(detect_winusb_dongles())
}

#[tauri::command]
pub async fn recheck_vigem(
    app: AppHandle,
    state: State<'_, Arc<SharedAppState>>,
) -> Result<AppStatusDto, String> {
    let mut vigem_guard = state.vigem.lock().await;
    if vigem_guard.is_none() {
        match VirtualXbox360::connect() {
            Ok(v) => {
                *vigem_guard = Some(v);
                *state.vigem_installed.lock().await = true;
            }
            Err(_) => {
                *state.vigem_installed.lock().await = VirtualXbox360::check_driver_installed();
            }
        }
    }
    drop(vigem_guard);
    let dto = state.snapshot().await;
    state.emit_status(&app).await;
    Ok(dto)
}
