//! `Headless::apply_changes`: a change log applied to the picture one
//! instance at a time, the way Roblox's own engine applies a property write
//! no rebuild, no re-walk of the place, a cost that scales with the edit.
//!
//! Each instance the log names is looked up in the DOM as it stands *now*
//! and classified by [`Role`]; that decides which of the renderer's passes
//! has to be told. A part is re-derived and its records rewritten, moved,
//! added or dropped; a decal is re-projected onto its part; a light, an
//! effect or a GUI marks its whole (cheap, CPU-only) list for a re-plan at
//! the end of the batch, so a hundred lights moved in one script cost one
//! buffer write rather than a hundred. Only the few things named in
//! [`Rebuild`] end in a reload.

mod pending;
mod posed;

use rbx_assets::AssetRef;
use rbx_dom::{Change, Ref, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::join::{undress, Dressing, Painter};
use super::waiting::Waiting;
use super::Headless;
use crate::capture::Offscreen;
use crate::changes::{fold, holds_gui, Applied, Known, Rebuild, Role, Roles, Touched};
use crate::hash::{FastMap, FastSet};
use crate::load::{Loaded, Resident, Toggles};
use crate::scene::{descendants_of, Bounds, PartSync};
use crate::textures;
use pending::Pending;
use web_time::Instant;

/// How many patches may wait for a frame to carry them. The buffer each write
/// went through is only let go by a submission after it, and a game running
/// behind a hidden window is patched sixty times a second with no frame drawn.
const PATCHES_PER_SUBMIT: u32 = 30;

impl Headless {
    /// Brings the picture in line with `dom` for every instance `changes`
    /// names, and only those, patching each in place. A `Change` is read
    /// as a hint about *which* instance may differ, never as a record of a
    /// value: whether the referent is now a part to draw, a part to drop,
    /// or a decal to re-project is decided by looking it up in `dom`, so an
    /// undo can hand over the very log its mutation produced and the
    /// restored DOM is what gets drawn. A `Model` reparented reaches its
    /// whole subtree; a property write reaches the one instance and what
    /// hangs off it (a moved part carries its decals, lights, emitters and
    /// attachments along).
    ///
    /// [`Applied::Rebuilt`] means one of the changes was one of the few
    /// that only a full [`Headless::reload`] can draw, see [`Rebuild`] for
    /// the complete list, and that reload has already been done; nothing
    /// is left for the caller to do either way. A patch that got part-way
    /// before hitting such a change is simply overtaken by the rebuild.
    pub fn apply_changes(&mut self, dom: &WeakDom, changes: &[Change]) -> Result<Applied, String> {
        let touched = fold(changes);
        let ran = self.patcher(dom, None).run(&touched);
        self.patched(dom, ran)
    }

    /// Draws the screens of `player_gui` (see [`crate::set_player_gui`]),
    /// planning every GUI tree again and nothing else.
    pub fn set_player_gui(
        &mut self,
        dom: &WeakDom,
        player_gui: Option<Ref>,
    ) -> Result<Applied, String> {
        crate::scene::set_player_gui(player_gui);
        let mut patcher = self.patcher(dom, None);
        patcher.gui_restyled();
        let ran = patcher.finish();
        self.patched(dom, ran)
    }

    /// `until` is when new parts start to wait, never with `None`.
    pub(super) fn patcher<'a>(
        &'a mut self,
        dom: &'a WeakDom,
        until: Option<Instant>,
    ) -> Patcher<'a> {
        let known_layers = self
            .offscreen
            .with_renderer(|renderer, _, _| renderer.material_layers());
        Patcher {
            dom,
            database: &self.database,
            roles: &mut self.roles,
            loaded: &mut self.loaded,
            resident: &mut self.resident,
            landed: &mut self.landed,
            offscreen: &mut self.offscreen,
            toggles: self.toggles,
            known_layers,
            gui_owed: &mut self.gui_owed,
            dressing: &mut self.dressing,
            pending: Pending::default(),
            above: None,
            framed: None,
            walked: FastSet::default(),
            waiting: &mut self.waiting,
            until,
            putting: false,
            open: FastMap::default(),
        }
    }

    /// What a patch that ran (`ran`) leaves to do: the new extent taken
    /// up, or the reload it could not do without.
    pub(super) fn patched(
        &mut self,
        dom: &WeakDom,
        ran: Result<Option<Bounds>, Rebuild>,
    ) -> Result<Applied, String> {
        match ran {
            Ok(bounds) => {
                self.redress();
                self.unsent += 1;
                if self.unsent >= PATCHES_PER_SUBMIT {
                    self.unsent = 0;
                    self.offscreen.with_renderer(|_, _, queue| queue.submit([]));
                }
                if let Some(bounds) = bounds {
                    // The controller reads these every tick; unlike a reload,
                    // nothing about the camera is started over for them.
                    self.bounds = bounds;
                }
                // A pose moves the rig about the stage; the shadow follows.
                if self.view.isolated() {
                    self.offscreen.set_stage(self.loaded.scene().stage_bounds());
                }
                Ok(Applied::Patched)
            }
            Err(why) => {
                self.reload(dom)?;
                Ok(Applied::Rebuilt(why))
            }
        }
    }
}

/// Everything one batch of changes reaches, borrowed apart so the scene can
/// be read while the renderer is written.
pub(super) struct Patcher<'a> {
    dom: &'a WeakDom,
    database: &'a ReflectionDatabase,
    roles: &'a mut Roles,
    loaded: &'a mut Loaded,
    resident: &'a mut Resident,
    offscreen: &'a mut Offscreen,
    toggles: Toggles,
    /// Assets the next swap-in folds into the picture: where an edit names
    /// one the session already holds, it is filed here as if it had just
    /// landed, since no fetch will ever land it.
    landed: &'a mut Vec<AssetRef>,
    /// The material catalog's layer count as the renderer uploaded it, read
    /// once before the first part is touched: a part that lands on a layer
    /// past it needs maps only a reload uploads, and a refused part must
    /// not raise the bar for the next one.
    known_layers: usize,
    /// Set where the GUI passes are owed a rebuild, see `Headless::gui_owed`.
    gui_owed: &'a mut bool,
    /// Filled where clothing is owed a join, see `Headless::dressing`.
    dressing: &'a mut Dressing,
    pending: Pending,
    /// What `posed::Patcher::above` last answered, and for which parent.
    above: Option<(Option<Ref>, bool)>,
    /// What [`Patcher::frame_above`] last answered, and for which instance.
    framed: Option<(Ref, Option<Ref>)>,
    /// Everything the walk of a structural change has presented.
    walked: FastSet<Ref>,
    /// See `headless::waiting`.
    waiting: &'a mut Waiting,
    until: Option<Instant>,
    /// Whether a part that waited is being put in.
    putting: bool,
    /// What [`Patcher::is_map`] answered so far.
    open: FastMap<Ref, bool>,
}

impl Patcher<'_> {
    /// The new extent, if the parts touched moved it.
    pub(super) fn run(&mut self, touched: &[Touched]) -> Result<Option<Bounds>, Rebuild> {
        for entry in touched {
            self.touch(entry)?;
        }
        self.put_in(false)?;
        self.finish()
    }

    /// Puts in parts that wait for as long as there is time, one whether
    /// there is or not with `one`.
    pub(super) fn put_in(&mut self, mut one: bool) -> Result<(), Rebuild> {
        if self.waiting.is_settled() {
            return Ok(());
        }
        self.putting = true;
        while one || !self.is_late() {
            let Some(part) = self.waiting.next() else {
                break;
            };
            if self.dom.get(part).is_some() {
                one = false;
                self.touch(&Touched {
                    referent: part,
                    structural: true,
                    old_parent: None,
                    moved: false,
                    posed: false,
                })?;
            }
        }
        self.putting = false;
        if self.waiting.is_empty() {
            // These can hang off a part from anywhere in the tree, and one
            // whose part wasn't there yet was left out.
            self.pending.effect(crate::scene::EffectKind::Adornments);
            for canvas in self.waiting.settle() {
                if self.dom.get(canvas).is_some() {
                    self.pending.spaces.root(canvas);
                }
            }
        }
        Ok(())
    }

    fn is_late(&self) -> bool {
        self.until.is_some_and(|until| Instant::now() >= until)
    }

    /// Whether `referent` is, or is on, a part that waits: it is read when
    /// that is put in.
    fn waits(&self, referent: Ref) -> bool {
        if self.waiting.is_empty() {
            return false;
        }
        let mut at = Some(referent);
        while let Some(here) = at {
            if self.loaded.scene().stands(here) {
                return false;
            }
            if self.waiting.holds(here) {
                return true;
            }
            at = self.dom.parent(here);
        }
        false
    }

    /// Whether `referent`, come across in the walk of a structural change,
    /// is a new part there is no time for.
    fn has_to_wait(&mut self, referent: Ref) -> bool {
        if self.putting || !(self.waiting.holds(referent) || self.is_late()) {
            return false;
        }
        let dom = self.dom;
        let is_part = dom
            .get(referent)
            .is_some_and(|instance| Role::of(self.database, instance.class()) == Role::Part);
        let was_part = (self.roles.get(referent)).is_none_or(|known| known.role == Role::Part);
        is_part
            && was_part
            && !self.loaded.scene().stands(referent)
            && !emits(dom, referent)
            && dom
                .parent(referent)
                .is_some_and(|parent| self.is_map(parent))
    }

    /// Whether parts under `referent` are the map's: in the workspace, in no
    /// character and not carried by the camera.
    fn is_map(&mut self, referent: Ref) -> bool {
        let dom = self.dom;
        let mut path = Vec::new();
        let mut at = Some(referent);
        let is_map = loop {
            let Some((here, instance)) = at.and_then(|at| Some((at, dom.get(at)?))) else {
                break false;
            };
            if let Some(&known) = self.open.get(&here) {
                break known;
            }
            path.push(here);
            match instance.class() {
                "Workspace" => break true,
                "Camera" => break false,
                _ => {}
            }
            let humanoid = |&child: &Ref| dom.get(child).is_some_and(|c| c.class() == "Humanoid");
            if instance.children().iter().any(humanoid) {
                break false;
            }
            at = dom.parent(here);
        };
        self.open
            .extend(path.into_iter().map(|here| (here, is_map)));
        is_map
    }

    fn touch(&mut self, touched: &Touched) -> Result<(), Rebuild> {
        let dom = self.dom;
        let referent = touched.referent;
        if dom.get(referent).is_none() {
            self.waiting.take_out(referent);
        } else if !self.putting && touched.old_parent.is_none() && self.waits(referent) {
            return Ok(());
        }
        // A `ViewportFrame` draws what sits under it out of its GUI tree's
        // plan, so a change anywhere inside one, its `Camera`, a part, a
        // model dropped in or taken out, is a change to that tree,
        // whatever the instance's own role says.
        let parents = [
            dom.get(referent).and_then(|_| dom.parent(referent)),
            touched.old_parent,
            self.roles.get(referent).and_then(|known| known.parent),
        ];
        if let Some(frame) = parents
            .into_iter()
            .flatten()
            .find_map(|parent| self.frame_above(parent))
        {
            // A game animating what a frame shows only moves its parts and
            // writes its joints and humanoids: the parts are put where they
            // stand, the rest draws nothing, the way it doesn't in the
            // workspace either. Nothing in a frame is in the workspace.
            match dom.get(referent).filter(|_| !touched.structural) {
                Some(instance) => match Role::of(self.database, instance.class()) {
                    Role::Part if touched.moved => {
                        self.pending.reposed.push((frame, referent));
                        return Ok(());
                    }
                    Role::Inert if instance.class() == "Camera" => {
                        self.pending.reposed.push((frame, referent));
                        return Ok(());
                    }
                    Role::Inert if instance.class() != "FaceControls" => return Ok(()),
                    _ => {
                        self.pending.frames.insert(frame);
                        self.gui_changed(Some(frame), true);
                    }
                },
                None => {
                    self.pending.frames.insert(frame);
                    self.gui_changed(Some(frame), !touched.structural);
                }
            }
        }
        if dom.get(referent).is_none() {
            return self.forget(referent);
        }
        if touched.posed
            && self
                .roles
                .get(referent)
                .is_some_and(|k| k.role == Role::Inert)
        {
            return Ok(());
        }
        if touched.moved && self.still_a_part(referent) {
            return self.move_part(referent);
        }
        if !touched.structural {
            return self.present(referent, true);
        }
        // A model put in names everything in it, so what is deep in one is
        // come across once for each of its levels. Walked before its own
        // turn, it was walked from something it sits under: all of it is in
        // place, read off this very DOM.
        let again = touched.old_parent.is_none() && self.walked.contains(&referent);
        if let Some(old) = touched.old_parent {
            self.left(old, referent)?;
        }
        // Pre-order, so a part is in place before the decals, lights and
        // emitters under it read where it stands. Each descendant answers
        // for itself here, which is why `present` is not asked to look at
        // children again.
        let subtree: Vec<Ref> = descendants_of(dom, referent).collect();
        // The parts among them that wait, with all that is on them.
        let mut later: FastSet<Ref> = FastSet::default();
        for instance in subtree {
            if again && self.stands(instance) {
                continue;
            }
            let on_one = !later.is_empty()
                && (dom.parent(instance)).is_some_and(|parent| later.contains(&parent));
            if on_one {
                later.insert(instance);
                continue;
            }
            if self.has_to_wait(instance) {
                self.waiting.add(instance);
                later.insert(instance);
                continue;
            }
            self.waiting.take_out(instance);
            self.present(instance, false)?;
            self.walked.insert(instance);
        }
        Ok(())
    }

    /// Whether an instance already presented would come out the same again:
    /// a part that draws by itself, or what is painted on one or shapes it.
    /// The rest is cheap, or may read what came after it (a joint finds its
    /// rig once the skinned parts are in).
    fn stands(&self, referent: Ref) -> bool {
        let role = |referent: Ref| self.roles.get(referent).map(|known| known.role);
        let part = match role(referent) {
            Some(Role::Part) => Some(referent),
            Some(Role::Face | Role::MeshChild | Role::Appearance) => self.dom.parent(referent),
            _ => None,
        };
        part.is_some_and(|part| {
            role(part) == Some(Role::Part) && self.loaded.scene().stands_alone(part)
        })
    }

    /// The `ViewportFrame` that `referent` is or sits under. The parts of a
    /// model come one after the other and ask about the same parent, so the
    /// last answer is kept: nothing moves in the tree during a batch.
    fn frame_above(&mut self, referent: Ref) -> Option<Ref> {
        if let Some((held, frame)) = self.framed {
            if held == referent {
                return frame;
            }
        }
        let frame = viewport_frame(self.dom, referent);
        self.framed = Some((referent, frame));
        frame
    }

    /// The part a `SpecialMesh` or `SurfaceAppearance` was just taken away
    /// from draws differently without it, as its own box again, or bare,
    /// and nothing in the DOM as it stands still leads from the child to it.
    /// The same goes for the container a GUI element left: a GUI tree is
    /// planned from its `ScreenGui`/`BillboardGui`/`SurfaceGui` down, so the
    /// container the element now sits in is not the only one whose plan is
    /// stale, left alone, the old one keeps drawing the element too, and
    /// a `Frame` dragged from an overlay onto a part shows up in both.
    fn left(&mut self, old_parent: Ref, moved: Ref) -> Result<(), Rebuild> {
        let dom = self.dom;
        let role = dom
            .get(moved)
            .map(|instance| Role::of(self.database, instance.class()));
        match role {
            Some(Role::MeshChild | Role::Appearance) => self.sync_parent_part(old_parent),
            Some(Role::Clothing) => self.sync_wearers(old_parent),
            // The face itself is taken off the GPU by `present` below, which
            // finds it under something that is not a part any more; the plan
            // the old part left behind still names it.
            Some(Role::Face) => {
                self.loaded.replan_faces(dom, self.database, old_parent);
                Ok(())
            }
            Some(Role::Gui) => {
                self.gui_changed(Some(old_parent), true);
                Ok(())
            }
            Some(Role::Styling) => {
                self.gui_restyled();
                Ok(())
            }
            Some(Role::Inert) if dom.get(moved).is_some_and(|i| i.class() == "FaceControls") => {
                self.resync_face(old_parent);
                Ok(())
            }
            // A `Folder` (or any other plain container) draws nothing itself,
            // yet a GUI tree may hang off one, and the whole subtree moves
            // with it, so the container it left is stale for the same
            // reason a `Frame`'s would be.
            Some(_) if holds_gui(dom, self.database, moved) => {
                self.gui_changed(Some(old_parent), true);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// An instance the DOM has: (re)built into whichever pass its role says.
    /// `with_children` re-reads what hangs off a part, a property write on
    /// the part alone moved them; a structural walk visits them itself.
    fn present(&mut self, referent: Ref, with_children: bool) -> Result<(), Rebuild> {
        let dom = self.dom;
        let Some(instance) = dom.get(referent) else {
            return Ok(());
        };
        let role = Role::of(self.database, instance.class());
        // Only a class change moves a live instance between passes, and the
        // pass it leaves still draws it until told otherwise: a part turned
        // into a `Folder` would stay on screen, a light turned into a value
        // object would keep lighting.
        let known = self.roles.get(referent);
        if let Some(was) = known.filter(|known| known.role != role) {
            // Still in the DOM, so not skipped the way one gone is.
            if let Role::Effect(kind) = was.role {
                self.loaded.scene_mut().effects_reshaped(kind);
            }
            self.forget(referent)?;
        }
        // New to its role, or somewhere else in the tree than it was.
        let reshaped = !with_children || known.is_none_or(|known| known.role != role);
        self.roles.insert(
            referent,
            Known {
                role,
                parent: dom.parent(referent),
            },
        );
        match role {
            Role::Part => {
                // A limb new to a model that already wears something: the
                // garments were joined to the limbs it had then, and the
                // template may have landed while nothing was drawn with it,
                // so nothing else would ever dress this one.
                let dressed = dom.parent(referent).filter(|&model| {
                    reshaped && crate::textures::clothing::Wardrobe::of(dom, model).is_some()
                });
                if let Some(model) = dressed {
                    self.dressing.models.insert(model);
                    self.dressing.limbs.insert(referent);
                }
                self.sync_part(referent, with_children)
            }
            Role::Face => self.sync_face(referent),
            Role::Light => {
                let holder = self.light_holder(dom.parent(referent));
                self.pending.lit(holder);
                Ok(())
            }
            Role::Lighting => {
                self.pending.lighting = true;
                Ok(())
            }
            Role::Sky => Err(Rebuild::Sky),
            Role::Effect(kind) => {
                if reshaped {
                    self.loaded.scene_mut().effects_reshaped(kind);
                }
                self.pending.effect(kind);
                Ok(())
            }
            Role::Attachment => {
                self.pending.attachment();
                if let Some(part) = dom.parent(referent) {
                    self.attachment_moved(referent, part);
                }
                Ok(())
            }
            Role::MeshChild | Role::Appearance => match dom.parent(referent) {
                Some(parent) => self.sync_parent_part(parent),
                None => Ok(()),
            },
            Role::Clothing => match dom.parent(referent) {
                Some(model) => self.sync_wearers(model),
                None => Ok(()),
            },
            // A write to the instance itself is `with_children`'s call;
            // the walk of a structural change's subtree is not.
            Role::Gui => {
                self.gui_changed(Some(referent), with_children);
                Ok(())
            }
            Role::Styling => {
                self.gui_restyled();
                Ok(())
            }
            Role::Material => Err(Rebuild::Materials),
            Role::Terrain => self.sync_terrain(),
            // `Workspace.GlobalWind` sways the terrain's grass. Re-reading
            // the terrain with its voxels unchanged costs one byte compare.
            Role::Inert if instance.class() == "Workspace" => self.sync_terrain(),
            // Not drawn itself, but `ShowDevelopmentGui` hides every screen
            // and canvas beneath it (see `scene::gui::plan::starter`).
            Role::Inert if with_children && instance.class() == "StarterGui" => {
                self.gui_restyled();
                Ok(())
            }
            // A rig joint whose `C0`/`C1` moved moves the rest its skinned
            // meshes bind against.
            Role::Inert => {
                let scene = self.loaded.scene();
                if let Some(model) = scene.rig_of(self.dom, self.database, referent) {
                    self.pending.rigs.insert(model);
                }
                if instance.class() == "FaceControls" {
                    if let Some(part) = dom.parent(referent) {
                        self.resync_face(part);
                    }
                }
                Ok(())
            }
        }
    }

    /// Re-reads the terrain and re-meshes the chunks whose voxels changed.
    fn sync_terrain(&mut self) -> Result<(), Rebuild> {
        let scene = self.loaded.scene_mut();
        let keys = scene.resync_terrain(self.dom, self.database);
        self.hold_materials();
        let scene = self.loaded.scene();
        let (terrain, catalog) = (scene.terrain(), scene.materials());
        self.offscreen.with_renderer(|renderer, device, queue| {
            renderer.sync_terrain(device, queue, (terrain, catalog), &keys)
        });
        if !keys.is_empty() {
            self.pending.parts = true;
        }
        Ok(())
    }

    /// An instance the DOM no longer has: taken out of the pass its
    /// remembered role put it in.
    fn forget(&mut self, referent: Ref) -> Result<(), Rebuild> {
        self.loaded.unwear(referent);
        let Some(known) = self.roles.remove(referent) else {
            return Ok(());
        };
        match known.role {
            Role::Part => {
                if !self.loaded.drop_faces(referent).is_empty() {
                    undress(self.offscreen, referent);
                }
                self.dressing.limbs.remove(&referent);
                let dropped = self.loaded.scene_mut().remove_part(referent);
                self.render_part(referent, &PartSync::gone(dropped));
                self.pending.parts = true;
                Ok(())
            }
            Role::Face => {
                self.offscreen
                    .with_renderer(|renderer, _, _| renderer.remove_face((referent, 0)));
                if let Some(parent) = known.parent {
                    self.loaded.replan_faces(self.dom, self.database, parent);
                }
                Ok(())
            }
            Role::Light => {
                let holder = self.light_holder(known.parent);
                self.pending.lit(holder);
                Ok(())
            }
            Role::Lighting => {
                self.pending.lighting = true;
                Ok(())
            }
            Role::Sky => Err(Rebuild::Sky),
            Role::Effect(kind) => {
                self.pending.effect(kind);
                Ok(())
            }
            Role::Attachment => {
                self.pending.attachment();
                Ok(())
            }
            Role::MeshChild | Role::Appearance => match known.parent {
                Some(parent) => self.sync_parent_part(parent),
                None => Ok(()),
            },
            Role::Clothing => match known.parent {
                Some(model) => self.sync_wearers(model),
                None => Ok(()),
            },
            Role::Gui => {
                self.gui_gone(referent, known.parent);
                Ok(())
            }
            Role::Styling => {
                self.gui_restyled();
                Ok(())
            }
            Role::Material => Err(Rebuild::Materials),
            Role::Terrain => self.sync_terrain(),
            Role::Inert => {
                if let Some(part) = known.parent {
                    self.resync_face(part);
                }
                Ok(())
            }
        }
    }

    /// A `FaceControls` under `part` was written, added or taken away.
    fn resync_face(&mut self, part: Ref) {
        if self.loaded.scene_mut().resync_face(self.dom, part) {
            self.pending.parts = true;
        }
    }

    /// Gives the renderer the layers of materials the place had not used
    /// before.
    fn hold_materials(&mut self) {
        let catalog = self.loaded.scene().materials();
        if catalog.layers() > self.known_layers {
            self.known_layers = self.offscreen.with_renderer(|renderer, device, queue| {
                renderer.hold_materials(device, queue, catalog);
                renderer.material_layers()
            });
        }
    }

    /// Re-derives one part and rewrites its records; with `with_children`,
    /// re-reads everything drawn on, at or from it as well.
    fn sync_part(&mut self, referent: Ref, with_children: bool) -> Result<(), Rebuild> {
        let sync = match self.resync_part(referent) {
            // A material the place had not used yet: the arrays take one
            // more layer, rather than the whole scene being rebuilt for it.
            Err(Rebuild::Asset) if self.loaded.scene().materials().layers() > self.known_layers => {
                self.hold_materials();
                self.resync_part(referent)?
            }
            sync => sync?,
        };
        if !self.render_part(referent, &sync) {
            return Err(Rebuild::Asset);
        }
        // Whatever this referent now needs, whether it patched onto a
        // resolved mesh/union or fell back to its box because one is not
        // resident yet, is asked for here: a `resync_part` box-fallback
        // draws right away, but only this keeps it from staying a box
        // forever.
        self.request_assets_of(referent);
        self.placed(referent, with_children)
    }

    /// Whether `referent` was a part last time and still hangs where it
    /// did: only then is a move nothing but a move.
    fn still_a_part(&self, referent: Ref) -> bool {
        self.roles.get(referent).is_some_and(|known| {
            known.role == Role::Part && known.parent == self.dom.parent(referent)
        })
    }

    /// A part the batch only moved: put where it stands now, with what
    /// hangs off it, and no more. Anything but a plain box takes the full
    /// [`Patcher::present`].
    fn move_part(&mut self, referent: Ref) -> Result<(), Rebuild> {
        let moved = self
            .loaded
            .scene_mut()
            .move_part(self.dom, self.database, referent);
        let Some(sync) = moved else {
            return self.present(referent, true);
        };
        if !self.render_part(referent, &sync) {
            return Err(Rebuild::Asset);
        }
        self.placed(referent, true)
    }

    /// What follows a part to where it stands now.
    fn placed(&mut self, referent: Ref, with_children: bool) -> Result<(), Rebuild> {
        // Keeps the decor plan's idea of where this part's own `Decal`s
        // project in step with where it actually stands now, the way
        // `render_part` just kept the GPU in step, without it, a decal
        // image landing later would re-assemble at the placement this
        // part had when the file was read.
        self.loaded.replan_faces(self.dom, self.database, referent);
        self.follow(referent, with_children, None)
    }

    /// What follows a part to where it stands now, its own faces' plan
    /// aside. `faces` are its faces as they now project, where the caller
    /// already has them.
    fn follow(
        &mut self,
        referent: Ref,
        with_children: bool,
        faces: Option<MovedFaces>,
    ) -> Result<(), Rebuild> {
        self.pending.parts = true;
        // A canvas adorned to this part hangs off it from anywhere in the
        // tree, so the children below are not the only thing that moved.
        let scene = self.loaded.scene();
        if faces.is_some() {
            // Those hung off what the part is in, `Patcher::above` saw to.
            (self.pending.hung).extend(scene.hanging_off(referent));
        } else {
            for canvas in scene.adorning(self.dom, referent) {
                if with_children {
                    self.pending.hung.insert(canvas);
                } else {
                    self.pending.spaces.root(canvas);
                }
            }
        }
        // A 3D adornment is placed against the part it adorns in the same
        // way, and its geometry is worked out once at plan time rather than
        // instanced per part, so a part that moves under one re-plans them.
        if self.loaded.scene().adornments_cover(referent) {
            self.pending.effect(crate::scene::EffectKind::Adornments);
        }
        if with_children {
            self.sync_children(referent, faces)?;
        }
        Ok(())
    }

    /// `sync_part` for the parent a mesh child or appearance hangs off, if
    /// that parent is a part at all: the shape or the skin it draws with is
    /// read off its children.
    fn sync_parent_part(&mut self, parent: Ref) -> Result<(), Rebuild> {
        let dom = self.dom;
        let is_part = dom
            .get(parent)
            .is_some_and(|instance| Role::of(self.database, instance.class()) == Role::Part);
        if is_part {
            self.sync_part(parent, true)?;
        }
        Ok(())
    }

    /// Re-reads every part under `model`, the character a garment was worn
    /// on or taken off: each limb's own faces (R6) and composite (R15) come
    /// from the garments around it, so none of them is its own to patch.
    /// Their paint is joined and uploaded once, at the batch's end.
    fn sync_wearers(&mut self, model: Ref) -> Result<(), Rebuild> {
        let dom = self.dom;
        let wardrobe = crate::textures::clothing::Wardrobe::of(dom, model);
        if !self.loaded.rewear(model, wardrobe.clone()) {
            return Ok(());
        }
        let wearers: Vec<Ref> = descendants_of(dom, model)
            .filter(|&part| {
                dom.get(part)
                    .is_some_and(|part| Role::of(self.database, part.class()) == Role::Part)
            })
            .collect();
        for &part in &wearers {
            self.sync_part(part, false)?;
        }
        // The garments' images belong to no part's own plan, so no part's
        // sync asks for them.
        if let Some(wardrobe) = wardrobe {
            let images: Vec<_> = [wardrobe.pants, wardrobe.shirt, wardrobe.graphic]
                .into_iter()
                .flatten()
                .map(|layer| layer.image)
                .collect();
            self.loaded.also_wants(&images);
            self.resident.images(&images);
        }
        // By now their old cuts are out of the plan the join paints from.
        self.dressing.models.insert(model);
        self.dressing.limbs.extend(wearers);
        Ok(())
    }

    /// An attachment on `part` moved or changed: the lights on it move
    /// too, read off the parts that hold lights when `part` is one.
    fn attachment_moved(&mut self, attachment: Ref, part: Ref) {
        let dom = self.dom;
        let lit = dom.get(attachment).is_some_and(|a| {
            a.children().iter().any(|&c| {
                dom.get(c)
                    .is_some_and(|l| self.database.is_subclass_of(l.class(), "Light"))
            })
        });
        if lit {
            if self.loaded.holds_lights(part) {
                self.pending.lights_moved = true;
            } else {
                self.pending.lit(Some(part));
            }
        }
    }

    /// The part a light under `parent` hangs on: `parent` itself, or the
    /// part an `Attachment` is on when the light is on one. Read off the
    /// roles where the DOM no longer has the attachment's place.
    fn light_holder(&self, parent: Option<Ref>) -> Option<Ref> {
        let parent = parent?;
        match self.roles.get(parent) {
            Some(known) if known.role == Role::Attachment => {
                self.dom.parent(parent).or(known.parent)
            }
            _ => Some(parent),
        }
    }

    fn sync_children(&mut self, referent: Ref, faces: Option<MovedFaces>) -> Result<(), Rebuild> {
        let dom = self.dom;
        let Some(instance) = dom.get(referent) else {
            return Ok(());
        };
        // Clothing cut onto a limb hangs off no child of it.
        let moved = faces.is_some();
        if self.toggles.textures {
            match &faces {
                Some(moved) => {
                    for (reference, face) in &moved.cuts {
                        self.painter().repaint(reference, face);
                    }
                }
                None => {
                    for (reference, face) in self.loaded.cuts_on(referent) {
                        self.painter().paint(&reference, &face);
                    }
                }
            }
        }
        let mut faces = faces.map(|moved| moved.own);
        // `sync_part` has just replanned this part's faces, so its decals
        // only need projecting again, from one reading of the lot.
        for &child in instance.children() {
            // What it was when the picture last had it, which its class
            // settles for good: next to every child of a moving part is a
            // joint or an attachment, told apart by one look.
            let role = match self.roles.get(child) {
                Some(known) => known.role,
                None => match dom.get(child) {
                    Some(instance) => Role::of(self.database, instance.class()),
                    None => continue,
                },
            };
            match role {
                Role::Face => {
                    let faces = faces.get_or_insert_with(|| match self.toggles.textures {
                        true => self.faces_of(referent),
                        false => Vec::new(),
                    });
                    self.project_face(child, faces, moved)?
                }
                // A part that held lights moved: they're read off the parts
                // that hold lights alone, not the whole workspace.
                Role::Light if self.loaded.holds_lights(referent) => {
                    self.pending.lights_moved = true
                }
                Role::Light => self.pending.lit(Some(referent)),
                Role::Effect(kind) => self.pending.effect(kind),
                Role::Attachment => {
                    self.pending.attachment();
                    self.attachment_moved(child, referent);
                }
                Role::Gui => {
                    self.pending.hung.insert(child);
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Asks the background loader for whatever `referent` now needs that
    /// this session does not have, see `Scene::wanted_assets_of`. Cheap to
    /// call whether or not anything is actually missing: `Resident`/
    /// `Loaded` skip a reference already resident or already asked for.
    fn request_assets_of(&mut self, referent: Ref) {
        let wanted = self
            .loaded
            .scene_mut()
            .wanted_assets_of(self.dom, self.database, referent);
        // What the session already holds comes back at once and is never
        // fetched, so nothing would ever land it: a part streamed out and
        // back in (Local Run's StreamingEnabled) after a swap-in had
        // dropped its mesh from the resolved set stayed a box for good.
        // Filed as landed, the next swap-in resolves it like a download.
        let resolved = self.loaded.scene().resolved_file_meshes();
        let (meshes, _) = self.resident.meshes(&wanted.meshes);
        let (images, _) = self.resident.images(&wanted.images);
        self.landed.extend(
            meshes
                .into_keys()
                .filter(|mesh| !resolved.meshes.contains_key(mesh))
                .chain(
                    images
                        .into_keys()
                        .filter(|image| !resolved.images.contains_key(image)),
                ),
        );
        self.resident.material_maps(&wanted.maps);
        self.resident.bytes(&wanted.unions);
        for references in [wanted.meshes, wanted.unions, wanted.images, wanted.maps] {
            self.loaded.also_wants(&references);
        }
    }

    fn render_part(&mut self, referent: Ref, sync: &PartSync) -> bool {
        let resolved = self.loaded.scene().resolved_file_meshes();
        self.offscreen.with_renderer(|renderer, device, queue| {
            renderer.sync_part(device, queue, resolved, referent, sync)
        })
    }

    fn resync_part(&mut self, referent: Ref) -> Result<PartSync, Rebuild> {
        self.loaded.scene_mut().resync_part(
            self.dom,
            self.database,
            referent,
            self.known_layers,
            &mut self.resident.unions,
        )
    }

    /// Re-projects one `Decal`/`Texture` onto its part as the scene now
    /// draws it, or takes the projection out: the part is gone, draws
    /// through a mesh, is not one the decal could be pinned to, or textures
    /// are off for this load. An image that was asked for and failed, or
    /// has not been asked for at all yet, is left unpainted, exactly as a
    /// full build leaves an image it does not have, never a rebuild, and
    /// an image nobody has asked for is asked for now, the same as
    /// `sync_part`'s own fallback does for a mesh.
    fn sync_face(&mut self, referent: Ref) -> Result<(), Rebuild> {
        let dom = self.dom;
        let painted = self
            .toggles
            .textures
            .then(|| dom.parent(referent))
            .flatten();
        // Before the projection below and whatever it finds: the plan is
        // what a later asset landing re-assembles every decal from, so it
        // has to be re-read from the DOM even when this face itself ends up
        // unpainted, see `Loaded::replan_faces`.
        if let Some(parent) = painted {
            self.loaded.replan_faces(dom, self.database, parent);
        }
        let faces = painted.map_or_else(Vec::new, |parent| self.faces_of(parent));
        self.project_face(referent, &faces, false)
    }

    /// Every face `part` projects, where the scene now draws it: what
    /// [`Patcher::project_face`] picks each of its decals out of, worked
    /// out once for a part whose decals all moved with it.
    fn faces_of(&self, part: Ref) -> Vec<(AssetRef, textures::FaceInstance)> {
        let scene = self.loaded.scene();
        let standing = match scene.placement_of(part) {
            Some(placement) => Some((placement, None)),
            None => scene.decal_mesh(part).map(|(p, mesh)| (p, Some(mesh))),
        };
        let Some((placement, mesh)) = standing else {
            return Vec::new();
        };
        textures::faces(self.dom, self.database, part, &placement)
            .into_iter()
            .map(|(reference, face)| (reference, textures::FaceInstance { mesh, ..face }))
            .collect()
    }

    fn painter(&mut self) -> Painter<'_> {
        Painter {
            loaded: self.loaded,
            resident: self.resident,
            offscreen: self.offscreen,
        }
    }

    /// Puts `referent`'s entry of `faces` on the GPU, or takes its
    /// projection out when it has none. `moved` where going along with the
    /// part is all it did.
    fn project_face(
        &mut self,
        referent: Ref,
        faces: &[(AssetRef, textures::FaceInstance)],
        moved: bool,
    ) -> Result<(), Rebuild> {
        let face = (faces.iter()).find(|(_, face)| face.id() == (referent, 0));
        let Some((reference, face)) = face else {
            self.offscreen
                .with_renderer(|renderer, _, _| renderer.remove_face((referent, 0)));
            return Ok(());
        };
        match moved {
            true => self.painter().repaint(reference, face),
            false => self.painter().paint(reference, face),
        }
        Ok(())
    }
}

/// The faces of a part that only moved, as they project now.
struct MovedFaces {
    /// Its own decals, on the mesh it is drawn as, if it is.
    own: Vec<(AssetRef, textures::FaceInstance)>,
    /// The clothing cut onto it.
    cuts: Vec<(AssetRef, textures::FaceInstance)>,
}

/// Whether particles come off `part`. A game puts such a part in and has it
/// emit in the same breath, and what isn't there yet emits nothing.
fn emits(dom: &WeakDom, part: Ref) -> bool {
    let children = |of: Ref| dom.get(of).into_iter().flat_map(|of| of.children());
    let is = |child: Ref, class: &str| dom.get(child).is_some_and(|c| c.class() == class);
    children(part).any(|&child| {
        is(child, "ParticleEmitter")
            || is(child, "Attachment") && children(child).any(|&on| is(on, "ParticleEmitter"))
    })
}

/// The `ViewportFrame` that `referent` is or sits somewhere under. By name, as
/// `posed::framed` has it.
fn viewport_frame(dom: &WeakDom, referent: Ref) -> Option<Ref> {
    let mut current = Some(referent);
    while let Some(at) = current {
        if dom.get(at)?.class() == "ViewportFrame" {
            return Some(at);
        }
        current = dom.parent(at);
    }
    None
}
