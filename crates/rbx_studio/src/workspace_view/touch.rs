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

/// How far from a finger a gizmo handle still answers it: half of a 44 px
/// touch target.
const HANDLE_REACH: f32 = 22.;

/// The finger's own point, then rings at half and full reach around it.
fn reach_points(at: Point<Pixels>) -> Vec<Point<Pixels>> {
    let mut points = vec![at];
    for radius in [HANDLE_REACH / 2., HANDLE_REACH] {
        for step in 0..8 {
            let angle = step as f32 * std::f32::consts::FRAC_PI_4;
            points.push(point(
                at.x + px(radius * angle.cos()),
                at.y + px(radius * angle.sin()),
            ));
        }
    }
    points
}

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

    /// Two fingers moving together pan the camera (the host's gesture, in
    /// window pixels): `phase` 0 starts, 2 moves, 1 ends.
    pub(crate) fn touch_pan(
        &mut self,
        at: Point<Pixels>,
        delta: (f32, f32),
        phase: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match phase {
            0 => self.begin_pan(at, window.scale_factor(), window, cx),
            2 if self.looking => self.pump.input(CameraInput::MouseLook {
                dx: delta.0,
                dy: delta.1,
            }),
            1 => self.end_look(),
            _ => {}
        }
    }

    /// A finger landing on, or within [`HANDLE_REACH`] of, a gizmo handle:
    /// the point that grabs it.
    fn handle_near(&self, at: Point<Pixels>, scale: f32) -> Option<Point<Pixels>> {
        reach_points(at).into_iter().find(|&point| {
            self.cursor_ray(point, scale)
                .is_some_and(|ray| self.grab_handle(ray, false, false).is_some())
        })
    }

    /// A one-finger drag on the view: on a handle it drags the handle
    /// (claimed, so GPUI doesn't also turn it into a camera pan).
    pub(super) fn touch_drag(
        &mut self,
        event: &TouchDragEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let scale = window.scale_factor();
        match event.phase {
            TouchPhase::Started => {
                if self.play.is_some() {
                    return false;
                }
                let Some(grab) = self.handle_near(event.start_position, scale) else {
                    return false;
                };
                self.touch_grab = Some(grab - event.start_position);
                self.press(grab, Modifiers::default(), scale, cx);
                true
            }
            TouchPhase::Moved => {
                let Some(offset) = self.touch_grab else {
                    return false;
                };
                if self.dragging() {
                    self.drag_pending = Some((event.position + offset, Modifiers::default()));
                    cx.notify();
                }
                true
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                if self.touch_grab.take().is_none() {
                    return false;
                }
                self.end_drag(window, cx);
                true
            }
        }
    }

    /// Where the context bar sits: the top centre of the selection's box,
    /// on the view, in logical pixels.
    pub(crate) fn selection_top(&self, scale: f32) -> Option<Point<Pixels>> {
        let models: Vec<_> = self.targets.iter().map(|target| target.model).collect();
        if models.is_empty() {
            return None;
        }
        let (centre, size) =
            crate::dragger::free::selection_box(glam::Mat3::IDENTITY, glam::Vec3::ZERO, models);
        self.project_world(centre + glam::Vec3::Y * size.y * 0.5, scale)
            .or_else(|| self.project_world(centre, scale))
    }

    /// Listens for one-finger drags over the view, for [`Self::touch_drag`].
    /// Touch builds only (`mobile::layout::enabled`).
    pub(super) fn touch_layer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity().downgrade();
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                if !crate::mobile::layout::enabled() {
                    return;
                }
                window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble
                        || (event.phase == TouchPhase::Started
                            && !bounds.contains(&event.start_position))
                    {
                        return;
                    }
                    let claimed = view
                        .update(cx, |view, cx| view.touch_drag(event, window, cx))
                        .unwrap_or(false);
                    if claimed {
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }

    pub(super) fn pinch(&mut self, event: &PinchEvent) {
        let notches = pinch_notches(event.delta);
        if notches != 0. {
            self.camera_moves = self.camera_moves.wrapping_add(1);
            self.pump.input(CameraInput::Wheel { notches });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{classify, pinch_notches, reach_points, Pan, HANDLE_REACH};
    use gpui_kit::{point, px, TouchPhase};

    #[test]
    fn a_handle_answers_a_finger_within_a_44_px_target() {
        let at = point(px(100.), px(100.));
        let points = reach_points(at);
        assert_eq!(points[0], at);
        let farthest = points
            .iter()
            .map(|p| f32::from(p.x - at.x).hypot(f32::from(p.y - at.y)))
            .fold(0., f32::max);
        assert!((farthest - HANDLE_REACH).abs() < 0.01);
        assert_eq!(HANDLE_REACH * 2., 44.);
    }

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
