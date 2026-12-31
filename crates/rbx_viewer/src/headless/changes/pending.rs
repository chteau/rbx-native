//! What a batch of changes owes at its end, once every instance in it has
//! been seen: the lists that are cheaper to re-plan whole than to patch one
//! member of, each once per batch, however many members changed, and the
//! extent, the lighting and the local lights the same way.

use crate::hash::FastSet;
use rbx_assets::AssetRef;
use rbx_dom::Ref;

use super::Patcher;
use crate::changes::Rebuild;
use crate::lighting::{self, Lighting};
use crate::scene::{Bounds, EffectKind};

/// What a batch owes at its end, once every instance in it has been seen:
/// each list re-planned once however many of its members changed.
#[derive(Default)]
pub(super) struct Pending {
    /// Any part changed, so the extent may have.
    pub(super) parts: bool,
    pub(super) lighting: bool,
    pub(super) lights: bool,
    /// Only parts that already held lights (or their attachments) moved:
    /// the lights are read again off those parts alone.
    pub(super) lights_moved: bool,
    /// The parts a light was made, changed or dropped on: each is looked
    /// at alone for whether it holds lights now, see [`Pending::lit`].
    pub(super) lit: FastSet<Ref>,
    /// By `EffectKind`: see [`Pending::effect`].
    pub(super) effects: [bool; 5],
    /// The GUI trees (every `ScreenGui`, and every `BillboardGui`/
    /// `SurfaceGui` as an editor's canvas), and the canvases placed in the
    /// scene, two lists, re-planned apart, since a part that moved can
    /// only have carried a canvas.
    pub(super) screens: Screens,
    pub(super) spaces: Screens,
    /// Canvases whose part was written to, not the canvas: what they show
    /// is as it was, and most likely only where they hang changed (a game
    /// moving a part with a name tag every step). Hung again where they
    /// can be, which leaves what each canvas painted alone, see
    /// `Scene::rehang_gui_spaces`.
    pub(super) hung: FastSet<Ref>,
    /// The GUI trees among those whose own place in the tree may not be
    /// what it was: made, moved, or under something that moved. Re-planned
    /// like the rest, then put where tree order has them now.
    pub(super) placed: FastSet<Ref>,
    /// The GUI trees and canvases the scene lists as the batch began, read
    /// once, by the first GUI instance the batch finds gone.
    pub(super) listed: Option<FastSet<Ref>>,
    /// An `Attachment` moved, came or went. What hangs off one, a `Beam`
    /// or `Trail` end, a `Light`: is re-planned only if the scene has any
    /// of that kind at all (see [`Pending::attachment_due`]): attachments
    /// are everywhere in a real place (every weld, every constraint), and
    /// re-walking the whole DOM for a beam plan that is empty before and
    /// after is what made dragging any model cost a full-place walk per
    /// mouse move.
    pub(super) attachments: bool,
    /// Models with a rig joint written to: their rests are read again once
    /// each, however many of their joints a pose wrote.
    pub(super) rigs: FastSet<Ref>,
    /// What a game only moved inside a `ViewportFrame`, by frame: drawn
    /// where it stands now without planning the tree again, see
    /// `Scene::repose_viewport`.
    pub(super) reposed: Vec<(Ref, Ref)>,
    /// The `ViewportFrame`s with something else changed in them, which are
    /// read anew when their tree is planned again.
    pub(super) frames: FastSet<Ref>,
}

/// Which GUI trees a batch re-plans.
///
/// A change inside one tree, every step of an editor's drag, every name
/// tag a game hangs on what it spawns, re-plans that tree alone: the whole
/// list costs a walk of the entire DOM (twice: once for style links, once
/// for roots) and a plan of every tree in the place, which is what made a
/// drag cost the place rather than the edit, and a game that spawns things
/// every frame cost the place every frame.
#[derive(Default, Debug, PartialEq)]
pub(super) enum Screens {
    #[default]
    None,
    Roots(Vec<Ref>),
    All,
}

/// Past this many trees in one batch the whole list is re-planned in one
/// walk instead: each tree planned alone pays for finding its styles and
/// its place, which a walk of everything does once for all of them.
const MOST_ROOTS: usize = 256;

impl Screens {
    pub(super) fn root(&mut self, root: Ref) {
        match self {
            Screens::None => *self = Screens::Roots(vec![root]),
            Screens::Roots(roots) if roots.contains(&root) => {}
            Screens::Roots(roots) if roots.len() < MOST_ROOTS => roots.push(root),
            Screens::Roots(_) => *self = Screens::All,
            Screens::All => {}
        }
    }

    fn owed(&self) -> bool {
        !matches!(self, Screens::None)
    }
}

/// The most parts one batch looks at one by one for the lights they hold:
/// past it the workspace is walked once for them all, as a batch that
/// rewrote that many lights is about as much work either way.
const MOST_LIT: usize = 256;

impl Pending {
    /// A light on `holder` was made, changed or dropped, `holder` being the
    /// part it hangs on (or would, were it one): the lights are owed a read,
    /// of that part alone. The whole workspace used to be walked for it, so
    /// a game cloning a lamp, or a template with one in it kept in storage,
    /// read every part of the place on each step it did.
    pub(super) fn lit(&mut self, holder: Option<Ref>) {
        let Some(holder) = holder else {
            return;
        };
        if self.lights {
            return;
        }
        self.lit.insert(holder);
        if self.lit.len() > MOST_LIT {
            self.lit.clear();
            self.lights = true;
        }
    }

    pub(super) fn effect(&mut self, kind: EffectKind) {
        self.effects[Self::slot(kind)] = true;
    }

    pub(super) fn slot(kind: EffectKind) -> usize {
        kind.slot()
    }

    /// An `Attachment` moved, came or went: it can be the endpoint of any
    /// number of beams and trails, and the anchor of a light.
    pub(super) fn attachment(&mut self) {
        self.attachments = true;
    }

    /// Whether a plan that attachments feed (a beam, a trail, the local
    /// lights) is due: asked for outright, or an attachment moved while the
    /// scene actually holds some of that kind (`any_now`).
    pub(super) fn attachment_due(&self, asked: bool, any_now: bool) -> bool {
        asked || (self.attachments && any_now)
    }
}

impl Patcher<'_> {
    /// Which GUI trees a changed instance stales, from the container it
    /// sits in, `start` being the instance itself, or the parent it left
    /// once it is gone. A `ScreenGui` is an overlay, a `BillboardGui`/
    /// `SurfaceGui` a canvas (and a tree for an editor's canvas, planned
    /// with the screens, see `scene::gui::plan`), and a `Frame` whichever
    /// holds it. The outermost of each counts: one nested in another is
    /// part of that one's tree and no tree of its own, but for a canvas kept
    /// in a `ScreenGui`, which draws in the world either way.
    ///
    /// Only that tree is re-planned, whatever happened in it (see
    /// [`Screens`]). `written` is a property write on a live instance, which
    /// leaves the tree where it stands in the list; anything else on the
    /// container itself may have made, moved or hidden the tree, which is
    /// then found its place again. Outside every container nothing is
    /// drawn and nothing is owed: a template a game keeps in storage and
    /// writes to is no tree.
    pub(super) fn gui_changed(&mut self, start: Option<Ref>, written: bool) {
        let dom = self.dom;
        let mut outer = None;
        let mut canvas = None;
        let mut current = start;
        while let Some(referent) = current {
            let Some(instance) = dom.get(referent) else {
                break;
            };
            let chain = self.database.superclasses(instance.class());
            let is = |class: &str| chain.iter().any(|name| &**name == class);
            let space = is("BillboardGui") || is("SurfaceGui");
            if space {
                canvas = Some(referent);
            }
            if space || is("ScreenGui") {
                outer = Some(referent);
            }
            current = dom.parent(referent);
        }
        let Some(container) = outer else {
            return;
        };
        self.pending.screens.root(container);
        if let Some(canvas) = canvas {
            self.pending.spaces.root(canvas);
            if !self.waiting.is_empty() {
                self.waiting.note_canvas(canvas);
            }
        }
        if !written && (start == outer || start == canvas) {
            self.pending.placed.extend(start);
        }
    }

    /// A GUI instance left the DOM: when it was a tree itself it comes out
    /// of the lists, and otherwise the tree it was in is stale.
    ///
    /// A parent that is gone too answers for itself: it is in this batch
    /// as well, and either it was the tree, or the walk up from what is
    /// left of the tree finds the container.
    pub(super) fn gui_gone(&mut self, referent: Ref, parent: Option<Ref>) {
        let scene = self.loaded.scene();
        let listed = (self.pending.listed).get_or_insert_with(|| scene.gui_roots().collect());
        if listed.contains(&referent) {
            self.pending.screens.root(referent);
            self.pending.spaces.root(referent);
            self.pending.placed.insert(referent);
        } else if parent.is_none_or(|parent| self.dom.get(parent).is_some()) {
            self.gui_changed(parent, true);
        }
    }

    /// The styling family changed, or `StarterGui` was written to: every
    /// tree is planned through them (see `Role::Styling`).
    pub(super) fn gui_restyled(&mut self) {
        self.pending.screens = Screens::All;
        self.pending.spaces = Screens::All;
    }

    pub(in crate::headless) fn finish(&mut self) -> Result<Option<Bounds>, Rebuild> {
        let dom = self.dom;
        let database = self.database;
        let mut moved = None;
        for model in std::mem::take(&mut self.pending.rigs) {
            let scene = self.loaded.scene_mut();
            self.pending.parts |= scene.resync_joints(dom, database, model);
        }
        // A rig's model gained, lost or renamed a part in this batch: every
        // skinned mesh part there that the batch did not itself re-patch
        // binds again. A few rounds at most, a re-patch can only start
        // watching a model, which never owes a part already planned there
        // more than one more pass.
        for _ in 0..4 {
            let owed = self.loaded.scene().skin_rebinds();
            if owed.is_empty() {
                break;
            }
            for referent in owed {
                if dom.get(referent).is_some() {
                    self.sync_part(referent, false)?;
                }
                self.loaded.scene_mut().rebound_skin(referent);
            }
        }
        if self.pending.parts {
            // Once per batch, however many of a rig's parts moved in it.
            let posed = self.loaded.scene_mut().pose_skins();
            if !posed.is_empty() {
                let resolved = self.loaded.scene().resolved_file_meshes();
                self.offscreen.with_renderer(|renderer, device, queue| {
                    renderer.refresh_meshes(device, queue, resolved, &posed)
                });
            }
        }
        if self.pending.parts && self.loaded.scene_mut().refresh_bounds() {
            let bounds = *self.loaded.scene().bounds();
            self.offscreen
                .with_renderer(|renderer, _, _| renderer.set_bounds(bounds));
            moved = Some(bounds);
        }
        if self.pending.lighting {
            let lighting = Lighting::from_dom(dom, database, self.toggles.clock_time);
            self.loaded.set_lighting(lighting);
            self.offscreen
                .with_renderer(|renderer, _, _| renderer.set_lighting(lighting));
        }
        if self.toggles.lights && !self.pending.lights && !self.pending.lit.is_empty() {
            // Where one of them cannot be placed among the holders, the
            // walk that lists them all is what is left.
            let lit = std::mem::take(&mut self.pending.lit);
            match self.loaded.relight(dom, database, &lit) {
                true => self.pending.lights_moved = true,
                false => self.pending.lights = true,
            }
        }
        if self.pending.lights || self.pending.lights_moved {
            // The same list a full build collects, off the same centre,
            // which only matters past `MAX_LOCAL_LIGHTS`, where it decides
            // which lights are kept.
            let center = self.loaded.scene().bounds().center();
            let lights = if !self.toggles.lights {
                Vec::new()
            } else if self.pending.lights {
                let (lights, holders) = lighting::local_lights_and_holders(dom, database, center);
                self.loaded.set_light_holders(holders);
                lights
            } else {
                lighting::local_lights_on(dom, database, self.loaded.light_holders(), center)
            };
            if lights != self.loaded.lights() {
                self.offscreen.with_renderer(|renderer, device, queue| {
                    renderer.set_lights(device, queue, &lights)
                });
                self.loaded.set_lights(lights);
            }
        }
        for kind in [
            EffectKind::Particles,
            EffectKind::Beams,
            EffectKind::Trails,
            EffectKind::Highlights,
            EffectKind::Adornments,
        ] {
            let any_now = match kind {
                EffectKind::Particles => false,
                EffectKind::Beams => !self.loaded.scene().beams().is_empty(),
                EffectKind::Trails => !self.loaded.scene().trails().is_empty(),
                // A highlight names its target by referent, never through an
                // `Attachment`, so a moved attachment owes it nothing. An
                // adornment names its adornee the same way.
                EffectKind::Highlights | EffectKind::Adornments => false,
            };
            if !self
                .pending
                .attachment_due(self.pending.effects[Pending::slot(kind)], any_now)
            {
                continue;
            }
            self.loaded.scene_mut().replan_effect(dom, database, kind);
            let world = self.loaded.world();
            let (scene, images) = (world.scene, world.images);
            // Always serves the edit now: a texture this renderer has no
            // upload for draws that effect's own fallback until it lands
            // (see `Renderer::patch_effect`), never a rebuild.
            self.offscreen.with_renderer(|renderer, device, queue| {
                renderer.patch_effect(device, queue, kind, scene, images)
            });
            self.request_effect_textures(kind);
        }
        let mut reposed = std::mem::take(&mut self.pending.reposed);
        reposed.sort_by_key(|&(frame, _)| frame);
        let mut rejoin = false;
        for moved in reposed.chunk_by(|a, b| a.0 == b.0) {
            let frame = moved[0].0;
            match (self.loaded.scene_mut()).repose_viewport(dom, database, frame, moved) {
                Some(again) => rejoin |= again,
                None => {
                    self.pending.frames.insert(frame);
                    self.gui_changed(Some(frame), true);
                }
            }
        }
        if rejoin {
            self.loaded.resolve_gui_images(self.resident);
        }
        if !reposed.is_empty() {
            *self.gui_owed = true;
        }
        let screens = std::mem::take(&mut self.pending.screens);
        match &screens {
            Screens::None => {}
            Screens::All => self.loaded.scene_mut().replan_gui_screens(dom, database),
            Screens::Roots(roots) => {
                // Whole after all only where a tree's place in the list
                // could not be read off the DOM.
                if !self.loaded.scene_mut().replan_gui_roots(
                    dom,
                    database,
                    roots,
                    &self.pending.placed,
                    self.roles.any_styling(),
                    &self.pending.frames,
                ) {
                    self.loaded.scene_mut().replan_gui_screens(dom, database);
                }
            }
        }
        let hung = std::mem::take(&mut self.pending.hung);
        let mut rehung = false;
        if let Screens::None | Screens::Roots(_) = &self.pending.spaces {
            let spaces = &self.pending.spaces;
            let hung = (hung.into_iter()).filter(
                |canvas| !matches!(spaces, Screens::Roots(roots) if roots.contains(canvas)),
            );
            let scene = self.loaded.scene_mut();
            let (any, again) = scene.rehang_gui_spaces(dom, database, hung);
            rehung = any;
            for canvas in again {
                self.pending.spaces.root(canvas);
            }
        }
        let spaces = std::mem::take(&mut self.pending.spaces);
        let patched = match &spaces {
            Screens::None => Some(false),
            Screens::All => None,
            Screens::Roots(roots) => self.loaded.scene_mut().replan_gui_space_roots(
                dom,
                database,
                roots,
                &self.pending.placed,
                self.roles.any_styling(),
            ),
        };
        let spaces_changed = patched.unwrap_or_else(|| {
            self.loaded.scene_mut().replan_gui_spaces(dom, database);
            true
        });
        if screens.owed() || spaces_changed {
            // An `ImageLabel` the edit pointed at an image this session has
            // never seen, and a text object it gave a family this session has
            // never seen, both draw their fallback until the asset lands;
            // asking now is what makes it land.
            self.loaded.resolve_gui_images(self.resident);
            self.loaded.resolve_fonts(self.resident);
            *self.gui_owed = true;
        }
        // Nothing painted changed: the canvases already drawn only hang
        // somewhere else. A rebuild still owed draws them from the scene.
        if rehung && !*self.gui_owed {
            let spaces = self.loaded.scene().drawn_gui_spaces();
            *self.gui_owed = !self
                .offscreen
                .with_renderer(|renderer, _, _| renderer.rehang_gui_spaces(&spaces));
        }
        Ok(moved)
    }

    /// Asks the background loader for the textures `kind`'s freshly
    /// re-planned list names, whichever of them this session does not have
    /// the whole list rather than just the touched instance, since
    /// `replan_effect` rebuilds it whole.
    fn request_effect_textures(&mut self, kind: EffectKind) {
        let images: Vec<AssetRef> = {
            let scene = self.loaded.scene();
            let refs: Vec<AssetRef> = match kind {
                EffectKind::Particles => scene
                    .particle_emitters()
                    .iter()
                    .map(|emitter| emitter.texture.clone())
                    .collect(),
                EffectKind::Beams => scene
                    .beams()
                    .iter()
                    .map(|beam| beam.texture.clone())
                    .collect(),
                EffectKind::Trails => scene
                    .trails()
                    .iter()
                    .map(|trail| trail.texture.clone())
                    .collect(),
                // A highlight is drawn from the geometry it covers and two
                // flat colours; there is no image to fetch.
                EffectKind::Highlights => Vec::new(),
                EffectKind::Adornments => scene.adornment_images(),
            };
            let mut wanted = Vec::new();
            for reference in refs {
                if reference != AssetRef::Empty && !wanted.contains(&reference) {
                    wanted.push(reference);
                }
            }
            wanted
        };
        if !images.is_empty() {
            self.loaded.also_wants(&images);
            self.resident.images(&images);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_attachment_move_replans_only_what_the_scene_already_has() {
        let mut pending = Pending::default();
        pending.attachment();
        assert!(pending.attachment_due(false, true), "a beam exists to move");
        assert!(
            !pending.attachment_due(false, false),
            "no beam, nothing to re-plan"
        );
        assert!(
            pending.attachment_due(true, false),
            "asked for outright, planned regardless"
        );
        assert!(
            !Pending::default().attachment_due(false, true),
            "nothing moved at all"
        );
    }
}
