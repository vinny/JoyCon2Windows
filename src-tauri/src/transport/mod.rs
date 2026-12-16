pub mod winrt_ble;
pub mod winusb_hci;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::broadcast;

use crate::core::protocol::JoyConSide;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransportMode {
    BleNative,
    WinusbDirect,
}

impl Default for TransportMode {
    fn default() -> Self {
        Self::BleNative
    }
}

impl TransportMode {
    pub fn nominal_hz(&self) -> u16 {
        match self {
            Self::BleNative => 70,
            Self::WinusbDirect => 133,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::BleNative => "BLE Native",
            Self::WinusbDirect => "WinUSB Direct",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredDevice {
    pub address: u64,
    pub address_formatted: String,
    pub name: String,
    pub side: JoyConSide,
    pub rssi: i16,
}

impl DiscoveredDevice {
    pub fn format_ble_address(addr: u64) -> String {
        format!(
            "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
            (addr >> 40) & 0xFF,
            (addr >> 32) & 0xFF,
            (addr >> 24) & 0xFF,
            (addr >> 16) & 0xFF,
            (addr >> 8) & 0xFF,
            addr & 0xFF,
        )
    }
}

#[derive(Debug, Clone)]
pub struct TransportPacket {
    pub side: JoyConSide,
    pub raw: Vec<u8>,
}

#[derive(Debug, Clone)]
pub enum TransportEvent {
    Packet(TransportPacket),
    Connected(JoyConSide),
    Disconnected(JoyConSide),
    Error(String),
}

#[derive(Debug, Error)]
pub enum TransportError {
    #[error("Bluetooth adapter is unavailable: {0}")]
    AdapterUnavailable(String),
    #[error("failed to connect to Joy-Con 2: {0}")]
    ConnectionFailed(String),
    #[error("GATT service or characteristic not found: {0}")]
    GattMissing(String),
    #[error("failed to write command: {0}")]
    WriteFailed(String),
    #[error("controller side {0:?} is not connected")]
    NotConnected(JoyConSide),
    #[error("WinUSB dongle error: {0}")]
    WinUsbError(String),
}

/// Unified transport abstraction shared by Windows BLE Native (WinRT) and WinUSB HCI (133 Hz).
#[async_trait]
pub trait JoyConTransport: Send + Sync {
    fn mode(&self) -> TransportMode;

    async fn scan(&self, timeout_ms: u64) -> Result<Vec<DiscoveredDevice>, TransportError>;

    async fn connect(&self, device: &DiscoveredDevice) -> Result<(), TransportError>;

    async fn disconnect(&self, side: JoyConSide) -> Result<(), TransportError>;

    async fn send_command(&self, side: JoyConSide, payload: &[u8]) -> Result<(), TransportError>;

    fn subscribe_events(&self) -> broadcast::Receiver<TransportEvent>;
}
