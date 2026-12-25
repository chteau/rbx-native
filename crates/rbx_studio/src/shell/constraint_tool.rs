//! Model › Attachment, Constraint and Weld: Studio 0.748's three tools
//! that build joints by clicking the scene (creator-docs
//! `physics/mechanical-constraints.md#create-constraints` and
//! `physics/constraints/weld.md`).
//!
//! - **Attachment** (or **Bone**): each click on a part puts one there,
//!   where the click lands, its axis along the surface's normal.
//! - **Constraint**: the picked kind between two clicks, each a part's
//!   surface (a new attachment there) or an attachment or bone already in
//!   place; a one-attachment kind (Vector Force and the like) takes one.
//! - **Weld** (or **No Collision**): the next two parts clicked; with one
//!   part selected, the next one clicked joins it; with several selected,
//!   every pair that touches is welded at once.
//!
//! The tool stays on after each one, as Studio's does, until Escape or
//! another tool. `M` keeps the first click for the next one too (Studio's
//! Multiple Constraint Mode), and the snap increment holds the point on the
//! move grid, `Shift` suspending it.
//!
//! What gets written is `build`'s; this is the state and the clicks.

mod build;
#[cfg(test)]
mod tests;
mod tiles;

pub(super) use build::{already_joined, weld, CONSTRAINTS};

use glam::Vec3;
use gpui_kit::Context;
use rbx_dom::{Ref, WeakDom};
use rbx_reflection::ReflectionDatabase;
use rbx_viewer::pick::{self, Meshes, PartSurface, Ray};
use rbx_viewer::Segment;

use crate::dragger::target;
use crate::transform::{Action, Tool};

use super::{selection, Shell};
use build::Spot;

/// Which of the three tools, and which of its kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Attachment,
    Bone,
    /// An index into [`CONSTRAINTS`].
    Constraint(usize),
    Weld,
    NoCollision,
}

impl Kind {
    /// Which ribbon tile this kind belongs to.
    pub(super) fn family(self) -> Family {
        match self {
            Kind::Attachment | Kind::Bone => Family::Attachment,
            Kind::Constraint(_) => Family::Constraint,
            Kind::Weld | Kind::NoCollision => Family::Weld,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Kind::Attachment => t!("constrainttool-attachment"),
            Kind::Bone => t!("constrainttool-bone"),
            Kind::Constraint(index) => crate::i18n::text(CONSTRAINTS[index].label),
            Kind::Weld => t!("constrainttool-weld"),
            Kind::NoCollision => t!("constrainttool-no-collision"),
        }
    }

    /// The class an attachment kind makes.
    fn attachment_class(self) -> &'static str {
        match self {
            Kind::Bone => "Bone",
            _ => "Attachment",
        }
    }

    /// The class a weld kind makes.
    fn weld_class(self) -> &'static str {
        match self {
            Kind::NoCollision => "NoCollisionConstraint",
            _ => "WeldConstraint",
        }
    }

    /// What the next click is for, for the tooltip and the hint.
    fn prompt(self, first: bool) -> &'static str {
        match (self, first) {
            (Kind::Attachment | Kind::Bone, _) => t!("constrainttool-prompt-place"),
            (Kind::Weld | Kind::NoCollision, false) => t!("constrainttool-prompt-first-part"),
            (Kind::Weld | Kind::NoCollision, true) => t!("constrainttool-prompt-second-part"),
            (Kind::Constraint(i), _) if CONSTRAINTS[i].single => {
                t!("constrainttool-prompt-single")
            }
            (Kind::Constraint(_), false) => t!("constrainttool-prompt-start"),
            (Kind::Constraint(_), true) => t!("constrainttool-prompt-finish"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Family {
    Attachment,
    Constraint,
    Weld,
}

/// The tools' state: the kind each tile would start, and the click in
/// progress.
pub(super) struct ConstraintTool {
    pub(super) kind: Kind,
    /// Each tile's last pick, what clicking it (not its arrow) starts.
    pub(super) attachment: Kind,
    pub(super) constraint: usize,
    pub(super) weld: Kind,
    /// The first click of a two-click kind.
    first: Option<Spot>,
    /// Studio's Multiple Constraint Mode: the first click stays for the next.
    pub(super) multiple: bool,
    /// Quarter turns about the surface's normal for the attachments made
    /// next (`R`).
    turns: u8,
    /// Whether the key help shows (`H`).
    help: bool,
    /// The place's constraints and welds drawn as lines while the tool is
    /// on (Studio's constraint and weld visualization), read when the tool
    /// starts and after each edit it makes.
    links: Vec<Segment>,
    /// The language the key help was last written in.
    lang: usize,
}

impl Default for ConstraintTool {
    fn default() -> Self {
        ConstraintTool {
            kind: Kind::Attachment,
            attachment: Kind::Attachment,
            constraint: 0,
            weld: Kind::Weld,
            first: None,
            multiple: false,
            turns: 0,
            help: true,
            links: Vec::new(),
            lang: crate::i18n::generation(),
        }
    }
}

/// How near the cursor's ray an attachment has to be to be the one
/// clicked, growing with its distance, as a dot of fixed screen size does.
fn reach(distance: f32) -> f32 {
    0.15 + distance * 0.02
}

/// Linear RGB of the tool's marks: Studio draws attachments green, the
/// point under the cursor yellow and the link being made in its purple.
const ATTACHMENT: [f32; 4] = [0.05, 0.75, 0.2, 1.0];
const CURSOR: [f32; 4] = [1.0, 0.8, 0.05, 1.0];
const LINK: [f32; 4] = [0.45, 0.2, 1.0, 1.0];
const WELDED: [f32; 4] = [0.1, 0.55, 1.0, 1.0];

/// A line for every constraint between two attachments and every weld
/// between two parts under `root`.
fn joint_links(dom: &WeakDom, database: &ReflectionDatabase, root: Ref) -> Vec<Segment> {
    let refs = |r: Ref, a: &str, b: &str| {
        let props = dom.get(r)?.properties();
        match (props.get(a)?, props.get(b)?) {
            (rbx_dom::Variant::Ref(x), rbx_dom::Variant::Ref(y)) => Some((*x, *y)),
            _ => None,
        }
    };
    let mut lines = Vec::new();
    let mut stack = vec![root];
    while let Some(r) = stack.pop() {
        let Some(instance) = dom.get(r) else { continue };
        stack.extend(instance.children().iter().copied());
        let ends = if let Some((a, b)) = refs(r, "Attachment0", "Attachment1") {
            build::world_of(dom, database, a)
                .zip(build::world_of(dom, database, b))
                .map(|(p, q)| (p.w_axis.truncate(), q.w_axis.truncate(), LINK))
        } else if let Some((a, b)) = refs(r, "Part0", "Part1") {
            build::frame_of(dom, a)
                .zip(build::frame_of(dom, b))
                .map(|(p, q)| (p.w_axis.truncate(), q.w_axis.truncate(), WELDED))
        } else {
            None
        };
        if let Some((from, to, color)) = ends {
            lines.push(line(from, to, color, 2.0));
            lines.push(dot(from, color, 7.0));
            lines.push(dot(to, color, 7.0));
        }
    }
    lines
}

fn dot(at: Vec3, color: [f32; 4], width: f32) -> Segment {
    Segment {
        from: at,
        to: at,
        color,
        on_top: true,
        width,
    }
}

fn line(from: Vec3, to: Vec3, color: [f32; 4], width: f32) -> Segment {
    Segment {
        from,
        to,
        color,
        on_top: true,
        width,
    }
}

/// Every attachment or bone under `part`, at any depth.
fn attachments_of(dom: &WeakDom, database: &ReflectionDatabase, part: Ref) -> Vec<Ref> {
    let mut found = Vec::new();
    let mut stack = vec![part];
    while let Some(at) = stack.pop() {
        let Some(instance) = dom.get(at) else {
            continue;
        };
        for &child in instance.children() {
            if build::is_attachment(dom, database, child) {
                found.push(child);
                stack.push(child);
            }
        }
    }
    found
}

/// Where `ray` lands for the tool: an attachment of one of the first parts
/// it passes through, when it passes close enough to one, or the nearest
/// part's surface, its point on the move grid (`grid`, zero for off).
fn spot_under(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    meshes: &Meshes,
    ray: Ray,
    grid: f32,
) -> Option<Spot> {
    let hits = pick::parts_along(dom, database, meshes, ray);
    let near = hits
        .iter()
        .take(3)
        .flat_map(|&part| attachments_of(dom, database, part))
        .filter_map(|a| {
            let at = build::world_of(dom, database, a)?.w_axis.truncate();
            let along = (at - ray.origin).dot(ray.direction);
            let off = (ray.origin + ray.direction * along).distance(at);
            (along > 0.0 && off <= reach(along)).then_some((a, along))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(a, _)| Spot::Existing(a));
    if near.is_some() {
        return near;
    }
    let part = *hits.first()?;
    let surface = PartSurface::read(dom, database, meshes, part)?;
    let (frame, point) = target::under(&surface, ray, grid)?;
    let point = if grid > 0.0 {
        let local = frame.local(point);
        let snap = |v: f32| (v / grid).round() * grid;
        frame.world(Vec3::new(snap(local.x), 0.0, snap(local.z)))
    } else {
        point
    };
    Some(Spot::Surface {
        part,
        point,
        normal: frame.y,
    })
}

/// Where a spot stands in the world.
fn spot_point(dom: &WeakDom, database: &ReflectionDatabase, spot: Spot) -> Option<Vec3> {
    match spot {
        Spot::Existing(a) => Some(build::world_of(dom, database, a)?.w_axis.truncate()),
        Spot::Surface { point, .. } => Some(point),
    }
}

/// The centre of a part, for a weld's spot.
fn part_spot(dom: &WeakDom, part: Ref) -> Option<Spot> {
    let at = build::frame_of(dom, part)?.w_axis.truncate();
    Some(Spot::Surface {
        part,
        point: at,
        normal: Vec3::Y,
    })
}

impl Shell {
    /// Starts `kind`'s tool from its tile or its menu. A weld kind acts on
    /// the selection first, as Studio's does: with several parts selected
    /// it welds the touching ones there and then, with one, that one is the
    /// first part of the next weld.
    pub(super) fn use_constraint_tool(&mut self, kind: Kind, cx: &mut Context<Self>) {
        let tool = &mut self.constraint_tool;
        tool.kind = kind;
        tool.first = None;
        match kind {
            Kind::Attachment | Kind::Bone => tool.attachment = kind,
            Kind::Constraint(index) => tool.constraint = index,
            Kind::Weld | Kind::NoCollision => tool.weld = kind,
        }
        if kind.family() == Family::Weld {
            let parts: Vec<Ref> = self
                .selected_all()
                .iter()
                .copied()
                .filter(|&r| {
                    self.dom
                        .get(r)
                        .is_some_and(|i| self.database.is_subclass_of(i.class(), "BasePart"))
                })
                .collect();
            match parts[..] {
                [] => {}
                [one] => self.constraint_tool.first = part_spot(&self.dom, one),
                _ => {
                    let class = kind.weld_class();
                    self.commit_joints(cx, |dom, _| build::weld_touching(dom, class, &parts));
                }
            }
        }
        self.transform_action(Action::Use(Tool::Constraint), cx);
        self.refresh_constraint_links();
        self.show_constraint_help(cx);
        self.draw_constraint_guides(None, cx);
    }

    fn refresh_constraint_links(&mut self) {
        self.constraint_tool.links = super::export::workspace(&self.dom)
            .map(|ws| joint_links(&self.dom, &self.database, ws))
            .unwrap_or_default();
    }

    /// The tool's tile tooltip line for `kind`.
    pub(super) fn constraint_prompt(&self) -> &'static str {
        let tool = &self.constraint_tool;
        tool.kind.prompt(tool.first.is_some())
    }

    /// Leaves the tool's half-made link and marks behind when another tool
    /// takes over.
    pub(super) fn constraint_tool_left(&mut self, cx: &mut Context<Self>) {
        self.constraint_tool.first = None;
        self.viewport.update(cx, |viewport, cx| {
            viewport.set_constraint_guides(Vec::new());
            viewport.set_key_help(None, cx);
        });
    }

    /// `M`, `H` or `R` over the view while the tool is on.
    pub(super) fn constraint_key(&mut self, key: char, cx: &mut Context<Self>) {
        let tool = &mut self.constraint_tool;
        match key {
            'm' => tool.multiple = !tool.multiple,
            'h' => tool.help = !tool.help,
            'r' => tool.turns = (tool.turns + 1) % 4,
            _ => return,
        }
        self.show_constraint_help(cx);
        cx.notify();
    }

    /// Studio's key help, bottom right of the view, while the tool is on.
    fn show_constraint_help(&mut self, cx: &mut Context<Self>) {
        let tool = &self.constraint_tool;
        let help = (self.transform.tool == Tool::Constraint).then(|| {
            let mut keys = vec![("H", t!("constrainttool-help-toggle").to_owned())];
            if tool.help {
                let multiple = if tool.multiple {
                    t!("constrainttool-help-multiple-on")
                } else {
                    t!("constrainttool-help-multiple-off")
                };
                keys = vec![
                    ("Esc", t!("constrainttool-help-exit").to_owned()),
                    (
                        "R",
                        t!(
                            "constrainttool-help-rotate",
                            degrees = u32::from(tool.turns) * 90
                        ),
                    ),
                    ("M", multiple.to_owned()),
                    ("Shift", t!("constrainttool-help-snapping").to_owned()),
                    ("H", t!("constrainttool-help-toggle").to_owned()),
                ];
            }
            keys.into_iter()
                .map(|(key, what)| (key.into(), what.into()))
                .collect()
        });
        self.viewport
            .update(cx, |viewport, cx| viewport.set_key_help(help, cx));
    }

    fn constraint_spot(&self, ray: Ray, cx: &mut Context<Self>) -> Option<Spot> {
        let viewport = self.viewport.read(cx);
        let meshes = viewport.meshes().clone();
        let grid = viewport.hover_grid();
        spot_under(&self.dom, &self.database, &meshes, ray, grid)
    }

    /// The cursor moved with the tool on: outlines the part under it and
    /// marks where a click would land.
    pub(super) fn constraint_hover(&mut self, ray: Option<Ray>, cx: &mut Context<Self>) {
        let spot = ray.and_then(|ray| self.constraint_spot(ray, cx));
        let part = spot.and_then(|spot| spot.part(&self.dom, &self.database));
        let hovered = part
            .map(|part| selection::outlined(&self.dom, &self.database, &[part]))
            .unwrap_or_default();
        self.viewport.update(cx, |viewport, _| {
            viewport.set_hover_target(None);
            viewport.set_hover(hovered.clone());
        });
        self.hovered = hovered;
        if crate::i18n::changed(&mut self.constraint_tool.lang) {
            self.show_constraint_help(cx);
        }
        self.draw_constraint_guides(spot, cx);
    }

    /// Draws the attachments on the parts in play, the point under the
    /// cursor and the link from the first click to it.
    fn draw_constraint_guides(&mut self, cursor: Option<Spot>, cx: &mut Context<Self>) {
        let (dom, database) = (&self.dom, &self.database);
        let first = self.constraint_tool.first;
        let parts: Vec<Ref> = [first, cursor]
            .into_iter()
            .flatten()
            .filter_map(|spot| spot.part(dom, database))
            .collect();
        let mut segments: Vec<Segment> = self.constraint_tool.links.clone();
        segments.extend(
            parts
                .iter()
                .flat_map(|&part| attachments_of(dom, database, part))
                .filter_map(|a| build::world_of(dom, database, a))
                .map(|frame| dot(frame.w_axis.truncate(), ATTACHMENT, 9.0)),
        );
        let weld = self.constraint_tool.kind.family() == Family::Weld;
        let point = |spot: Spot| match (weld, spot.part(dom, database)) {
            (true, Some(part)) => build::frame_of(dom, part).map(|f| f.w_axis.truncate()),
            _ => spot_point(dom, database, spot),
        };
        let from = first.and_then(point);
        let to = cursor.and_then(point);
        if let Some(to) = to {
            segments.push(dot(to, CURSOR, 11.0));
            if let Some(Spot::Surface { normal, .. }) = cursor.filter(|_| !weld) {
                segments.push(line(to, to + normal * 0.8, CURSOR, 2.0));
            }
        }
        if let Some(from) = from {
            segments.push(dot(from, LINK, 11.0));
            if let Some(to) = to {
                segments.push(line(from, to, LINK, 2.0));
            }
        }
        self.viewport
            .update(cx, |viewport, _| viewport.set_constraint_guides(segments));
    }

    /// A click with the tool on.
    pub(super) fn constraint_click(&mut self, ray: Ray, cx: &mut Context<Self>) {
        let Some(spot) = self.constraint_spot(ray, cx) else {
            return;
        };
        let tool = &self.constraint_tool;
        let (kind, first, multiple, turns) = (tool.kind, tool.first, tool.multiple, tool.turns);
        match kind {
            Kind::Attachment | Kind::Bone => {
                let class = kind.attachment_class();
                // A click on one already there places nothing.
                self.commit_joints(cx, |dom, _| match spot {
                    Spot::Existing(_) => Vec::new(),
                    Spot::Surface { .. } => build::attachment_at(dom, class, class, spot, turns)
                        .into_iter()
                        .collect(),
                });
            }
            Kind::Constraint(index) if CONSTRAINTS[index].single => {
                self.commit_joints(cx, |dom, database| {
                    build::constraint(dom, database, &CONSTRAINTS[index], spot, None, turns)
                        .into_iter()
                        .collect()
                });
            }
            Kind::Constraint(index) => match first {
                None => self.constraint_tool.first = Some(spot),
                Some(first) => {
                    let made = self.commit_joints(cx, |dom, database| {
                        build::constraint(
                            dom,
                            database,
                            &CONSTRAINTS[index],
                            first,
                            Some(spot),
                            turns,
                        )
                        .into_iter()
                        .collect()
                    });
                    // In Multiple Constraint Mode the next link starts from
                    // the attachment this one just made there.
                    self.constraint_tool.first = match (multiple, made) {
                        (true, Some(made)) => {
                            let a0 = self.attachment0_of(made);
                            a0.map(Spot::Existing).or(Some(first))
                        }
                        _ => None,
                    };
                }
            },
            Kind::Weld | Kind::NoCollision => {
                let Some(part) = spot.part(&self.dom, &self.database) else {
                    return;
                };
                match first.and_then(|f| f.part(&self.dom, &self.database)) {
                    None => self.constraint_tool.first = part_spot(&self.dom, part),
                    // The same part twice makes nothing, and the next click
                    // starts over.
                    Some(first_part) => {
                        let class = kind.weld_class();
                        self.commit_joints(cx, |dom, _| {
                            build::weld(dom, class, first_part, part)
                                .into_iter()
                                .collect()
                        });
                        if !multiple {
                            self.constraint_tool.first = None;
                        }
                    }
                }
            }
        }
        self.refresh_constraint_links();
        self.draw_constraint_guides(Some(spot), cx);
        cx.notify();
    }

    fn attachment0_of(&self, constraint: Ref) -> Option<Ref> {
        match self.dom.get(constraint)?.properties().get("Attachment0")? {
            rbx_dom::Variant::Ref(r) => Some(*r),
            _ => None,
        }
    }

    /// Runs `make` on the DOM as one undo step, then selects the last thing
    /// it made, as Studio selects what its tools make. Nothing made, no
    /// step. Returns that last thing.
    fn commit_joints(
        &mut self,
        cx: &mut Context<Self>,
        make: impl FnOnce(&mut WeakDom, &ReflectionDatabase) -> Vec<Ref>,
    ) -> Option<Ref> {
        self.commit_dom_edit(true, cx, make)
    }

    /// `make`'s edit as one undo step, the last instance it made selected
    /// when `select_made`.
    pub(super) fn commit_dom_edit(
        &mut self,
        select_made: bool,
        cx: &mut Context<Self>,
        make: impl FnOnce(&mut WeakDom, &ReflectionDatabase) -> Vec<Ref>,
    ) -> Option<Ref> {
        self.dom.take_changes();
        let before = self.dom.clone();
        let made = make(&mut self.dom, &self.database);
        let changes = self.dom.take_changes();
        if changes.is_empty() {
            return None;
        }
        self.push_history_snapshot(before);
        self.sync_explorer(&changes, cx);
        if let Some(&last) = made.last().filter(|_| select_made) {
            self.select(last, cx);
        }
        self.reflect_changes(&changes, cx);
        self.record_history_change(changes);
        cx.notify();
        made.last().copied()
    }
}
