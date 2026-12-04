//! The panel's Auto-rig section, shown while a mesh is being rigged: the
//! front's turn and flip (Avatar Setup's "Manually Align Front"), mirrored
//! joint edits, each joint's position, Publish and Done (first, so they
//! show without scrolling). Every edit cuts the
//! body parts again and rebuilds the rig in place; the skeleton view shows
//! the joint being edited.

use gpui_kit::component::h_flex;
use gpui_kit::component::input::InputState;
use gpui_kit::*;
use rbx_autorig::Joint;

use super::super::widgets::{
    keyed_button, label, picker, publish_button, section, wide_button, xyz_row,
};
use super::{number, resync, Shell};
use crate::shell::menu::{self, MenuId};

impl Shell {
    /// Writes one typed coordinate of the selected joint and re-cuts.
    pub(super) fn commit_autorig_axis(&mut self, axis: usize, text: &str, cx: &mut Context<Self>) {
        let Ok(value) = text.trim().parse::<f32>() else {
            return;
        };
        let Some(rig) = self.anim_autorig() else {
            return;
        };
        let joint = rig.joint;
        let mut at = rig.fit.joint(joint);
        if (at[axis] - value).abs() < 1e-4 {
            return;
        }
        at[axis] = value;
        self.autorig_move_joint(joint, at, cx);
    }

    pub(in crate::shell::animation) fn anim_autorig_section(
        &mut self,
        inputs: &[Entity<InputState>; 3],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let rig = self.anim_autorig()?;
        let joint = rig.joint;
        let at = rig.fit.joint(joint);
        let (symmetric, busy, smooth) = (rig.symmetric, rig.busy, rig.smooth);
        let file = rig
            .source
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let warnings = rig.warnings.len();
        for (i, input) in inputs.iter().enumerate() {
            resync(input, &number(at[i]), window, cx);
        }
        let joints = Joint::ALL
            .into_iter()
            .map(|j| {
                menu::item(j.name())
                    .checked(j == joint)
                    .on_click(move |shell, cx| {
                        if let Some(rig) = shell.anim_autorig_mut() {
                            rig.joint = j;
                        }
                        shell.anim.editor.joint = Some(j.part().name().to_owned());
                        cx.notify();
                    })
            })
            .collect();
        let status = match (busy, warnings) {
            (true, _) => t!("animation3-autorig-cutting", file = file),
            (false, 0) => file,
            (false, n) => tn!(n, "animation3-autorig-warnings", file = file),
        };
        Some(
            section(t!("animation3-autorig"))
                .child(label(status))
                // Done and Publish first: the panel is often no taller than
                // the stage, and these are what the section is for.
                .child(
                    h_flex()
                        .gap(px(6.))
                        .child(
                            wide_button("autorig-done", t!("animation3-done"), true)
                                .on_click(cx.listener(|shell, _, _, cx| shell.finish_autorig(cx))),
                        )
                        .child(
                            publish_button("autorig-publish", self.anim.publishing)
                                .on_click(cx.listener(|shell, _, _, cx| shell.publish_autorig(cx))),
                        ),
                )
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap(px(6.))
                        .child(
                            wide_button("autorig-turn", t!("animation3-turn-90"), true)
                                .on_click(cx.listener(|shell, _, _, cx| shell.autorig_turn(1, cx))),
                        )
                        .child(
                            wide_button("autorig-flip", t!("animation3-flip-front"), true)
                                .on_click(cx.listener(|shell, _, _, cx| shell.autorig_turn(2, cx))),
                        )
                        .child(
                            keyed_button(
                                "autorig-smooth".into(),
                                if smooth {
                                    t!("animation3-smooth-bends")
                                } else {
                                    t!("animation3-rigid-parts")
                                },
                                true,
                            )
                            .tooltip(|window, cx| {
                                crate::shell::tooltip::text(
                                    t!("animation3-smooth-tooltip"),
                                    window,
                                    cx,
                                )
                            })
                            .on_click(cx.listener(
                                |shell, _, _, cx| {
                                    if let Some(rig) = shell.anim_autorig_mut() {
                                        rig.smooth = !rig.smooth;
                                    }
                                    shell.recut_autorig(cx);
                                },
                            )),
                        )
                        .child(
                            keyed_button(
                                "autorig-mirror".into(),
                                if symmetric {
                                    t!("animation3-mirrored")
                                } else {
                                    t!("animation3-not-mirrored")
                                },
                                true,
                            )
                            .on_click(cx.listener(
                                |shell, _, _, cx| {
                                    if let Some(rig) = shell.anim_autorig_mut() {
                                        rig.symmetric = !rig.symmetric;
                                    }
                                    cx.notify();
                                },
                            )),
                        ),
                )
                .child(h_flex().gap(px(6.)).child(picker(
                    self,
                    MenuId::AnimAutorigJoint,
                    "autorig-joint",
                    joint.name(),
                    joints,
                    cx,
                )))
                .child(xyz_row(t!("animation3-joint-position"), inputs))
                .into_any_element(),
        )
    }
}
