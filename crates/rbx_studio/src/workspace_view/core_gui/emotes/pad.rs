//! The open wheel on a gamepad, as the real client does it (the macOS
//! client with a virtual Xbox pad, 2026-12-05).

use super::super::CoreGuiView;
use super::{slot_at, PICTURE_AT};

/// How far the left stick tilts before it points at a slot: past 80% of
/// full tilt on the real client (0.8 doesn't, 0.82 does).
const STICK_PICK: f32 = 0.8;

impl CoreGuiView {
    /// A gamepad button while the wheel is up, as on the real client: A
    /// plays the slot the left stick points at (with none, nothing
    /// happens) and B closes it. `None` for the buttons the wheel leaves
    /// to the game; the D-pad does nothing to it.
    pub(in crate::workspace_view::core_gui) fn wheel_pad(&mut self, code: &str) -> Option<bool> {
        match code {
            "ButtonA" => {
                if let Some(slot) = self.wheel.hover {
                    self.pick(slot);
                }
                Some(true)
            }
            "ButtonB" => {
                self.set_wheel(false);
                Some(true)
            }
            _ => None,
        }
    }

    /// The left stick (`Thumbstick1`, y up). While the wheel is up it
    /// points at a slot, kept when the stick comes back to the middle, and
    /// the character stands still; the right stick still turns the camera.
    /// The Escape menu takes it too. Whether the game doesn't hear it.
    pub(crate) fn left_stick(&mut self, x: f32, y: f32) -> bool {
        if self.wheel_open() {
            let tilt = x.hypot(y);
            if tilt > STICK_PICK {
                let r = PICTURE_AT / tilt;
                self.wheel.hover = slot_at(x * r, -y * r).filter(|s| self.filled(*s));
            }
            return true;
        }
        if self.menu {
            return true;
        }
        self.wheel.stick_to_game = x != 0. || y != 0.;
        false
    }

    /// Once, when the wheel is up over a character the game still has
    /// walking: the game's left stick goes back to the middle.
    pub(crate) fn take_stick_release(&mut self) -> bool {
        self.wheel_open() && std::mem::take(&mut self.wheel.stick_to_game)
    }
}
