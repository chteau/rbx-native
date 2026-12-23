//! Bringing one `BasePart` of a built scene in line with the DOM, added,
//! edited, moved or gone, see [`Scene::resync_part`].

mod pieces;

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use glam::Mat4;
use rbx_dom::{CFrameData, Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::patch::{Assets, Replanned};
use super::{
    bounds, build_part, is_drawable, Part, Placement, Scene, UnionEvaluations, WORKSPACE_CLASS,
};
use crate::changes::Rebuild;
use crate::textures::MeshFace;

/// What the renderer now has to show for one referent after
/// [`Scene::resync_part`], every pass either rewrites its record for it or
/// takes it out, whichever [`Drawn`] says, plus the piece slots the referent
/// has stopped filling.
#[derive(Debug, Clone)]
pub(crate) struct PartSync {
    pub(crate) drawn: Drawn,
    /// The recovered pieces (see [`PartId`]) this scene drew `referent` as
    /// before the resync and does not draw it as now: a union whose asset
    /// changed under it, or one that stopped being drawn as pieces at all.
    /// Empty for everything else, which is nearly every edit.
    pub(crate) dropped: Range<u32>,
}

/// What one referent draws as now.
#[derive(Debug, Clone)]
pub(crate) enum Drawn {
    /// Its own unit-shape box, `Part::is_drawn` permitting: a fully
    /// transparent box still keeps its placement, for the decals on it.
    Box(Part),
    /// A resolved file mesh or computed union mesh:
    /// `Scene::resolved_file_meshes`'s `instances[index]`. Its box is
    /// suppressed from the shaded passes, but `placement` is kept, its own
    /// oriented bounding box, so the selection and hover outlines and the
    /// transform gizmo still have a placement for a mesh part, exactly as
    /// Studio outlines a mesh by its bounding box and sits the gizmo on its
    /// `CFrame`/`Size`.
    Mesh { index: usize, placement: Placement },
    /// The additive pieces recovered from a union whose boolean failed (see
    /// `scene::union`), each its own instance in every box pass. `placement`
    /// is the union's own box, which is not drawn but is still what an
    /// outline is drawn around and what a decal is projected on, see
    /// [`Scene::placements`].
    Pieces {
        placement: Placement,
        pieces: Vec<Part>,
    },
    /// Nothing drawn for it any more: not in the DOM, not under `Workspace`,
    /// not a drawable class, without a size or a frame, or a mesh part that
    /// turned invisible.
    Gone,
}

impl PartSync {
    /// Nothing drawn for `referent`, and `dropped` pieces to take out with
    /// it, what a removal hands the renderer.
    pub(crate) fn gone(dropped: Range<u32>) -> Self {
        PartSync {
            drawn: Drawn::Gone,
            dropped,
        }
    }
}

/// Where a referent stands in `Scene::parts`, so an edit finds it without a
/// pass over the place, see [`Scene::standing_of`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Standing {
    /// Its own box. `None` only while a union being inserted has had its
    /// recovered pieces placed and its own box not yet.
    pub(super) whole: Option<usize>,
    /// How many of those pieces stand under it (see `union::tree`), zero
    /// for everything but a union whose boolean failed. They are counted
    /// rather than indexed one by one: a handful of parts under one
    /// referent, and only an edit of that very union ever walks them.
    pub(super) pieces: u32,
}

impl Standing {
    /// A referent's own box, standing alone at `index`.
    pub(super) fn whole(index: usize) -> Self {
        Standing {
            whole: Some(index),
            pieces: 0,
        }
    }
}

impl Scene {
    /// Recomputes one part from `dom`, exactly as [`Scene::from_dom`] and
    /// the resolutions after it would build it, and puts the result in
    /// place of whatever this scene held for `referent`: which may be
    /// nothing at all (an insert, a `Model` moved into `Workspace`), a box,
    /// a resolved mesh or a union's recovered pieces, and may become any of
    /// the four.
    ///
    /// Everything is read back from the DOM rather than taken from an edit:
    /// an undo hands over the log its mutation produced, and the DOM, not
    /// the log, is the truth about what the referent is now.
    ///
    /// `known_layers` is the material catalog's layer count as of the last
    /// full build, how many texture-array layers the renderer holds. An
    /// edit that lands on a material past that count needs its maps
    /// uploaded, which only a reload does (see [`Rebuild::Asset`]).
    ///
    /// A mesh, texture, `SurfaceAppearance` set or union boolean this
    /// session has not resolved yet is never a rebuild either: the part
    /// draws as its box, exactly as a full build with that asset withheld
    /// leaves it, the asset is asked for in the background (see
    /// `Headless::apply_changes`), and the box gives way to the resolved
    /// instance, or, for a union whose boolean failed, its recovered
    /// pieces, in place whenever it lands; otherwise every later edit of a
    /// `MeshPart`/union whose asset had not arrived yet would be a reload
    /// for the rest of the session. `unions` is every boolean this place
    /// has already carved, which is what lets a union be re-derived here
    /// without re-running one (see [`Scene::resync_union`]). Nothing is
    /// refused for being *new*: a shape kind the place never used, a part
    /// with no counterpart in the scene, a mesh another instance already
    /// draws through are all patched.
    pub(crate) fn resync_part(
        &mut self,
        dom: &WeakDom,
        database: &ReflectionDatabase,
        referent: Ref,
        known_layers: usize,
        unions: &UnionEvaluations,
    ) -> Result<PartSync, Rebuild> {
        // A part a skinned mesh binds to bends that mesh wherever it moves,
        // drawn or not; `Scene::pose_skins` folds it in once per batch.
        self.file_mesh_plan.poses.track(dom, referent);
        // It may have just joined, left or been renamed in a rig's model,
        // which has every skinned mesh there bind again.
        let models = self.file_mesh_plan.poses.note(dom, database, referent);
        self.file_mesh_plan.rebind_models(&models);
        let present = dom.get(referent).is_some()
            && is_drawable(dom, database, referent)
            && in_workspace(dom, database, referent);
        let built = present
            .then(|| build_part(dom, database, referent, &mut self.materials))
            .flatten();
        let Some(mut part) = built else {
            return Ok(PartSync::gone(self.remove_part(referent)));
        };
        if part.material.layer as usize >= known_layers {
            return Err(Rebuild::Asset);
        }
        // Asked of the DOM on every resync rather than kept from the last
        // one: the edit may be the very move that put this part under an
        // isolated root, or took it out from under one.
        part.isolated_out = self.isolates_out(dom, referent);

        // Where the referent's own box sits and how many pieces stand under
        // it, read before anything below moves either.
        let (held, held_pieces) = self.standing_of(referent);
        let drawn = match Replanned::of(dom, database, referent, &mut self.materials) {
            None => {
                self.file_mesh_plan.install(referent, None);
                self.resolved_file_meshes.drop_rig(referent);
                self.resolved_file_meshes.remove(referent);
                Drawn::Box(part)
            }
            Some(Replanned::Union(entry)) => {
                self.resync_union(&mut part, entry, unions, known_layers)?
            }
            Some(Replanned::Mesh(mesh_entry)) => {
                // A single-instance edit that changes what this referent
                // draws through has to leave the file-mesh plan saying so,
                // or a mesh landing later would resolve against the
                // `MeshId` the place opened with (see
                // `filemesh::Plan::install`).
                self.file_mesh_plan
                    .install(referent, Some((*mesh_entry).clone()));
                self.bind_skin(dom, database, &mesh_entry);
                if !self
                    .resolved_file_meshes
                    .meshes
                    .contains_key(mesh_entry.asset())
                {
                    // Before the transparency check on purpose: a fully
                    // transparent box keeps its placement, and a full
                    // build never hid the box of a part whose mesh did
                    // not come.
                    //
                    // Never a rebuild for this reason: the missing asset
                    // is asked for in the background (see
                    // `Headless::apply_changes`) and folded in whenever it
                    // lands.
                    self.resolved_file_meshes.remove(referent);
                    Drawn::Box(part)
                } else {
                    // The box stays, suppressed, exactly as
                    // `resolve_file_meshes` leaves it: it is what says the
                    // referent draws through the mesh path, and what a
                    // decal would have been projected on if the mesh had
                    // not taken over.
                    part.suppressed = true;
                    if mesh_entry.is_invisible() {
                        self.resolved_file_meshes.remove(referent);
                        Drawn::Gone
                    } else {
                        match mesh_entry.patched(&self.resolved_file_meshes) {
                            // A texture, `SurfaceAppearance` set or
                            // material sample not finished downloading:
                            // the same "not landed yet" case as the mesh
                            // itself not resolving, so the box until it
                            // does.
                            // The join that builds what is missing from
                            // what has landed is owed, see `Scene::join`.
                            None => {
                                self.owed.insert(referent);
                                part.suppressed = false;
                                self.resolved_file_meshes.remove(referent);
                                Drawn::Box(part)
                            }
                            Some(instance) if instance.material.layer as usize >= known_layers => {
                                return Err(Rebuild::Asset);
                            }
                            Some(instance) => Drawn::Mesh {
                                index: self.place_instance(super::ResolvedInstance {
                                    isolated_out: part.isolated_out,
                                    ..instance
                                }),
                                placement: part.placement(),
                            },
                        }
                    }
                }
            }
        };

        let kept = match &drawn {
            Drawn::Pieces { pieces, .. } => pieces.len() as u32,
            _ => 0,
        };
        // Dropping a piece moves whichever part fills its slot, so the box's
        // own slot has to be read again, and only then, which is next to
        // never.
        let held = if kept < held_pieces {
            self.drop_pieces_from(referent, kept);
            self.standing_of(referent).0
        } else {
            held
        };
        let old = held.map(|index| self.parts[index]);
        match held {
            Some(index) => self.parts[index] = part,
            None => self.push_part(part),
        }
        self.note_extent(old.as_ref(), Some(&part));
        Ok(PartSync {
            drawn,
            dropped: kept.min(held_pieces)..held_pieces,
        })
    }

    /// Brings the rig of a just re-planned mesh part in step (see
    /// `filemesh::skinned::bind`), before its instance is patched against
    /// the resolved set.
    fn bind_skin(
        &mut self,
        dom: &WeakDom,
        database: &ReflectionDatabase,
        entry: &super::filemesh::Entry,
    ) {
        let plan = &mut self.file_mesh_plan;
        let stale = plan.rebinds.remove(&entry.referent());
        let bound = super::filemesh::skinned::bind(
            dom,
            database,
            &mut plan.poses,
            &mut self.resolved_file_meshes,
            entry,
            stale,
        );
        plan.rebind_models(&bound.models);
        // Itself included in a model it just started watching; bound now.
        plan.rebinds.remove(&entry.referent());
        plan.rebound.extend(bound.key);
        // Worn, and not fitted to the body yet.
        if entry.is_unfitted(&self.resolved_file_meshes) {
            self.owed.insert(entry.referent());
        }
    }

    /// The mesh, union and image assets a fresh re-plan of `referent` would
    /// need, whether or not this session already has them, what
    /// `Headless::apply_changes` asks the background loader for right after
    /// [`Scene::resync_part`], so an asset that just took the box-fallback
    /// path is asked for rather than left missing for good. Empty for a
    /// referent [`Replanned::of`] has nothing to say about (a plain `Part`),
    /// but every referent still in `dom` also gets its own material sample's
    /// maps checked, whether or not it is mesh/union-backed: a brand-new
    /// material named for the first time needs its own pack fetched too.
    pub(crate) fn wanted_assets_of(
        &mut self,
        dom: &WeakDom,
        database: &ReflectionDatabase,
        referent: Ref,
    ) -> Assets {
        let mut wanted = Replanned::of(dom, database, referent, &mut self.materials)
            .map(|entry| entry.assets())
            .unwrap_or_default();
        if let Some(instance) = dom.get(referent) {
            let slot = self.materials.slot_for(instance.properties(), database);
            wanted.maps = self.materials.maps_of(slot.layer);
        }
        wanted
    }

    /// The model whose skinned meshes the rig joint `referent` holds
    /// together, whose rests [`Scene::resync_joints`] then reads again.
    pub(crate) fn rig_of(
        &self,
        dom: &WeakDom,
        database: &ReflectionDatabase,
        referent: Ref,
    ) -> Option<Ref> {
        self.file_mesh_plan.poses.rig_of(dom, database, referent)
    }

    /// Joints of `model` were written: when that moved a rest frame its
    /// parts' skinned meshes bind again (see `Poses::rejoint`). Answers
    /// whether one did.
    pub(crate) fn resync_joints(
        &mut self,
        dom: &WeakDom,
        database: &ReflectionDatabase,
        model: Ref,
    ) -> bool {
        let moved = self.file_mesh_plan.poses.rejoint(dom, database, model);
        if moved {
            self.file_mesh_plan.rebind_models(&[model]);
        }
        moved
    }

    /// Re-reads the `FaceControls` under `part`: whether the face it poses
    /// changed, which re-poses its skinned mesh on the next
    /// [`Scene::pose_skins`].
    pub(crate) fn resync_face(&mut self, dom: &WeakDom, part: Ref) -> bool {
        self.file_mesh_plan.poses.face(dom, part)
    }

    /// Takes every box and resolved instance standing for `referent` out of
    /// the scene, all of them, so a deleted union goes with its pieces,
    /// and names the piece slots the renderer must now let go of too.
    pub(crate) fn remove_part(&mut self, referent: Ref) -> Range<u32> {
        self.resolved_file_meshes.drop_rig(referent);
        self.resolved_file_meshes.remove(referent);
        self.file_mesh_plan.rebinds.remove(&referent);
        self.owed.remove(&referent);
        // Without this the plan keeps the part's entry, and the next resolve
        // (an asset landing, a streaming tick) builds a deleted skinned body
        // back into the view.
        self.file_mesh_plan.install(referent, None);
        // The same for a union: the next resolve re-adds whatever is merged.
        self.unions_resolved.forget(referent);
        self.union_plan.forget(referent);
        if let Some(model) = self.file_mesh_plan.poses.forget_part(referent) {
            self.file_mesh_plan.rebind_models(&[model]);
        }
        let Some(standing) = self.standing.remove(&referent) else {
            return 0..0;
        };
        if let Some(index) = standing.whole {
            let whole = self.parts[index];
            self.note_extent(Some(&whole), None);
        }
        let doomed = match standing.pieces {
            // The one pass that still walks the parts: pieces are counted,
            // not indexed, and a failed union being deleted is rare enough
            // not to be worth indexing them for.
            1.. => self.slots_of(referent, |_| true),
            0 => standing.whole.into_iter().collect(),
        };
        self.remove_slots(doomed);
        0..standing.pieces
    }

    /// Where `referent`'s own box sits in `parts`, and how many recovered
    /// pieces stand under it.
    /// [`Scene::resync_part`] for a part only its `CFrame` was written on,
    /// when it is a box or a mesh: rebuilt from the DOM and swapped in if all
    /// that differs is where it stands. `None` for anything else, which a
    /// full resync answers.
    pub(crate) fn move_part(
        &mut self,
        dom: &WeakDom,
        database: &ReflectionDatabase,
        referent: Ref,
    ) -> Option<PartSync> {
        let (Some(index), 0) = self.standing_of(referent) else {
            return None;
        };
        let old = self.parts[index];
        let mut part = build_part(dom, database, referent, &mut self.materials)?;
        part.isolated_out = old.isolated_out;
        part.suppressed = old.suppressed;
        let standing_still = Part {
            transform: old.transform,
            ..part
        };
        if standing_still != old {
            return None;
        }
        let Some(Variant::CFrame(cframe)) = dom.get(referent)?.properties().get("CFrame") else {
            return None;
        };
        self.stand(dom, index, part, cframe)
    }

    /// Puts `part` in the slot of the one it only differs from by where it
    /// stands, with the mesh it is drawn as, if it is.
    fn stand(
        &mut self,
        dom: &WeakDom,
        index: usize,
        part: Part,
        cframe: &CFrameData,
    ) -> Option<PartSync> {
        let referent = part.referent();
        let drawn = if part.suppressed {
            let resolved = &mut self.resolved_file_meshes;
            // Nothing drawn: see-through, or a union.
            let index = resolved.slot_of(referent)?;
            let frame = super::cframe_matrix(cframe);
            let plan = &mut self.file_mesh_plan;
            resolved.instances[index].model = plan.moved(referent, frame, &resolved.meshes)?;
            Drawn::Mesh {
                index,
                placement: part.placement(),
            }
        } else {
            Drawn::Box(part)
        };
        self.file_mesh_plan.poses.track(dom, referent);
        let old = std::mem::replace(&mut self.parts[index], part);
        self.note_extent(Some(&old), Some(&part));
        Some(PartSync {
            drawn,
            dropped: 0..0,
        })
    }

    /// [`Scene::move_part`] for a part whose `CFrame` is all that changed
    /// since it was last built, as a running game's motion between two of
    /// its steps is: placed at `cframe` without reading the DOM again.
    pub(crate) fn move_to(
        &mut self,
        dom: &WeakDom,
        referent: Ref,
        cframe: &CFrameData,
    ) -> Option<PartSync> {
        let (Some(index), 0) = self.standing_of(referent) else {
            return None;
        };
        let old = self.parts[index];
        let transform = super::cframe_matrix(cframe)
            * Mat4::from_translation(old.offset)
            * Mat4::from_scale(old.size);
        if !transform.is_finite() {
            return None;
        }
        self.stand(dom, index, Part { transform, ..old }, cframe)
    }

    pub(super) fn standing_of(&self, referent: Ref) -> (Option<usize>, u32) {
        match self.standing.get(&referent) {
            Some(standing) => (standing.whole, standing.pieces),
            None => (None, 0),
        }
    }

    /// How many recovered pieces this scene draws `referent` as, zero for
    /// everything but a union whose boolean failed.
    pub(crate) fn piece_count(&self, referent: Ref) -> u32 {
        self.standing_of(referent).1
    }

    /// Takes `referent`'s recovered pieces from `first` on out of the scene,
    /// leaving its own box and the pieces before `first` alone.
    fn drop_pieces_from(&mut self, referent: Ref, first: u32) {
        let doomed = self.slots_of(referent, |part| {
            part.id.piece_index().is_some_and(|index| index >= first)
        });
        self.remove_slots(doomed);
    }

    /// Every slot `referent` fills that `wanted` accepts.
    fn slots_of(&self, referent: Ref, wanted: impl Fn(&Part) -> bool) -> Vec<usize> {
        self.parts
            .iter()
            .enumerate()
            .filter(|(_, part)| part.referent() == referent && wanted(part))
            .map(|(index, _)| index)
            .collect()
    }

    /// Takes the parts at `doomed` out, highest slot first: [`remove_slot`]
    /// fills each hole with the last part, which would renumber a slot still
    /// to be taken out if it ran the other way round.
    ///
    /// [`remove_slot`]: Scene::remove_slot
    fn remove_slots(&mut self, mut doomed: Vec<usize>) {
        doomed.sort_unstable();
        for index in doomed.into_iter().rev() {
            self.remove_slot(index);
        }
    }

    /// Takes the part at `index` out, the last one filling the hole and told
    /// where it now stands. Order among parts only ever mattered to a full
    /// build's batch construction; a patch finds parts by referent.
    fn remove_slot(&mut self, index: usize) {
        let dropped = self.parts.swap_remove(index);
        if !dropped.id.is_whole() {
            if let Some(standing) = self.standing.get_mut(&dropped.referent()) {
                standing.pieces -= 1;
            }
        }
        let Some(moved) = self.parts.get(index) else {
            return;
        };
        if moved.id.is_whole() {
            if let Some(standing) = self.standing.get_mut(&moved.referent()) {
                standing.whole = Some(index);
            }
        }
    }

    /// Puts one re-derived mesh instance where the scene already held that
    /// referent's, or at the end, and says where it landed.
    fn place_instance(&mut self, instance: super::ResolvedInstance) -> usize {
        let resolved = &mut self.resolved_file_meshes;
        match resolved.slot_of(instance.referent) {
            Some(index) => {
                resolved.instances[index] = instance;
                index
            }
            None => resolved.push(instance),
        }
    }

    /// Where `referent`'s box is drawn, if this scene draws one for it, the
    /// entry [`Scene::placements`] would hold for it, without building the
    /// whole map to look up one part. A union drawn as its recovered pieces
    /// keeps its own box's placement, for the same reason `placements` does.
    ///
    /// `None` too for a part an isolation hides, which `Scene::placements`
    /// leaves out for the same reason.
    pub(crate) fn placement_of(&self, referent: Ref) -> Option<Placement> {
        self.placement_of_any(referent).filter(|_| {
            self.standing_part(referent)
                .is_some_and(|part| !part.isolated_out)
        })
    }

    /// [`Scene::placement_of`] as if nothing were isolated: where a decal
    /// plan has to project the faces of a part an isolation hides, so the
    /// plan is already right the moment the isolation ends.
    pub(crate) fn placement_of_any(&self, referent: Ref) -> Option<Placement> {
        let standing = self.standing.get(&referent)?;
        let part = self.parts.get(standing.whole?)?;
        (!part.suppressed || standing.pieces > 0).then(|| part.placement())
    }

    /// Where `referent`'s decals land when a resolved file mesh draws in
    /// place of its box: the box's placement (the unit space a projection
    /// is measured in) and the mesh. `None` for a part drawing its box, one
    /// an isolation hides, and a skinned mesh, whose surface moves with
    /// bones the decal pass does not follow.
    pub(crate) fn decal_mesh(&self, referent: Ref) -> Option<(Placement, MeshFace)> {
        let part = self.standing_part(referent)?;
        if !part.suppressed || part.isolated_out {
            return None;
        }
        let resolved = &self.resolved_file_meshes;
        if resolved.rigs.contains_key(&referent) {
            return None;
        }
        let instance = &resolved.instances[resolved.slot_of(referent)?];
        let placement = part.placement();
        let face = MeshFace {
            key: MeshFace::key_of(&instance.mesh),
            to_unit: placement.model.inverse() * instance.model,
        };
        Some((placement, face))
    }

    /// [`Scene::decal_mesh`] for every part that has one.
    pub(crate) fn decal_meshes(&self) -> HashMap<Ref, MeshFace> {
        self.resolved_file_meshes
            .instances
            .iter()
            .filter_map(|instance| {
                let (_, face) = self.decal_mesh(instance.referent)?;
                Some((instance.referent, face))
            })
            .collect()
    }

    /// `referent`'s own box, wherever it stands in `parts`.
    fn standing_part(&self, referent: Ref) -> Option<&Part> {
        self.parts.get(self.standing.get(&referent)?.whole?)
    }

    /// Keeps the extent in step with one part going from `old` to `new`
    /// (either absent): grown on the spot by the new corners, which is all a
    /// move outward or an insert needs, and marked for a recount only when
    /// the old part may have been holding an edge, nothing short of every
    /// part says where that edge is now. A part strictly inside the box
    /// therefore moves for free, however many parts the place has.
    fn note_extent(&mut self, old: Option<&Part>, new: Option<&Part>) {
        if let Some(old) = old.filter(|old| counts_towards_extent(old)) {
            let was = bounds::of_part(old);
            if was.min.cmple(self.bounds.min).any() || was.max.cmpge(self.bounds.max).any() {
                self.extent_stale = true;
            }
        }
        if let Some(new) = new.filter(|new| counts_towards_extent(new)) {
            let now = bounds::of_part(new);
            self.bounds.min = self.bounds.min.min(now.min);
            self.bounds.max = self.bounds.max.max(now.max);
        }
    }

    /// The scene's extent after its parts changed, and whether it moved
    /// since the last call. Exact either way: what `note_extent` grew is the
    /// answer unless a part that may have held an edge changed, in which
    /// case every part is counted again. A scene left with no part at all
    /// keeps its last extent rather than none: the camera and the shadow fit
    /// still need a box to work against.
    pub(crate) fn refresh_bounds(&mut self) -> bool {
        if std::mem::take(&mut self.extent_stale) {
            let originals = self.parts.iter().filter(|part| counts_towards_extent(part));
            let terrain = self
                .terrain
                .as_ref()
                .and_then(super::terrain::Terrain::extent);
            if let Some(extent) = [bounds::of(originals), terrain]
                .into_iter()
                .flatten()
                .reduce(super::Bounds::union)
            {
                self.bounds = extent;
            }
        }
        if self.bounds != self.reported {
            self.reported = self.bounds;
            true
        } else {
            false
        }
    }

    /// Re-reads every enabled `ScreenGui` from `dom`, the way
    /// [`Scene::from_dom`] did.
    pub(crate) fn replan_gui_screens(&mut self, dom: &WeakDom, database: &ReflectionDatabase) {
        self.gui = super::gui::plan(dom, database, &mut self.materials);
    }

    /// Re-plans the GUI trees `roots` alone. One the list holds is planned
    /// again where it stands, or taken out once it is no tree any more; one
    /// in `placed`, whose own place in the tree may have changed, and one
    /// the list does not hold yet, are put where tree order has them now
    /// (see `order`), which is where the whole walk would list them.
    ///
    /// `false`, leaving the list to be re-planned whole, when a place
    /// cannot be read, or when more trees need one than the whole walk is
    /// worth saving. `links` is whether the place holds anything of the
    /// styling family, which a tree is then planned through.
    pub(crate) fn replan_gui_roots(
        &mut self,
        dom: &WeakDom,
        database: &ReflectionDatabase,
        roots: &[Ref],
        placed: &HashSet<Ref>,
        links: bool,
    ) -> bool {
        let mut budget = MOST_PLACED;
        for &root in roots {
            let planned = super::gui::plan_root(dom, database, &mut self.materials, root, links);
            let at = self.gui.iter().position(|screen| screen.referent == root);
            match (at, planned) {
                (Some(index), Some(screen)) if !placed.contains(&root) => self.gui[index] = screen,
                (at, planned) => {
                    if let Some(index) = at {
                        self.gui.remove(index);
                    }
                    let Some(screen) = planned else {
                        continue;
                    };
                    if budget == 0
                        || !super::order::insert(dom, &mut self.gui, |s| s.referent, screen)
                    {
                        return false;
                    }
                    budget -= 1;
                }
            }
        }
        true
    }

    /// Re-reads every placeable `BillboardGui`/`SurfaceGui` from `dom`,
    /// measured against the parts as this scene now draws them, the way
    /// [`Scene::from_dom`] did. The whole list, for the same reason
    /// [`Scene::replan_effect`] re-reads a whole effect list: paint order is
    /// tree order, and a canvas re-placed on its own would lose its place in
    /// it.
    pub(crate) fn replan_gui_spaces(&mut self, dom: &WeakDom, database: &ReflectionDatabase) {
        let placements = super::Standings {
            parts: &self.parts,
            standing: &self.standing,
        };
        self.gui_spaces = super::gui::plan_space(dom, database, &placements, &mut self.materials);
        self.sweep_effects(&|at| dom.parent(at));
    }

    /// Re-plans the canvases `roots` alone, as [`Scene::replan_gui_roots`]
    /// does the trees: planned again in place, taken out, or put where tree
    /// order has one that is newly placeable or in `placed`. A root that was
    /// not listed and still is not costs nothing, a disabled name tag on a
    /// moving part being the usual one.
    pub(crate) fn replan_gui_space_roots(
        &mut self,
        dom: &WeakDom,
        database: &ReflectionDatabase,
        roots: &[Ref],
        placed: &HashSet<Ref>,
        links: bool,
    ) -> bool {
        let placements = super::Standings {
            parts: &self.parts,
            standing: &self.standing,
        };
        let mut budget = MOST_PLACED;
        for &root in roots {
            let planned = super::gui::plan_space_one(
                dom,
                database,
                &placements,
                &mut self.materials,
                root,
                links,
            );
            let at = self.gui_spaces.iter().position(|gui| gui.referent == root);
            match (at, planned) {
                (Some(index), Some(gui)) if !placed.contains(&root) => self.gui_spaces[index] = gui,
                (at, planned) => {
                    if let Some(index) = at {
                        self.gui_spaces.remove(index);
                    }
                    let Some(gui) = planned else {
                        continue;
                    };
                    if budget == 0
                        || !super::order::insert(dom, &mut self.gui_spaces, |g| g.referent, gui)
                    {
                        return false;
                    }
                    budget -= 1;
                }
            }
        }
        self.sweep_effects(&|at| dom.parent(at));
        true
    }

    /// The listed canvases among `canvases` hung again off what they hang
    /// from, where only that moved (see `gui::placed_again`); the rest are
    /// handed back for a re-plan.
    pub(crate) fn rehang_gui_spaces(
        &mut self,
        dom: &WeakDom,
        database: &ReflectionDatabase,
        canvases: &[Ref],
        links: bool,
    ) -> Vec<Ref> {
        let placements = super::Standings {
            parts: &self.parts,
            standing: &self.standing,
        };
        let mut again = Vec::new();
        for &canvas in canvases {
            let gui = self
                .gui_spaces
                .iter_mut()
                .find(|gui| gui.referent == canvas);
            let anchor = (gui.as_deref())
                .and_then(|gui| super::gui::placed_again(dom, database, &placements, gui, links));
            match (gui, anchor) {
                (Some(gui), Some(anchor)) => gui.anchor = anchor,
                _ => again.push(canvas),
            }
        }
        again
    }

    /// Every tree and every canvas this scene lists.
    pub(crate) fn gui_roots(&self) -> impl Iterator<Item = Ref> + '_ {
        (self.gui.iter().map(|screen| screen.referent))
            .chain(self.gui_spaces.iter().map(|gui| gui.referent))
    }

    /// The `BillboardGui`/`SurfaceGui` canvases this scene placed that hang
    /// off `referent`: through `Adornee`, which can name a part anywhere,
    /// not only the container's parent, or a model holding it (a canvas
    /// on a model hangs off the middle of its parts).
    pub(crate) fn adorning(&self, dom: &WeakDom, referent: Ref) -> Vec<Ref> {
        let mut found = Vec::new();
        if self.gui_spaces.is_empty() {
            return found;
        }
        let mut at = Some(referent);
        while let Some(here) = at {
            found.extend(
                self.gui_spaces
                    .iter()
                    .filter(|gui| gui.adornee == here)
                    .map(|gui| gui.referent),
            );
            at = dom.parent(here);
        }
        found
    }
}

/// How many GUI trees one batch finds a place in the list for before the
/// list is planned whole instead: each reads a dozen places off the DOM,
/// and a place under a parent of a hundred thousand children is a scan of
/// them.
const MOST_PLACED: usize = 32;

/// The same box [`Scene::from_dom`] computes: every instance's own box as
/// the DOM lists it, suppressed or not, but not a failed union's recovered
/// pieces, which `from_dom` never saw either, it took its bounds before
/// `resolve_unions` appended them.
fn counts_towards_extent(part: &Part) -> bool {
    part.id.is_whole()
}

/// Whether `referent` hangs under the DOM's `Workspace` service, the only
/// subtree the scene draws from (see [`super::workspace_descendants`]).
/// Walks up the parent chain rather than down from `Workspace`, so it costs
/// the instance's depth instead of the size of the place.
pub(crate) fn in_workspace(dom: &WeakDom, database: &ReflectionDatabase, referent: Ref) -> bool {
    let mut current = referent;
    while let Some(parent) = dom.parent(current) {
        current = parent;
    }
    current != referent
        && dom
            .get(current)
            .is_some_and(|root| database.is_subclass_of(root.class(), WORKSPACE_CLASS))
}

#[cfg(test)]
#[path = "resync/tests.rs"]
mod tests;
