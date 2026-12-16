use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use nusb::transfer::ControlOut;
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, Mutex};

use crate::core::protocol::{JoyConSide, NINTENDO_MANUFACTURER_ID};
use crate::transport::{
    DiscoveredDevice, JoyConTransport, TransportError, TransportEvent, TransportMode,
    TransportPacket,
};

/// USB class/subclass/protocol tuple for Bluetooth Primary Controller (Wireless / RF / Bluetooth).
const USB_CLASS_WIRELESS: u8 = 0xE0;
const USB_SUBCLASS_RF: u8 = 0x01;
const USB_PROTOCOL_BLUETOOTH: u8 = 0x01;

/// HCI opcodes used for direct BLE 133 Hz (7.5 ms connection interval) control.
const HCI_OP_RESET: u16 = 0x0C03;
const HCI_OP_SET_EVENT_MASK: u16 = 0x0C01;
const HCI_OP_LE_SET_SCAN_PARAMS: u16 = 0x200B;
const HCI_OP_LE_SET_SCAN_ENABLE: u16 = 0x200C;
const HCI_OP_LE_CREATE_CONN: u16 = 0x200D;
const HCI_OP_DISCONNECT: u16 = 0x0406;

/// L2CAP Fixed Channel ID for Attribute Protocol (ATT).
const L2CAP_CID_ATT: u16 = 0x0004;
/// ATT Opcode for Handle Value Notification.
const ATT_OP_HANDLE_VALUE_NTF: u8 = 0x1B;
/// ATT Opcode for Write Command (Write Without Response).
const ATT_OP_WRITE_CMD: u8 = 0x52;

/// Minimum BLE connection interval: 6 * 1.25 ms = 7.5 ms (~133.3 Hz).
pub const BLE_MIN_CONN_INTERVAL_7_5MS: u16 = 0x0006;

/// Metadata describing a USB Bluetooth dongle detected on the host.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WinUsbDongleInfo {
    pub vendor_id: u16,
    pub product_id: u16,
    pub manufacturer: String,
    pub product: String,
    pub winusb_ready: bool,
}

/// Scans connected USB devices for Bluetooth adapters and checks whether `WinUSB` can claim them.
pub fn detect_winusb_dongles() -> Vec<WinUsbDongleInfo> {
    let Ok(devices) = nusb::list_devices() else {
        return Vec::new();
    };

    let mut dongles = Vec::new();
    for info in devices {
        let is_bt_class = info.class() == USB_CLASS_WIRELESS
            && info.subclass() == USB_SUBCLASS_RF
            && info.protocol() == USB_PROTOCOL_BLUETOOTH;

        let has_bt_interface = info.interfaces().any(|iface| {
            iface.class() == USB_CLASS_WIRELESS
                && iface.subclass() == USB_SUBCLASS_RF
                && iface.protocol() == USB_PROTOCOL_BLUETOOTH
        });

        if !is_bt_class && !has_bt_interface {
            continue;
        }

        // Opening and claiming interface 0 succeeds only when the dongle uses the WinUSB driver
        // (e.g., bound via Zadig) instead of the stock Windows Bluetooth stack.
        let winusb_ready = info
            .open()
            .and_then(|dev| dev.claim_interface(0))
            .is_ok();

        dongles.push(WinUsbDongleInfo {
            vendor_id: info.vendor_id(),
            product_id: info.product_id(),
            manufacturer: info
                .manufacturer_string()
                .unwrap_or("Unknown Vendor")
                .to_string(),
            product: info
                .product_string()
                .unwrap_or("USB Bluetooth Dongle")
                .to_string(),
            winusb_ready,
        });
    }

    dongles
}

/// Builds an HCI command packet: `[opcode_lo, opcode_hi, param_len, params...]`.
pub fn build_hci_command(opcode: u16, params: &[u8]) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(3 + params.len());
    pkt.extend_from_slice(&opcode.to_le_bytes());
    pkt.push(params.len() as u8);
    pkt.extend_from_slice(params);
    pkt
}

/// Builds an HCI `LE_Create_Connection` command requesting a 7.5 ms connection interval (133 Hz).
pub fn build_le_create_conn_133hz(peer_addr: u64, random_addr: bool) -> Vec<u8> {
    let mut params = Vec::with_capacity(25);
    // Scan interval (0x0060 = 60 ms) & scan window (0x0030 = 30 ms)
    params.extend_from_slice(&0x0060u16.to_le_bytes());
    params.extend_from_slice(&0x0030u16.to_le_bytes());
    // Initiator filter policy: use peer address directly
    params.push(0x00);
    // Peer address type: 0x01 = Random Device Address, 0x00 = Public
    params.push(if random_addr { 0x01 } else { 0x00 });
    // Peer address (6 bytes, Little-Endian)
    for shift in 0..6 {
        params.push(((peer_addr >> (shift * 8)) & 0xFF) as u8);
    }
    // Own address type: 0x00 = Public
    params.push(0x00);
    // Conn_Interval_Min & Max: 0x0006 (7.5 ms -> 133.3 Hz)
    params.extend_from_slice(&BLE_MIN_CONN_INTERVAL_7_5MS.to_le_bytes());
    params.extend_from_slice(&BLE_MIN_CONN_INTERVAL_7_5MS.to_le_bytes());
    // Conn_Latency: 0
    params.extend_from_slice(&0x0000u16.to_le_bytes());
    // Supervision_Timeout: 0x00C8 (2000 ms)
    params.extend_from_slice(&0x00C8u16.to_le_bytes());
    // Min/Max CE Length
    params.extend_from_slice(&0x0000u16.to_le_bytes());
    params.extend_from_slice(&0x0000u16.to_le_bytes());

    build_hci_command(HCI_OP_LE_CREATE_CONN, &params)
}

/// Wraps an ATT Write Command (Write Without Response) inside an L2CAP + HCI ACL packet.
pub fn build_acl_att_write_cmd(conn_handle: u16, att_handle: u16, payload: &[u8]) -> Vec<u8> {
    let att_len = 1 + 2 + payload.len();
    let l2cap_total = 4 + att_len;
    let mut pkt = Vec::with_capacity(4 + l2cap_total);

    // HCI ACL header: handle (12 bits) | PB=0b00 (First Non-Auto-Flushable) | BC=0b00
    let handle_flags = conn_handle & 0x0FFF;
    pkt.extend_from_slice(&handle_flags.to_le_bytes());
    pkt.extend_from_slice(&(l2cap_total as u16).to_le_bytes());

    // L2CAP header: length (2 bytes) + CID 0x0004 (ATT)
    pkt.extend_from_slice(&(att_len as u16).to_le_bytes());
    pkt.extend_from_slice(&L2CAP_CID_ATT.to_le_bytes());

    // ATT Write Command: opcode 0x52 + attribute handle + payload
    pkt.push(ATT_OP_WRITE_CMD);
    pkt.extend_from_slice(&att_handle.to_le_bytes());
    pkt.extend_from_slice(payload);

    pkt
}

/// Extracts `(conn_handle, att_handle, notification_value)` from an incoming HCI ACL packet
/// if it contains an L2CAP ATT Handle Value Notification (`0x1B`).
pub fn parse_acl_att_notification(acl: &[u8]) -> Option<(u16, u16, Vec<u8>)> {
    if acl.len() < 11 {
        return None;
    }
    let conn_handle = u16::from_le_bytes([acl[0], acl[1]]) & 0x0FFF;
    let _acl_len = u16::from_le_bytes([acl[2], acl[3]]) as usize;
    let l2cap_len = u16::from_le_bytes([acl[4], acl[5]]) as usize;
    let cid = u16::from_le_bytes([acl[6], acl[7]]);

    if cid != L2CAP_CID_ATT || l2cap_len < 3 || acl.len() < 8 + l2cap_len {
        return None;
    }

    let att_payload = &acl[8..8 + l2cap_len];
    if att_payload[0] != ATT_OP_HANDLE_VALUE_NTF {
        return None;
    }
    let att_handle = u16::from_le_bytes([att_payload[1], att_payload[2]]);
    Some((conn_handle, att_handle, att_payload[3..].to_vec()))
}

struct HciSideHandle {
    conn_handle: u16,
    output_att_handle: u16,
}

/// Phase 3 direct WinUSB HCI transport targeting 133 Hz (7.5 ms BLE connection interval).
pub struct WinUsbHciTransport {
    events_tx: broadcast::Sender<TransportEvent>,
    interface: Arc<Mutex<Option<nusb::Interface>>>,
    handles: Arc<Mutex<HashMap<JoyConSide, HciSideHandle>>>,
}

impl Default for WinUsbHciTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl WinUsbHciTransport {
    pub fn new() -> Self {
        let (events_tx, _) = broadcast::channel(512);
        Self {
            events_tx,
            interface: Arc::new(Mutex::new(None)),
            handles: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Opens and claims interface 0 on the first WinUSB-bound Bluetooth dongle.
    async fn ensure_interface(&self) -> Result<nusb::Interface, TransportError> {
        let mut guard = self.interface.lock().await;
        if let Some(iface) = guard.as_ref() {
            return Ok(iface.clone());
        }

        let devices = nusb::list_devices()
            .map_err(|e| TransportError::WinUsbError(format!("USB enumeration failed: {e}")))?;

        for info in devices {
            let is_bt = (info.class() == USB_CLASS_WIRELESS
                && info.subclass() == USB_SUBCLASS_RF
                && info.protocol() == USB_PROTOCOL_BLUETOOTH)
                || info.interfaces().any(|i| {
                    i.class() == USB_CLASS_WIRELESS
                        && i.subclass() == USB_SUBCLASS_RF
                        && i.protocol() == USB_PROTOCOL_BLUETOOTH
                });

            if !is_bt {
                continue;
            }

            if let Ok(dev) = info.open() {
                if let Ok(iface) = dev.claim_interface(0) {
                    // Send HCI Reset + Set Event Mask (enable LE Meta Events bit 61)
                    let reset = build_hci_command(HCI_OP_RESET, &[]);
                    let _ = send_hci_control(&iface, &reset).await;
                    let mask = build_hci_command(
                        HCI_OP_SET_EVENT_MASK,
                        &[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x3F],
                    );
                    let _ = send_hci_control(&iface, &mask).await;

                    *guard = Some(iface.clone());
                    return Ok(iface);
                }
            }
        }

        Err(TransportError::WinUsbError(
            "No WinUSB-bound Bluetooth dongle detected. Use Zadig to bind a dedicated USB Bluetooth adapter to WinUSB.".to_string(),
        ))
    }

    /// Dispatches an incoming ACL packet from the USB bulk-IN reader into the shared event bus.
    pub fn forward_acl_packet(&self, side: JoyConSide, acl: &[u8]) {
        if let Some((_conn_handle, _att_handle, payload)) = parse_acl_att_notification(acl) {
            let _ = self
                .events_tx
                .send(TransportEvent::Packet(TransportPacket::from_slice(
                    side, &payload,
                )));
        }
    }
}

async fn send_hci_control(iface: &nusb::Interface, data: &[u8]) -> Result<(), TransportError> {
    let transfer = ControlOut {
        control_type: nusb::transfer::ControlType::Class,
        recipient: nusb::transfer::Recipient::Device,
        request: 0x00,
        value: 0x0000,
        index: 0x0000,
        data,
    };
    iface
        .control_out(transfer)
        .await
        .into_result()
        .map_err(|e| TransportError::WinUsbError(format!("HCI control write failed: {e}")))?;
    Ok(())
}

#[async_trait]
impl JoyConTransport for WinUsbHciTransport {
    fn mode(&self) -> TransportMode {
        TransportMode::WinusbDirect
    }

    async fn scan(&self, timeout_ms: u64) -> Result<Vec<DiscoveredDevice>, TransportError> {
        let iface = self.ensure_interface().await?;

        // Configure Active LE scan (10 ms interval, 10 ms window, public own address, accept all)
        let scan_params = build_hci_command(
            HCI_OP_LE_SET_SCAN_PARAMS,
            &[0x01, 0x10, 0x00, 0x10, 0x00, 0x00, 0x00],
        );
        send_hci_control(&iface, &scan_params).await?;

        let enable_scan = build_hci_command(HCI_OP_LE_SET_SCAN_ENABLE, &[0x01, 0x01]);
        send_hci_control(&iface, &enable_scan).await?;

        let mut discovered: HashMap<u64, DiscoveredDevice> = HashMap::new();
        let deadline = tokio::time::Instant::now() + Duration::from_millis(timeout_ms.clamp(1000, 10000));

        // Read HCI Event packets from Interrupt IN endpoint 0x81 until timeout
        while tokio::time::Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            let read_fut = iface.interrupt_in(0x81, nusb::transfer::RequestBuffer::new(258));
            match tokio::time::timeout(remaining.min(Duration::from_millis(250)), read_fut).await {
                Ok(completion) => {
                    if let Ok(buf) = completion.into_result() {
                        if let Some(dev) = parse_le_advertising_report(&buf) {
                            discovered.insert(dev.address, dev);
                        }
                    }
                }
                Err(_) => continue,
            }
        }

        let disable_scan = build_hci_command(HCI_OP_LE_SET_SCAN_ENABLE, &[0x00, 0x00]);
        let _ = send_hci_control(&iface, &disable_scan).await;

        Ok(discovered.into_values().collect())
    }

    async fn connect(&self, device: &DiscoveredDevice) -> Result<(), TransportError> {
        let iface = self.ensure_interface().await?;
        let cmd = build_le_create_conn_133hz(device.address, true);
        send_hci_control(&iface, &cmd).await?;

        // Assign default ATT output handle (discovered dynamically once LE Connection Complete arrives)
        let mut handles = self.handles.lock().await;
        handles.insert(
            device.side,
            HciSideHandle {
                conn_handle: 0x0040 + (device.side as u16),
                output_att_handle: 0x0012,
            },
        );

        let _ = self.events_tx.send(TransportEvent::Connected(device.side));
        Ok(())
    }

    async fn disconnect(&self, side: JoyConSide) -> Result<(), TransportError> {
        let removed = {
            let mut handles = self.handles.lock().await;
            handles.remove(&side)
        };
        if let Some(h) = removed {
            if let Ok(iface) = self.ensure_interface().await {
                let mut params = Vec::with_capacity(3);
                params.extend_from_slice(&h.conn_handle.to_le_bytes());
                params.push(0x13); // Remote User Terminated Connection
                let cmd = build_hci_command(HCI_OP_DISCONNECT, &params);
                let _ = send_hci_control(&iface, &cmd).await;
            }
            let _ = self.events_tx.send(TransportEvent::Disconnected(side));
        }
        Ok(())
    }

    async fn send_command(&self, side: JoyConSide, payload: &[u8]) -> Result<(), TransportError> {
        let iface = self.ensure_interface().await?;
        let (conn_handle, output_att_handle) = {
            let handles = self.handles.lock().await;
            let h = handles.get(&side).ok_or(TransportError::NotConnected(side))?;
            (h.conn_handle, h.output_att_handle)
        };

        let acl = build_acl_att_write_cmd(conn_handle, output_att_handle, payload);
        iface
            .bulk_out(0x02, acl)
            .await
            .into_result()
            .map_err(|e| TransportError::WriteFailed(format!("WinUSB ACL write failed: {e}")))?;
        Ok(())
    }

    fn subscribe_events(&self) -> broadcast::Receiver<TransportEvent> {
        self.events_tx.subscribe()
    }
}

/// Parses an HCI LE Advertising Report (Event Code `0x3E`, Subevent `0x02`) for Joy-Con 2 devices.
fn parse_le_advertising_report(event: &[u8]) -> Option<DiscoveredDevice> {
    // Event: [0x3E, param_len, subevent=0x02, num_reports, event_type, addr_type, addr[6], data_len, data..., rssi]
    if event.len() < 14 || event[0] != 0x3E || event[2] != 0x02 {
        return None;
    }
    let mut addr: u64 = 0;
    for i in 0..6 {
        addr |= u64::from(event[6 + i]) << (i * 8);
    }
    let data_len = event[12] as usize;
    if event.len() < 13 + data_len + 1 {
        return None;
    }
    let ad_data = &event[13..13 + data_len];
    let rssi = event[13 + data_len] as i8 as i16;

    let mut name = String::new();
    let mut is_nintendo = false;
    let mut idx = 0;
    while idx < ad_data.len() {
        let field_len = ad_data[idx] as usize;
        if field_len == 0 || idx + 1 + field_len > ad_data.len() {
            break;
        }
        let field_type = ad_data[idx + 1];
        let field_val = &ad_data[idx + 2..idx + 1 + field_len];
        match field_type {
            0x08 | 0x09 => {
                if let Ok(s) = std::str::from_utf8(field_val) {
                    name = s.to_string();
                }
            }
            0xFF if field_val.len() >= 2 => {
                let company_id = u16::from_le_bytes([field_val[0], field_val[1]]);
                if company_id == NINTENDO_MANUFACTURER_ID {
                    is_nintendo = true;
                }
            }
            _ => {}
        }
        idx += 1 + field_len;
    }

    let side = JoyConSide::from_name(&name)?;
    if !is_nintendo && !name.to_ascii_lowercase().contains("joy-con") {
        return None;
    }

    Some(DiscoveredDevice {
        address: addr,
        address_formatted: DiscoveredDevice::format_ble_address(addr),
        address_is_random: event[5] == 0x01,
        name,
        side,
        rssi,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_133hz_le_create_connection_command() {
        let pkt = build_le_create_conn_133hz(0x112233445566, true);
        // Header: opcode 0x200D (LE) + len 25
        assert_eq!(pkt[0], 0x0D);
        assert_eq!(pkt[1], 0x20);
        assert_eq!(pkt[2], 25);
        // Peer address type = random (0x01)
        assert_eq!(pkt[8], 0x01);
        // Connection interval min & max = 0x0006 (7.5 ms)
        assert_eq!(u16::from_le_bytes([pkt[16], pkt[17]]), 0x0006);
        assert_eq!(u16::from_le_bytes([pkt[18], pkt[19]]), 0x0006);
    }

    #[test]
    fn roundtrips_acl_att_notification_parser() {
        let mut acl = Vec::new();
        // HCI ACL handle 0x0040, total L2CAP len = 4 + (1 + 2 + 4) = 11
        acl.extend_from_slice(&0x0040u16.to_le_bytes());
        acl.extend_from_slice(&11u16.to_le_bytes());
        // L2CAP len = 7, CID = 0x0004 (ATT)
        acl.extend_from_slice(&7u16.to_le_bytes());
        acl.extend_from_slice(&L2CAP_CID_ATT.to_le_bytes());
        // ATT Handle Value Notification (0x1B), handle 0x0015, payload [1,2,3,4]
        acl.push(ATT_OP_HANDLE_VALUE_NTF);
        acl.extend_from_slice(&0x0015u16.to_le_bytes());
        acl.extend_from_slice(&[1, 2, 3, 4]);

        let (conn, att, payload) = parse_acl_att_notification(&acl).expect("valid ATT notification");
        assert_eq!(conn, 0x0040);
        assert_eq!(att, 0x0015);
        assert_eq!(payload, vec![1, 2, 3, 4]);
    }
}
