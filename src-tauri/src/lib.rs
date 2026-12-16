pub mod commands;
pub mod core;
pub mod transport;

use std::sync::Arc;
use std::time::{Duration, Instant};

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;

use crate::commands::SharedAppState;
use crate::core::protocol::{parse_input_report, JoyConSide};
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

        while let Ok(event) = rx.recv().await {
            // Stop listening if the user switched to a different transport mode
            if *state.transport_mode.lock().await != active_mode {
                break;
            }

            match event {
                TransportEvent::Packet(pkt) => {
                    if let Ok(report) = parse_input_report(&pkt.raw) {
                        let xinput = {
                            let mut merger = state.merger.lock().await;
                            merger.update_report(pkt.side, report)
                        };

                        if let Some(vigem) = state.vigem.lock().await.as_mut() {
                            let _ = vigem.update(&xinput);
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
                            state.emit_status(&app).await;
                        }
                    }
                }
                TransportEvent::Connected(side) => {
                    state.merger.lock().await.mark_connected(side);
                    state.emit_status(&app).await;
                }
                TransportEvent::Disconnected(side) => {
                    // Resilient disconnect: zero only the dropped side without tearing down Xbox 360 target
                    let xinput = {
                        let mut merger = state.merger.lock().await;
                        merger.mark_disconnected(side);
                        merger.build_xinput_state()
                    };
                    if let Some(vigem) = state.vigem.lock().await.as_mut() {
                        let _ = vigem.update(&xinput);
                    }
                    state.emit_status(&app).await;

                    // Attempt a non-blocking single-side reconnect in the background
                    let reconnect_state = Arc::clone(&state);
                    let reconnect_transport = Arc::clone(&transport);
                    tauri::async_runtime::spawn(async move {
                        tokio::time::sleep(Duration::from_secs(2)).await;
                        if *reconnect_state.transport_mode.lock().await != active_mode {
                            return;
                        }
                        let maybe_device = reconnect_state.known_devices.lock().await.get(&side).cloned();
                        if let Some(device) = maybe_device {
                            if !reconnect_state.merger.lock().await.is_connected(side) {
                                let _ = reconnect_transport.connect(&device).await;
                            }
                        }
                    });
                }
                TransportEvent::Error(msg) => {
                    *state.last_error.lock().await = Some(msg);
                    state.emit_status(&app).await;
                }
            }
        }
    });
}

fn spawn_inactivity_monitor(app: AppHandle, state: Arc<SharedAppState>) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(30));
        loop {
            interval.tick().await;
            let timeout_mins = *state.inactivity_minutes.lock().await;
            if timeout_mins == 0 {
                continue;
            }
            let (any_connected, idle_for) = {
                let merger = state.merger.lock().await;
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
                app.exit(0);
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

    let shared_state = Arc::new(SharedAppState::new());

    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .manage(Arc::clone(&shared_state))
        .setup(move |app| {
            setup_system_tray(app)?;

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
            spawn_inactivity_monitor(app_handle, Arc::clone(&shared_state));

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<Arc<SharedAppState>>();
                let should_minimize =
                    tauri::async_runtime::block_on(async { *state.minimize_to_tray.lock().await });
                if should_minimize {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::scan_and_connect,
            commands::set_button_layout,
            commands::set_deadzone,
            commands::set_inactivity_timeout,
            commands::set_minimize_to_tray,
            commands::set_transport_mode,
            commands::sleep_controllers,
            commands::list_winusb_dongles,
            commands::recheck_vigem,
        ])
        .run(tauri::generate_context!())
        .expect("error while running JoyCon2Windows");
}
