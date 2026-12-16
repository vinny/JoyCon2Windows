use thiserror::Error;

use crate::core::merger::XInputState;

/// Official ViGEmBus driver release URL shown when the driver is missing on Windows.
pub const VIGEMBUS_DOWNLOAD_URL: &str = "https://github.com/nefarius/ViGEmBus/releases/latest";

#[derive(Debug, Error)]
pub enum VigemError {
    #[error("ViGEmBus driver is not installed or unavailable: {0}")]
    DriverUnavailable(String),
    #[error("failed to update virtual Xbox 360 controller: {0}")]
    UpdateFailed(String),
}

#[cfg(windows)]
mod platform {
    use super::*;
    use vigem_client::{Client, TargetId, XButtons, XGamepad, Xbox360Wired};

    pub struct VirtualXbox360 {
        target: Xbox360Wired<Client>,
    }

    impl VirtualXbox360 {
        pub fn connect() -> Result<Self, VigemError> {
            let client =
                Client::connect().map_err(|e| VigemError::DriverUnavailable(e.to_string()))?;
            let mut target = Xbox360Wired::new(client, TargetId::XBOX360_WIRED);
            target
                .plugin()
                .map_err(|e| VigemError::DriverUnavailable(e.to_string()))?;
            target
                .wait_ready()
                .map_err(|e| VigemError::DriverUnavailable(e.to_string()))?;
            Ok(Self { target })
        }

        pub fn check_driver_installed() -> bool {
            Client::connect().is_ok()
        }

        pub fn update(&mut self, state: &XInputState) -> Result<(), VigemError> {
            let mut bits: u16 = 0;
            if state.dpad_up {
                bits |= XButtons::UP;
            }
            if state.dpad_down {
                bits |= XButtons::DOWN;
            }
            if state.dpad_left {
                bits |= XButtons::LEFT;
            }
            if state.dpad_right {
                bits |= XButtons::RIGHT;
            }
            if state.start {
                bits |= XButtons::START;
            }
            if state.back {
                bits |= XButtons::BACK;
            }
            if state.left_thumb {
                bits |= XButtons::LTHUMB;
            }
            if state.right_thumb {
                bits |= XButtons::RTHUMB;
            }
            if state.left_shoulder {
                bits |= XButtons::LB;
            }
            if state.right_shoulder {
                bits |= XButtons::RB;
            }
            if state.guide {
                bits |= XButtons::GUIDE;
            }
            if state.a {
                bits |= XButtons::A;
            }
            if state.b {
                bits |= XButtons::B;
            }
            if state.x {
                bits |= XButtons::X;
            }
            if state.y {
                bits |= XButtons::Y;
            }

            let gamepad = XGamepad {
                buttons: XButtons { raw: bits },
                left_trigger: state.left_trigger,
                right_trigger: state.right_trigger,
                thumb_lx: state.thumb_lx,
                thumb_ly: state.thumb_ly,
                thumb_rx: state.thumb_rx,
                thumb_ry: state.thumb_ry,
            };

            self.target
                .update(&gamepad)
                .map_err(|e| VigemError::UpdateFailed(e.to_string()))
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::*;

    pub struct VirtualXbox360;

    impl VirtualXbox360 {
        pub fn connect() -> Result<Self, VigemError> {
            Err(VigemError::DriverUnavailable(
                "ViGEmBus is only supported on Windows".to_string(),
            ))
        }

        pub fn check_driver_installed() -> bool {
            false
        }

        pub fn update(&mut self, _state: &XInputState) -> Result<(), VigemError> {
            Ok(())
        }
    }
}

pub use platform::VirtualXbox360;
