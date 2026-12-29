//! Folding what landed, and what characters put on, into the picture for
//! the parts it reaches alone.
//!
//! The whole place is resolved and uploaded again (see `headless::assets`)
//! only for what is shared by everything drawn, a sky or a union, or for a
//! landing so wide that part by part would cost more. A game on screen has
//! no time for that second one: there, a wide landing is joined a few parts
//! at a time.

use crate::hash::FastSet;
use rbx_assets::AssetRef;
use rbx_dom::Ref;
use std::collections::HashSet;
use std::time::{Duration, Instant};

use super::Headless;
use crate::capture::Offscreen;
use crate::load::{Loaded, Resident};
use crate::textures::{FaceInstance, CUTS};

/// Characters whose clothing is owed a join: a limb new to a dressed
/// model, or a garment worn, edited or taken off.
#[derive(Default)]
pub(super) struct Dressing {
    pub(super) models: FastSet<Ref>,
    /// Their limbs, whose own faces classic clothing is cut onto.
    pub(super) limbs: FastSet<Ref>,
}

impl Dressing {
    pub(super) fn is_empty(&self) -> bool {
        self.models.is_empty()
    }
}

/// Past this many mesh parts, and half of all there are, one join of
/// everything is the cheaper one: a place's own load, mostly.
const MOST_PARTS: usize = 256;

/// How many of the mesh parts a landing reaches are joined at once while a
/// game is on screen; the rest follow on the next ticks.
pub(super) const MOST_JOINED: usize = 128;

/// How long each tick may spend on parts whose material landed, there.
const REDRAWING: Duration = Duration::from_millis(3);

/// The picture is swept of what characters that left wore once it holds
/// this many meshes more than half again what the last whole swap-in left.
const MESH_SLACK: usize = 128;

impl Headless {
    /// Folds in `landed` and the clothing owed. `false` where only a whole
    /// swap-in will do, with everything still owed.
    pub(super) fn join(&mut self, landed: &[AssetRef]) -> bool {
        let landed: HashSet<&AssetRef> = landed.iter().collect();
        if self.loaded.is_shared(&landed) {
            return false;
        }
        let scene = self.loaded.scene();
        let made_of = scene.made_of(&landed);
        let most = if self.playing {
            MOST_JOINED
        } else {
            usize::MAX
        };
        let reached = scene.reached(&landed, &self.dressing.models, most);
        let wide = |parts: usize, all: usize| parts > MOST_PARTS.max(all / 2);
        if !self.playing
            && (wide(reached.parts.len(), scene.mesh_parts())
                || made_of.is_some_and(|parts| wide(parts, scene.parts().len())))
        {
            return false;
        }
        if made_of.is_some() && !self.join_materials() {
            return false;
        }

        if !reached.parts.is_empty() || self.loaded.scene().owes_join() {
            let (meshes, images) = self.loaded.fetch_joined(&mut self.resident, &reached);
            let joined = self.loaded.scene_mut().join(&reached, meshes, images);
            let resolved = self.loaded.scene().resolved_file_meshes();
            let drawn = self.offscreen.with_renderer(|renderer, device, queue| {
                renderer.join(device, queue, resolved, &joined)
            });
            if !drawn {
                return false;
            }
        }

        let dressing = std::mem::take(&mut self.dressing);
        let parts: FastSet<Ref> = reached.parts.union(&dressing.limbs).copied().collect();
        for &limb in &dressing.limbs {
            undress(&mut self.offscreen, limb);
        }
        let mut painter = Painter {
            loaded: &mut self.loaded,
            resident: &mut self.resident,
            offscreen: &mut self.offscreen,
        };
        painter.paint_among(&parts, &landed);

        if self.loaded.gui_shows(&landed) {
            self.loaded.resolve_gui_images(&mut self.resident);
            self.loaded.resolve_fonts(&mut self.resident);
            self.gui_owed = true;
        }
        if self.loaded.effects_show(&landed) {
            self.loaded.resolve_effect_images(&mut self.resident);
            let world = self.loaded.world();
            self.offscreen.with_renderer(|renderer, device, queue| {
                renderer.refresh_effects(device, queue, world)
            });
        }
        self.sweep();
        true
    }

    /// Draws the materials whose maps landed as themselves, on the parts
    /// made of them: all of them now, or, while a game is on screen, as many
    /// as there is time for. `false` where only a whole swap-in will do.
    fn join_materials(&mut self) -> bool {
        let (parts, framed) = self.loaded.join_materials(&mut self.resident);
        let scene = self.loaded.scene();
        let (terrain, catalog) = (scene.terrain(), scene.materials());
        self.offscreen.with_renderer(|renderer, device, queue| {
            renderer.hold_materials(device, queue, catalog);
            if terrain.is_some() {
                let still = std::collections::BTreeSet::new();
                renderer.sync_terrain(device, queue, (terrain, catalog), &still);
            }
        });
        self.uploaded_material_layers = catalog.layers();
        self.gui_owed |= framed;
        self.remade.extend(parts);
        let until = self.playing.then(|| Instant::now() + REDRAWING);
        self.draw_remade(until)
    }

    /// Writes the parts in `remade` again, until `until`. `false` where one
    /// can't be drawn without a whole swap-in.
    pub(super) fn draw_remade(&mut self, until: Option<Instant>) -> bool {
        while let Some(part) = self.remade.pop_front() {
            let scene = self.loaded.scene();
            if let Some(sync) = scene.drawn_as(part) {
                let resolved = scene.resolved_file_meshes();
                let drawn = self.offscreen.with_renderer(|renderer, device, queue| {
                    renderer.sync_part(device, queue, resolved, part, &sync)
                });
                if !drawn {
                    return false;
                }
            }
            if until.is_some_and(|until| Instant::now() >= until) {
                break;
            }
        }
        true
    }

    /// Goes on with the parts [`Headless::join_materials`] left. Whether
    /// there were any.
    pub(super) fn go_on_remaking(&mut self) -> bool {
        if self.remade.is_empty() {
            return false;
        }
        if !self.draw_remade(Some(Instant::now() + REDRAWING)) {
            self.resolve_whole(&[]);
        }
        true
    }

    fn sweep(&mut self) {
        let held = self.loaded.scene().resolved_file_meshes().meshes.len();
        if held <= self.meshes_kept + self.meshes_kept / 2 + MESH_SLACK {
            return;
        }
        self.loaded.scene_mut().sweep_meshes();
        self.offscreen
            .with_renderer(|renderer, device, queue| renderer.sweep_meshes(device, queue));
        self.meshes_kept = self.loaded.scene().resolved_file_meshes().meshes.len();
    }
}

/// Takes the cuts of clothing on `limb` out of the picture.
pub(super) fn undress(offscreen: &mut Offscreen, limb: Ref) {
    offscreen.with_renderer(|renderer, _, _| {
        for cut in 1..=CUTS {
            renderer.remove_face((limb, cut));
        }
    });
}

/// Puts planned faces on the GPU, one at a time.
pub(super) struct Painter<'a> {
    pub(super) loaded: &'a mut Loaded,
    pub(super) resident: &'a mut Resident,
    pub(super) offscreen: &'a mut Offscreen,
}

impl Painter<'_> {
    /// Paints every face on one of `parts` or cut from one of `images`, on
    /// the box or the mesh its part is drawn with now.
    fn paint_among(&mut self, parts: &FastSet<Ref>, images: &HashSet<&AssetRef>) {
        let planned: Vec<_> = self.loaded.faces_among(parts, images);
        for (part, reference, face) in planned {
            let scene = self.loaded.scene();
            let mesh = match scene.placement_of(part) {
                Some(_) => None,
                None => match scene.decal_mesh(part) {
                    Some((_, mesh)) => Some(mesh),
                    None => {
                        self.offscreen
                            .with_renderer(|renderer, _, _| renderer.remove_face(face.id()));
                        continue;
                    }
                },
            };
            self.paint(&reference, &FaceInstance { mesh, ..face });
        }
    }

    /// [`Painter::paint`] for a face that only moved.
    pub(super) fn repaint(&mut self, reference: &AssetRef, face: &FaceInstance) {
        let moved = (self.offscreen).with_renderer(|renderer, _, _| renderer.move_face(face));
        if !moved {
            self.paint(reference, face);
        }
    }

    /// Paints one face, or asks for its image and leaves it bare until that
    /// lands.
    pub(super) fn paint(&mut self, reference: &AssetRef, face: &FaceInstance) {
        let resolved = self.loaded.scene().resolved_file_meshes();
        let synced = self.offscreen.with_renderer(|renderer, device, _| {
            renderer.sync_face(device, reference, face, resolved)
        });
        if synced || self.resident.image_failed(reference) {
            return;
        }
        let asked = std::slice::from_ref(reference);
        let (images, _) = self.resident.images(asked);
        self.loaded.also_wants(asked);
        let Some(image) = images.get(reference) else {
            return;
        };
        let resolved = self.loaded.scene().resolved_file_meshes();
        self.offscreen.with_renderer(|renderer, device, queue| {
            renderer.hold_face_image(device, queue, (reference, face.pixelated), image);
            renderer.sync_face(device, reference, face, resolved)
        });
    }
}
