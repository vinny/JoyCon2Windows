use crate::core::protocol::RawStick;

/// Calibration bounds for a single 12-bit analog stick (`0..=4095`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StickCalibration {
    pub center_x: u16,
    pub center_y: u16,
    pub min_x: u16,
    pub max_x: u16,
    pub min_y: u16,
    pub max_y: u16,
}

impl Default for StickCalibration {
    fn default() -> Self {
        Self {
            center_x: 2048,
            center_y: 2048,
            min_x: 600,
            max_x: 3496,
            min_y: 600,
            max_y: 3496,
        }
    }
}

impl StickCalibration {
    /// Captures a new resting center while preserving reasonable travel bounds.
    pub fn recenter(&mut self, sample: RawStick) {
        self.center_x = sample.x.clamp(1200, 2900);
        self.center_y = sample.y.clamp(1200, 2900);
    }

    /// Expands min/max bounds dynamically when the user pushes the stick past prior limits.
    pub fn expand_bounds(&mut self, sample: RawStick) {
        if sample.x < self.min_x && sample.x > 100 {
            self.min_x = sample.x;
        }
        if sample.x > self.max_x && sample.x < 4000 {
            self.max_x = sample.x;
        }
        if sample.y < self.min_y && sample.y > 100 {
            self.min_y = sample.y;
        }
        if sample.y > self.max_y && sample.y < 4000 {
            self.max_y = sample.y;
        }
    }

    /// Normalizes a raw 12-bit stick reading into XInput `(x, y)` `i16` values (`-32768..=32767`).
    ///
    /// - Applies radial deadzone (`deadzone_percent` in `0.0..=20.0`).
    /// - Joy-Con 2 raw Y increases upward, matching XInput (+Y = up).
    pub fn normalize(&self, raw: RawStick, deadzone_percent: f32) -> (i16, i16) {
        let nx = normalize_axis(raw.x, self.center_x, self.min_x, self.max_x);
        let ny = normalize_axis(raw.y, self.center_y, self.min_y, self.max_y);

        let safe_dz = if deadzone_percent.is_finite() {
            deadzone_percent.clamp(0.0, 20.0)
        } else {
            8.0
        };
        let deadzone = safe_dz / 100.0;
        let magnitude = (nx * nx + ny * ny).sqrt();

        if magnitude <= deadzone || magnitude == 0.0 {
            return (0, 0);
        }

        // Rescale magnitude smoothly from [deadzone, 1.0] -> [0.0, 1.0]
        let clamped_mag = magnitude.min(1.0);
        let scaled_mag = ((clamped_mag - deadzone) / (1.0 - deadzone)).clamp(0.0, 1.0);
        let scale = scaled_mag / magnitude;

        let fx = (nx * scale).clamp(-1.0, 1.0);
        let fy = (ny * scale).clamp(-1.0, 1.0);

        (float_to_i16(fx), float_to_i16(fy))
    }
}

fn normalize_axis(raw: u16, center: u16, min: u16, max: u16) -> f32 {
    let raw_f = f32::from(raw);
    let center_f = f32::from(center);
    if raw >= center {
        let span = f32::from(max.saturating_sub(center)).max(1.0);
        ((raw_f - center_f) / span).clamp(0.0, 1.0)
    } else {
        let span = f32::from(center.saturating_sub(min)).max(1.0);
        -((center_f - raw_f) / span).clamp(0.0, 1.0)
    }
}

fn float_to_i16(v: f32) -> i16 {
    if v >= 0.0 {
        (v * f32::from(i16::MAX)).round() as i16
    } else {
        (v * 32768.0).round().clamp(f32::from(i16::MIN), 0.0) as i16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn center_maps_to_zero() {
        let cal = StickCalibration::default();
        let (x, y) = cal.normalize(RawStick { x: 2048, y: 2048 }, 8.0);
        assert_eq!((x, y), (0, 0));
    }

    #[test]
    fn deadzone_suppresses_small_drift() {
        let cal = StickCalibration::default();
        // ~4% deflection should be zeroed under 10% deadzone
        let (x, y) = cal.normalize(RawStick { x: 2100, y: 2048 }, 10.0);
        assert_eq!((x, y), (0, 0));
    }

    #[test]
    fn y_axis_maps_up_positive_and_down_negative_for_xinput() {
        let cal = StickCalibration::default();
        // High raw Y -> positive XInput Y (stick pushed up)
        let (_, y_up) = cal.normalize(RawStick { x: 2048, y: 3496 }, 0.0);
        assert_eq!(y_up, i16::MAX);

        // Low raw Y -> negative XInput Y (stick pushed down)
        let (_, y_down) = cal.normalize(RawStick { x: 2048, y: 600 }, 0.0);
        assert_eq!(y_down, i16::MIN);
    }

    #[test]
    fn full_right_maps_to_max() {
        let cal = StickCalibration::default();
        let (x, y) = cal.normalize(RawStick { x: 3496, y: 2048 }, 8.0);
        assert_eq!(x, i16::MAX);
        assert_eq!(y, 0);
    }
}
