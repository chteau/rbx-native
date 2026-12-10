//! What the left mouse button in the 3D view asks of the editor: resolve a
//! click against the DOM, or move, resize or turn the part a drag is carrying.
//!
//! The split is deliberate. `WorkspaceView` has the cursor, the camera and the
//! handles' geometry but no DOM; `Shell` has the DOM, the Explorer and the
//! undo stack but no idea where the cursor is. Everything in between travels
//! as a [`ViewportAction`].

use glam::{Mat3, Mat4, Vec3};
use gpui_kit::*;
use rbx_dom::{CFrameData, Ref, WeakDom};
use rbx_lua::pivot::Follower;
use rbx_reflection::ReflectionDatabase;
use rbx_viewer::gizmo;
use rbx_viewer::pick::{self, PartSurface, Ray, Selected};

use crate::dragger::target;
use crate::properties;
use crate::settle::{self, Settle};
use crate::transform;
use crate::workspace_view::ViewportAction;

use super::mobile_ui;

use super::{ribbon, selection, Shell};

/// `RBX_STUDIO_DRAG` / `RBX_STUDIO_RESIZE`: one drag step, applied at startup
/// through the same entry points a real gesture ends with.
mod debug;
#[cfg(test)]
mod tests;

/// The property a viewport move or rotation writes. A move gives it three
/// numbers and a rotation nine, and `properties::edit::commit` carries the
/// half that was left out through untouched, which is what keeps a dragged
/// part facing the way it was, and a turned one standing where it was.
pub(super) const CFRAME_PROPERTY: &str = "CFrame";
/// Roblox's binary format spells `BasePart.Size` lowercase, which is the name
/// the DOM keeps, see `rbx_viewer::pick::model_of`, which reads the same pair.
pub(super) const SIZE_PROPERTY: &str = "size";

impl Shell {
    pub(super) fn handle_viewport_action(
        &mut self,
        action: &ViewportAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            ViewportAction::Pick {
                ray,
                cycling,
                extend,
                held,
                locked,
            } => self.pick_in_viewport(*ray, *cycling, *extend, *held, *locked, cx),
            ViewportAction::Hover { ray, .. }
                if self.transform.tool == transform::Tool::Constraint =>
            {
                self.constraint_hover(*ray, cx)
            }
            ViewportAction::Hover { ray, alt } => self.hover_in_viewport(*ray, *alt, cx),
            ViewportAction::MoveEnded => {
                self.join_surfaces(cx);
                self.mobile_walk_event(mobile_ui::WalkEvent::Moved, cx);
            }
            ViewportAction::FocusSelection => self.focus_selection(cx),
            ViewportAction::ConstraintKey(key) => self.constraint_key(*key, cx),
            ViewportAction::PanStart(ray) => self.pan_from(*ray, cx),
            ViewportAction::Scrolled(scroll) => self.scroll_canvas(scroll, cx),
            ViewportAction::Moved {
                moves,
                first,
                settle,
            } => self.move_parts(moves, *first, settle.as_deref().copied(), cx),
            ViewportAction::Resized {
                parts,
                pivot,
                first,
            } => self.resize_parts(parts, *pivot, *first, cx),
            ViewportAction::Rotated { parts, first } => self.rotate_parts(parts, *first, cx),
            ViewportAction::Sun { ray, first } => self.sun_step(*ray, *first, cx),
            ViewportAction::SnapView(forward) => self.snap_view(*forward, cx),
            ViewportAction::Terrain(input) => self.terrain_step(*input, cx),
            ViewportAction::Pivot { to, first } => self.pivot_step(*to, *first, cx),
            ViewportAction::Joint { index, to, phase } => {
                self.autorig_drag_joint(*index, *to, *phase, cx)
            }
            ViewportAction::PluginHandle(event) => self.plugin_handle_event(event.clone(), cx),
            ViewportAction::PluginMouse(input, at) => self.plugin_mouse(*input, *at, cx),
            ViewportAction::KeyboardLayout(layout) => self.set_keyboard_layout(*layout, cx),
            ViewportAction::KeyboardTap(tap) => self.type_into_client(tap),
            // The one toolbar action that moves the caret instead of changing
            // state, which is why this path carries a `Window` at all.
            ViewportAction::Tool(transform::Action::FocusIncrement(kind)) => {
                self.snap_fields.focus(*kind, window, cx);
            }
            ViewportAction::Tool(action) => self.transform_action(*action, cx),
        }
    }

    /// Tells the view how far away the point a pan just grabbed is.
    fn pan_from(&mut self, ray: Ray, cx: &mut Context<Self>) {
        let meshes = self.viewport.read(cx).meshes().clone();
        let distance = pick::parts_along(&self.dom, &self.database, &meshes, ray)
            .first()
            .and_then(|&part| pick::model_of(&self.dom, part))
            .and_then(|model| pick::ray_hits_box(ray, model));
        if let Some(distance) = distance {
            self.viewport
                .update(cx, |view, _| view.set_pan_distance(distance));
        }
    }

    /// Cursor motion with nothing held: outlines the nearest `BasePart`
    /// under `ray`, distinctly from the selection outline, Studio's "about
    /// to click" cue (see `ViewportAction::Hover`'s own doc comment for what
    /// `None` means).
    ///
    /// Resolves the outline exactly as a click would (see
    /// `selection::from_click`): plain, the whole enclosing `Model`'s parts,
    /// so the cue previews what a click selects; with `alt`, the single part
    /// under the cursor, what `Alt`-click's cycling lands on. A hover that
    /// only ever showed the raw nearest part told a Studio user the wrong
    /// thing about a plain click on a model, and showed nothing extra when
    /// they held `Alt` to reach a child.
    ///
    /// The parts the current selection already covers are dropped: a hover
    /// box drawn right under the selection's own outline adds nothing (see
    /// `Shell::selection_changed` for the other half of this, the selection
    /// changing out from under a still-hovered part).
    fn hover_in_viewport(&mut self, ray: Option<Ray>, alt: bool, cx: &mut Context<Self>) {
        let meshes = self.viewport.read(cx).meshes().clone();
        let grid = self.viewport.read(cx).hover_grid();
        let covered = self.covered.clone();
        let picking = self.edits.ref_pick.is_armed();
        let mut target = None;
        let mut mouse = None;
        // Against the rig as it is drawn, posed (see `Shell::pose_in`).
        let posed = self.pose_in();
        let hovered: Vec<Selected> = ray
            .and_then(|ray| {
                let mut hits = pick::parts_along(&self.dom, &self.database, &meshes, ray);
                // A locked layer is no more a hover target than a click one.
                hits.retain(|&hit| !self.layer_locked(hit));
                // The same resolution a click makes, current selection and
                // all: a plain hover previews the enclosing `Model` a plain
                // click would take, and an `Alt` hover previews the *next*
                // part `Alt`-click cycling would land on from the current
                // selection, so the cue tracks the cycle rather than always
                // showing the nearest hit. That last part is what makes the
                // preview work with the camera inside a part: the surrounding
                // part is the nearest hit (distance zero), and only cycling
                // from the current selection reaches the child in front of it,
                // for the hover exactly as for the click.
                let referent = match picking {
                    true => self.ref_pick_candidate(&hits, alt)?,
                    false => match self.joint_pick(&hits, alt) {
                        Some(part) => part,
                        None => selection::from_click(
                            &self.dom,
                            &self.database,
                            &hits,
                            self.selected(),
                            alt,
                        )?,
                    },
                };
                // Studio's hover ruler measures the face of whatever the
                // cursor is over, selected or not, once there is something
                // selectable there at all.
                target = hits.first().and_then(|&part| {
                    let surface = PartSurface::read(&self.dom, &self.database, &meshes, part)?;
                    let (frame, hit) = target::under(&surface, ray, grid)?;
                    Some((frame, hit, surface))
                });
                mouse = hits
                    .first()
                    .copied()
                    .zip(target.as_ref())
                    .map(|(part, t)| (part, t.1.to_array()));
                selection::outlined(&self.dom, &self.database, &[referent])
                    .into_iter()
                    // A hover entirely inside the current selection adds only a
                    // second box right under the selection's own outline, so it
                    // is dropped (see `Shell::selection_changed` for the other
                    // half of this).
                    // A pick's candidate stays, though: a `Model`'s own part
                    // is exactly what its `PrimaryPart` pick is after.
                    .find(|entry| {
                        picking || entry.parts().iter().any(|part| !covered.contains(part))
                    })
                    .map(|entry| vec![entry])
            })
            .unwrap_or_default();
        self.pose_out(posed);
        self.plugins.mouse = mouse;

        let readout = self.perf_readout(mouse.map(|(part, _)| part));
        self.viewport.update(cx, |viewport, cx| {
            viewport.set_hover_target(target);
            viewport.set_heat_readout(readout, cx);
        });
        if hovered == self.hovered {
            return;
        }
        self.hovered = hovered.clone();
        self.viewport
            .update(cx, |viewport, _| viewport.set_hover(hovered));
    }

    /// A click in the 3D view: select whatever it resolves to, clear the
    /// selection when it resolves to nothing (clicking the sky deselects, the
    /// same as clicking empty space in the Explorer would), or, with
    /// `extend` (`Shift`/`Ctrl`/`Cmd` held), add it to or remove it from the
    /// selection instead, leaving an empty-space click with the modifier held
    /// alone rather than clearing everything a Studio user did not ask to
    /// drop.
    ///
    /// With `held`, the view has a Move body-drag waiting on this same click
    /// (see `ViewportAction::Pick`): it goes ahead, and the selection stays
    /// as it is, only when the part actually under the cursor is already
    /// selected, itself, or through a selected `Model`, the way Studio
    /// drags a selected object from any point on it. Anything nearer takes
    /// the click as an ordinary pick instead.
    ///
    /// With `locked` (`Ctrl`+`Alt` held), a `Locked` part counts as a hit
    /// like any other, so it can be selected without unlocking it.
    fn pick_in_viewport(
        &mut self,
        ray: Ray,
        cycling: bool,
        extend: bool,
        held: bool,
        locked: bool,
        cx: &mut Context<Self>,
    ) {
        // The viewport holds a handle onto the render thread's own mesh data
        // (see `WorkspaceView::meshes`): what keeps a `MeshPart`'s pick on the
        // triangles actually drawn rather than the box around them.
        if self.transform.tool == transform::Tool::Constraint {
            self.constraint_click(ray, cx);
            return;
        }
        let meshes = self.viewport.read(cx).meshes().clone();
        let posed = self.pose_in();
        let hits = pick::parts_along(&self.dom, &self.database, &meshes, ray);
        self.pose_out(posed);
        // An armed `Ref` row takes the click as its value instead (see
        // `shell::ref_pick`). The sky picks nothing and keeps the pick armed:
        // a miss is not a selection change, and must not deselect the
        // instance whose row is waiting.
        if self.edits.ref_pick.is_armed() {
            if let Some(target) = self.ref_pick_candidate(&hits, cycling) {
                self.finish_ref_pick(target, cx);
            }
            return;
        }
        // Studio: a locked part can't be clicked or dragged in the viewport,
        // only selected from the Explorer; holding the locked-pick chord is
        // the one way past that here.
        let hits: Vec<Ref> = hits
            .into_iter()
            .filter(|&hit| {
                (locked || !ribbon::is_locked(&self.dom, hit)) && !self.layer_locked(hit)
            })
            .collect();
        // Touch: a press is a tap, never the start of a body drag (a drag
        // on a part turns the camera; the gizmo's handles move it).
        let touch = crate::mobile::layout::enabled();
        if touch && held {
            self.viewport
                .update(cx, |viewport, _| viewport.refuse_grab());
        }
        let held = held && !touch;
        let carries = held && self.viewport.read(cx).picks_up();
        if held {
            let posed = self.pose_in();
            let outlined = selection::outlined(&self.dom, &self.database, self.selected_all());
            let covered = selection::covers(&outlined, hits.first().copied());
            // The grab holds the part by the surface under this press, found
            // here and now against the real geometry.
            let surface = if covered {
                self.surface_under(hits.first().copied(), ray, &meshes, cx)
            } else {
                None
            };
            self.pose_out(posed);
            self.viewport.update(cx, |viewport, cx| match covered {
                true => viewport.confirm_grab(surface, cx),
                // Answered below, once the pick has landed.
                false if carries => {}
                false => viewport.refuse_grab(),
            });
            if covered {
                return;
            }
        }
        let picked = self.joint_pick(&hits, cycling).or_else(|| match touch {
            // The part itself first, then each tap on it one model up.
            true => hits.first().map(|&hit| {
                let models = crate::mobile::touch::models_above(&self.dom, hit);
                crate::mobile::touch::tap_target(hit, self.selected(), &models)
            }),
            false => {
                selection::from_click(&self.dom, &self.database, &hits, self.selected(), cycling)
            }
        });

        match (picked, extend) {
            (Some(referent), true) => self.extend_selection(referent, cx),
            (Some(referent), false) => self.select(referent, cx),
            (None, true) => {}
            (None, false) => self.deselect(cx),
        }
        if carries {
            let posed = self.pose_in();
            let surface = self.surface_under(hits.first().copied(), ray, &meshes, cx);
            self.pose_out(posed);
            self.viewport.update(cx, |viewport, cx| match picked {
                Some(_) => viewport.carry_pick(surface, cx),
                None => viewport.refuse_grab(),
            });
        }
    }

    /// The frame under a press and where the press met it, against the real
    /// geometry. The caller poses the rig first.
    fn surface_under(
        &self,
        hit: Option<Ref>,
        ray: Ray,
        meshes: &pick::Meshes,
        cx: &mut Context<Self>,
    ) -> Option<(crate::dragger::surface::SurfaceFrame, Vec3)> {
        let grid = self.viewport.read(cx).hover_grid();
        let part = PartSurface::read(&self.dom, &self.database, meshes, hit?)?;
        target::under(&part, ray, grid)
    }

    /// One step of a drag, whether it carries one selected part or a whole
    /// group of them.
    ///
    /// A cursor drag asks, through `settle`, to rest the selection on
    /// whatever the cursor is over. Only the DOM can answer that, so it is
    /// answered here: the answer carries every part from where it stood at
    /// the grab, turned and moved as one, and each part's whole `CFrame` is
    /// written. The answer is handed back to the view too
    /// (`WorkspaceView::settle_at`): its draggers are following their own
    /// flat-plane guess until told otherwise. With nothing to rest on, the
    /// guess is what is written: `moves`, positions alone.
    ///
    /// History is pushed once, on `first`, for every part the drag carries
    /// together (see `write_drag`).
    fn move_parts(
        &mut self,
        moves: &[(Ref, Vec3)],
        first: bool,
        settle: Option<Settle>,
        cx: &mut Context<Self>,
    ) {
        let posed = self.pose_in();
        let modes = {
            let settings = self.dragger();
            settings.physical || settings.collisions
        };
        let mut held: Vec<(Ref, Mat4)> = self
            .viewport
            .read(cx)
            .held()
            .iter()
            .map(|target| (target.referent, target.model))
            .collect();
        if first {
            let refs: Vec<Ref> = held.iter().map(|&(r, _)| r).collect();
            self.grab_mates(&refs);
        }
        // Physical carries what is welded to the held parts: they land and
        // collide as one, and the drag never lands on itself.
        held.extend(self.drag_mates.iter().copied());
        let settled = settle.and_then(|settle| {
            // Same render-thread mesh handle `pick_in_viewport` reads, a
            // settle's own surface search needs to agree with what a click
            // would have hit.
            let meshes = self.viewport.read(cx).meshes().clone();
            let settled = settle::settled(&self.dom, &self.database, &meshes, &held, settle)?;
            Some((settled, held.clone()))
        });
        // Collisions and Physical work on whole placements: a settled step's
        // carry, or a free move's travel from the anchor's grab position.
        let constrained = modes.then(|| {
            let carry = match &settled {
                Some((settled, _)) => settled.carry,
                None => {
                    let &(anchor, model) = held.first()?;
                    let &(_, to) = moves.iter().find(|&&(r, _)| r == anchor)?;
                    Mat4::from_translation(to - model.w_axis.truncate())
                }
            };
            Some(self.constrain_step(&held, carry))
        });
        let writes: Vec<(Ref, &str, String)> = match (constrained.flatten(), &settled) {
            (Some(writes), _) => writes,
            (None, Some((settled, held))) => held
                .iter()
                .map(|&(referent, model)| {
                    let carried = settled.carry * model;
                    let [x, y, z] = gizmo::basis(Some(Mat3::from_mat4(carried)));
                    let placement =
                        cframe_text(Mat3::from_cols(x, y, z), carried.w_axis.truncate());
                    (referent, CFRAME_PROPERTY, placement)
                })
                .collect(),
            (None, None) => moves
                .iter()
                .map(|&(referent, position)| (referent, CFRAME_PROPERTY, vector(position)))
                .collect(),
        };
        self.pose_out(posed);
        self.write_drag(first, &writes, cx);
        if settle.is_some() {
            let settled = settled.map(|(settled, _)| settled);
            self.viewport
                .update(cx, |viewport, _| viewport.settle_at(settled.as_ref()));
        }
    }

    /// One step of a Scale drag, for every part it carries. Two properties
    /// per part, because Studio's Scale tool holds the face opposite the
    /// grabbed one still: the part's `Size` grows and its `CFrame` shifts by
    /// half of that growth, or, for a group scaled as a whole, by its
    /// offset from the box's far face, and either one written without the
    /// other would show the part jumping.
    ///
    /// `pivot` is where the view scaled the selection's pivot to, when it
    /// scaled a group as a whole (see `ViewportAction::Resized`).
    fn resize_parts(
        &mut self,
        parts: &[(Ref, Vec3, Vec3)],
        pivot: Option<Mat4>,
        first: bool,
        cx: &mut Context<Self>,
    ) {
        let writes: Vec<(Ref, &str, String)> = parts
            .iter()
            .flat_map(|&(referent, size, position)| {
                [
                    (referent, SIZE_PROPERTY, vector(size)),
                    (referent, CFRAME_PROPERTY, vector(position)),
                ]
            })
            .collect();
        self.write_drag_with(first, &writes, &[], pivot, cx);
    }

    /// One step of a Rotate drag, for every part it carries: the rotation
    /// and the centre together, as the twelve numbers Roblox's own
    /// `CFrame.new(x, y, z, R00 … R22)` takes them in, row by row
    /// (`creator-docs`, `reference/engine/datatypes/CFrame.yaml`), a lone
    /// part turning about itself keeps its centre, a part of a group swings
    /// round the group's.
    fn rotate_parts(&mut self, parts: &[(Ref, Mat3, Vec3)], first: bool, cx: &mut Context<Self>) {
        let writes: Vec<(Ref, &str, String)> = parts
            .iter()
            .map(|&(referent, orientation, position)| {
                (
                    referent,
                    CFRAME_PROPERTY,
                    cframe_text(orientation, position),
                )
            })
            .collect();
        self.write_drag(first, &writes, cx);
    }

    /// Writes one step of a Scale or Rotate drag into the DOM.
    ///
    /// History is pushed once, on `first`: a snapshot is a whole `WeakDom`
    /// clone (see `crate::history`), so one per mouse move would both cost
    /// a copy of the place per frame and flush every earlier undo step out of
    /// a fifty-deep stack in under a second. The writes themselves go through
    /// the same `properties::edit::commit` the Properties panel uses, so a
    /// drag and a typed value cannot disagree about what transforming a part
    /// means.
    pub(super) fn write_drag(
        &mut self,
        first: bool,
        writes: &[(Ref, &str, String)],
        cx: &mut Context<Self>,
    ) {
        self.write_drag_after(first, writes, &[], cx);
    }

    /// [`Shell::write_drag`] for a gesture whose opening step changed the
    /// tree as well, the UI editor's scrub adding the `UICorner` it then
    /// rounds: `opened` is that step's log, kept at the head of every later
    /// step's so the one entry still undoes it.
    pub(super) fn write_drag_after(
        &mut self,
        first: bool,
        writes: &[(Ref, &str, String)],
        opened: &[rbx_dom::Change],
        cx: &mut Context<Self>,
    ) {
        self.write_drag_with(first, writes, opened, None, cx);
    }

    /// [`Shell::write_drag_after`], and the one part's or model's pivot put
    /// on `pivot` after the writes, in place of wherever carrying it with
    /// its parts left it.
    fn write_drag_with(
        &mut self,
        first: bool,
        writes: &[(Ref, &str, String)],
        opened: &[rbx_dom::Change],
        pivot: Option<Mat4>,
        cx: &mut Context<Self>,
    ) {
        if first {
            self.drag_unfiled = Some(self.history_snapshot());
            // Studio carries a dragged model's pivot with it; the writes
            // below only move its parts. Read once, here, against the DOM
            // as the drag found it: every step's writes are measured from
            // there too, so the pivot is carried in one go each step rather
            // than nudged on from the last one, piling up rounding.
        }
        // A posed rig part is dragged from where it is drawn: its rotation,
        // kept by a move, is the posed one (see `Shell::pose_in`).
        let posed = self.pose_in();
        if first {
            self.drag_followers =
                rbx_lua::pivot::followers(&self.dom, &self.database, self.selection.all());
        }
        let pivot = pivot.and_then(|to| match self.pivot_owners()[..] {
            [owner] => Some((owner, transform::cframe(to))),
            _ => None,
        });

        let written = apply(
            &mut self.dom,
            &self.database,
            writes,
            &self.drag_followers,
            pivot,
        );
        self.pose_out(posed);
        // Same reasoning as `move_parts`: overwrites the entry's log with
        // just this step's writes, one `CFrame` per part for a Rotate,
        // Size and CFrame per part for a Scale, one patch of each part
        // either way, here and on undo.
        let mut changes = self.dom.take_changes();
        // A posed limb dragged is a key, and the part goes back to rest.
        changes.extend(self.settle_pose_edits(&changes));
        self.reflect_changes(&changes, cx);
        // A step that wrote nothing (a drag still on its grid cell, equal
        // values) files no entry, so it can't clear redo for a no-op.
        if !changes.is_empty() || !opened.is_empty() {
            if let Some(before) = self.drag_unfiled.take() {
                self.push_history_snapshot(before);
            }
        }
        if self.drag_unfiled.is_none() {
            self.record_history_change([opened, &changes].concat());
        }

        if let Err(err) = written {
            self.output
                .push_warning(&t!("misc5-drag-failed", error = err));
        }
        cx.notify();
    }

    /// Hands the viewport the boxes a handle drag can soft-snap onto: every
    /// drawn part in the workspace except whichever the selection carries, a
    /// group drag carries all of them together, so none should pull the
    /// others.
    ///
    /// Only on a selection change, after an edit moved something other
    /// than the selection (see `Shell::reflect_changes`), and when the
    /// Animation Editor stages or unstages a rig, never per mouse move:
    /// this walks the whole workspace, and during a drag nothing but the
    /// dragged parts is moving anyway.
    ///
    /// While a rig is staged the rest of the place is hidden (see
    /// `Shell::stage_rig`), and a hidden part is no more a snap target than
    /// it is a click target (see `pick::parts_along`): only the rig's own
    /// parts are offered then.
    pub(super) fn sync_snap_neighbours(&mut self, cx: &mut Context<Self>) {
        let staged = self.anim.staged;
        let on_stage = |referent: Ref| {
            staged.is_none_or(|model| {
                std::iter::successors(Some(referent), |&at| self.dom.parent(at))
                    .any(|at| at == model)
            })
        };
        // Everything the selection carries is left out, a selected
        // `Model`'s own parts included, which `covered` holds and the
        // selection itself does not.
        let neighbours: Vec<Mat4> = pick::drawable_parts(&self.dom, &self.database)
            .filter(|&referent| on_stage(referent))
            .filter(|referent| !self.covered.contains(referent))
            .filter_map(|referent| pick::model_of(&self.dom, referent))
            .collect();
        self.viewport
            .update(cx, |viewport, _| viewport.set_neighbours(neighbours));
    }
}

/// One drag step's writes into `dom`, each through the same
/// `properties::edit::commit` the Properties panel uses; then every model
/// pivot in `followers` carried along with its parts, and the one in `pivot`
/// put where the view put it (see `ViewportAction::Resized`).
fn apply(
    dom: &mut WeakDom,
    database: &ReflectionDatabase,
    writes: &[(Ref, &str, String)],
    followers: &[Follower],
    pivot: Option<(Ref, CFrameData)>,
) -> Result<(), String> {
    for (referent, name, text) in writes {
        properties::edit::commit(dom, database, *referent, name, text)?;
    }
    rbx_lua::pivot::follow(dom, database, followers)?;
    match pivot {
        Some((owner, to)) => rbx_lua::pivot::set_pivot(dom, database, owner, &to).unwrap_or(Ok(())),
        None => Ok(()),
    }
}

/// A whole `CFrame` as the twelve numbers Roblox's own `CFrame.new(x, y, z,
/// R00 … R22)` takes, the rotation row by row (`creator-docs`,
/// `reference/engine/datatypes/CFrame.yaml`), which `properties::edit::parse`
/// reads back.
pub(super) fn cframe_text(orientation: Mat3, position: Vec3) -> String {
    let rows = (0..3).flat_map(|row| (0..3).map(move |column| orientation.col(column)[row]));
    [position.x, position.y, position.z]
        .into_iter()
        .chain(rows)
        .map(|term| term.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The three-number text `properties::edit::parse` reads a `Vector3`: or a
/// `CFrame`'s position, back out of. `pub(super)`: also `shell::align`'s own
/// position writes, which commit through this exact same text-shaped path.
pub(super) fn vector(value: Vec3) -> String {
    format!("{}, {}, {}", value.x, value.y, value.z)
}
