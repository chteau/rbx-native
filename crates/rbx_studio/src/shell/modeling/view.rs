//! The tab's layout: what to add on top, the model in the 3D view, the
//! steps beside it and its size below.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::handles::Grip;
use super::{Pick, Shell};
use crate::shell::chrome;
use crate::tokens;

impl Shell {
    pub(in crate::shell) fn modeling_editor(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.sync_model();
        self.stage_model(cx);
        let strip = self.modeling_strip(cx);
        let panel = self.modeling_panel(window, cx);
        let toast = self.toast_overlay(|shell| &mut shell.modeling.toast, "modeling-toast", cx);
        let palette = self.modeling_palette(cx);
        let trace = self.modeling_trace(cx);
        let empty = self.modeling.model.mesh.faces.is_empty();
        let gallery = empty.then(|| self.modeling_gallery(cx));
        v_flex()
            .id("modeling-editor")
            .size_full()
            .bg(tokens::dock())
            .track_focus(&self.modeling.focus)
            .on_key_down(cx.listener(|shell, event: &KeyDownEvent, window, cx| {
                // A key typed in one of the fields bubbles up here too.
                if !shell.modeling.focus.is_focused(window) || event.keystroke.modifiers.modified()
                {
                    return;
                }
                if shell.modeling_key(&event.keystroke.key, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(strip)
            .child(
                h_flex()
                    .flex_1()
                    .min_h(px(80.))
                    .overflow_hidden()
                    .child(palette)
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .h_full()
                            .overflow_hidden()
                            .child(self.viewport(window, cx))
                            .children(trace)
                            .children(gallery)
                            .children(toast),
                    )
                    .child(panel),
            )
            .child(self.modeling_status())
            .into_any_element()
    }

    fn modeling_strip(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let modes = [
            (
                Pick::Shapes,
                "modeling-pick-shapes",
                t!("modeling-pick-shapes"),
                t!("modeling-pick-shapes-tip"),
            ),
            (
                Pick::Faces,
                "modeling-pick-faces",
                t!("modeling-pick-faces"),
                t!("modeling-pick-faces-tip"),
            ),
            (
                Pick::Points,
                "modeling-pick-points",
                t!("modeling-pick-points"),
                t!("modeling-pick-points-tip"),
            ),
        ];
        let grips = [
            (
                Grip::Move,
                "modeling-grip-move",
                t!("modeling-grip-move"),
                t!("modeling-grip-move-tip"),
            ),
            (
                Grip::Turn,
                "modeling-grip-turn",
                t!("modeling-grip-turn"),
                t!("modeling-grip-turn-tip"),
            ),
            (
                Grip::Size,
                "modeling-grip-size",
                t!("modeling-grip-size"),
                t!("modeling-grip-size-tip"),
            ),
        ];
        let modes = modes.map(|(mode, id, name, tip)| {
            toggle(id, name, tip, self.modeling.pick == mode).on_click(cx.listener(
                move |shell, _, _, cx| {
                    shell.modeling_pick(mode);
                    cx.notify();
                },
            ))
        });
        let grips = grips.map(|(grip, id, name, tip)| {
            toggle(id, name, tip, self.modeling.grip == grip).on_click(cx.listener(
                move |shell, _, _, cx| {
                    shell.modeling.grip = grip;
                    cx.notify();
                },
            ))
        });
        let symmetry = toggle(
            "modeling-symmetry",
            t!("modeling-symmetry"),
            t!("modeling-symmetry-tip"),
            self.modeling.symmetry,
        )
        .on_click(cx.listener(|shell, _, _, cx| {
            shell.modeling.symmetry = !shell.modeling.symmetry;
            cx.notify();
        }));
        let line = || div().w(px(1.)).h(px(16.)).mx(px(4.)).bg(tokens::border());
        let left = h_flex()
            .gap(px(2.))
            .items_center()
            .children(modes)
            .child(line())
            .children(grips)
            .child(line())
            .child(symmetry);
        let bones = !self.modeling.model.mesh.bones.is_empty();
        let trailing = h_flex()
            .gap(px(4.))
            .child(
                toggle(
                    "modeling-animate",
                    t!("modeling-animate"),
                    t!("modeling-animate-tip"),
                    bones,
                )
                .when(!bones, |this| this.opacity(0.45))
                .on_click(cx.listener(|shell, _, _, cx| shell.animate_model(cx))),
            )
            .child(
                toggle(
                    "modeling-new",
                    t!("modeling-new"),
                    t!("modeling-new-tooltip"),
                    false,
                )
                .on_click(cx.listener(|shell, _, _, cx| {
                    shell.modeling.clear();
                    cx.notify();
                })),
            )
            .child(
                toggle(
                    "modeling-open",
                    t!("modeling-open"),
                    t!("modeling-open-tooltip"),
                    false,
                )
                .on_click(cx.listener(|shell, _, _, cx| {
                    match shell.selected_model() {
                        Some(r) => shell.open_model(r),
                        None => shell.model_from_parts(cx),
                    }
                    cx.notify();
                })),
            )
            .child(
                toggle(
                    "modeling-trace",
                    t!("modeling-trace"),
                    t!("modeling-trace-tip"),
                    self.modeling.trace.is_some(),
                )
                .on_click(cx.listener(|shell, _, _, cx| shell.pick_trace(cx))),
            )
            .child(
                toggle(
                    "modeling-around",
                    t!("modeling-around"),
                    t!("modeling-around-tip"),
                    self.modeling.around,
                )
                .on_click(cx.listener(|shell, _, _, cx| {
                    shell.modeling.around = !shell.modeling.around;
                    // Staged again, with or without the rest.
                    shell.modeling.staged = None;
                    cx.notify();
                })),
            )
            .child(
                chrome::button("modeling-frame", t!("modeling-frame"), false)
                    .on_click(cx.listener(|shell, _, _, cx| shell.look_at_model(cx))),
            )
            .into_any_element();
        div()
            .w_full()
            .flex_none()
            .child(chrome::dock_strip(
                vec![left.into_any_element()],
                Some(trailing),
                true,
            ))
            .into_any_element()
    }

    pub(super) fn modeling_pick(&mut self, mode: Pick) {
        self.modeling.pick = mode;
        self.modeling.point = None;
        match mode {
            Pick::Faces => self.modeling.faces.clear(),
            Pick::Shapes | Pick::Points => self.modeling.light_shape(),
        }
    }

    fn modeling_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        match (key, self.modeling.step) {
            ("delete" | "backspace", Some(at)) => {
                let point = self
                    .modeling
                    .point
                    .filter(|_| self.modeling.pick == Pick::Points);
                match point {
                    Some(point) => {
                        self.restep(at, |step| step.without_point(point), cx);
                        self.modeling.point = None;
                    }
                    None => self.remove_step(at, cx),
                }
            }
            ("escape", _) => {
                self.modeling.faces.clear();
                self.modeling.point = None;
                if self.modeling.pick != Pick::Faces {
                    self.modeling.step = None;
                }
            }
            ("1", _) => self.modeling.grip = Grip::Move,
            ("2", _) => self.modeling.grip = Grip::Turn,
            ("3", _) => self.modeling.grip = Grip::Size,
            ("tab", _) => {
                let next = match self.modeling.pick {
                    Pick::Shapes => Pick::Faces,
                    Pick::Faces => Pick::Points,
                    Pick::Points => Pick::Shapes,
                };
                self.modeling_pick(next);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    fn modeling_status(&self) -> AnyElement {
        let model = &self.modeling.model;
        let [x, y, z] = model.corners.size;
        // Nothing made yet: no size to tell, and no shape to click.
        let empty = model.corners.triangles.is_empty();
        let hint = match self.modeling.pick {
            _ if empty => t!("modeling-hint-empty"),
            _ if self.modeling.shown_bone().is_some() => t!("modeling-hint-bone"),
            Pick::Shapes => t!("modeling-hint-shapes"),
            Pick::Faces => t!("modeling-hint-faces"),
            Pick::Points => t!("modeling-hint-points"),
        };
        let size = t!(
            "modeling-size",
            size = format!("{x:.2} × {y:.2} × {z:.2}"),
            count = model.corners.triangles.len(),
            most = rbx_modeler::MAX_TRIANGLES * model.pieces.len().max(1)
        );
        h_flex()
            .flex_none()
            .h(px(24.))
            .px(px(8.))
            .gap(px(12.))
            .items_center()
            .border_t(px(1.))
            .border_color(tokens::border())
            .text_size(tokens::text_sm())
            .text_color(tokens::text_label())
            .children((!empty).then_some(size))
            .child(div().text_color(tokens::text_muted()).child(hint))
            .into_any_element()
    }
}

/// A text button that can be on, with a word on what it does.
fn toggle(id: &'static str, name: &'static str, tip: &'static str, on: bool) -> Stateful<Div> {
    chrome::button(id, name, on)
        .debug_selector(move || id.into())
        .tooltip(move |window, cx| crate::shell::tooltip::text(tip, window, cx))
}
