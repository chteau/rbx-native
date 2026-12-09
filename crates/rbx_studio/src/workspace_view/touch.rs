//! Touch on the viewport (the Android app): one finger dragging turns the
//! camera and two fingers pinching zoom it, as Roblox's own mobile camera
//! does. GPUI turns a finger pan into pixel scrolls that carry a touch phase
//! (`Started` first, `Ended` or `Cancelled` last, the fling's tail included).
//! Only on Android: a desktop trackpad's two-finger scroll carries the same
//! phases (macOS reports them), and there it must keep zooming.

use gpui_kit::*;

use super::WorkspaceView;
use rbx_viewer::CameraInput;

/// Wheel notches a full pinch spread (a `PinchEvent` delta of 1.0) is worth:
/// three, so a pinch zooms about as far per gesture as a flick of the wheel.
const PINCH_ZOOM_NOTCHES: f32 = 3.;

/// What a scroll event does to the camera when it is a finger pan.
#[derive(Debug, PartialEq)]
pub(super) enum Pan {
    Begin {
        dx: f32,
        dy: f32,
    },
    Turn {
        dx: f32,
        dy: f32,
    },
    End,
    /// Not a finger pan: the wheel's zoom.
    Wheel,
}

/// Sorts a scroll event; `panning` is whether a finger pan is in progress.
pub(super) fn classify(phase: TouchPhase, delta: Point<Pixels>, panning: bool) -> Pan {
    let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
    match phase {
        TouchPhase::Started => Pan::Begin { dx, dy },
        TouchPhase::Moved if panning => Pan::Turn { dx, dy },
        TouchPhase::Ended | TouchPhase::Cancelled if panning => Pan::End,
        _ => Pan::Wheel,
    }
}

/// How far the camera zooms for a pinch step.
pub(super) fn pinch_notches(delta: f32) -> f32 {
    delta * PINCH_ZOOM_NOTCHES
}

impl WorkspaceView {
    /// Turns the camera when `event` is a finger pan; `false` leaves it to
    /// the wheel.
    pub(super) fn touch_scroll(
        &mut self,
        event: &ScrollWheelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let delta = event.delta.pixel_delta(px(1.));
        match classify(event.touch_phase, delta, self.touch_look) {
            Pan::Begin { dx, dy } => {
                self.touch_look = true;
                self.begin_look(window, cx);
                self.pump.input(CameraInput::MouseLook { dx, dy });
            }
            Pan::Turn { dx, dy } => self.pump.input(CameraInput::MouseLook { dx, dy }),
            Pan::End => {
                self.touch_look = false;
                self.end_look();
            }
            Pan::Wheel => return false,
        }
        true
    }

    pub(super) fn pinch(&mut self, event: &PinchEvent) {
        let notches = pinch_notches(event.delta);
        if notches != 0. {
            self.pump.input(CameraInput::Wheel { notches });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{classify, pinch_notches, Pan};
    use gpui_kit::{point, px, TouchPhase};

    #[test]
    fn a_finger_pan_turns_the_camera_from_start_to_end() {
        let d = point(px(4.), px(-2.));
        assert_eq!(
            classify(TouchPhase::Started, d, false),
            Pan::Begin { dx: 4., dy: -2. }
        );
        assert_eq!(
            classify(TouchPhase::Moved, d, true),
            Pan::Turn { dx: 4., dy: -2. }
        );
        assert_eq!(classify(TouchPhase::Ended, d, true), Pan::End);
        assert_eq!(classify(TouchPhase::Cancelled, d, true), Pan::End);
    }

    #[test]
    fn a_wheel_still_zooms() {
        let d = point(px(0.), px(120.));
        assert_eq!(classify(TouchPhase::Moved, d, false), Pan::Wheel);
        assert_eq!(classify(TouchPhase::Ended, d, false), Pan::Wheel);
    }

    #[test]
    fn a_full_spread_is_three_notches() {
        assert_eq!(pinch_notches(1.), 3.);
        assert_eq!(pinch_notches(-0.5), -1.5);
    }
}
