//! The tab's layout: what the effect is and where it goes on top, the
//! picture with the layer's settings beside it, the timeline, the transport.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Gesture, Shell};
use crate::shell::chrome;
use crate::tokens;

/// How far a drag of one pixel turns the camera, in radians.
const TURN: f32 = 0.008;

impl Shell {
    pub(in crate::shell) fn vfx_editor(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.vfx_frame(cx);
        let strip = self.vfx_strip(cx);
        if self.vfx.gallery {
            let gallery = self.vfx_gallery(cx);
            let toast = self.toast_overlay(|shell| &mut shell.vfx.toast, "vfx-toast", cx);
            return v_flex()
                .id("vfx-editor")
                .relative()
                .size_full()
                .bg(tokens::dock())
                .child(strip)
                .child(div().flex_1().min_h_0().child(gallery))
                .children(toast)
                .into_any_element();
        }
        let picture = self.vfx_picture(window, cx);
        let panel = self.vfx_panel(window, cx);
        let palette = self.vfx_palette(cx);
        let timeline = self.vfx_timeline(window, cx);
        let transport = self.vfx_transport(cx);
        let toast = self.toast_overlay(|shell| &mut shell.vfx.toast, "vfx-toast", cx);
        v_flex()
            .id("vfx-editor")
            .size_full()
            .bg(tokens::dock())
            .track_focus(&self.vfx.focus)
            .on_key_down(cx.listener(|shell, event: &KeyDownEvent, window, cx| {
                // A key typed in one of the fields bubbles up here too.
                if !shell.vfx.focus.is_focused(window) || event.keystroke.modifiers.modified() {
                    return;
                }
                match event.keystroke.key.as_str() {
                    "space" => shell.vfx_play(cx),
                    "delete" | "backspace" => shell.vfx_edit(cx, |editor| editor.delete()),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(strip)
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .overflow_hidden()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_h(px(80.))
                                    .w_full()
                                    .overflow_hidden()
                                    .child(picture)
                                    .children(toast),
                            )
                            .child(palette)
                            .child(timeline)
                            .child(transport),
                    )
                    .child(panel),
            )
            .into_any_element()
    }

    fn vfx_strip(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let editor = &self.vfx.editor;
        let title = format!(
            "{}{}",
            editor.effect.name,
            if editor.dirty { " •" } else { "" }
        );
        let (can_undo, can_redo) = (editor.can_undo(), editor.can_redo());
        let new = chrome::button("vfx-new", t!("vfx-new"), self.vfx.gallery)
            .tooltip(|window, cx| crate::shell::tooltip::text(t!("vfx-new-tooltip"), window, cx))
            .on_click(cx.listener(|shell, _, _, cx| {
                shell.vfx.gallery = !shell.vfx.gallery;
                cx.notify();
            }));
        let tools = h_flex()
            .gap(px(4.))
            .items_center()
            .child(
                div()
                    .px(px(8.))
                    .text_size(tokens::text_sm())
                    .text_color(tokens::text_label())
                    .child(title),
            )
            .child(
                tool("vfx-undo", IconName::Undo2, t!("vfx-undo"), can_undo).on_click(cx.listener(
                    |shell, _, _, cx| {
                        shell.undo_vfx(cx);
                    },
                )),
            )
            .child(
                tool("vfx-redo", IconName::Redo2, t!("vfx-redo"), can_redo).on_click(cx.listener(
                    |shell, _, _, cx| {
                        shell.redo_vfx(cx);
                    },
                )),
            )
            .child(new)
            .child(
                chrome::button("vfx-open", t!("vfx-open"), false)
                    .tooltip(|window, cx| {
                        crate::shell::tooltip::text(t!("vfx-open-tooltip"), window, cx)
                    })
                    .on_click(cx.listener(|shell, _, _, cx| shell.open_selected_effect(cx))),
            )
            .child(
                chrome::button("vfx-save", t!("vfx-save"), true)
                    .tooltip(|window, cx| {
                        crate::shell::tooltip::text(t!("vfx-save-tooltip"), window, cx)
                    })
                    .on_click(cx.listener(|shell, _, _, cx| shell.save_vfx(cx))),
            )
            .into_any_element();
        div()
            .w_full()
            .flex_none()
            .child(chrome::dock_strip(Vec::new(), Some(tools), true))
            .into_any_element()
    }

    fn vfx_picture(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (image, gone) = self.vfx.preview.show(self.vfx.time);
        if let Some(gone) = gone {
            // Every image drawn stays in the window's atlas until dropped.
            cx.drop_image(gone, Some(window));
        }
        let empty = self.vfx.editor.effect.layers.is_empty();
        let progress = self.vfx.preview.busy().then(|| self.vfx.preview.progress());
        let error = self.vfx.preview.error.clone();
        let own_camera = self.vfx.editor.effect.has_camera();
        let pane = self.vfx.pane.clone();
        div()
            .id("vfx-picture")
            .relative()
            .size_full()
            .bg(tokens::black())
            .flex()
            .items_center()
            .justify_center()
            .when(!own_camera, |this| {
                this.cursor_grab()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|shell, event: &MouseDownEvent, window, cx| {
                            window.focus(&shell.vfx.focus, cx);
                            shell.vfx.gesture = Some(Gesture::Orbit { at: event.position });
                        }),
                    )
                    .on_scroll_wheel(cx.listener(|shell, event: &ScrollWheelEvent, _, cx| {
                        let by = f32::from(event.delta.pixel_delta(px(20.)).y);
                        shell.vfx_zoom((-by * 0.004).exp(), cx);
                    }))
            })
            .when_some(image, |this, image| {
                // Filmed in the tab's own shape: this only covers the moment
                // between pulling the window and the new clip.
                this.child(img(image).size_full().object_fit(ObjectFit::Cover))
            })
            .child(
                canvas(move |b, _, _| pane.set(Some(b)), |_, _, _, _| {})
                    .absolute()
                    .size_full(),
            )
            .when(empty, |this| this.child(note(t!("vfx-empty").into())))
            .when_some(progress, |this, done| {
                this.child(
                    div()
                        .absolute()
                        .left_0()
                        .bottom_0()
                        .h(px(3.))
                        .w(relative(done.max(0.01)))
                        .bg(tokens::check_on()),
                )
            })
            .when_some(error, |this, error| {
                this.child(
                    div()
                        .absolute()
                        .left(px(8.))
                        .bottom(px(10.))
                        .child(note(t!("vfx-preview-failed", error = error).into())),
                )
            })
            .into_any_element()
    }

    fn vfx_zoom(&mut self, by: f32, cx: &mut Context<Self>) {
        let zoom = &mut self.vfx.orbit.zoom;
        *zoom = (*zoom * by).clamp(0.2, 5.0);
        self.vfx.touched();
        cx.notify();
    }

    /// The window root's mouse move: a drag goes on wherever it is taken.
    pub(in crate::shell) fn vfx_drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(gesture) = &mut self.vfx.gesture else {
            return;
        };
        // Let go outside the window, where no release was told.
        if event.pressed_button != Some(MouseButton::Left) {
            self.vfx_release(cx);
            return;
        }
        match gesture {
            Gesture::Orbit { at } => {
                let by = event.position - *at;
                *at = event.position;
                let orbit = &mut self.vfx.orbit;
                orbit.yaw -= f32::from(by.x) * TURN;
                orbit.pitch = (orbit.pitch + f32::from(by.y) * TURN).clamp(-0.3, 1.5);
                self.vfx.touched();
            }
            Gesture::Scrub => self.vfx_scrub(event.position),
            Gesture::Bar {
                layer,
                grab,
                was,
                x,
                moved,
            } => {
                let by = f32::from(event.position.x) - *x;
                // A click that shakes a little is still a click.
                if !*moved && by.abs() < 3.0 {
                    return;
                }
                let (layer, grab, was) = (*layer, *grab, *was);
                if !std::mem::replace(moved, true) {
                    self.vfx.editor.mark();
                }
                let seconds = by / self.vfx.timeline.scale;
                self.vfx
                    .editor
                    .drag(layer, grab, was, seconds, event.modifiers.shift);
                self.vfx.touched();
            }
        }
        cx.notify();
    }

    /// The window root's mouse up.
    pub(in crate::shell) fn vfx_release(&mut self, cx: &mut Context<Self>) {
        if self.vfx.gesture.take().is_some() {
            cx.notify();
        }
    }

    fn vfx_transport(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let effect = &self.vfx.editor.effect;
        let playing = self.vfx.playing;
        let time = format!("{:.2} / {:.2} s", self.vfx.time, effect.total());
        let cost = t!(
            "vfx-cost",
            layers = effect.layers.len(),
            particles = effect.particles(),
            parts = effect.pieces()
        );
        let play_label = if playing {
            t!("vfx-pause")
        } else {
            t!("vfx-play")
        };
        let far = |id: &'static str, text: &'static str, zoom: f32| {
            chrome::button(id, text, (self.vfx.orbit.zoom - zoom).abs() < 0.01).on_click(
                cx.listener(move |shell, _, _, cx| {
                    shell.vfx.orbit.zoom = zoom;
                    shell.vfx.touched();
                    cx.notify();
                }),
            )
        };
        let views = (!effect.has_camera()).then(|| {
            h_flex()
                .gap(px(2.))
                .child(far("vfx-near", t!("vfx-near"), 0.5))
                .child(far("vfx-middle", t!("vfx-middle"), 1.0))
                .child(far("vfx-far", t!("vfx-far"), 2.0))
        });
        h_flex()
            .id("vfx-transport")
            .w_full()
            .h(tokens::dock_tabs_height())
            .flex_none()
            .items_center()
            .gap(px(4.))
            .px(px(8.))
            .bg(tokens::chrome())
            .border_t(px(1.))
            .border_color(tokens::border())
            .child(
                tool("vfx-start", IconName::ChevronFirst, t!("vfx-start"), true).on_click(
                    cx.listener(|shell, _, _, cx| {
                        shell.vfx.time = 0.0;
                        cx.notify();
                    }),
                ),
            )
            .child(
                tool(
                    "vfx-play",
                    if playing {
                        IconName::Pause
                    } else {
                        IconName::Play
                    },
                    play_label,
                    true,
                )
                .on_click(cx.listener(|shell, _, _, cx| shell.vfx_play(cx))),
            )
            .child(
                tool("vfx-again", IconName::Repeat, t!("vfx-again"), true)
                    .when(self.vfx.again, |this| this.bg(tokens::accent_soft()))
                    .on_click(cx.listener(|shell, _, _, cx| {
                        shell.vfx.again = !shell.vfx.again;
                        cx.notify();
                    })),
            )
            .child(caption(time))
            .child(div().flex_1())
            .child(caption(cost))
            .children(views)
            .into_any_element()
    }
}

fn caption(text: impl Into<SharedString>) -> impl IntoElement {
    div()
        .px(px(6.))
        .text_size(tokens::text_sm())
        .text_color(tokens::text_label())
        .child(text.into())
}

fn note(text: SharedString) -> impl IntoElement {
    div()
        .px(px(8.))
        .py(px(4.))
        .rounded(px(4.))
        .bg(tokens::chrome())
        .text_size(tokens::text_sm())
        .text_color(tokens::text_label())
        .child(text)
}

pub(super) fn tool(
    id: &'static str,
    icon: IconName,
    label: &'static str,
    enabled: bool,
) -> Stateful<Div> {
    chrome::icon_button(id, icon, label)
        .debug_selector(move || id.into())
        .when(!enabled, |this| this.opacity(0.4).cursor_not_allowed())
}
