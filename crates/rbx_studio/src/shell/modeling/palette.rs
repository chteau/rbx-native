//! What can be added, by name: shapes to start from, things to do to the
//! faces picked, and to a whole shape or model.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::tools::{Tool, FACES, RIG, SHAPES, WHOLE};
use super::{Pick, Shell, ToastKind};
use crate::tokens;

const WIDTH: f32 = 196.0;

type Face = (&'static str, IconName, &'static str, &'static str);

/// A tool's button: its id, icon, name and what it does.
#[rustfmt::skip]
fn face(tool: Tool) -> Face {
    use IconName as I;
    match tool {
        Tool::Box => ("modeling-add-box", I::Box, t!("modeling-box"), t!("modeling-tip-box")),
        Tool::Cylinder => ("modeling-add-cylinder", I::Cylinder, t!("modeling-cylinder"), t!("modeling-tip-cylinder")),
        Tool::Ball => ("modeling-add-ball", I::Circle, t!("modeling-ball"), t!("modeling-tip-ball")),
        Tool::Cone => ("modeling-add-cone", I::Cone, t!("modeling-cone"), t!("modeling-tip-cone")),
        Tool::Ring => ("modeling-add-ring", I::Torus, t!("modeling-ring"), t!("modeling-tip-ring")),
        Tool::Pipe => ("modeling-add-pipe", I::Spline, t!("modeling-tube"), t!("modeling-tip-pipe")),
        Tool::Vase => ("modeling-add-vase", I::Database, t!("modeling-vase"), t!("modeling-tip-vase")),
        Tool::Rock => ("modeling-add-rock", I::Mountain, t!("modeling-rock"), t!("modeling-tip-rock")),
        Tool::Body => ("modeling-add-body", I::Egg, t!("modeling-loft"), t!("modeling-tip-body")),
        Tool::Spike => ("modeling-add-spike", I::Triangle, t!("modeling-spike"), t!("modeling-tip-spike")),
        Tool::Wing => ("modeling-add-wing", I::TriangleRight, t!("modeling-sheet"), t!("modeling-tip-wing")),
        Tool::Push => ("modeling-add-push", I::ArrowUpFromLine, t!("modeling-push"), t!("modeling-tip-push")),
        Tool::Inset => ("modeling-add-inset", I::Scaling, t!("modeling-inset"), t!("modeling-tip-inset")),
        Tool::Bevel => ("modeling-add-bevel", I::Squircle, t!("modeling-bevel"), t!("modeling-tip-bevel")),
        Tool::Slice => ("modeling-add-slice", I::Slice, t!("modeling-slice"), t!("modeling-tip-slice")),
        Tool::Paint => ("modeling-add-paint", I::PaintBucket, t!("modeling-paint"), t!("modeling-tip-paint")),
        Tool::Smooth => ("modeling-add-smooth", I::Droplet, t!("modeling-smooth"), t!("modeling-tip-smooth")),
        Tool::Mirror => ("modeling-add-mirror", I::FlipHorizontal2, t!("modeling-mirror"), t!("modeling-tip-mirror")),
        Tool::Repeat => ("modeling-add-repeat", I::Copy, t!("modeling-repeat"), t!("modeling-tip-repeat")),
        Tool::Carve => ("modeling-add-carve", I::Scissors, t!("modeling-carve"), t!("modeling-tip-carve")),
        Tool::Join => ("modeling-add-join", I::Combine, t!("modeling-join"), t!("modeling-tip-join")),
        Tool::Cover => ("modeling-add-cover", I::Layers, t!("modeling-cover"), t!("modeling-tip-cover")),
        Tool::Bend => ("modeling-add-bend", I::Redo2, t!("modeling-bend"), t!("modeling-tip-bend")),
        Tool::Twist => ("modeling-add-twist", I::RotateCw, t!("modeling-twist"), t!("modeling-tip-twist")),
        Tool::Taper => ("modeling-add-taper", I::Minus, t!("modeling-taper"), t!("modeling-tip-taper")),
        Tool::Rough => ("modeling-add-rough", I::Sparkles, t!("modeling-rough"), t!("modeling-tip-rough")),
        Tool::Bone => ("modeling-add-bone", I::Bone, t!("modeling-bone"), t!("modeling-tip-bone")),
    }
}

impl Shell {
    pub(super) fn modeling_palette(&self, cx: &mut Context<Self>) -> AnyElement {
        let groups: [(&'static str, &[Tool]); 4] = [
            (t!("modeling-group-shapes"), &SHAPES),
            (t!("modeling-group-faces"), &FACES),
            (t!("modeling-group-rig"), &RIG),
            (t!("modeling-group-whole"), &WHOLE),
        ];
        v_flex()
            .id("modeling-palette")
            .flex_none()
            .w(px(WIDTH))
            .h_full()
            .overflow_y_scroll()
            .p(px(8.))
            .gap(px(10.))
            .border_r(px(1.))
            .border_color(tokens::border())
            .children(groups.map(|(name, tools)| {
                v_flex().flex_none().gap(px(4.)).child(heading(name)).child(
                    h_flex()
                        .flex_wrap()
                        .gap(px(4.))
                        .children(tools.iter().map(|&tool| self.modeling_tile(tool, cx))),
                )
            }))
            .into_any_element()
    }

    fn modeling_tile(&self, tool: Tool, cx: &mut Context<Self>) -> AnyElement {
        let (id, icon, name, tip) = face(tool);
        let ready = self.modeling.ready(tool).is_ok();
        h_flex()
            .id(id)
            .debug_selector(move || id.into())
            .w(px((WIDTH - 21.) / 2.))
            .h(px(28.))
            .px(px(6.))
            .gap(px(6.))
            .items_center()
            .rounded(tokens::radius())
            .bg(tokens::field_select())
            .text_size(tokens::text_sm())
            .text_color(tokens::text_label())
            .cursor_pointer()
            .hover(|this| {
                tokens::hover_fx(this)
                    .bg(tokens::hover())
                    .text_color(tokens::text_full())
            })
            .when(!ready, |this| this.opacity(0.45))
            .child(Icon::new(icon).size(px(14.)))
            .child(div().flex_1().min_w_0().truncate().child(name))
            .tooltip(move |window, cx| crate::shell::tooltip::text(tip, window, cx))
            .on_click(cx.listener(move |shell, _, window, cx| {
                window.focus(&shell.modeling.focus, cx);
                shell.modeling_tool(tool, cx);
            }))
            .into_any_element()
    }

    pub(super) fn modeling_tool(&mut self, tool: Tool, cx: &mut Context<Self>) {
        match self.modeling.ready(tool) {
            Ok(()) => {
                let step = self.modeling.step_for(tool);
                // A new shape is there to be placed.
                if SHAPES.contains(&tool) && self.modeling.pick == Pick::Faces {
                    self.modeling.pick = Pick::Shapes;
                }
                self.add_step(step, cx);
            }
            Err(why) => {
                // What it wants is a face: have the next click pick one.
                if FACES.contains(&tool) && !self.modeling.model.mesh.faces.is_empty() {
                    self.modeling_pick(Pick::Faces);
                }
                self.modeling.say(ToastKind::Info, why);
            }
        }
        cx.notify();
    }
}

pub(super) fn heading(text: &'static str) -> Div {
    div()
        .text_size(tokens::text_sm())
        .text_color(tokens::text_muted())
        .child(text)
}
