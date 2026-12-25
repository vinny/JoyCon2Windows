use std::collections::HashMap;
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::{broadcast, Mutex};

use crate::core::protocol::{
    build_activate_features_command, build_enable_features_command, build_player_led_command,
    JoyConSide, JOYCON2_CMD_RESPONSE_UUID, JOYCON2_INPUT_UUID, JOYCON2_OUTPUT_UUID,
    JOYCON2_RUMBLE_RIGHT_UUID, JOYCON2_RUMBLE_UUID, JOYCON2_SERVICE_UUID, NINTENDO_MANUFACTURER_ID,
};
use crate::transport::{
    DiscoveredDevice, JoyConTransport, TransportError, TransportEvent, TransportMode,
    TransportPacket,
};

#[cfg(windows)]
use windows::{
    core::GUID,
    Devices::Bluetooth::{
        Advertisement::{
            BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher,
            BluetoothLEScanningMode,
        },
        BluetoothAddressType, BluetoothCacheMode, BluetoothConnectionStatus, BluetoothLEDevice,
        BluetoothLEPreferredConnectionParameters, BluetoothLEPreferredConnectionParametersRequest,
    },
    Devices::Bluetooth::GenericAttributeProfile::{
        GattCharacteristic, GattClientCharacteristicConfigurationDescriptorValue,
        GattCommunicationStatus, GattDeviceService, GattSession, GattValueChangedEventArgs,
        GattWriteOption,
    },
    Foundation::{EventRegistrationToken, TypedEventHandler},
    Storage::Streams::{DataReader, DataWriter},
};

#[cfg(windows)]
fn uuid_to_guid(uuid: uuid::Uuid) -> GUID {
    let (d1, d2, d3, d4) = uuid.as_fields();
    GUID::from_values(d1, d2, d3, *d4)
}

#[cfg(windows)]
struct BleSideSession {
    _device: BluetoothLEDevice,
    _service: GattDeviceService,
    _gatt_session: Option<GattSession>,
    _conn_params_req: Option<BluetoothLEPreferredConnectionParametersRequest>,
    _cmd_resp_char: Option<(GattCharacteristic, EventRegistrationToken)>,
    input_char: GattCharacteristic,
    output_char: GattCharacteristic,
    rumble_char: Option<GattCharacteristic>,
    value_changed_token: EventRegistrationToken,
    status_changed_token: EventRegistrationToken,
}

#[cfg(not(windows))]
struct BleSideSession;

/// Windows WinRT BLE Native transport (~70 Hz with `ThroughputOptimized` connection parameters).
pub struct WinRtBleTransport {
    events_tx: broadcast::Sender<TransportEvent>,
    sessions: Arc<Mutex<HashMap<JoyConSide, BleSideSession>>>,
}

impl Default for WinRtBleTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl WinRtBleTransport {
    pub fn new() -> Self {
        let (events_tx, _) = broadcast::channel(512);
        Self {
            events_tx,
            sessions: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

#[async_trait]
impl JoyConTransport for WinRtBleTransport {
    fn mode(&self) -> TransportMode {
        TransportMode::BleNative
    }

    #[cfg(windows)]
    async fn scan(&self, timeout_ms: u64) -> Result<Vec<DiscoveredDevice>, TransportError> {
        let clamped_ms = timeout_ms.clamp(1000, 15000);
        tokio::task::spawn_blocking(move || -> Result<Vec<DiscoveredDevice>, TransportError> {
            let watcher = BluetoothLEAdvertisementWatcher::new()
                .map_err(|e| TransportError::AdapterUnavailable(e.to_string()))?;
            watcher
                .SetScanningMode(BluetoothLEScanningMode::Active)
                .map_err(|e| TransportError::AdapterUnavailable(e.to_string()))?;
            let _ = watcher.SetAllowExtendedAdvertisements(true);

            let found: Arc<StdMutex<HashMap<u64, DiscoveredDevice>>> =
                Arc::new(StdMutex::new(HashMap::new()));
            let total_packets = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let nintendo_packets = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let found_cb = Arc::clone(&found);
            let total_cb = Arc::clone(&total_packets);
            let nintendo_cb = Arc::clone(&nintendo_packets);
            let target_service_guid = uuid_to_guid(JOYCON2_SERVICE_UUID);

            let handler = TypedEventHandler::<
                BluetoothLEAdvertisementWatcher,
                BluetoothLEAdvertisementReceivedEventArgs,
            >::new(move |_watcher, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                total_cb.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let addr = args.BluetoothAddress()?;
                let addr_type = args
                    .BluetoothAddressType()
                    .unwrap_or(BluetoothAddressType::Public);
                let is_random = addr_type == BluetoothAddressType::Random;
                let rssi = args.RawSignalStrengthInDBm()?;
                let adv = args.Advertisement()?;
                let local_name = adv.LocalName()?.to_string_lossy();

                let mut matches_service = false;
                if let Ok(uuids) = adv.ServiceUuids() {
                    for guid in uuids {
                        if guid == target_service_guid {
                            matches_service = true;
                            break;
                        }
                    }
                }

                let mut matches_nintendo_mfg = false;
                let mut mfg_side_hint: Option<JoyConSide> = None;
                if let Ok(mfg_sections) = adv.ManufacturerData() {
                    for section in mfg_sections {
                        if let Ok(company_id) = section.CompanyId() {
                            if company_id == NINTENDO_MANUFACTURER_ID {
                                matches_nintendo_mfg = true;
                                nintendo_cb.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                if let Ok(buf) = section.Data() {
                                    if let Ok(reader) = DataReader::FromBuffer(&buf) {
                                        let len =
                                            reader.UnconsumedBufferLength().unwrap_or(0) as usize;
                                        if len > 0 {
                                            let mut bytes = vec![0u8; len];
                                            if reader.ReadBytes(&mut bytes).is_ok() {
                                                log::debug!(
                                                    "[BLE SCAN] Nintendo 0x0553 addr={} rssi={} name={:?} data={:02X?}",
                                                    DiscoveredDevice::format_ble_address(addr),
                                                    rssi,
                                                    local_name,
                                                    bytes
                                                );
                                                // Switch 2 Product IDs in Manufacturer Data (LE):
                                                // 0x2067 (67 20) = Joy-Con 2 (Left)
                                                // 0x2066 (66 20) = Joy-Con 2 (Right)
                                                if bytes.windows(2).any(|w| w == [0x67, 0x20] || w == [0x20, 0x67]) {
                                                    mfg_side_hint = Some(JoyConSide::Left);
                                                } else if bytes.windows(2).any(|w| w == [0x66, 0x20] || w == [0x20, 0x66]) {
                                                    mfg_side_hint = Some(JoyConSide::Right);
                                                } else if bytes.contains(&0x67) {
                                                    mfg_side_hint = Some(JoyConSide::Left);
                                                } else if bytes.contains(&0x66) {
                                                    mfg_side_hint = Some(JoyConSide::Right);
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                let side = JoyConSide::from_name(&local_name).or(mfg_side_hint);
                // Require Nintendo manufacturer ID (0x0553) or Joy-Con 2 GATT service UUID
                // rather than trusting an arbitrary spoofed LocalName alone.
                if (matches_service || matches_nintendo_mfg) && side.is_some() {
                    if let Some(side) = side {
                        let display_name = if local_name.is_empty() {
                            match side {
                                JoyConSide::Left => "Joy-Con 2 (L)".to_string(),
                                JoyConSide::Right => "Joy-Con 2 (R)".to_string(),
                            }
                        } else {
                            local_name
                        };
                        if let Ok(mut map) = found_cb.lock() {
                            map.insert(
                                addr,
                                DiscoveredDevice {
                                    address: addr,
                                    address_formatted: DiscoveredDevice::format_ble_address(addr),
                                    address_is_random: is_random,
                                    name: display_name,
                                    side,
                                    rssi,
                                },
                            );
                        }
                    }
                }
                Ok(())
            });

            let token = watcher
                .Received(&handler)
                .map_err(|e| TransportError::AdapterUnavailable(e.to_string()))?;
            watcher
                .Start()
                .map_err(|e| TransportError::AdapterUnavailable(e.to_string()))?;

            std::thread::sleep(Duration::from_millis(clamped_ms));

            let _ = watcher.Stop();
            let _ = watcher.RemoveReceived(token);

            let total_seen = total_packets.load(std::sync::atomic::Ordering::Relaxed);
            let nintendo_seen = nintendo_packets.load(std::sync::atomic::Ordering::Relaxed);
            log::debug!(
                "[BLE SCAN] Finished: total_ble_packets={total_seen}, nintendo_0553_packets={nintendo_seen}"
            );

            let devices: Vec<DiscoveredDevice> = found
                .lock()
                .map(|map| map.values().cloned().collect())
                .unwrap_or_default();

            if devices.is_empty() && total_seen == 0 {
                return Err(TransportError::AdapterUnavailable(
                    "No BLE advertisements received at all. Check that Windows Bluetooth is turned ON.".to_string(),
                ));
            }

            Ok(devices)
        })
        .await
        .map_err(|e| TransportError::AdapterUnavailable(e.to_string()))?
    }

    #[cfg(not(windows))]
    async fn scan(&self, _timeout_ms: u64) -> Result<Vec<DiscoveredDevice>, TransportError> {
        Err(TransportError::AdapterUnavailable(
            "WinRT BLE is only supported on Windows".to_string(),
        ))
    }

    #[cfg(windows)]
    async fn connect(&self, device_info: &DiscoveredDevice) -> Result<(), TransportError> {
        let side = device_info.side;
        let address = device_info.address;
        let is_random = device_info.address_is_random;
        let addr_str = device_info.address_formatted.clone();

        // Clean up any stale session for this side first
        let _ = self.disconnect(side).await;

        // Run WinRT async operations on a blocking worker thread so Tokio's async executor stays free.
        let events_tx = self.events_tx.clone();
        let session = tokio::task::spawn_blocking(move || -> Result<BleSideSession, TransportError> {
            let addr_type = if is_random {
                BluetoothAddressType::Random
            } else {
                BluetoothAddressType::Public
            };
            log::info!(
                "[BLE CONNECT] Connecting to {:?} at {} (type={:?})",
                side, addr_str, addr_type
            );

            let device = BluetoothLEDevice::FromBluetoothAddressWithBluetoothAddressTypeAsync(
                address,
                addr_type,
            )
            .and_then(|op| op.get())
            .or_else(|_| {
                BluetoothLEDevice::FromBluetoothAddressAsync(address).and_then(|op| op.get())
            })
            .map_err(|e| {
                log::warn!("[BLE CONNECT] FromBluetoothAddress failed: {e}");
                TransportError::ConnectionFailed(e.to_string())
            })?;

            // Keep the unpaired BLE connection alive on Windows via GattSession::SetMaintainConnection(true)
            let gatt_session = device
                .BluetoothDeviceId()
                .ok()
                .and_then(|id| GattSession::FromDeviceIdAsync(&id).ok())
                .and_then(|op| op.get().ok());
            if let Some(ref gs) = gatt_session {
                let res = gs.SetMaintainConnection(true);
                log::debug!("[BLE CONNECT] SetMaintainConnection(true): {:?}", res);
            }

            // Request ThroughputOptimized connection parameters (~70 Hz on Windows 11).
            // Keep the request handle alive in BleSideSession so Windows honors it.
            let conn_params_req = BluetoothLEPreferredConnectionParameters::ThroughputOptimized()
                .ok()
                .and_then(|params| device.RequestPreferredConnectionParameters(&params).ok());
            log::debug!("[BLE CONNECT] ThroughputOptimized: {:?}", conn_params_req.is_some());

            let service_guid = uuid_to_guid(JOYCON2_SERVICE_UUID);
            let services_result = device
                .GetGattServicesWithCacheModeAsync(BluetoothCacheMode::Uncached)
                .and_then(|op| op.get())
                .map_err(|e| {
                    log::warn!("[BLE CONNECT] GetGattServicesAsync failed: {e}");
                    TransportError::GattMissing(e.to_string())
                })?;

            let gatt_status = services_result.Status().ok();
            log::debug!("[BLE CONNECT] GATT services status: {:?}", gatt_status);
            if gatt_status != Some(GattCommunicationStatus::Success) {
                return Err(TransportError::GattMissing(format!(
                    "GATT discovery failed with status {:?}",
                    gatt_status
                )));
            }

            let services = services_result
                .Services()
                .map_err(|e| TransportError::GattMissing(e.to_string()))?;

            let mut target_service = None;
            for i in 0..services.Size().unwrap_or(0) {
                if let Ok(svc) = services.GetAt(i) {
                    if let Ok(uuid) = svc.Uuid() {
                        log::debug!("[BLE CONNECT] Found GATT service: {:?}", uuid);
                        if uuid == service_guid {
                            target_service = Some(svc);
                        }
                    }
                }
            }

            let service = target_service.ok_or_else(|| {
                TransportError::GattMissing(
                    "Joy-Con 2 primary GATT service (...7fd0) not found on device".to_string(),
                )
            })?;

            // Enumerate all characteristics on the Joy-Con 2 service
            let chars_res = service
                .GetCharacteristicsWithCacheModeAsync(BluetoothCacheMode::Uncached)
                .and_then(|op| op.get())
                .map_err(|e| TransportError::GattMissing(e.to_string()))?;
            let chars = chars_res
                .Characteristics()
                .map_err(|e| TransportError::GattMissing(e.to_string()))?;

            let input_guid = uuid_to_guid(JOYCON2_INPUT_UUID);
            let output_guid = uuid_to_guid(JOYCON2_OUTPUT_UUID);
            let cmd_resp_guid = uuid_to_guid(JOYCON2_CMD_RESPONSE_UUID);
            let rumble_guid = uuid_to_guid(JOYCON2_RUMBLE_UUID);
            let rumble_right_guid = uuid_to_guid(JOYCON2_RUMBLE_RIGHT_UUID);
            let mut input_char = None;
            let mut output_char = None;
            let mut cmd_resp_char = None;
            let mut rumble_char = None;

            for i in 0..chars.Size().unwrap_or(0) {
                if let Ok(ch) = chars.GetAt(i) {
                    if let Ok(uuid) = ch.Uuid() {
                        if uuid == input_guid {
                            input_char = Some(ch);
                        } else if uuid == output_guid {
                            output_char = Some(ch);
                        } else if uuid == cmd_resp_guid {
                            cmd_resp_char = Some(ch);
                        } else if uuid == rumble_guid || uuid == rumble_right_guid {
                            rumble_char = Some(ch);
                        }
                    }
                }
            }

            let input_char = input_char.ok_or_else(|| {
                TransportError::GattMissing(
                    "Joy-Con 2 input characteristic (...fd2) not found".to_string(),
                )
            })?;
            let output_char = output_char.ok_or_else(|| {
                TransportError::GattMissing(
                    "Joy-Con 2 command characteristic (649d4ac9-...f005) not found".to_string(),
                )
            })?;

            // Subscribe to input report notifications
            let tx_notify = events_tx.clone();
            let logged_first = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let value_handler =
                TypedEventHandler::<GattCharacteristic, GattValueChangedEventArgs>::new(
                    move |_sender, args| {
                        let Some(args) = args else {
                            return Ok(());
                        };
                        let buf = args.CharacteristicValue()?;
                        let reader = DataReader::FromBuffer(&buf)?;
                        let len = (reader.UnconsumedBufferLength()? as usize).min(64);
                        if len > 0 {
                            let mut raw = [0u8; 64];
                            reader.ReadBytes(&mut raw[..len])?;
                            if !logged_first.swap(true, std::sync::atomic::Ordering::Relaxed) {
                                log::debug!(
                                    "[BLE INPUT] First packet from {:?} (len={}): {:02X?}",
                                    side,
                                    len,
                                    &raw[..len]
                                );
                            }
                            let _ = tx_notify.send(TransportEvent::Packet(TransportPacket {
                                side,
                                raw,
                                len: len as u8,
                            }));
                        }
                        Ok(())
                    },
                );
            let value_changed_token = input_char
                .ValueChanged(&value_handler)
                .map_err(|e| TransportError::ConnectionFailed(e.to_string()))?;

            let cccd_status = input_char
                .WriteClientCharacteristicConfigurationDescriptorAsync(
                    GattClientCharacteristicConfigurationDescriptorValue::Notify,
                )
                .and_then(|op| op.get())
                .map_err(|e| TransportError::ConnectionFailed(e.to_string()))?;

            log::debug!("[BLE CONNECT] CCCD Notify status: {:?}", cccd_status);
            if cccd_status != GattCommunicationStatus::Success {
                let _ = input_char.RemoveValueChanged(value_changed_token);
                return Err(TransportError::ConnectionFailed(format!(
                    "failed to enable GATT Notify (status: {:?})",
                    cccd_status
                )));
            }

            // Monitor connection status for resilient single-side disconnect detection
            let tx_status = events_tx.clone();
            let status_handler =
                TypedEventHandler::<BluetoothLEDevice, windows::core::IInspectable>::new(
                    move |sender, _args| {
                        if let Some(dev) = sender {
                            if let Ok(status) = dev.ConnectionStatus() {
                                log::info!("[BLE STATUS] {:?} -> {:?}", side, status);
                                if status == BluetoothConnectionStatus::Disconnected {
                                    let _ = tx_status.send(TransportEvent::Disconnected(side));
                                }
                            }
                        }
                        Ok(())
                    },
                );
            let status_changed_token = device
                .ConnectionStatusChanged(&status_handler)
                .map_err(|e| TransportError::ConnectionFailed(e.to_string()))?;

            // Subscribe to command response notifications (c765a961-...) so the controller can ACK init commands
            let cmd_resp_handle = if let Some(resp_ch) = cmd_resp_char {
                let resp_handler =
                    TypedEventHandler::<GattCharacteristic, GattValueChangedEventArgs>::new(
                        move |_sender, args| {
                            if let Some(args) = args {
                                if let Ok(buf) = args.CharacteristicValue() {
                                    if let Ok(reader) = DataReader::FromBuffer(&buf) {
                                        let len =
                                            reader.UnconsumedBufferLength().unwrap_or(0) as usize;
                                        if len > 0 {
                                            let mut raw = vec![0u8; len];
                                            if reader.ReadBytes(&mut raw).is_ok() {
                                                log::debug!(
                                                    "[BLE CMD RESP] {:?} (len={}): {:02X?}",
                                                    side,
                                                    len,
                                                    &raw[..len.min(16)]
                                                );
                                            }
                                        }
                                    }
                                }
                            }
                            Ok(())
                        },
                    );
                if let Ok(tok) = resp_ch.ValueChanged(&resp_handler) {
                    let _ = resp_ch
                        .WriteClientCharacteristicConfigurationDescriptorAsync(
                            GattClientCharacteristicConfigurationDescriptorValue::Notify,
                        )
                        .and_then(|op| op.get());
                    Some((resp_ch, tok))
                } else {
                    None
                }
            } else {
                None
            };

            // 1) Set Player 1 LEDs first (8-byte payload) to complete pairing state & stop SYNC timeout
            let led_cmd = build_player_led_command(0x01);
            let _ = write_characteristic_without_response(&output_char, &led_cmd);
            std::thread::sleep(Duration::from_millis(80));

            // 2) Configure feature mask (buttons + analog sticks + rumble; IMU & mouse disabled)
            let enable_cmd = build_enable_features_command(true);
            let _ = write_characteristic_without_response(&output_char, &enable_cmd);
            std::thread::sleep(Duration::from_millis(120));

            // 3) Activate configured features
            let activate_cmd = build_activate_features_command(true);
            let _ = write_characteristic_without_response(&output_char, &activate_cmd);

            log::info!("[BLE CONNECT] Successfully connected {:?}!", side);

            Ok(BleSideSession {
                _device: device,
                _service: service,
                _gatt_session: gatt_session,
                _conn_params_req: conn_params_req,
                _cmd_resp_char: cmd_resp_handle,
                input_char,
                output_char,
                rumble_char,
                value_changed_token,
                status_changed_token,
            })
        })
        .await
        .map_err(|e| TransportError::ConnectionFailed(e.to_string()))??;

        let mut sessions = self.sessions.lock().await;
        sessions.insert(side, session);
        let _ = self.events_tx.send(TransportEvent::Connected(side));
        Ok(())
    }

    #[cfg(not(windows))]
    async fn connect(&self, _device: &DiscoveredDevice) -> Result<(), TransportError> {
        Err(TransportError::AdapterUnavailable(
            "WinRT BLE is only supported on Windows".to_string(),
        ))
    }

    #[cfg(windows)]
    async fn disconnect(&self, side: JoyConSide) -> Result<(), TransportError> {
        let removed = {
            let mut sessions = self.sessions.lock().await;
            sessions.remove(&side)
        };
        if let Some(session) = removed {
            let _ = tokio::task::spawn_blocking(move || {
                // Disable Notify CCCD descriptors so Windows releases the GATT handles cleanly
                let _ = session
                    .input_char
                    .WriteClientCharacteristicConfigurationDescriptorAsync(
                        GattClientCharacteristicConfigurationDescriptorValue::None,
                    )
                    .and_then(|op| op.get());
                let _ = session
                    .input_char
                    .RemoveValueChanged(session.value_changed_token);

                if let Some((resp_ch, tok)) = session._cmd_resp_char {
                    let _ = resp_ch
                        .WriteClientCharacteristicConfigurationDescriptorAsync(
                            GattClientCharacteristicConfigurationDescriptorValue::None,
                        )
                        .and_then(|op| op.get());
                    let _ = resp_ch.RemoveValueChanged(tok);
                }

                let _ = session
                    ._device
                    .RemoveConnectionStatusChanged(session.status_changed_token);

                // Drop ThroughputOptimized request before closing GATT session & device
                drop(session._conn_params_req);

                if let Some(gs) = session._gatt_session {
                    let _ = gs.SetMaintainConnection(false);
                    let _ = gs.Close();
                }

                // Explicitly Close() WinRT IClosable handles so Windows terminates the BLE ACL link immediately
                let _ = session._service.Close();
                let _ = session._device.Close();
            })
            .await;

            let _ = self.events_tx.send(TransportEvent::Disconnected(side));
        }
        Ok(())
    }

    #[cfg(not(windows))]
    async fn disconnect(&self, side: JoyConSide) -> Result<(), TransportError> {
        let mut sessions = self.sessions.lock().await;
        sessions.remove(&side);
        Ok(())
    }

    #[cfg(windows)]
    async fn send_command(&self, side: JoyConSide, payload: &[u8]) -> Result<(), TransportError> {
        let output_char = {
            let sessions = self.sessions.lock().await;
            sessions
                .get(&side)
                .map(|s| s.output_char.clone())
                .ok_or(TransportError::NotConnected(side))?
        };
        let bytes = payload.to_vec();
        tokio::task::spawn_blocking(move || {
            write_characteristic_without_response(&output_char, &bytes)
        })
        .await
        .map_err(|e| TransportError::WriteFailed(e.to_string()))?
    }

    #[cfg(not(windows))]
    async fn send_command(&self, side: JoyConSide, _payload: &[u8]) -> Result<(), TransportError> {
        Err(TransportError::NotConnected(side))
    }

    #[cfg(windows)]
    async fn send_rumble(&self, side: JoyConSide, payload: &[u8]) -> Result<(), TransportError> {
        let rumble_char = {
            let sessions = self.sessions.lock().await;
            sessions
                .get(&side)
                .and_then(|s| s.rumble_char.clone())
                .ok_or(TransportError::NotConnected(side))?
        };
        let bytes = payload.to_vec();
        tokio::task::spawn_blocking(move || {
            write_characteristic_without_response(&rumble_char, &bytes)
        })
        .await
        .map_err(|e| TransportError::WriteFailed(e.to_string()))?
    }

    #[cfg(not(windows))]
    async fn send_rumble(&self, side: JoyConSide, _payload: &[u8]) -> Result<(), TransportError> {
        Err(TransportError::NotConnected(side))
    }

    fn subscribe_events(&self) -> broadcast::Receiver<TransportEvent> {
        self.events_tx.subscribe()
    }
}

#[cfg(windows)]
fn write_characteristic_without_response(
    characteristic: &GattCharacteristic,
    payload: &[u8],
) -> Result<(), TransportError> {
    let writer = DataWriter::new().map_err(|e| TransportError::WriteFailed(e.to_string()))?;
    writer
        .WriteBytes(payload)
        .map_err(|e| TransportError::WriteFailed(e.to_string()))?;
    let buffer = writer
        .DetachBuffer()
        .map_err(|e| TransportError::WriteFailed(e.to_string()))?;
    let status = characteristic
        .WriteValueWithOptionAsync(&buffer, GattWriteOption::WriteWithoutResponse)
        .and_then(|op| op.get())
        .map_err(|e| TransportError::WriteFailed(e.to_string()))?;
    if status != GattCommunicationStatus::Success {
        return Err(TransportError::WriteFailed(format!(
            "GATT write returned status {:?}",
            status
        )));
    }
    Ok(())
}
