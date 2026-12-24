//! The tab's layout: what to add on top, the model in the 3D view, the
//! steps beside it and its size below.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::tools::{Tool, FACES, SHAPES, WHOLE};
use super::{Shell, ToastKind};
use crate::shell::chrome;
use crate::tokens;

fn face(tool: Tool) -> (&'static str, IconName, &'static str) {
    match tool {
        Tool::Box => ("modeling-add-box", IconName::Box, t!("modeling-tip-box")),
        Tool::Cylinder => (
            "modeling-add-cylinder",
            IconName::Cylinder,
            t!("modeling-tip-cylinder"),
        ),
        Tool::Ball => (
            "modeling-add-ball",
            IconName::Circle,
            t!("modeling-tip-ball"),
        ),
        Tool::Cone => ("modeling-add-cone", IconName::Cone, t!("modeling-tip-cone")),
        Tool::Ring => (
            "modeling-add-ring",
            IconName::Torus,
            t!("modeling-tip-ring"),
        ),
        Tool::Push => (
            "modeling-add-push",
            IconName::ArrowUpFromLine,
            t!("modeling-tip-push"),
        ),
        Tool::Inset => (
            "modeling-add-inset",
            IconName::Scaling,
            t!("modeling-tip-inset"),
        ),
        Tool::Bevel => (
            "modeling-add-bevel",
            IconName::Squircle,
            t!("modeling-tip-bevel"),
        ),
        Tool::Slice => (
            "modeling-add-slice",
            IconName::Slice,
            t!("modeling-tip-slice"),
        ),
        Tool::Paint => (
            "modeling-add-paint",
            IconName::PaintBucket,
            t!("modeling-tip-paint"),
        ),
        Tool::Smooth => (
            "modeling-add-smooth",
            IconName::Spline,
            t!("modeling-tip-smooth"),
        ),
        Tool::Mirror => (
            "modeling-add-mirror",
            IconName::FlipHorizontal2,
            t!("modeling-tip-mirror"),
        ),
        Tool::Repeat => (
            "modeling-add-repeat",
            IconName::Copy,
            t!("modeling-tip-repeat"),
        ),
        Tool::Carve => (
            "modeling-add-carve",
            IconName::Scissors,
            t!("modeling-tip-carve"),
        ),
        Tool::Join => (
            "modeling-add-join",
            IconName::Combine,
            t!("modeling-tip-join"),
        ),
    }
}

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
        let empty = self.modeling.model.mesh.faces.is_empty();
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
                match (event.keystroke.key.as_str(), shell.modeling.step) {
                    ("delete" | "backspace", Some(at)) => shell.remove_step(at, cx),
                    ("escape", _) => {
                        shell.modeling.faces.clear();
                        cx.notify();
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(strip)
            .child(
                h_flex()
                    .flex_1()
                    .min_h(px(80.))
                    .overflow_hidden()
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .h_full()
                            .overflow_hidden()
                            .child(self.viewport(window, cx))
                            .when(empty, |this| this.child(hint(t!("modeling-empty"))))
                            .children(toast),
                    )
                    .child(panel),
            )
            .child(self.modeling_status())
            .into_any_element()
    }

    fn modeling_strip(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut tools = h_flex().gap(px(2.)).items_center();
        for (n, group) in [SHAPES, FACES, WHOLE].into_iter().enumerate() {
            if n > 0 {
                tools = tools.child(div().w(px(1.)).h(px(16.)).mx(px(4.)).bg(tokens::border()));
            }
            for tool in group {
                let (id, icon, tip) = face(tool);
                let ready = self.modeling.ready(tool);
                tools = tools.child(
                    chrome::icon_button(id, icon, tip)
                        .debug_selector(move || id.into())
                        .when(ready.is_err(), |this| this.opacity(0.4))
                        .on_click(
                            cx.listener(move |shell, _, _, cx| shell.modeling_tool(tool, cx)),
                        ),
                );
            }
        }
        let trailing = h_flex()
            .gap(px(4.))
            .child(
                chrome::button("modeling-new", t!("modeling-new"), false)
                    .tooltip(|window, cx| {
                        crate::shell::tooltip::text(t!("modeling-new-tooltip"), window, cx)
                    })
                    .on_click(cx.listener(|shell, _, _, cx| {
                        shell.modeling.clear();
                        cx.notify();
                    })),
            )
            .child(
                chrome::button("modeling-open", t!("modeling-open"), false)
                    .tooltip(|window, cx| {
                        crate::shell::tooltip::text(t!("modeling-open-tooltip"), window, cx)
                    })
                    .on_click(cx.listener(|shell, _, _, cx| {
                        match shell.selected_model() {
                            Some(r) => shell.open_model(r),
                            None => shell
                                .modeling
                                .say(ToastKind::Warning, t!("modeling-open-none")),
                        }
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
                vec![tools.into_any_element()],
                Some(trailing),
                true,
            ))
            .into_any_element()
    }

    pub(super) fn modeling_tool(&mut self, tool: Tool, cx: &mut Context<Self>) {
        match self.modeling.ready(tool) {
            Ok(()) => {
                let step = self.modeling.step_for(tool);
                self.add_step(step, cx);
            }
            Err(why) => self.modeling.say(ToastKind::Info, why),
        }
        cx.notify();
    }

    fn modeling_status(&self) -> AnyElement {
        let model = &self.modeling.model;
        let [x, y, z] = model.corners.size;
        let size = t!(
            "modeling-size",
            size = format!("{x:.2} × {y:.2} × {z:.2}"),
            count = model.corners.triangles.len(),
            most = rbx_modeler::MAX_TRIANGLES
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
            .child(size)
            .child(
                div()
                    .text_color(tokens::text_muted())
                    .child(t!("modeling-hint")),
            )
            .into_any_element()
    }
}

fn hint(text: &'static str) -> impl IntoElement {
    div()
        .absolute()
        .top(px(12.))
        .left(px(12.))
        .px(px(8.))
        .py(px(4.))
        .rounded(px(4.))
        .bg(tokens::chrome())
        .text_size(tokens::text_sm())
        .text_color(tokens::text_label())
        .child(text)
}
