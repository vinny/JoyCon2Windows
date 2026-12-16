use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::core::calibration::StickCalibration;
use crate::core::protocol::{InputReport, JoyConSide, RawButtons};

/// Face button layout mapping mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ButtonLayout {
    /// Swaps A↔B and X↔Y so physical positions match an Xbox 360 controller.
    Xbox,
    /// Preserves Nintendo labels directly (A->A, B->B, X->X, Y->Y).
    Nintendo,
}

impl Default for ButtonLayout {
    fn default() -> Self {
        Self::Xbox
    }
}

/// Platform-agnostic Xbox 360 gamepad state ready to be sent to ViGEmBus.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct XInputState {
    pub a: bool,
    pub b: bool,
    pub x: bool,
    pub y: bool,
    pub dpad_up: bool,
    pub dpad_down: bool,
    pub dpad_left: bool,
    pub dpad_right: bool,
    pub start: bool,
    pub back: bool,
    pub guide: bool,
    pub left_shoulder: bool,
    pub right_shoulder: bool,
    pub left_thumb: bool,
    pub right_thumb: bool,
    pub left_trigger: u8,
    pub right_trigger: u8,
    pub thumb_lx: i16,
    pub thumb_ly: i16,
    pub thumb_rx: i16,
    pub thumb_ry: i16,
}

#[derive(Debug, Clone, Copy, Default)]
struct SideState {
    connected: bool,
    buttons: RawButtons,
    stick_x: i16,
    stick_y: i16,
    battery_percent: Option<u8>,
    is_charging: bool,
    calibration: StickCalibration,
    calibrated_center: bool,
}

/// Merges independent Left and Right Joy-Con 2 streams into one unified Xbox 360 state.
pub struct ControllerMerger {
    left: SideState,
    right: SideState,
    layout: ButtonLayout,
    deadzone_percent: f32,
    last_activity: Instant,
}

impl Default for ControllerMerger {
    fn default() -> Self {
        Self::new(ButtonLayout::Xbox, 8.0)
    }
}

impl ControllerMerger {
    pub fn new(layout: ButtonLayout, deadzone_percent: f32) -> Self {
        let safe_dz = if deadzone_percent.is_finite() {
            deadzone_percent.clamp(0.0, 20.0)
        } else {
            8.0
        };
        Self {
            left: SideState::default(),
            right: SideState::default(),
            layout,
            deadzone_percent: safe_dz,
            last_activity: Instant::now(),
        }
    }

    pub fn set_layout(&mut self, layout: ButtonLayout) {
        self.layout = layout;
    }

    pub fn layout(&self) -> ButtonLayout {
        self.layout
    }

    pub fn set_deadzone(&mut self, deadzone_percent: f32) {
        if deadzone_percent.is_finite() {
            self.deadzone_percent = deadzone_percent.clamp(0.0, 20.0);
        }
    }

    pub fn deadzone(&self) -> f32 {
        self.deadzone_percent
    }

    pub fn mark_connected(&mut self, side: JoyConSide) {
        let state = self.side_mut(side);
        state.connected = true;
        state.calibrated_center = false;
        self.last_activity = Instant::now();
    }

    /// Resets only the disconnected side's inputs so the virtual Xbox 360 controller stays alive.
    pub fn mark_disconnected(&mut self, side: JoyConSide) {
        let state = self.side_mut(side);
        state.connected = false;
        state.buttons = RawButtons::default();
        state.stick_x = 0;
        state.stick_y = 0;
        state.battery_percent = None;
        state.is_charging = false;
        state.calibrated_center = false;
    }

    pub fn is_connected(&self, side: JoyConSide) -> bool {
        self.side(side).connected
    }

    pub fn battery(&self, side: JoyConSide) -> Option<u8> {
        self.side(side).battery_percent
    }

    pub fn is_charging(&self, side: JoyConSide) -> bool {
        self.side(side).is_charging
    }

    pub fn last_activity(&self) -> Instant {
        self.last_activity
    }

    /// Updates state from a newly received 63-byte input report for the given side.
    pub fn update_report(&mut self, side: JoyConSide, report: InputReport) -> XInputState {
        let deadzone = self.deadzone_percent;
        let state = self.side_mut(side);
        state.connected = true;
        state.battery_percent = Some(report.battery_percent);
        state.is_charging = report.is_charging;

        let raw_stick = match side {
            JoyConSide::Left => report.left_stick,
            JoyConSide::Right => report.right_stick,
        };

        if !state.calibrated_center {
            state.calibration.recenter(raw_stick);
            state.calibrated_center = true;
        } else {
            state.calibration.expand_bounds(raw_stick);
        }

        let (sx, sy) = state.calibration.normalize(raw_stick, deadzone);
        let moved = sx.abs() > 3000 || sy.abs() > 3000;
        let pressed = report.buttons.any_pressed();

        state.buttons = report.buttons;
        state.stick_x = sx;
        state.stick_y = sy;

        if moved || pressed {
            self.last_activity = Instant::now();
        }

        self.build_xinput_state()
    }

    /// Builds the current merged Xbox 360 controller state.
    pub fn build_xinput_state(&self) -> XInputState {
        let l = &self.left;
        let r = &self.right;

        let (a, b, x, y) = match self.layout {
            // Xbox physical layout: Nintendo B (bottom) -> Xbox A, Nintendo A (right) -> Xbox B,
            // Nintendo Y (left) -> Xbox X, Nintendo X (top) -> Xbox Y.
            ButtonLayout::Xbox => (r.buttons.b, r.buttons.a, r.buttons.y, r.buttons.x),
            // Nintendo label layout: direct 1:1 label mapping.
            ButtonLayout::Nintendo => (r.buttons.a, r.buttons.b, r.buttons.x, r.buttons.y),
        };

        XInputState {
            a,
            b,
            x,
            y,
            dpad_up: l.buttons.up,
            dpad_down: l.buttons.down,
            dpad_left: l.buttons.left,
            dpad_right: l.buttons.right,
            start: r.buttons.plus,
            back: l.buttons.minus,
            guide: r.buttons.home || r.buttons.c_button,
            left_shoulder: l.buttons.l,
            right_shoulder: r.buttons.r,
            left_thumb: l.buttons.l_stick,
            right_thumb: r.buttons.r_stick,
            left_trigger: if l.buttons.zl { 255 } else { 0 },
            right_trigger: if r.buttons.zr { 255 } else { 0 },
            thumb_lx: l.stick_x,
            thumb_ly: l.stick_y,
            thumb_rx: r.stick_x,
            thumb_ry: r.stick_y,
        }
    }

    fn side(&self, side: JoyConSide) -> &SideState {
        match side {
            JoyConSide::Left => &self.left,
            JoyConSide::Right => &self.right,
        }
    }

    fn side_mut(&mut self, side: JoyConSide) -> &mut SideState {
        match side {
            JoyConSide::Left => &mut self.left,
            JoyConSide::Right => &mut self.right,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::protocol::RawStick;

    fn sample_report(buttons: RawButtons, left_stick: RawStick, right_stick: RawStick) -> InputReport {
        InputReport {
            rolling_counter: 1,
            buttons,
            left_stick,
            right_stick,
            battery_percent: 85,
            is_charging: false,
        }
    }

    #[test]
    fn merges_left_and_right_into_xbox_layout() {
        let mut merger = ControllerMerger::new(ButtonLayout::Xbox, 8.0);
        let left_btn = RawButtons {
            up: true,
            l: true,
            zl: true,
            minus: true,
            ..Default::default()
        };
        let right_btn = RawButtons {
            b: true, // Nintendo B -> Xbox A
            y: true, // Nintendo Y -> Xbox X
            r: true,
            zr: true,
            plus: true,
            ..Default::default()
        };

        merger.update_report(
            JoyConSide::Left,
            sample_report(left_btn, RawStick::default(), RawStick::default()),
        );
        let state = merger.update_report(
            JoyConSide::Right,
            sample_report(right_btn, RawStick::default(), RawStick::default()),
        );

        assert!(state.a);
        assert!(!state.b);
        assert!(state.x);
        assert!(!state.y);
        assert!(state.dpad_up);
        assert!(state.left_shoulder);
        assert!(state.right_shoulder);
        assert_eq!(state.left_trigger, 255);
        assert_eq!(state.right_trigger, 255);
        assert!(state.back);
        assert!(state.start);
    }

    #[test]
    fn switches_to_nintendo_layout() {
        let mut merger = ControllerMerger::new(ButtonLayout::Nintendo, 8.0);
        let right_btn = RawButtons {
            a: true,
            x: true,
            ..Default::default()
        };

        let state = merger.update_report(
            JoyConSide::Right,
            sample_report(right_btn, RawStick::default(), RawStick::default()),
        );

        assert!(state.a);
        assert!(!state.b);
        assert!(state.x);
        assert!(!state.y);
    }

    #[test]
    fn disconnecting_one_side_only_zeroes_that_side() {
        let mut merger = ControllerMerger::new(ButtonLayout::Xbox, 8.0);
        merger.update_report(
            JoyConSide::Left,
            sample_report(
                RawButtons {
                    left: true,
                    zl: true,
                    ..Default::default()
                },
                RawStick::default(),
                RawStick::default(),
            ),
        );
        merger.update_report(
            JoyConSide::Right,
            sample_report(
                RawButtons {
                    b: true,
                    zr: true,
                    ..Default::default()
                },
                RawStick::default(),
                RawStick::default(),
            ),
        );

        merger.mark_disconnected(JoyConSide::Left);
        let state = merger.build_xinput_state();

        assert!(!state.dpad_left);
        assert_eq!(state.left_trigger, 0);
        assert!(state.a);
        assert_eq!(state.right_trigger, 255);
    }
}
