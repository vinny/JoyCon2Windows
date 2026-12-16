use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

/// Primary proprietary GATT service UUID for Nintendo Switch 2 Joy-Con 2 controllers.
pub const JOYCON2_SERVICE_UUID_STR: &str = "ab7de9be-89fe-49ad-828f-118f09df7fd0";
/// Output / Subcommand characteristic UUID (Write Without Response).
pub const JOYCON2_OUTPUT_UUID_STR: &str = "649d4ac9-8eb7-4e6c-af44-1ea54fe5f005";
/// Command Response characteristic UUID (Notify).
pub const JOYCON2_CMD_RESPONSE_UUID_STR: &str = "c765a961-d9d8-4d36-a20a-5315b111836a";
/// Output / Vibration (HD Rumble) characteristic UUIDs (Write Without Response).
pub const JOYCON2_RUMBLE_UUID_STR: &str = "289326cb-a471-485d-a8f4-240c14f18241";
pub const JOYCON2_RUMBLE_RIGHT_UUID_STR: &str = "fa19b0fb-cd1f-46a7-84a1-bbb09e00c149";
/// Input Report characteristic UUID (Read, Notify).
pub const JOYCON2_INPUT_UUID_STR: &str = "ab7de9be-89fe-49ad-828f-118f09df7fd2";

pub const JOYCON2_SERVICE_UUID: Uuid = Uuid::from_u128(0xab7de9be_89fe_49ad_828f_118f09df7fd0);
pub const JOYCON2_OUTPUT_UUID: Uuid = Uuid::from_u128(0x649d4ac9_8eb7_4e6c_af44_1ea54fe5f005);
pub const JOYCON2_CMD_RESPONSE_UUID: Uuid =
    Uuid::from_u128(0xc765a961_d9d8_4d36_a20a_5315b111836a);
pub const JOYCON2_RUMBLE_UUID: Uuid = Uuid::from_u128(0x289326cb_a471_485d_a8f4_240c14f18241);
pub const JOYCON2_RUMBLE_RIGHT_UUID: Uuid =
    Uuid::from_u128(0xfa19b0fb_cd1f_46a7_84a1_bbb09e00c149);
pub const JOYCON2_INPUT_UUID: Uuid = Uuid::from_u128(0xab7de9be_89fe_49ad_828f_118f09df7fd2);

/// Nintendo Co., Ltd. Bluetooth SIG Company Identifier (0x0553).
pub const NINTENDO_MANUFACTURER_ID: u16 = 0x0553;

/// Expected raw BLE input report length (Report ID 0x05 is omitted over BLE).
pub const RAW_INPUT_REPORT_LEN: usize = 63;

/// Feature bitmask constants for Joy-Con 2 initialization.
/// Note: IMU (0x04) and optical mouse sensor (0x10) are intentionally kept disabled.
pub const FEATURE_BUTTONS: u8 = 0x01;
pub const FEATURE_ANALOG_STICKS: u8 = 0x02;
pub const FEATURE_RUMBLE: u8 = 0x20;

/// Default feature mask: buttons + analog sticks + rumble (no IMU, no optical mouse).
pub const DEFAULT_FEATURE_MASK: u8 = FEATURE_BUTTONS | FEATURE_ANALOG_STICKS | FEATURE_RUMBLE;

/// Standard 8-byte Joy-Con 2 BLE subcommand header magic and transport constants.
const CMD_HEADER_MAGIC: u8 = 0x91;
const TRANSPORT_BLE: u8 = 0x01;
const CMD_SET_FEATURES: u8 = 0x0C;
const SUBCMD_SET_FEATURE_MASK: u8 = 0x02;
const SUBCMD_ACTIVATE_FEATURES: u8 = 0x04;
const CMD_POWER: u8 = 0x01;
const SUBCMD_SLEEP: u8 = 0x06;
const CMD_PLAYER_LED: u8 = 0x09;
const SUBCMD_SET_LED: u8 = 0x07;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JoyConSide {
    Left,
    Right,
}

impl JoyConSide {
    /// Identify controller side from BLE advertised local name or manufacturer payload hints.
    pub fn from_name(name: &str) -> Option<Self> {
        let lower = name.to_ascii_lowercase();
        if lower.contains("joy-con 2 (l)") || lower.contains("joy-con (l)") || lower.ends_with("(l)") {
            Some(Self::Left)
        } else if lower.contains("joy-con 2 (r)") || lower.contains("joy-con (r)") || lower.ends_with("(r)") {
            Some(Self::Right)
        } else {
            None
        }
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ProtocolError {
    #[error("input report too short: expected at least {expected} bytes, got {actual}")]
    ReportTooShort { expected: usize, actual: usize },
}

/// Decoded button flags from raw bytes `[4..7]` (Little-Endian bitmask).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawButtons {
    // Byte [4] - Right face & shoulder buttons
    pub y: bool,
    pub x: bool,
    pub b: bool,
    pub a: bool,
    pub r: bool,
    pub zr: bool,

    // Byte [5] - Shared system & stick clicks
    pub minus: bool,
    pub plus: bool,
    pub r_stick: bool,
    pub l_stick: bool,
    pub home: bool,
    pub capture: bool,
    pub c_button: bool,

    // Byte [6] - Left D-pad & shoulder buttons
    pub down: bool,
    pub up: bool,
    pub right: bool,
    pub left: bool,
    pub l: bool,
    pub zl: bool,
}

impl RawButtons {
    pub fn from_bytes(b4: u8, b5: u8, b6: u8) -> Self {
        Self {
            y: (b4 & 0x01) != 0,
            x: (b4 & 0x02) != 0,
            b: (b4 & 0x04) != 0,
            a: (b4 & 0x08) != 0,
            r: (b4 & 0x40) != 0,
            zr: (b4 & 0x80) != 0,

            minus: (b5 & 0x01) != 0,
            plus: (b5 & 0x02) != 0,
            r_stick: (b5 & 0x04) != 0,
            l_stick: (b5 & 0x08) != 0,
            home: (b5 & 0x10) != 0,
            capture: (b5 & 0x20) != 0,
            c_button: (b5 & 0x40) != 0,

            down: (b6 & 0x01) != 0,
            up: (b6 & 0x02) != 0,
            right: (b6 & 0x04) != 0,
            left: (b6 & 0x08) != 0,
            l: (b6 & 0x40) != 0,
            zl: (b6 & 0x80) != 0,
        }
    }

    pub fn any_pressed(&self) -> bool {
        self.y
            || self.x
            || self.b
            || self.a
            || self.r
            || self.zr
            || self.minus
            || self.plus
            || self.r_stick
            || self.l_stick
            || self.home
            || self.capture
            || self.c_button
            || self.down
            || self.up
            || self.right
            || self.left
            || self.l
            || self.zl
    }
}

/// Raw 12-bit analog stick sample (`0..=4095`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawStick {
    pub x: u16,
    pub y: u16,
}

impl Default for RawStick {
    fn default() -> Self {
        Self { x: 2048, y: 2048 }
    }
}

impl RawStick {
    /// Unpacks 3 bytes into two 12-bit unsigned coordinates (`0..=4095`).
    ///
    /// Layout:
    /// - `x = b0 | ((b1 & 0x0F) << 8)`
    /// - `y = (b1 >> 4) | (b2 << 4)`
    pub fn unpack(bytes: [u8; 3]) -> Self {
        let b0 = u16::from(bytes[0]);
        let b1 = u16::from(bytes[1]);
        let b2 = u16::from(bytes[2]);
        let x = b0 | ((b1 & 0x0F) << 8);
        let y = (b1 >> 4) | (b2 << 4);
        Self { x, y }
    }
}

/// Decoded Joy-Con 2 63-byte BLE input report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputReport {
    pub rolling_counter: u8,
    pub buttons: RawButtons,
    pub left_stick: RawStick,
    pub right_stick: RawStick,
    /// Estimated battery percentage (`0..=100`).
    pub battery_percent: u8,
    pub is_charging: bool,
}

/// Parses a 63-byte Joy-Con 2 BLE input report.
///
/// Offsets:
/// - `[0]`: Rolling counter
/// - `[1]`: Battery status byte (high nibble level 0..=8, bit 4 charging indicator)
/// - `[4..=6]`: Button bitmask (Little-Endian)
/// - `[10..=12]`: Left stick (12-bit packed)
/// - `[13..=15]`: Right stick (12-bit packed)
pub fn parse_input_report(data: &[u8]) -> Result<InputReport, ProtocolError> {
    if data.len() < 16 {
        return Err(ProtocolError::ReportTooShort {
            expected: RAW_INPUT_REPORT_LEN,
            actual: data.len(),
        });
    }

    let rolling_counter = data[0];
    let (battery_percent, is_charging) = parse_battery_from_report(data);
    let buttons = RawButtons::from_bytes(data[4], data[5], data[6]);
    let left_stick = RawStick::unpack([data[10], data[11], data[12]]);
    let right_stick = RawStick::unpack([data[13], data[14], data[15]]);

    Ok(InputReport {
        rolling_counter,
        buttons,
        left_stick,
        right_stick,
        battery_percent,
        is_charging,
    })
}

/// Decodes Joy-Con 2 battery percentage from the 63-byte BLE input report.
///
/// In Switch 2 BLE input reports, bytes `[0..=3]` are a rolling packet counter,
/// while the battery ADC reading (u16 LE) sits at offset `31..=32`:
/// - `~3100` = 0% (cutoff)
/// - `~3620` = 100% (empirically verified on Joy-Con 2 L & R at full charge: 3623 / 3631)
fn parse_battery_from_report(data: &[u8]) -> (u8, bool) {
    const BATTERY_MIN_RAW: u16 = 3100;
    const BATTERY_MAX_RAW: u16 = 3620;

    let raw_val = if data.len() >= 33 {
        let v = u16::from_le_bytes([data[31], data[32]]);
        if (2800..=4350).contains(&v) {
            Some(v)
        } else {
            None
        }
    } else {
        None
    };

    let percent = match raw_val {
        Some(v) => {
            let clamped = v.clamp(BATTERY_MIN_RAW, BATTERY_MAX_RAW);
            let raw_pct = ((u32::from(clamped - BATTERY_MIN_RAW) * 100)
                / u32::from(BATTERY_MAX_RAW - BATTERY_MIN_RAW)) as u8;
            // Round to nearest 5% to prevent 1-2% ADC jitter on the bar
            ((raw_pct + 2) / 5 * 5).min(100)
        }
        None => 100,
    };

    let is_charging = raw_val.is_some_and(|v| v >= 3700);
    (percent, is_charging)
}

/// Builds a standard 8-byte Joy-Con 2 subcommand packet:
/// `[command] [0x91] [transport] [subcommand] [0x00] [data_length] [0x00] [0x00] [data...]`
pub fn build_subcommand(command: u8, subcommand: u8, data: &[u8]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(8 + data.len());
    packet.push(command);
    packet.push(CMD_HEADER_MAGIC);
    packet.push(TRANSPORT_BLE);
    packet.push(subcommand);
    packet.push(0x00);
    packet.push(data.len() as u8);
    packet.push(0x00);
    packet.push(0x00);
    packet.extend_from_slice(data);
    packet
}

/// Builds the feature mask configuration subcommand (`0C 91 01 02 00 04 00 00 <mask> 00 00 00`).
/// Enables buttons (`0x01`), analog sticks (`0x02`), and optionally rumble (`0x20`).
/// Keeps IMU (`0x04`) and optical mouse (`0x10`) disabled.
pub fn build_enable_features_command(enable_rumble: bool) -> Vec<u8> {
    let mut mask = FEATURE_BUTTONS | FEATURE_ANALOG_STICKS;
    if enable_rumble {
        mask |= FEATURE_RUMBLE;
    }
    build_subcommand(CMD_SET_FEATURES, SUBCMD_SET_FEATURE_MASK, &[mask, 0x00, 0x00, 0x00])
}

/// Builds the feature activation commit subcommand (`0C 91 01 04 00 04 00 00 <mask> 00 00 00`).
pub fn build_activate_features_command(enable_rumble: bool) -> Vec<u8> {
    let mut mask = FEATURE_BUTTONS | FEATURE_ANALOG_STICKS;
    if enable_rumble {
        mask |= FEATURE_RUMBLE;
    }
    build_subcommand(CMD_SET_FEATURES, SUBCMD_ACTIVATE_FEATURES, &[mask, 0x00, 0x00, 0x00])
}

/// Builds the subcommand that sets the player indicator LEDs (`09 91 01 07 00 08 00 00 <mask> 00..`).
/// Setting the player LEDs also completes the Joy-Con 2 pairing state so it stops flashing and stays connected.
pub fn build_player_led_command(led_mask: u8) -> Vec<u8> {
    build_subcommand(
        CMD_PLAYER_LED,
        SUBCMD_SET_LED,
        &[led_mask & 0x0F, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    )
}

/// Builds a 17-byte Joy-Con 2 BLE HD Rumble packet (`0x00` + 16-byte actuator block).
///
/// - `low_intensity` (`0..=255`): low-band heavy motor intensity (Xbox large motor).
/// - `high_intensity` (`0..=255`): high-band crisp motor intensity (Xbox small motor).
/// - `seq`: 4-bit rolling sequence counter (`0..=15`).
pub fn build_rumble_packet(low_intensity: u8, high_intensity: u8, seq: u8) -> [u8; 17] {
    let mut pkt = [0u8; 17];
    // Byte 0: BLE report ID / padding (0x00)
    pkt[0] = 0x00;

    if low_intensity == 0 && high_intensity == 0 {
        // Neutral / stop packet: 1 empty sample
        pkt[1] = 0x50 | (seq & 0x0F);
        return pkt;
    }

    // Header: 0x40 | (3 samples << 4) | seq = 0x70 | (seq & 0x0F)
    pkt[1] = 0x70 | (seq & 0x0F);

    // Encode 10-bit Low Band (freq ~160 Hz -> 0x100) + 10-bit High Band (freq ~320 Hz -> 0x180)
    let low_freq: u64 = if low_intensity > 0 { 0x100 } else { 0 };
    let low_amp: u64 = (u64::from(low_intensity) * 1023) / 255;
    let high_freq: u64 = if high_intensity > 0 { 0x180 } else { 0 };
    let high_amp: u64 = (u64::from(high_intensity) * 1023) / 255;

    let packed_40bit: u64 = (low_freq & 0x3FF)
        | ((low_amp & 0x3FF) << 10)
        | ((high_freq & 0x3FF) << 20)
        | ((high_amp & 0x3FF) << 30);
    let sample = packed_40bit.to_le_bytes();

    // Repeat the 5-byte sample across all 3 sample slots (bytes 2..=16) for smooth continuous vibration
    pkt[2..7].copy_from_slice(&sample[..5]);
    pkt[7..12].copy_from_slice(&sample[..5]);
    pkt[12..17].copy_from_slice(&sample[..5]);
    pkt
}

/// Builds the subcommand that puts the Joy-Con 2 into low-power Sleep mode.
pub fn build_sleep_command() -> Vec<u8> {
    build_subcommand(CMD_POWER, SUBCMD_SLEEP, &[0x00])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpacks_12bit_stick_extremes_and_center() {
        // Center: x = 0x800 (2048), y = 0x800 (2048)
        // b0 = 0x00, b1 = (0x08) | ((0x00) << 4) = 0x08, b2 = 0x80
        let center = RawStick::unpack([0x00, 0x08, 0x80]);
        assert_eq!(center.x, 2048);
        assert_eq!(center.y, 2048);

        // Max: x = 0xFFF (4095), y = 0xFFF (4095)
        let max = RawStick::unpack([0xFF, 0xFF, 0xFF]);
        assert_eq!(max.x, 4095);
        assert_eq!(max.y, 4095);

        // Min: x = 0, y = 0
        let min = RawStick::unpack([0x00, 0x00, 0x00]);
        assert_eq!(min.x, 0);
        assert_eq!(min.y, 0);

        // Asymmetric: x = 0x123 (291), y = 0xABC (2748)
        // b0 = 0x23, b1 = 0xC1, b2 = 0xAB
        let asym = RawStick::unpack([0x23, 0xC1, 0xAB]);
        assert_eq!(asym.x, 0x123);
        assert_eq!(asym.y, 0xABC);
    }

    #[test]
    fn parses_63_byte_input_report() {
        let mut raw = [0u8; RAW_INPUT_REPORT_LEN];
        raw[0] = 42;
        raw[31..33].copy_from_slice(&3490u16.to_le_bytes()); // ~75% calibrated Joy-Con 2 reading
        raw[4] = 0x01 | 0x08 | 0x80; // Y, A, ZR
        raw[5] = 0x02 | 0x04 | 0x40; // Plus, R-Stick, C button
        raw[6] = 0x02 | 0x40 | 0x80; // Up, L, ZL
        raw[10..13].copy_from_slice(&[0x00, 0x08, 0x80]); // Left stick center
        raw[13..16].copy_from_slice(&[0xFF, 0xFF, 0xFF]); // Right stick max

        let report = parse_input_report(&raw).expect("valid 63-byte report");
        assert_eq!(report.rolling_counter, 42);
        assert_eq!(report.battery_percent, 75);
        assert!(!report.is_charging);
        assert!(report.buttons.y);
        assert!(report.buttons.a);
        assert!(report.buttons.zr);
        assert!(!report.buttons.x);
        assert!(report.buttons.plus);
        assert!(report.buttons.r_stick);
        assert!(report.buttons.c_button);
        assert!(report.buttons.up);
        assert!(report.buttons.l);
        assert!(report.buttons.zl);
        assert_eq!(report.left_stick, RawStick { x: 2048, y: 2048 });
        assert_eq!(report.right_stick, RawStick { x: 4095, y: 4095 });
    }

    #[test]
    fn rejects_short_report() {
        let err = parse_input_report(&[0u8; 8]).unwrap_err();
        assert_eq!(
            err,
            ProtocolError::ReportTooShort {
                expected: RAW_INPUT_REPORT_LEN,
                actual: 8,
            }
        );
    }

    #[test]
    fn builds_feature_and_sleep_subcommands() {
        let feat = build_enable_features_command(true);
        assert_eq!(
            feat,
            vec![0x0C, 0x91, 0x01, 0x02, 0x00, 0x04, 0x00, 0x00, 0x23, 0x00, 0x00, 0x00]
        );

        let act = build_activate_features_command(true);
        assert_eq!(
            act,
            vec![0x0C, 0x91, 0x01, 0x04, 0x00, 0x04, 0x00, 0x00, 0x23, 0x00, 0x00, 0x00]
        );

        let led = build_player_led_command(0x01);
        assert_eq!(
            led,
            vec![
                0x09, 0x91, 0x01, 0x07, 0x00, 0x08, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00,
                0x00, 0x00, 0x00
            ]
        );

        let sleep = build_sleep_command();
        assert_eq!(
            sleep,
            vec![0x01, 0x91, 0x01, 0x06, 0x00, 0x01, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn builds_rumble_active_and_neutral_packets() {
        let stop = build_rumble_packet(0, 0, 3);
        assert_eq!(stop[0], 0x00);
        assert_eq!(stop[1], 0x53);
        assert!(stop[2..].iter().all(|&b| b == 0));

        let active = build_rumble_packet(255, 128, 5);
        assert_eq!(active[0], 0x00);
        assert_eq!(active[1], 0x75);
        assert_eq!(&active[2..7], &active[7..12]);
        assert_eq!(&active[7..12], &active[12..17]);
        assert!(active[2..7].iter().any(|&b| b != 0));
    }

    #[test]
    fn identifies_joycon_side_from_name() {
        assert_eq!(JoyConSide::from_name("Joy-Con 2 (L)"), Some(JoyConSide::Left));
        assert_eq!(JoyConSide::from_name("Joy-Con 2 (R)"), Some(JoyConSide::Right));
        assert_eq!(JoyConSide::from_name("Pro Controller 2"), None);
    }
}
