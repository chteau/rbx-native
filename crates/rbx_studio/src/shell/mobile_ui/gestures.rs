//! Gestures on the touch editor: what the host recognises (two fingers
//! pan, two- and three-finger taps undo and redo, three held toggle the
//! HUD), and the swipe in from an upright phone's edge that steps tabs.

use gpui_kit::*;

use crate::mobile::layout::Form;
use crate::mobile::touch::{Gesture, TapAction};

use super::super::Shell;
use super::{EDGE, SWIPE};

impl Shell {
    /// The host's gestures: two fingers pan the camera, a two- or
    /// three-finger tap undoes or redoes, three fingers held toggle the
    /// performance HUD.
    pub(super) fn mobile_gesture(&mut self, gesture: Gesture, cx: &mut Context<Self>) {
        match gesture {
            Gesture::Pan {
                x,
                y,
                dx,
                dy,
                phase,
            } => {
                let viewport = self.viewport.clone();
                self.with_window(cx, move |_, window, cx| {
                    viewport.update(cx, |view, cx| {
                        view.touch_pan(point(px(x), px(y)), (dx, dy), phase, window, cx)
                    });
                });
            }
            Gesture::Tap { fingers } => match crate::mobile::touch::tap_action(fingers) {
                Some(TapAction::Undo) => {
                    self.undo(cx);
                    self.mobile_say(t!("mobileui-undone"), cx);
                }
                Some(TapAction::Redo) => {
                    self.redo(cx);
                    self.mobile_say(t!("mobileui-redone"), cx);
                }
                None => {}
            },
            Gesture::LongPress { fingers: 3 } => {
                let mut performance = self.performance();
                performance.overlay = !performance.overlay;
                self.set_performance(performance, cx);
            }
            Gesture::LongPress { .. } => {}
        }
    }

    /// A swipe in from the side of an upright phone's screen steps to the
    /// next or previous tab.
    pub(super) fn m_edge_swipe(&self, form: Form, cx: &mut Context<Self>) -> impl IntoElement {
        let shell = cx.entity().downgrade();
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                if form != Form::Portrait {
                    return;
                }
                window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let _ = shell.update(cx, |shell, cx| {
                        let handled = shell.m_edge_swipe_step(event, bounds, cx);
                        if handled {
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    });
                });
            },
        )
        .absolute()
        .inset_0()
    }

    pub(super) fn m_edge_swipe_step(
        &mut self,
        event: &TouchDragEvent,
        bounds: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        match event.phase {
            TouchPhase::Started => {
                let x = event.start_position.x;
                let near = x - bounds.left() < px(EDGE) || bounds.right() - x < px(EDGE);
                if near && self.mobile.settings.is_none() && self.mobile.sheet.is_none() {
                    self.mobile.swipe = Some(event.start_position);
                }
                // Not claimed yet: a tap by the edge (a chevron, a back
                // arrow) still has to click.
                false
            }
            TouchPhase::Moved => self
                .mobile
                .swipe
                .is_some_and(|start| (event.position.x - start.x).abs() > px(EDGE / 2.)),
            TouchPhase::Ended | TouchPhase::Cancelled => {
                let Some(start) = self.mobile.swipe.take() else {
                    return false;
                };
                let dx = f32::from(event.position.x - start.x);
                let swiped = event.phase == TouchPhase::Ended && dx.abs() >= SWIPE;
                if swiped {
                    // A swipe to the left brings the tab on the right in.
                    let tab = self.mobile.prefs().tab;
                    if let Some(next) = tab.step(dx < 0.) {
                        self.mobile_show_tab(next, cx);
                    }
                }
                swiped
            }
        }
    }
}
