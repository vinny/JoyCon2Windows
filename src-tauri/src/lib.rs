pub mod commands;
pub mod core;
pub mod transport;

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::watch;

use crate::commands::SharedAppState;
use crate::core::merger::XInputState;
use crate::core::protocol::{build_rumble_packet, parse_input_report, JoyConSide};
use crate::core::vigem::RumbleMotors;
use crate::transport::{JoyConTransport, TransportEvent};

/// Subscribes to a transport's event stream, feeding 63-byte packets into `ControllerMerger`
/// and `VirtualXbox360`, and handling resilient single-side disconnects + auto-reconnect.
pub fn spawn_transport_listener(
    app: AppHandle,
    state: Arc<SharedAppState>,
    transport: Arc<dyn JoyConTransport>,
) {
    let mut rx = transport.subscribe_events();
    let active_mode = transport.mode();

    tauri::async_runtime::spawn(async move {
        let mut last_ui_emit = Instant::now();
        let mut last_battery_left: Option<u8> = None;
        let mut last_battery_right: Option<u8> = None;
        let mut last_xinput: Option<XInputState> = None;

        loop {
            let event = match rx.recv().await {
                Ok(ev) => ev,
                Err(RecvError::Lagged(skipped)) => {
                    log::warn!("Transport event stream lagged by {skipped} packets; continuing");
                    continue;
                }
                Err(RecvError::Closed) => break,
            };

            // Stop listening if the user switched to a different transport mode
            if state.current_transport_mode() != active_mode {
                break;
            }

            match event {
                TransportEvent::Packet(pkt) => {
                    if let Ok(report) = parse_input_report(pkt.as_slice()) {
                        let xinput = {
                            let mut merger = state.merger.lock().expect("merger mutex poisoned");
                            merger.update_report(pkt.side, report)
                        };

                        // Only issue a ViGEmBus driver IOCTL when controller state actually changed
                        if last_xinput != Some(xinput) {
                            last_xinput = Some(xinput);
                            if let Ok(mut vigem_guard) = state.vigem.lock() {
                                if let Some(vigem) = vigem_guard.as_mut() {
                                    let _ = vigem.update(&xinput);
                                }
                            }
                        }

                        // Emit UI update only when battery changes or every 5 seconds max
                        let battery_changed = match pkt.side {
                            JoyConSide::Left => {
                                let changed = last_battery_left != Some(report.battery_percent);
                                last_battery_left = Some(report.battery_percent);
                                changed
                            }
                            JoyConSide::Right => {
                                let changed = last_battery_right != Some(report.battery_percent);
                                last_battery_right = Some(report.battery_percent);
                                changed
                            }
                        };

                        if battery_changed || last_ui_emit.elapsed() >= Duration::from_secs(5) {
                            last_ui_emit = Instant::now();
                            state.emit_status(&app);
                        }
                    }
                }
                TransportEvent::Connected(side) => {
                    if let Ok(mut merger) = state.merger.lock() {
                        merger.mark_connected(side);
                    }
                    state.emit_status(&app);
                }
                TransportEvent::Disconnected(side) => {
                    // Resilient disconnect: zero only the dropped side without tearing down Xbox 360 target
                    let xinput = {
                        let mut merger = state.merger.lock().expect("merger mutex poisoned");
                        merger.mark_disconnected(side);
                        merger.build_xinput_state()
                    };
                    last_xinput = Some(xinput);
                    if let Ok(mut vigem_guard) = state.vigem.lock() {
                        if let Some(vigem) = vigem_guard.as_mut() {
                            let _ = vigem.update(&xinput);
                        }
                    }
                    state.emit_status(&app);

                    // Attempt a non-blocking single-side reconnect in the background
                    let reconnect_state = Arc::clone(&state);
                    let reconnect_transport = Arc::clone(&transport);
                    tauri::async_runtime::spawn(async move {
                        tokio::time::sleep(Duration::from_secs(2)).await;
                        if reconnect_state.current_transport_mode() != active_mode {
                            return;
                        }
                        let maybe_device = reconnect_state
                            .known_devices
                            .lock()
                            .ok()
                            .and_then(|known| known.get(&side).cloned());
                        if let Some(device) = maybe_device {
                            let is_trusted =
                                reconnect_state.is_address_trusted(&device.address_formatted);
                            let is_connected = reconnect_state
                                .merger
                                .lock()
                                .map(|m| m.is_connected(side))
                                .unwrap_or(false);
                            if is_trusted && !is_connected {
                                let _ = reconnect_transport.connect(&device).await;
                            }
                        }
                    });
                }
                TransportEvent::Error(msg) => {
                    state.set_last_error(Some(msg));
                    state.emit_status(&app);
                }
            }
        }
    });
}

fn spawn_rumble_pump(state: Arc<SharedAppState>, mut rumble_rx: watch::Receiver<RumbleMotors>) {
    tauri::async_runtime::spawn(async move {
        let mut seq: u8 = 0;
        let mut was_active = false;
        let mut tick = tokio::time::interval(Duration::from_millis(40));

        loop {
            tokio::select! {
                changed = rumble_rx.changed() => {
                    if changed.is_err() {
                        break;
                    }
                }
                _ = tick.tick() => {}
            }

            let motors = *rumble_rx.borrow();
            let enabled = state.rumble_enabled.load(Ordering::Relaxed);
            let active = enabled && (motors.large_motor > 0 || motors.small_motor > 0);

            if !active && !was_active {
                continue;
            }
            was_active = active;

            let transport = state.transport.lock().await.clone();
            seq = (seq + 1) & 0x0F;

            let (left_connected, right_connected) = state
                .merger
                .lock()
                .map(|m| {
                    (
                        m.is_connected(JoyConSide::Left),
                        m.is_connected(JoyConSide::Right),
                    )
                })
                .unwrap_or((false, false));

            if left_connected {
                let pkt = if active {
                    build_rumble_packet(motors.large_motor, motors.small_motor / 2, seq)
                } else {
                    build_rumble_packet(0, 0, seq)
                };
                let _ = transport.send_rumble(JoyConSide::Left, &pkt).await;
            }

            if right_connected {
                let pkt = if active {
                    build_rumble_packet(motors.large_motor / 2, motors.small_motor, seq)
                } else {
                    build_rumble_packet(0, 0, seq)
                };
                let _ = transport.send_rumble(JoyConSide::Right, &pkt).await;
            }
        }
    });
}

fn spawn_inactivity_monitor(app: AppHandle, state: Arc<SharedAppState>) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(30));
        loop {
            interval.tick().await;
            let timeout_mins = state.inactivity_minutes.load(Ordering::Relaxed);
            if timeout_mins == 0 {
                continue;
            }
            let (any_connected, idle_for) = {
                let merger = state.merger.lock().expect("merger mutex poisoned");
                let any = merger.is_connected(JoyConSide::Left)
                    || merger.is_connected(JoyConSide::Right);
                (any, merger.last_activity().elapsed())
            };
            if any_connected && idle_for >= Duration::from_secs(u64::from(timeout_mins) * 60) {
                let _ = state.sleep_all_controllers(&app).await;
            }
        }
    });
}

fn setup_system_tray(app: &tauri::App) -> tauri::Result<()> {
    let open_item = MenuItem::with_id(app, "open", "Open JoyCon2Windows", true, None::<&str>)?;
    let sleep_item = MenuItem::with_id(app, "sleep", "Sleep Controllers", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open_item, &sleep_item, &quit_item])?;

    let mut builder = TrayIconBuilder::with_id("main-tray")
        .menu(&menu)
        .tooltip("JoyCon2Windows | Joy-Con L: -- | R: --")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
            "sleep" => {
                let state = app.state::<Arc<SharedAppState>>().inner().clone();
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = state.sleep_all_controllers(&handle).await;
                });
            }
            "quit" => {
                let state = app.state::<Arc<SharedAppState>>().inner().clone();
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = state.sleep_all_controllers(&handle).await;
                    handle.exit(0);
                });
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    env_logger::init();

    let (state_inner, rumble_rx) = SharedAppState::new();
    let shared_state = Arc::new(state_inner);

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .manage(Arc::clone(&shared_state))
        .setup(move |app| {
            setup_system_tray(app)?;

            // Honor --minimized launch argument from Windows autostart
            if std::env::args().any(|arg| arg == "--minimized") {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                }
            }

            let app_handle = app.handle().clone();
            let state_for_listener = Arc::clone(&shared_state);
            let initial_transport = tauri::async_runtime::block_on(async {
                state_for_listener.transport.lock().await.clone()
            });

            spawn_transport_listener(
                app_handle.clone(),
                Arc::clone(&shared_state),
                initial_transport,
            );
            spawn_rumble_pump(Arc::clone(&shared_state), rumble_rx);
            spawn_inactivity_monitor(app_handle, Arc::clone(&shared_state));

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<Arc<SharedAppState>>();
                if state.minimize_to_tray.load(Ordering::Relaxed) {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::apply_preferences,
            commands::scan_and_connect,
            commands::approve_pending_device,
            commands::dismiss_pending_devices,
            commands::forget_trusted_devices,
            commands::set_button_layout,
            commands::set_deadzone,
            commands::set_inactivity_timeout,
            commands::set_minimize_to_tray,
            commands::set_rumble_enabled,
            commands::test_rumble,
            commands::set_transport_mode,
            commands::sleep_controllers,
            commands::list_winusb_dongles,
            commands::check_zadig_installed,
            commands::download_and_launch_zadig,
            commands::recheck_vigem,
        ])
        .run(tauri::generate_context!())
        .expect("error while running JoyCon2Windows");
}
