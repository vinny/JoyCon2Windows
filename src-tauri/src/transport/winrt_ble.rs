use std::collections::HashMap;
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::{broadcast, Mutex};

use crate::core::protocol::{
    build_enable_features_command, build_player_led_command, JoyConSide,
    JOYCON2_INPUT_UUID, JOYCON2_OUTPUT_UUID, JOYCON2_SERVICE_UUID, NINTENDO_MANUFACTURER_ID,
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
        BluetoothLEPreferredConnectionParameters,
    },
    Devices::Bluetooth::GenericAttributeProfile::{
        GattCharacteristic, GattClientCharacteristicConfigurationDescriptorValue,
        GattCommunicationStatus, GattValueChangedEventArgs, GattWriteOption,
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
    input_char: GattCharacteristic,
    output_char: GattCharacteristic,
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

            let found: Arc<StdMutex<HashMap<u64, DiscoveredDevice>>> =
                Arc::new(StdMutex::new(HashMap::new()));
            let found_cb = Arc::clone(&found);
            let target_service_guid = uuid_to_guid(JOYCON2_SERVICE_UUID);

            let handler = TypedEventHandler::<
                BluetoothLEAdvertisementWatcher,
                BluetoothLEAdvertisementReceivedEventArgs,
            >::new(move |_watcher, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let addr = args.BluetoothAddress()?;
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
                                if let Ok(buf) = section.Data() {
                                    if let Ok(reader) = DataReader::FromBuffer(&buf) {
                                        let len =
                                            reader.UnconsumedBufferLength().unwrap_or(0) as usize;
                                        if len >= 2 {
                                            let mut bytes = vec![0u8; len];
                                            if reader.ReadBytes(&mut bytes).is_ok() {
                                                if bytes.iter().any(|&b| b == 0x66) {
                                                    mfg_side_hint = Some(JoyConSide::Left);
                                                } else if bytes.iter().any(|&b| b == 0x67) {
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
                if matches_service || (matches_nintendo_mfg && side.is_some()) || side.is_some() {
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

            let devices = found
                .lock()
                .map(|map| map.values().cloned().collect())
                .unwrap_or_default();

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

        // Clean up any stale session for this side first
        let _ = self.disconnect(side).await;

        // Run WinRT async operations on a blocking worker thread so Tokio's async executor stays free.
        let events_tx = self.events_tx.clone();
        let session = tokio::task::spawn_blocking(move || -> Result<BleSideSession, TransportError> {
            // Connect using random BLE address first (Joy-Con 2 uses static random BLE addresses),
            // falling back to default address lookup if needed.
            let device = BluetoothLEDevice::FromBluetoothAddressWithBluetoothAddressTypeAsync(
                address,
                BluetoothAddressType::Random,
            )
            .and_then(|op| op.get())
            .or_else(|_| {
                BluetoothLEDevice::FromBluetoothAddressAsync(address).and_then(|op| op.get())
            })
            .map_err(|e| TransportError::ConnectionFailed(e.to_string()))?;

            // Request ThroughputOptimized connection parameters (~70 Hz on Windows 11).
            if let Ok(params) = BluetoothLEPreferredConnectionParameters::ThroughputOptimized() {
                let _ = device.RequestPreferredConnectionParameters(&params);
            }

            let service_guid = uuid_to_guid(JOYCON2_SERVICE_UUID);
            let services_result = device
                .GetGattServicesForUuidWithCacheModeAsync(
                    service_guid,
                    BluetoothCacheMode::Uncached,
                )
                .and_then(|op| op.get())
                .map_err(|e| TransportError::GattMissing(e.to_string()))?;

            if services_result.Status().ok() != Some(GattCommunicationStatus::Success) {
                return Err(TransportError::GattMissing(
                    "failed to query Joy-Con 2 primary GATT service".to_string(),
                ));
            }

            let services = services_result
                .Services()
                .map_err(|e| TransportError::GattMissing(e.to_string()))?;
            if services.Size().unwrap_or(0) == 0 {
                return Err(TransportError::GattMissing(
                    "Joy-Con 2 primary GATT service not found on device".to_string(),
                ));
            }
            let service = services
                .GetAt(0)
                .map_err(|e| TransportError::GattMissing(e.to_string()))?;

            // Locate Input (Notify) characteristic
            let input_res = service
                .GetCharacteristicsForUuidWithCacheModeAsync(
                    uuid_to_guid(JOYCON2_INPUT_UUID),
                    BluetoothCacheMode::Uncached,
                )
                .and_then(|op| op.get())
                .map_err(|e| TransportError::GattMissing(e.to_string()))?;
            let input_chars = input_res
                .Characteristics()
                .map_err(|e| TransportError::GattMissing(e.to_string()))?;
            if input_chars.Size().unwrap_or(0) == 0 {
                return Err(TransportError::GattMissing(
                    "Joy-Con 2 input characteristic (...fd2) not found".to_string(),
                ));
            }
            let input_char = input_chars
                .GetAt(0)
                .map_err(|e| TransportError::GattMissing(e.to_string()))?;

            // Locate Output (Write Without Response) characteristic
            let output_res = service
                .GetCharacteristicsForUuidWithCacheModeAsync(
                    uuid_to_guid(JOYCON2_OUTPUT_UUID),
                    BluetoothCacheMode::Uncached,
                )
                .and_then(|op| op.get())
                .map_err(|e| TransportError::GattMissing(e.to_string()))?;
            let output_chars = output_res
                .Characteristics()
                .map_err(|e| TransportError::GattMissing(e.to_string()))?;
            if output_chars.Size().unwrap_or(0) == 0 {
                return Err(TransportError::GattMissing(
                    "Joy-Con 2 output characteristic (...fd1) not found".to_string(),
                ));
            }
            let output_char = output_chars
                .GetAt(0)
                .map_err(|e| TransportError::GattMissing(e.to_string()))?;

            // Subscribe to input report notifications
            let tx_notify = events_tx.clone();
            let value_handler =
                TypedEventHandler::<GattCharacteristic, GattValueChangedEventArgs>::new(
                    move |_sender, args| {
                        let Some(args) = args else {
                            return Ok(());
                        };
                        let buf = args.CharacteristicValue()?;
                        let reader = DataReader::FromBuffer(&buf)?;
                        let len = reader.UnconsumedBufferLength()? as usize;
                        if len > 0 {
                            let mut raw = vec![0u8; len];
                            reader.ReadBytes(&mut raw)?;
                            let _ = tx_notify.send(TransportEvent::Packet(TransportPacket {
                                side,
                                raw,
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

            if cccd_status != GattCommunicationStatus::Success {
                let _ = input_char.RemoveValueChanged(value_changed_token);
                return Err(TransportError::ConnectionFailed(
                    "failed to enable GATT Notify on Joy-Con 2 input characteristic".to_string(),
                ));
            }

            // Monitor connection status for resilient single-side disconnect detection
            let tx_status = events_tx.clone();
            let status_handler =
                TypedEventHandler::<BluetoothLEDevice, windows::core::IInspectable>::new(
                    move |sender, _args| {
                        if let Some(dev) = sender {
                            if let Ok(status) = dev.ConnectionStatus() {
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

            // Enable only buttons + analog sticks + rumble (keep IMU and mouse disabled)
            let enable_cmd = build_enable_features_command(true);
            write_characteristic_without_response(&output_char, &enable_cmd)?;

            // Set Player 1 LED indicator
            let led_cmd = build_player_led_command(0x01);
            let _ = write_characteristic_without_response(&output_char, &led_cmd);

            Ok(BleSideSession {
                _device: device,
                input_char,
                output_char,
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
            let _ = session
                .input_char
                .RemoveValueChanged(session.value_changed_token);
            let _ = session
                ._device
                .RemoveConnectionStatusChanged(session.status_changed_token);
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
