//! The Home and Model tabs' Geometric tile: Studio's dragger modes menu
//! (`DraggerService`'s movement mode, Collisions, Join Surfaces and its
//! two snap switches), and what each switch does to a drag.
//!
//! - Collisions: a move stops where the moved parts would first sink into
//!   another part, against it rather than through it.
//! - Physical: the drag carries every part welded to the held ones (their
//!   assembly), with collisions on, so what is built together moves
//!   together and stops against the rest. Studio's Physical mode pushes
//!   with impulses through the physics solver, which also swings hinged
//!   parts; ours keeps rigid assemblies only.
//! - Join Surfaces: when a move ends, each moved part gets a
//!   `WeldConstraint` to every part it now rests against, one undo step.

use std::collections::{HashSet, VecDeque};

use glam::{Mat3, Mat4};
use gpui_kit::assets::IconName;
use gpui_kit::*;
use rbx_dom::{Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::chrome::Trigger;
use super::menu::{self, MenuId};
use super::{ribbon, tooltip, Shell};
use crate::dragger::contact;
use crate::settings::DraggerSettings;

/// One menu switch: which field of [`DraggerSettings`] it flips.
type Switch = fn(&mut DraggerSettings) -> &mut bool;

/// The parts rigidly joined to any of `parts`, `parts` left out: every
/// enabled `WeldConstraint` and `JointInstance` (`Weld`, `Motor6D`...) with
/// both parts set, followed across, what Roblox calls an assembly.
pub(super) fn assembly_mates(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    workspace: Ref,
    parts: &[Ref],
) -> Vec<Ref> {
    let part_of = |joint: &rbx_dom::Instance, name: &str| match joint.properties().get(name) {
        Some(Variant::Ref(r)) => Some(*r),
        _ => None,
    };
    let mut links: Vec<(Ref, Ref)> = Vec::new();
    let mut stack = vec![workspace];
    while let Some(r) = stack.pop() {
        let Some(instance) = dom.get(r) else { continue };
        stack.extend(instance.children().iter().copied());
        let class = instance.class();
        let rigid = database.is_subclass_of(class, "WeldConstraint")
            || database.is_subclass_of(class, "JointInstance");
        let enabled = !matches!(
            instance.properties().get("Enabled"),
            Some(Variant::Bool(false))
        );
        if rigid && enabled {
            let a = part_of(instance, "Part0").or_else(|| part_of(instance, "Part0Internal"));
            let b = part_of(instance, "Part1").or_else(|| part_of(instance, "Part1Internal"));
            if let (Some(a), Some(b)) = (a, b) {
                links.push((a, b));
            }
        }
    }
    let mut seen: HashSet<Ref> = parts.iter().copied().collect();
    let mut queue: VecDeque<Ref> = parts.iter().copied().collect();
    let mut mates = Vec::new();
    while let Some(part) = queue.pop_front() {
        for &(a, b) in &links {
            let other = match part {
                p if p == a => b,
                p if p == b => a,
                _ => continue,
            };
            if seen.insert(other) {
                mates.push(other);
                queue.push_back(other);
            }
        }
    }
    mates
}

/// A part's placement (unscaled) with `rotation`'s basis, `CFrame` text.
fn placement_text(model: Mat4) -> String {
    let [x, y, z] = rbx_viewer::gizmo::basis(Some(Mat3::from_mat4(model)));
    super::drag::cframe_text(Mat3::from_cols(x, y, z), model.w_axis.truncate())
}

impl Shell {
    /// Geometric (or Physical) with its menu.
    pub(super) fn dragger_tile(&self, cx: &mut Context<Self>) -> AnyElement {
        let settings = self.dragger();
        let (icon, label) = match settings.physical {
            true => (IconName::Orbit, "Physical"),
            false => (IconName::Shapes, "Geometric"),
        };
        let tip = match settings.physical {
            true => "Physical: drags carry what is welded together and stop against other parts",
            false => "Geometric: drags place parts exactly, nothing else moves",
        };
        let trigger = ribbon::tile(&self.ribbon_nav, "ribbon-dragger", icon, label, cx)
            .tooltip(move |window, cx| tooltip::text(tip, window, cx));
        let switch = |label: &'static str, hint: &'static str, field: Switch, enabled: bool| {
            let on = *field(&mut { settings });
            let row = menu::item(label)
                .checked(on)
                .hint(hint)
                .on_click(move |shell, cx| {
                    let mut settings = shell.dragger();
                    *field(&mut settings) = !on;
                    shell.set_dragger(settings, cx);
                });
            if enabled {
                row
            } else {
                row.disabled()
            }
        };
        let mode = |label: &'static str, physical: bool| {
            menu::item(label)
                .checked(settings.physical == physical)
                .on_click(move |shell, cx| {
                    let settings = DraggerSettings {
                        physical,
                        ..shell.dragger()
                    };
                    shell.set_dragger(settings, cx);
                })
        };
        let rows = vec![
            mode("Geometric", false).hint("Moves exactly what is selected, where you put it"),
            mode("Physical", true)
                .hint("Moves what is welded to the selection too, and stops against other parts"),
            menu::separator(),
            switch(
                "Collisions",
                "A moved part stops against other parts instead of passing through",
                |s| &mut s.collisions,
                !settings.physical,
            ),
            switch(
                "Join Surfaces",
                "Welds a moved part to what it rests against when the drag ends",
                |s| &mut s.join_surfaces,
                !settings.physical,
            ),
            menu::separator(),
            switch(
                "Use Bounding Boxes",
                "Lands on the box round a part instead of its exact shape",
                |s| &mut s.use_bounding_boxes,
                true,
            ),
            switch(
                "Snap to Parts",
                "Pulls a dragged part flush with the edges near it",
                |s| &mut s.snap_to_parts,
                true,
            ),
        ];
        menu::dropdown_in_group(self, MenuId::RibbonDragger, Trigger::new(trigger), rows, cx)
            .into_any_element()
    }

    /// Whether a move stops against other parts: Collisions on, or Physical.
    fn collides(&self) -> bool {
        let settings = self.dragger();
        settings.collisions || settings.physical
    }

    /// The parts welded to the held ones, with their placements at the
    /// grab, read once on a drag's first step (Physical mode only).
    pub(super) fn grab_mates(&mut self, held: &[Ref]) {
        self.drag_mates.clear();
        if !self.dragger().physical {
            return;
        }
        let Some(workspace) = super::export::workspace(&self.dom) else {
            return;
        };
        self.drag_mates = assembly_mates(&self.dom, &self.database, workspace, held)
            .into_iter()
            .filter(|&part| !super::ribbon::model_tiles::is_locked(&self.dom, part))
            .filter_map(|part| Some((part, rbx_viewer::pick::model_of(&self.dom, part)?)))
            .collect();
    }

    /// One drag step's writes, cut short where it would sink into another
    /// part (Collisions or Physical).
    ///
    /// `held` is each moved part at the grab, the welded ones Physical
    /// carries included, and `carry` the rigid move from there to this step.
    pub(super) fn constrain_step(
        &self,
        held: &[(Ref, Mat4)],
        carry: Mat4,
    ) -> Vec<(Ref, &'static str, String)> {
        let moving = held;
        let mut to: Vec<Mat4> = moving.iter().map(|&(_, model)| carry * model).collect();
        if self.collides() {
            let skip: Vec<Ref> = moving.iter().map(|&(r, _)| r).collect();
            let others = super::export::workspace(&self.dom)
                .map(|ws| contact::obstacles(&self.dom, &self.database, ws, &skip))
                .unwrap_or_default();
            // Where they stand now, the last step's answer, which was clear.
            let from: Vec<Mat4> = moving
                .iter()
                .map(|&(r, grab)| rbx_viewer::pick::model_of(&self.dom, r).unwrap_or(grab))
                .collect();
            let t = contact::clear_fraction(&from, &to, &others);
            if t < 1.0 {
                for (target, start) in to.iter_mut().zip(&from) {
                    let at = start.w_axis.truncate().lerp(target.w_axis.truncate(), t);
                    // A turn that would sink in waits too.
                    *target = if t > 0.0 { *target } else { *start };
                    target.w_axis = at.extend(1.0);
                }
            }
        }
        moving
            .iter()
            .zip(to)
            .map(|(&(r, _), model)| (r, super::drag::CFRAME_PROPERTY, placement_text(model)))
            .collect()
    }

    /// Join Surfaces: the moved parts welded to what they rest against,
    /// once the drag lets go.
    pub(super) fn join_surfaces(&mut self, cx: &mut Context<Self>) {
        self.drag_mates.clear();
        let settings = self.dragger();
        if !settings.join_surfaces || settings.physical {
            return;
        }
        let moved = super::ribbon::model_tiles::target_parts(
            &self.dom,
            &self.database,
            self.selected_all(),
        );
        let Some(workspace) = super::export::workspace(&self.dom) else {
            return;
        };
        let others = contact::obstacles(&self.dom, &self.database, workspace, &moved);
        let pairs: Vec<(Ref, Ref)> = moved
            .iter()
            .filter_map(|&part| Some((part, rbx_viewer::pick::model_of(&self.dom, part)?)))
            .flat_map(|(part, model)| {
                contact::resting_on(model, &others)
                    .into_iter()
                    .map(move |other| (part, other))
            })
            .collect();
        if pairs.is_empty() {
            return;
        }
        self.commit_dom_edit(false, cx, |dom, _| {
            let mut made = Vec::new();
            for (a, b) in pairs {
                if !super::constraint_tool::already_joined(dom, "WeldConstraint", a, b) {
                    made.extend(super::constraint_tool::weld(dom, "WeldConstraint", a, b));
                }
            }
            made
        });
    }
}

#[cfg(test)]
mod tests {
    use rbx_dom::{Ref, Variant, WeakDom};
    use rbx_reflection::ReflectionDatabase;

    use super::assembly_mates;

    #[test]
    fn welds_are_followed_across_but_disabled_ones_are_not() {
        let database = ReflectionDatabase::embedded();
        let mut dom = WeakDom::new();
        let ws = dom.new_instance("Workspace", "Workspace", None);
        let [a, b, c, d] =
            ["A", "B", "C", "D"].map(|name| dom.new_instance("Part", name, Some(ws)));
        for (p0, p1, enabled) in [(a, b, true), (b, c, true), (c, d, false)] {
            let weld = dom.new_instance("WeldConstraint", "WeldConstraint", Some(p0));
            let _ = dom.set_property(weld, "Part0", Variant::Ref(p0));
            let _ = dom.set_property(weld, "Part1", Variant::Ref(p1));
            let _ = dom.set_property(weld, "Enabled", Variant::Bool(enabled));
        }
        assert_eq!(assembly_mates(&dom, &database, ws, &[a]), vec![b, c]);
        assert_eq!(assembly_mates(&dom, &database, ws, &[d]), Vec::<Ref>::new());
    }
}
