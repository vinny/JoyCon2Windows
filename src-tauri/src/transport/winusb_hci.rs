use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use async_trait::async_trait;
use nusb::transfer::{ControlOut, Direction, EndpointType, RequestBuffer};
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, oneshot, Mutex};
use uuid::Uuid;

use crate::core::protocol::{
    build_activate_features_command, build_enable_features_command, build_player_led_command,
    JoyConSide, JOYCON2_CMD_RESPONSE_UUID, JOYCON2_INPUT_UUID, JOYCON2_OUTPUT_UUID,
    JOYCON2_RUMBLE_RIGHT_UUID, JOYCON2_RUMBLE_UUID, NINTENDO_MANUFACTURER_ID,
};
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
const HCI_OP_WRITE_LE_HOST_SUPPORT: u16 = 0x0C6D;
const HCI_OP_LE_SET_EVENT_MASK: u16 = 0x2001;
const HCI_OP_LE_SET_SCAN_PARAMS: u16 = 0x200B;
const HCI_OP_LE_SET_SCAN_ENABLE: u16 = 0x200C;
const HCI_OP_LE_CREATE_CONN: u16 = 0x200D;
const HCI_OP_LE_CREATE_CONN_CANCEL: u16 = 0x200E;
const HCI_OP_DISCONNECT: u16 = 0x0406;

/// HCI Event codes.
const HCI_EVT_DISCONNECTION_COMPLETE: u8 = 0x05;
const HCI_EVT_LE_META: u8 = 0x3E;
const HCI_LE_SUBEVT_CONN_COMPLETE: u8 = 0x01;
const HCI_LE_SUBEVT_ADV_REPORT: u8 = 0x02;
const HCI_LE_SUBEVT_ENHANCED_CONN_COMPLETE: u8 = 0x0A;

/// L2CAP Fixed Channel ID for Attribute Protocol (ATT).
const L2CAP_CID_ATT: u16 = 0x0004;

/// ATT Opcodes.
const ATT_OP_ERROR_RSP: u8 = 0x01;
const ATT_OP_EXCHANGE_MTU_REQ: u8 = 0x02;
const ATT_OP_EXCHANGE_MTU_RSP: u8 = 0x03;
const ATT_OP_FIND_INFO_REQ: u8 = 0x04;
const ATT_OP_FIND_INFO_RSP: u8 = 0x05;
const ATT_OP_READ_BY_TYPE_REQ: u8 = 0x08;
const ATT_OP_READ_BY_TYPE_RSP: u8 = 0x09;
const ATT_OP_WRITE_REQ: u8 = 0x12;
const ATT_OP_WRITE_RSP: u8 = 0x13;
const ATT_OP_HANDLE_VALUE_NTF: u8 = 0x1B;
const ATT_OP_WRITE_CMD: u8 = 0x52;

/// GATT 16-bit UUIDs used during ATT discovery.
const GATT_UUID_CHARACTERISTIC: u16 = 0x2803;
const GATT_UUID_CCCD: u16 = 0x2902;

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
    pub compatible: bool,
    pub incompatibility_reason: Option<String>,
}

/// Classifies a USB Bluetooth adapter's VID/PID for raw WinUSB HCI compatibility.
///
/// Uses a strict allowlist of self-contained on-chip firmware BLE controllers (CSR8510)
/// and blocks built-in/host-firmware adapters (Intel, Realtek, MediaTek, Qualcomm, Barrot)
/// so users cannot accidentally break Windows built-in Bluetooth or use unsupported chips.
pub fn classify_winusb_dongle(vid: u16, pid: u16) -> (bool, Option<&'static str>) {
    match (vid, pid) {
        // Known compatible: CSR8510 on-chip firmware Bluetooth dongles (e.g. genuine TP-Link UB400)
        (0x0A12, 0x0001) => (true, None),
        // Known incompatible built-in & host-firmware adapters
        (0x8087, _) => (
            false,
            Some("Intel built-in Bluetooth requires Windows host firmware — use BLE Native."),
        ),
        (0x2357, 0x0604) => (
            false,
            Some("TP-Link UB500 (Realtek) requires Windows host firmware — use BLE Native."),
        ),
        (0x0BDA, _) => (
            false,
            Some("Realtek Bluetooth requires Windows host firmware — use BLE Native."),
        ),
        (0x0E8D, _) | (0x13D3, _) => (
            false,
            Some("MediaTek built-in Bluetooth requires Windows host firmware — use BLE Native."),
        ),
        (0x0CF3, _) | (0x0489, _) => (
            false,
            Some(
                "Qualcomm/Atheros built-in Bluetooth requires Windows host firmware — use BLE Native.",
            ),
        ),
        (0x33FA, 0x0001) => (
            false,
            Some("Barrot brbtusb filter driver blocks WinUSB (Code 10) — use BLE Native."),
        ),
        _ => (
            false,
            Some("Unverified chipset for raw WinUSB HCI — use BLE Native."),
        ),
    }
}

/// Tracks `(vid << 16) | pid` of the dongle currently claimed by `WinUsbHciTransport`
/// so `detect_winusb_dongles` still reports it as `winusb_ready = true` while in use.
static ACTIVE_WINUSB_DONGLE: AtomicU32 = AtomicU32::new(0);

/// Scans connected USB devices for Bluetooth adapters and checks whether `WinUSB` can claim them.
pub fn detect_winusb_dongles() -> Vec<WinUsbDongleInfo> {
    let Ok(devices) = nusb::list_devices() else {
        return Vec::new();
    };
    let active_key = ACTIVE_WINUSB_DONGLE.load(Ordering::Relaxed);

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

        let (compatible, reason) = classify_winusb_dongle(info.vendor_id(), info.product_id());
        let dev_key = (u32::from(info.vendor_id()) << 16) | u32::from(info.product_id());
        let winusb_ready = if !compatible {
            false
        } else if active_key != 0 && dev_key == active_key {
            true
        } else {
            info.open().and_then(|dev| dev.claim_interface(0)).is_ok()
        };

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
            compatible,
            incompatibility_reason: reason.map(str::to_string),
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
    // Conn_Interval_Min = 0x0006 (7.5 ms -> 133.3 Hz), Max = 0x000C (15 ms)
    // Giving a small max window lets dual-link CSR8510 schedulers interleave Left + Right.
    params.extend_from_slice(&BLE_MIN_CONN_INTERVAL_7_5MS.to_le_bytes());
    params.extend_from_slice(&0x000Cu16.to_le_bytes());
    // Conn_Latency: 0
    params.extend_from_slice(&0x0000u16.to_le_bytes());
    // Supervision_Timeout: 0x0190 (4000 ms)
    params.extend_from_slice(&0x0190u16.to_le_bytes());
    // Min/Max CE Length
    params.extend_from_slice(&0x0000u16.to_le_bytes());
    params.extend_from_slice(&0x0000u16.to_le_bytes());

    build_hci_command(HCI_OP_LE_CREATE_CONN, &params)
}

/// Wraps an arbitrary ATT PDU inside an L2CAP (`CID=0x0004`) + HCI ACL frame.
fn build_acl_att_pdu(conn_handle: u16, att_pdu: &[u8]) -> Vec<u8> {
    let l2cap_total = 4 + att_pdu.len();
    let mut pkt = Vec::with_capacity(4 + l2cap_total);

    let handle_flags = conn_handle & 0x0FFF;
    pkt.extend_from_slice(&handle_flags.to_le_bytes());
    pkt.extend_from_slice(&(l2cap_total as u16).to_le_bytes());

    pkt.extend_from_slice(&(att_pdu.len() as u16).to_le_bytes());
    pkt.extend_from_slice(&L2CAP_CID_ATT.to_le_bytes());
    pkt.extend_from_slice(att_pdu);
    pkt
}

/// Wraps an ATT Write Command (Write Without Response) inside an L2CAP + HCI ACL packet.
pub fn build_acl_att_write_cmd(conn_handle: u16, att_handle: u16, payload: &[u8]) -> Vec<u8> {
    let mut pdu = Vec::with_capacity(3 + payload.len());
    pdu.push(ATT_OP_WRITE_CMD);
    pdu.extend_from_slice(&att_handle.to_le_bytes());
    pdu.extend_from_slice(payload);
    build_acl_att_pdu(conn_handle, &pdu)
}

/// Extracts `(conn_handle, att_handle, notification_value)` from an incoming HCI ACL packet
/// if it contains an L2CAP ATT Handle Value Notification (`0x1B`).
pub fn parse_acl_att_notification(acl: &[u8]) -> Option<(u16, u16, Vec<u8>)> {
    let (conn_handle, att_pdu) = parse_acl_att_pdu(acl)?;
    if att_pdu.len() < 3 || att_pdu[0] != ATT_OP_HANDLE_VALUE_NTF {
        return None;
    }
    let att_handle = u16::from_le_bytes([att_pdu[1], att_pdu[2]]);
    Some((conn_handle, att_handle, att_pdu[3..].to_vec()))
}

fn parse_acl_att_pdu(acl: &[u8]) -> Option<(u16, &[u8])> {
    if acl.len() < 9 {
        return None;
    }
    let conn_handle = u16::from_le_bytes([acl[0], acl[1]]) & 0x0FFF;
    let l2cap_len = u16::from_le_bytes([acl[4], acl[5]]) as usize;
    let cid = u16::from_le_bytes([acl[6], acl[7]]);
    if cid != L2CAP_CID_ATT || l2cap_len == 0 || acl.len() < 8 + l2cap_len {
        return None;
    }
    Some((conn_handle, &acl[8..8 + l2cap_len]))
}

/// Converts a 16-byte little-endian BLE UUID into a standard `uuid::Uuid`.
fn uuid_from_ble_le_bytes(le: &[u8]) -> Option<Uuid> {
    if le.len() != 16 {
        return None;
    }
    let mut be = [0u8; 16];
    for i in 0..16 {
        be[i] = le[15 - i];
    }
    Some(Uuid::from_bytes(be))
}

/// Parses an ATT `Read By Type Response` (`0x09`) for `0x2803` Characteristic Declarations.
/// Returns `(last_decl_handle, Vec<(value_handle, uuid)>)`.
pub fn parse_att_char_declarations(att_pdu: &[u8]) -> Option<(u16, Vec<(u16, Uuid)>)> {
    if att_pdu.len() < 2 || att_pdu[0] != ATT_OP_READ_BY_TYPE_RSP {
        return None;
    }
    let entry_len = att_pdu[1] as usize;
    if entry_len < 7 {
        return None;
    }
    let mut results = Vec::new();
    let mut last_handle = 0u16;
    let mut offset = 2;
    while offset + entry_len <= att_pdu.len() {
        let entry = &att_pdu[offset..offset + entry_len];
        let decl_handle = u16::from_le_bytes([entry[0], entry[1]]);
        last_handle = decl_handle;
        // entry[2] = properties, entry[3..5] = value handle, entry[5..] = UUID (2 or 16 bytes)
        let value_handle = u16::from_le_bytes([entry[3], entry[4]]);
        let uuid_bytes = &entry[5..];
        if uuid_bytes.len() == 16 {
            if let Some(uuid) = uuid_from_ble_le_bytes(uuid_bytes) {
                results.push((value_handle, uuid));
            }
        }
        offset += entry_len;
    }
    Some((last_handle, results))
}

#[derive(Debug, Clone, Copy)]
struct UsbEndpoints {
    interrupt_in: u8,
    bulk_in: u8,
    bulk_out: u8,
}

#[derive(Debug, Clone)]
struct HciSideHandle {
    conn_handle: u16,
    output_att_handle: u16,
    rumble_att_handle: Option<u16>,
}

type PendingConnWaiter = (u64, oneshot::Sender<Result<u16, String>>);

struct HciRuntime {
    interface: nusb::Interface,
    endpoints: UsbEndpoints,
}

/// Shared synchronization state between background USB reader loops and `scan`/`connect` calls.
struct HciShared {
    scan_results: StdMutex<Option<HashMap<u64, DiscoveredDevice>>>,
    pending_conn: StdMutex<Option<PendingConnWaiter>>,
    pending_att: StdMutex<HashMap<u16, oneshot::Sender<Vec<u8>>>>,
    handles: StdMutex<HashMap<JoyConSide, HciSideHandle>>,
    conn_to_side: StdMutex<HashMap<u16, (JoyConSide, u16)>>,
}

impl HciShared {
    fn new() -> Self {
        Self {
            scan_results: StdMutex::new(None),
            pending_conn: StdMutex::new(None),
            pending_att: StdMutex::new(HashMap::new()),
            handles: StdMutex::new(HashMap::new()),
            conn_to_side: StdMutex::new(HashMap::new()),
        }
    }
}

/// Phase 3 direct WinUSB HCI transport targeting 133 Hz (7.5 ms BLE connection interval).
pub struct WinUsbHciTransport {
    events_tx: broadcast::Sender<TransportEvent>,
    runtime: Arc<Mutex<Option<HciRuntime>>>,
    shared: Arc<HciShared>,
}

impl Drop for WinUsbHciTransport {
    fn drop(&mut self) {
        ACTIVE_WINUSB_DONGLE.store(0, Ordering::Relaxed);
    }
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
            runtime: Arc::new(Mutex::new(None)),
            shared: Arc::new(HciShared::new()),
        }
    }

    /// Opens and claims interface 0 on the first WinUSB-bound Bluetooth dongle,
    /// discovers its HCI/ACL endpoints, and starts the Interrupt-IN and Bulk-IN reader tasks.
    async fn ensure_runtime(&self) -> Result<(nusb::Interface, UsbEndpoints), TransportError> {
        let mut guard = self.runtime.lock().await;
        if let Some(rt) = guard.as_ref() {
            return Ok((rt.interface.clone(), rt.endpoints));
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

            let (compatible, _) = classify_winusb_dongle(info.vendor_id(), info.product_id());
            if !compatible {
                continue;
            }

            if let Ok(dev) = info.open() {
                let endpoints = discover_bt_endpoints(&dev);
                if let Ok(iface) = dev.claim_interface(0) {
                    log::info!(
                        "[WINUSB] Claimed Bluetooth dongle {:04X}:{:04X} (int_in=0x{:02X}, bulk_in=0x{:02X}, bulk_out=0x{:02X})",
                        info.vendor_id(),
                        info.product_id(),
                        endpoints.interrupt_in,
                        endpoints.bulk_in,
                        endpoints.bulk_out
                    );

                    let dev_key =
                        (u32::from(info.vendor_id()) << 16) | u32::from(info.product_id());
                    ACTIVE_WINUSB_DONGLE.store(dev_key, Ordering::Relaxed);

                    // Reset controller, enable LE Host Support (required on Realtek/dual-mode dongles),
                    // and enable HCI + LE Meta Events.
                    let reset = build_hci_command(HCI_OP_RESET, &[]);
                    let _ = send_hci_control(&iface, &reset).await;
                    tokio::time::sleep(Duration::from_millis(120)).await;

                    let le_host = build_hci_command(HCI_OP_WRITE_LE_HOST_SUPPORT, &[0x01, 0x00]);
                    let _ = send_hci_control(&iface, &le_host).await;

                    let mask = build_hci_command(
                        HCI_OP_SET_EVENT_MASK,
                        &[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x3F],
                    );
                    let _ = send_hci_control(&iface, &mask).await;

                    let le_mask = build_hci_command(
                        HCI_OP_LE_SET_EVENT_MASK,
                        &[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF],
                    );
                    let _ = send_hci_control(&iface, &le_mask).await;

                    spawn_hci_event_reader(
                        iface.clone(),
                        endpoints.interrupt_in,
                        Arc::clone(&self.shared),
                        self.events_tx.clone(),
                    );
                    spawn_acl_bulk_reader(
                        iface.clone(),
                        endpoints.bulk_in,
                        Arc::clone(&self.shared),
                        self.events_tx.clone(),
                    );

                    *guard = Some(HciRuntime {
                        interface: iface.clone(),
                        endpoints,
                    });
                    return Ok((iface, endpoints));
                }
            }
        }

        Err(TransportError::WinUsbError(
            "No WinUSB-bound Bluetooth dongle detected. Use Zadig to bind a dedicated USB Bluetooth adapter to WinUSB.".to_string(),
        ))
    }

    /// Sends an ATT request PDU and awaits the matching ATT response PDU on `conn_handle`.
    async fn att_roundtrip(
        &self,
        iface: &nusb::Interface,
        bulk_out: u8,
        conn_handle: u16,
        att_pdu: &[u8],
    ) -> Result<Vec<u8>, TransportError> {
        let (tx, rx) = oneshot::channel();
        if let Ok(mut pending) = self.shared.pending_att.lock() {
            pending.insert(conn_handle, tx);
        }

        let acl = build_acl_att_pdu(conn_handle, att_pdu);
        iface
            .bulk_out(bulk_out, acl)
            .await
            .into_result()
            .map_err(|e| TransportError::WinUsbError(format!("ATT bulk_out failed: {e}")))?;

        match tokio::time::timeout(Duration::from_millis(2000), rx).await {
            Ok(Ok(resp)) => Ok(resp),
            Ok(Err(_)) => Err(TransportError::WinUsbError(
                "ATT response channel closed".to_string(),
            )),
            Err(_) => {
                if let Ok(mut pending) = self.shared.pending_att.lock() {
                    pending.remove(&conn_handle);
                }
                Err(TransportError::WinUsbError(
                    "Timed out waiting for ATT response".to_string(),
                ))
            }
        }
    }

    /// Discovers Joy-Con 2 GATT handles (`input`, `output`, `rumble`, `cmd_resp`) and enables Notify CCCDs.
    async fn discover_and_init_gatt(
        &self,
        iface: &nusb::Interface,
        bulk_out: u8,
        conn_handle: u16,
    ) -> Result<(u16, u16, Option<u16>), TransportError> {
        // 1) Request MTU 247 so 63-byte input reports arrive unfragmented in one notification
        let mtu_req = [ATT_OP_EXCHANGE_MTU_REQ, 0xF7, 0x00];
        let _ = self.att_roundtrip(iface, bulk_out, conn_handle, &mtu_req).await;

        // 2) Walk all characteristic declarations (0x2803) from handle 0x0001..=0xFFFF
        let mut start_handle: u16 = 0x0001;
        let mut input_handle: Option<u16> = None;
        let mut output_handle: Option<u16> = None;
        let mut rumble_handle: Option<u16> = None;
        let mut cmd_resp_handle: Option<u16> = None;

        while start_handle < 0xFFFF {
            let mut req = [0u8; 7];
            req[0] = ATT_OP_READ_BY_TYPE_REQ;
            req[1..3].copy_from_slice(&start_handle.to_le_bytes());
            req[3..5].copy_from_slice(&0xFFFFu16.to_le_bytes());
            req[5..7].copy_from_slice(&GATT_UUID_CHARACTERISTIC.to_le_bytes());

            let resp = match self.att_roundtrip(iface, bulk_out, conn_handle, &req).await {
                Ok(r) => r,
                Err(_) => break,
            };

            if resp.first() == Some(&ATT_OP_ERROR_RSP) {
                break;
            }

            let Some((last_decl, chars)) = parse_att_char_declarations(&resp) else {
                break;
            };

            for (val_handle, char_uuid) in chars {
                if char_uuid == JOYCON2_INPUT_UUID {
                    log::debug!("[WINUSB GATT] matched input handle=0x{:04X}", val_handle);
                    input_handle = Some(val_handle);
                } else if char_uuid == JOYCON2_OUTPUT_UUID {
                    log::debug!("[WINUSB GATT] matched output handle=0x{:04X}", val_handle);
                    output_handle = Some(val_handle);
                } else if char_uuid == JOYCON2_CMD_RESPONSE_UUID {
                    log::debug!("[WINUSB GATT] matched cmd_resp handle=0x{:04X}", val_handle);
                    cmd_resp_handle = Some(val_handle);
                } else if char_uuid == JOYCON2_RUMBLE_UUID
                    || char_uuid == JOYCON2_RUMBLE_RIGHT_UUID
                {
                    log::debug!("[WINUSB GATT] matched rumble handle=0x{:04X}", val_handle);
                    rumble_handle = Some(val_handle);
                }
            }

            if last_decl == 0 || last_decl == 0xFFFF {
                break;
            }
            start_handle = last_decl.saturating_add(1);
        }

        let input_att = input_handle.ok_or_else(|| {
            TransportError::GattMissing("Joy-Con 2 input characteristic (...7fd2) not found via WinUSB".to_string())
        })?;
        let output_att = output_handle.ok_or_else(|| {
            TransportError::GattMissing("Joy-Con 2 command characteristic (649d4ac9-...) not found via WinUSB".to_string())
        })?;

        // 3) Enable Notify (0x0001) on Input CCCD (and Command Response CCCD if present)
        for target_val_handle in [Some(input_att), cmd_resp_handle].into_iter().flatten() {
            let cccd_handle = self
                .find_cccd_handle(iface, bulk_out, conn_handle, target_val_handle)
                .await
                .unwrap_or(target_val_handle.saturating_add(1));

            let mut write_cccd = [0u8; 5];
            write_cccd[0] = ATT_OP_WRITE_REQ;
            write_cccd[1..3].copy_from_slice(&cccd_handle.to_le_bytes());
            write_cccd[3..5].copy_from_slice(&0x0001u16.to_le_bytes());
            let _ = self
                .att_roundtrip(iface, bulk_out, conn_handle, &write_cccd)
                .await;
        }

        // 4) Send Joy-Con 2 init sequence (Player 1 LED + Feature Select + Activate)
        let led_cmd = build_player_led_command(0x01);
        let _ = iface
            .bulk_out(bulk_out, build_acl_att_write_cmd(conn_handle, output_att, &led_cmd))
            .await;
        tokio::time::sleep(Duration::from_millis(80)).await;

        let feat_cmd = build_enable_features_command(true);
        let _ = iface
            .bulk_out(bulk_out, build_acl_att_write_cmd(conn_handle, output_att, &feat_cmd))
            .await;
        tokio::time::sleep(Duration::from_millis(120)).await;

        let act_cmd = build_activate_features_command(true);
        let _ = iface
            .bulk_out(bulk_out, build_acl_att_write_cmd(conn_handle, output_att, &act_cmd))
            .await;

        Ok((input_att, output_att, rumble_handle))
    }

    async fn find_cccd_handle(
        &self,
        iface: &nusb::Interface,
        bulk_out: u8,
        conn_handle: u16,
        value_handle: u16,
    ) -> Option<u16> {
        let start = value_handle.saturating_add(1);
        let end = value_handle.saturating_add(4);
        let mut req = [0u8; 5];
        req[0] = ATT_OP_FIND_INFO_REQ;
        req[1..3].copy_from_slice(&start.to_le_bytes());
        req[3..5].copy_from_slice(&end.to_le_bytes());

        let resp = self.att_roundtrip(iface, bulk_out, conn_handle, &req).await.ok()?;
        if resp.len() < 6 || resp[0] != ATT_OP_FIND_INFO_RSP || resp[1] != 0x01 {
            return None;
        }
        // Format 0x01 = 4-byte pairs of [handle_lo, handle_hi, uuid16_lo, uuid16_hi]
        let mut idx = 2;
        while idx + 4 <= resp.len() {
            let h = u16::from_le_bytes([resp[idx], resp[idx + 1]]);
            let uuid16 = u16::from_le_bytes([resp[idx + 2], resp[idx + 3]]);
            if uuid16 == GATT_UUID_CCCD {
                return Some(h);
            }
            idx += 4;
        }
        None
    }

    /// Dispatches an incoming ACL packet into the shared event bus (also used in tests).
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

fn discover_bt_endpoints(dev: &nusb::Device) -> UsbEndpoints {
    let mut eps = UsbEndpoints {
        interrupt_in: 0x81,
        bulk_in: 0x82,
        bulk_out: 0x02,
    };
    if let Ok(cfg) = dev.active_configuration() {
        for iface in cfg.interfaces() {
            if iface.interface_number() != 0 {
                continue;
            }
            if let Some(alt) = iface.alt_settings().next() {
                for ep in alt.endpoints() {
                    match (ep.transfer_type(), ep.direction()) {
                        (EndpointType::Interrupt, Direction::In) => {
                            eps.interrupt_in = ep.address();
                        }
                        (EndpointType::Bulk, Direction::In) => {
                            eps.bulk_in = ep.address();
                        }
                        (EndpointType::Bulk, Direction::Out) => {
                            eps.bulk_out = ep.address();
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    eps
}

fn spawn_hci_event_reader(
    iface: nusb::Interface,
    interrupt_in: u8,
    shared: Arc<HciShared>,
    events_tx: broadcast::Sender<TransportEvent>,
) {
    tokio::spawn(async move {
        let mut logged_err = false;
        let mut adv_count: usize = 0;
        loop {
            // WinUSB requires IN transfer buffers to be an exact multiple of wMaxPacketSize (16 bytes for HCI Interrupt-IN)
            let completion = iface
                .interrupt_in(interrupt_in, RequestBuffer::new(256))
                .await;
            let buf = match completion.into_result() {
                Ok(b) => {
                    logged_err = false;
                    b
                }
                Err(e) => {
                    if !logged_err {
                        log::warn!("[WINUSB HCI] interrupt_in(0x{:02X}) error: {e}", interrupt_in);
                        logged_err = true;
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    continue;
                }
            };
            if buf.len() < 2 {
                continue;
            }

            match buf[0] {
                0x0E if buf.len() >= 6 => {
                    let opcode = u16::from_le_bytes([buf[3], buf[4]]);
                    let status = buf[5];
                    log::debug!(
                        "[WINUSB HCI] Command Complete opcode=0x{:04X} status=0x{:02X}",
                        opcode,
                        status
                    );
                }
                0x0F if buf.len() >= 6 => {
                    let status = buf[2];
                    let opcode = u16::from_le_bytes([buf[4], buf[5]]);
                    log::debug!(
                        "[WINUSB HCI] Command Status opcode=0x{:04X} status=0x{:02X}",
                        opcode,
                        status
                    );
                    if opcode == HCI_OP_LE_CREATE_CONN && status != 0x00 {
                        if let Ok(mut pending) = shared.pending_conn.lock() {
                            if let Some((_addr, tx)) = pending.take() {
                                let msg = if status == 0x09 {
                                    "Dongle rejected 2nd BLE connection (HCI 0x09: Connection Limit Exceeded). Some CSR8510 clones only allow 1 simultaneous BLE link.".to_string()
                                } else {
                                    format!("LE_Create_Connection rejected with HCI status 0x{status:02X}")
                                };
                                let _ = tx.send(Err(msg));
                            }
                        }
                    }
                }
                HCI_EVT_LE_META if buf.len() >= 3 => match buf[2] {
                    HCI_LE_SUBEVT_ADV_REPORT => {
                        adv_count += 1;
                        if adv_count <= 3 {
                            log::debug!("[WINUSB HCI] Received LE Adv Report #{} (len={})", adv_count, buf.len());
                        }
                        if let Some(dev) = parse_le_advertising_report(&buf) {
                            if let Ok(mut guard) = shared.scan_results.lock() {
                                if let Some(map) = guard.as_mut() {
                                    if !map.contains_key(&dev.address) {
                                        log::info!(
                                            "[WINUSB SCAN] Found {:?} at {} (rssi={})",
                                            dev.side,
                                            dev.address_formatted,
                                            dev.rssi
                                        );
                                    }
                                    map.insert(dev.address, dev);
                                }
                            }
                        }
                    }
                    HCI_LE_SUBEVT_CONN_COMPLETE | HCI_LE_SUBEVT_ENHANCED_CONN_COMPLETE
                        if buf.len() >= 14 =>
                    {
                        let status = buf[3];
                        let conn_handle = u16::from_le_bytes([buf[4], buf[5]]) & 0x0FFF;
                        let mut peer_addr: u64 = 0;
                        for i in 0..6 {
                            peer_addr |= u64::from(buf[8 + i]) << (i * 8);
                        }
                        log::info!(
                            "[WINUSB HCI] LE Connection Complete: status=0x{:02X} handle=0x{:04X} peer={}",
                            status,
                            conn_handle,
                            DiscoveredDevice::format_ble_address(peer_addr)
                        );
                        if let Ok(mut pending) = shared.pending_conn.lock() {
                            if let Some((expected_addr, tx)) = pending.take() {
                                if expected_addr == peer_addr || status != 0 {
                                    if status == 0 {
                                        let _ = tx.send(Ok(conn_handle));
                                    } else {
                                        let _ = tx.send(Err(format!(
                                            "LE Connection failed with HCI status 0x{status:02X}"
                                        )));
                                    }
                                } else {
                                    *pending = Some((expected_addr, tx));
                                }
                            }
                        }
                    }
                    _ => {}
                },
                HCI_EVT_DISCONNECTION_COMPLETE if buf.len() >= 6 => {
                    let conn_handle = u16::from_le_bytes([buf[3], buf[4]]) & 0x0FFF;
                    let maybe_side = shared
                        .conn_to_side
                        .lock()
                        .ok()
                        .and_then(|mut map| map.remove(&conn_handle))
                        .map(|(side, _)| side);
                    if let Some(side) = maybe_side {
                        if let Ok(mut handles) = shared.handles.lock() {
                            handles.remove(&side);
                        }
                        log::info!("[WINUSB HCI] Disconnected {:?} (handle=0x{:04X})", side, conn_handle);
                        let _ = events_tx.send(TransportEvent::Disconnected(side));
                    }
                }
                _ => {}
            }
        }
    });
}

fn spawn_acl_bulk_reader(
    iface: nusb::Interface,
    bulk_in: u8,
    shared: Arc<HciShared>,
    events_tx: broadcast::Sender<TransportEvent>,
) {
    tokio::spawn(async move {
        loop {
            let completion = iface.bulk_in(bulk_in, RequestBuffer::new(512)).await;
            let Ok(buf) = completion.into_result() else {
                tokio::time::sleep(Duration::from_millis(20)).await;
                continue;
            };
            let Some((conn_handle, att_pdu)) = parse_acl_att_pdu(&buf) else {
                continue;
            };

            match att_pdu[0] {
                ATT_OP_HANDLE_VALUE_NTF if att_pdu.len() >= 3 => {
                    let att_handle = u16::from_le_bytes([att_pdu[1], att_pdu[2]]);
                    let payload = &att_pdu[3..];
                    let side_info = shared
                        .conn_to_side
                        .lock()
                        .ok()
                        .and_then(|map| map.get(&conn_handle).copied());
                    if let Some((side, input_handle)) = side_info {
                        if att_handle == input_handle {
                            let _ = events_tx.send(TransportEvent::Packet(
                                TransportPacket::from_slice(side, payload),
                            ));
                        }
                    }
                }
                ATT_OP_ERROR_RSP
                | ATT_OP_EXCHANGE_MTU_RSP
                | ATT_OP_FIND_INFO_RSP
                | ATT_OP_READ_BY_TYPE_RSP
                | ATT_OP_WRITE_RSP => {
                    if let Ok(mut pending) = shared.pending_att.lock() {
                        if let Some(tx) = pending.remove(&conn_handle) {
                            let _ = tx.send(att_pdu.to_vec());
                        }
                    }
                }
                _ => {}
            }
        }
    });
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
    // Pace consecutive HCI control writes (40 ms) so CSR8510 chips never drop back-to-back commands
    tokio::time::sleep(Duration::from_millis(40)).await;
    Ok(())
}

#[async_trait]
impl JoyConTransport for WinUsbHciTransport {
    fn mode(&self) -> TransportMode {
        TransportMode::WinusbDirect
    }

    async fn scan(&self, timeout_ms: u64) -> Result<Vec<DiscoveredDevice>, TransportError> {
        let (iface, _eps) = self.ensure_runtime().await?;

        if let Ok(mut guard) = self.shared.scan_results.lock() {
            *guard = Some(HashMap::new());
        }

        // Configure Active LE scan (30 ms interval, 30 ms window, public own address, accept all)
        let scan_params = build_hci_command(
            HCI_OP_LE_SET_SCAN_PARAMS,
            &[0x01, 0x30, 0x00, 0x30, 0x00, 0x00, 0x00],
        );
        send_hci_control(&iface, &scan_params).await?;

        let enable_scan = build_hci_command(HCI_OP_LE_SET_SCAN_ENABLE, &[0x01, 0x00]);
        send_hci_control(&iface, &enable_scan).await?;

        tokio::time::sleep(Duration::from_millis(timeout_ms.clamp(1000, 10000))).await;

        let disable_scan = build_hci_command(HCI_OP_LE_SET_SCAN_ENABLE, &[0x00, 0x00]);
        let _ = send_hci_control(&iface, &disable_scan).await;

        let devices = self
            .shared
            .scan_results
            .lock()
            .ok()
            .and_then(|mut guard| guard.take())
            .map(|map| map.into_values().collect())
            .unwrap_or_default();

        Ok(devices)
    }

    async fn connect(&self, device: &DiscoveredDevice) -> Result<(), TransportError> {
        let (iface, eps) = self.ensure_runtime().await?;

        let (tx, rx) = oneshot::channel();
        if let Ok(mut pending) = self.shared.pending_conn.lock() {
            *pending = Some((device.address, tx));
        }

        let cmd = build_le_create_conn_133hz(device.address, device.address_is_random);
        send_hci_control(&iface, &cmd).await?;

        let conn_handle = match tokio::time::timeout(Duration::from_secs(5), rx).await {
            Ok(Ok(Ok(handle))) => handle,
            Ok(Ok(Err(msg))) => return Err(TransportError::ConnectionFailed(msg)),
            Ok(Err(_)) => {
                return Err(TransportError::ConnectionFailed(
                    "Connection waiter cancelled".to_string(),
                ))
            }
            Err(_) => {
                let cancel = build_hci_command(HCI_OP_LE_CREATE_CONN_CANCEL, &[]);
                let _ = send_hci_control(&iface, &cancel).await;
                return Err(TransportError::ConnectionFailed(
                    "Timed out waiting for WinUSB LE Connection Complete".to_string(),
                ));
            }
        };

        let (input_att_handle, output_att_handle, rumble_att_handle) = self
            .discover_and_init_gatt(&iface, eps.bulk_out, conn_handle)
            .await?;

        if let Ok(mut handles) = self.shared.handles.lock() {
            handles.insert(
                device.side,
                HciSideHandle {
                    conn_handle,
                    output_att_handle,
                    rumble_att_handle,
                },
            );
        }
        if let Ok(mut map) = self.shared.conn_to_side.lock() {
            map.insert(conn_handle, (device.side, input_att_handle));
        }

        log::info!(
            "[WINUSB] Connected {:?} at 133 Hz (conn=0x{:04X}, in=0x{:04X}, out=0x{:04X})",
            device.side,
            conn_handle,
            input_att_handle,
            output_att_handle
        );
        let _ = self.events_tx.send(TransportEvent::Connected(device.side));
        Ok(())
    }

    async fn disconnect(&self, side: JoyConSide) -> Result<(), TransportError> {
        let removed = self
            .shared
            .handles
            .lock()
            .ok()
            .and_then(|mut map| map.remove(&side));

        if let Some(h) = removed {
            if let Ok(mut map) = self.shared.conn_to_side.lock() {
                map.remove(&h.conn_handle);
            }
            if let Ok((iface, _eps)) = self.ensure_runtime().await {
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
        let (iface, eps) = self.ensure_runtime().await?;
        let (conn_handle, output_att_handle) = self
            .shared
            .handles
            .lock()
            .ok()
            .and_then(|map| map.get(&side).map(|h| (h.conn_handle, h.output_att_handle)))
            .ok_or(TransportError::NotConnected(side))?;

        let acl = build_acl_att_write_cmd(conn_handle, output_att_handle, payload);
        iface
            .bulk_out(eps.bulk_out, acl)
            .await
            .into_result()
            .map_err(|e| TransportError::WriteFailed(format!("WinUSB ACL write failed: {e}")))?;
        Ok(())
    }

    async fn send_rumble(&self, side: JoyConSide, payload: &[u8]) -> Result<(), TransportError> {
        let (iface, eps) = self.ensure_runtime().await?;
        let (conn_handle, rumble_att_handle) = self
            .shared
            .handles
            .lock()
            .ok()
            .and_then(|map| {
                map.get(&side)
                    .and_then(|h| h.rumble_att_handle.map(|rh| (h.conn_handle, rh)))
            })
            .ok_or(TransportError::NotConnected(side))?;

        let acl = build_acl_att_write_cmd(conn_handle, rumble_att_handle, payload);
        iface
            .bulk_out(eps.bulk_out, acl)
            .await
            .into_result()
            .map_err(|e| TransportError::WriteFailed(format!("WinUSB rumble write failed: {e}")))?;
        Ok(())
    }

    fn subscribe_events(&self) -> broadcast::Receiver<TransportEvent> {
        self.events_tx.subscribe()
    }
}

/// Parses an HCI LE Advertising Report (Event Code `0x3E`, Subevent `0x02`) for Joy-Con 2 devices,
/// matching Nintendo Company ID `0x0553` + Switch 2 Product IDs (`0x2067` Left / `0x2066` Right).
pub fn parse_le_advertising_report(event: &[u8]) -> Option<DiscoveredDevice> {
    if event.len() < 14 || event[0] != HCI_EVT_LE_META || event[2] != HCI_LE_SUBEVT_ADV_REPORT {
        return None;
    }
    let addr_is_random = event[5] == 0x01;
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
    let mut mfg_side: Option<JoyConSide> = None;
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
                    let payload = &field_val[2..];
                    if payload.windows(2).any(|w| w == [0x67, 0x20] || w == [0x20, 0x67]) {
                        mfg_side = Some(JoyConSide::Left);
                    } else if payload.windows(2).any(|w| w == [0x66, 0x20] || w == [0x20, 0x66]) {
                        mfg_side = Some(JoyConSide::Right);
                    }
                }
            }
            _ => {}
        }
        idx += 1 + field_len;
    }

    let side = JoyConSide::from_name(&name).or(mfg_side)?;
    let display_name = if name.is_empty() {
        match side {
            JoyConSide::Left => "Joy-Con 2 (L)".to_string(),
            JoyConSide::Right => "Joy-Con 2 (R)".to_string(),
        }
    } else {
        name
    };

    Some(DiscoveredDevice {
        address: addr,
        address_formatted: DiscoveredDevice::format_ble_address(addr),
        address_is_random: addr_is_random,
        name: display_name,
        side,
        rssi,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_133hz_le_create_connection_command() {
        let pkt = build_le_create_conn_133hz(0x112233445566, false);
        assert_eq!(pkt[0], 0x0D);
        assert_eq!(pkt[1], 0x20);
        assert_eq!(pkt[2], 25);
        assert_eq!(pkt[8], 0x00); // Public address
        assert_eq!(u16::from_le_bytes([pkt[16], pkt[17]]), 0x0006);
        assert_eq!(u16::from_le_bytes([pkt[18], pkt[19]]), 0x000C);
    }

    #[test]
    fn parses_nintendo_0553_advertising_report_without_local_name() {
        // Real Joy-Con 2 (L) manufacturer payload observed on hardware (0x0553 + 67 20)
        let ad: [u8; 12] = [
            11, 0xFF, 0x53, 0x05, 0x01, 0x00, 0x03, 0x7E, 0x05, 0x67, 0x20, 0x00,
        ];
        let mut evt = vec![
            0x3E,
            (11 + ad.len() + 1) as u8,
            0x02,
            0x01,
            0x00,
            0x00, // Public address
            0x75,
            0xB5,
            0xC6,
            0xAB,
            0xA9,
            0x3C,
            ad.len() as u8,
        ];
        evt.extend_from_slice(&ad);
        evt.push(0xC6); // RSSI = -58 dBm

        let dev = parse_le_advertising_report(&evt).expect("valid Joy-Con 2 (L) adv");
        assert_eq!(dev.side, JoyConSide::Left);
        assert!(!dev.address_is_random);
        assert_eq!(dev.address_formatted, "3C:A9:AB:C6:B5:75");
        assert_eq!(dev.name, "Joy-Con 2 (L)");
    }

    #[test]
    fn parses_128bit_att_characteristic_declarations() {
        let mut pdu = vec![ATT_OP_READ_BY_TYPE_RSP, 21]; // 2+1+2+16 = 21 bytes per entry
        // Decl handle 0x0013, props 0x04, value handle 0x0014, UUID = JOYCON2_OUTPUT_UUID (LE)
        pdu.extend_from_slice(&0x0013u16.to_le_bytes());
        pdu.push(0x04);
        pdu.extend_from_slice(&0x0014u16.to_le_bytes());
        let mut out_le = *JOYCON2_OUTPUT_UUID.as_bytes();
        out_le.reverse();
        pdu.extend_from_slice(&out_le);

        let (last_decl, list) = parse_att_char_declarations(&pdu).expect("valid ATT char list");
        assert_eq!(last_decl, 0x0013);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0], (0x0014, JOYCON2_OUTPUT_UUID));
    }

    #[test]
    fn roundtrips_acl_att_notification_parser() {
        let mut acl = Vec::new();
        acl.extend_from_slice(&0x0040u16.to_le_bytes());
        acl.extend_from_slice(&11u16.to_le_bytes());
        acl.extend_from_slice(&7u16.to_le_bytes());
        acl.extend_from_slice(&L2CAP_CID_ATT.to_le_bytes());
        acl.push(ATT_OP_HANDLE_VALUE_NTF);
        acl.extend_from_slice(&0x0015u16.to_le_bytes());
        acl.extend_from_slice(&[1, 2, 3, 4]);

        let (conn, att, payload) = parse_acl_att_notification(&acl).expect("valid ATT notification");
        assert_eq!(conn, 0x0040);
        assert_eq!(att, 0x0015);
        assert_eq!(payload, vec![1, 2, 3, 4]);
    }

    #[test]
    fn classifies_compatible_and_incompatible_winusb_dongles() {
        assert_eq!(classify_winusb_dongle(0x0A12, 0x0001), (true, None));

        for (vid, pid) in [
            (0x8087, 0x0032), // Intel AX210 built-in
            (0x2357, 0x0604), // TP-Link UB500 (Realtek)
            (0x0BDA, 0x8771), // Generic Realtek
            (0x0E8D, 0x0616), // MediaTek built-in
            (0x0CF3, 0xE300), // Qualcomm/Atheros built-in
            (0x33FA, 0x0001), // Barrot
            (0x1234, 0x5678), // Unverified
        ] {
            let (compatible, reason) = classify_winusb_dongle(vid, pid);
            assert!(!compatible, "{vid:04X}:{pid:04X} must be blocked");
            assert!(reason.is_some());
        }
    }
}
