//! Joining a place to the assets that have decoded so far, once when it is
//! read, and again every time the background pool lands more of them.
//!
//! The steps run in the order they do for the same reasons a single build
//! always ran them in it: a `MeshPart` that gets real geometry stops drawing
//! the box its decals would be projected onto, a recovered pre-CSG part
//! replaces a union's box before materials are joined to every part at once,
//! and the decals are assembled against whatever is still drawn once both are
//! done.
//!
//! What is new is that every step has to survive being run again over a
//! superset of the same assets and leave the place exactly as one run with all
//! of them would have. Each of the three is idempotent for its own reason,
//! see `Scene::resolve_file_meshes`, `Scene::resolve_unions` (which ignores a
//! union it has already merged, since it appends the parts it recovers) and
//! `scene::material::Catalog::resolve`.

use rbx_assets::AssetRef;

use super::{Loaded, Resident};
use crate::scene::{Scene, UnionEvaluations};

/// How many levels of union assets naming further union assets a load
/// follows; one is all any place seen so far has needed.
const NESTED_ROUNDS: usize = 4;
use std::collections::{HashMap, HashSet};

use crate::fonts::{Face, Family};
use crate::textures::clothing::Wardrobe;
use crate::textures::Decor;
use rbx_dom::Ref;

type Bytes = HashMap<AssetRef, Vec<u8>>;

impl Loaded {
    /// Re-joins the place to everything `resident` has decoded, and asks it
    /// for whatever is still missing.
    ///
    /// Returns the warnings of assets that failed for good. Cheap to call
    /// with nothing new: the joins are a walk over plans that are already in
    /// memory, with no decode, no DOM and no network anywhere in them.
    pub(crate) fn resolve(&mut self, resident: &mut Resident) -> Vec<String> {
        self.resolve_after(resident, None)
    }

    /// [`Loaded::resolve`] after the assets `landed` arrived. The file-mesh
    /// join, the heaviest (every layered garment wrapped, every R15
    /// character's clothing composited again), is skipped where none of its
    /// assets is among them: it would rebuild exactly what it holds.
    pub(crate) fn resolve_landed(
        &mut self,
        resident: &mut Resident,
        landed: &[AssetRef],
    ) -> Vec<String> {
        let landed: HashSet<&AssetRef> = landed.iter().collect();
        self.resolve_after(resident, Some(&landed))
    }

    fn resolve_after(
        &mut self,
        resident: &mut Resident,
        landed: Option<&HashSet<&AssetRef>>,
    ) -> Vec<String> {
        let mut warnings = Vec::new();
        self.wanted.clear();

        warnings.extend(self.resolve_file_meshes(resident, landed));
        warnings.extend(self.resolve_unions(resident));
        warnings.extend(self.resolve_materials(resident));
        warnings.extend(self.resolve_decor(resident));
        warnings.extend(self.resolve_effect_images(resident));
        self.resolve_fonts(resident);
        warnings
    }

    /// Downloads the geometry (and, unless `--no-textures`, the textures)
    /// every `MeshPart`/file `SpecialMesh` in the scene needs, then joins them
    /// in place.
    ///
    /// Mesh geometry always downloads. Nothing here can fail the run: an
    /// unresolved instance simply keeps drawing the box `Scene::from_dom`
    /// already gave it.
    fn resolve_file_meshes(
        &mut self,
        resident: &mut Resident,
        landed: Option<&HashSet<&AssetRef>>,
    ) -> Vec<String> {
        let hsr_refs = self.scene.hidden_surface_assets();
        self.want(&hsr_refs);
        let (mesh_refs, texture_refs) = self.scene.file_mesh_assets();
        self.want(&mesh_refs);
        if self.toggles.textures {
            self.want(&texture_refs);
        }
        let touched = |refs: &[AssetRef]| refs.iter().any(|r| landed.is_none_or(|l| l.contains(r)));
        let (viewport_meshes, viewport_textures) = self.scene.viewport_mesh_assets();
        if ![
            hsr_refs.as_slice(),
            &mesh_refs,
            &texture_refs,
            &viewport_meshes,
            &viewport_textures,
        ]
        .into_iter()
        .any(touched)
        {
            return Vec::new();
        }
        let (surfaces, mut warnings) = resident.bytes(&hsr_refs);
        self.scene.resolve_hidden_surfaces(surfaces);
        let (meshes, mesh_warnings) = resident.meshes(&mesh_refs);
        warnings.extend(mesh_warnings);
        let images = if self.toggles.textures {
            let (images, texture_warnings) = resident.images(&texture_refs);
            warnings.extend(texture_warnings);
            images
        } else {
            std::collections::HashMap::new()
        };
        self.scene.resolve_file_meshes(meshes, images);
        warnings
    }

    /// Downloads the legacy union assets and swaps each union's box for the
    /// original parts found inside. Nothing here can fail the run either.
    fn resolve_unions(&mut self, resident: &mut Resident) -> Vec<String> {
        let references: Vec<AssetRef> = self
            .scene
            .union_assets()
            .into_iter()
            .map(|(_, reference)| reference)
            .collect();
        // No early return on an empty list: a union carrying its own tree
        // downloads nothing and still has to be carved.
        let (bytes, mut warnings) =
            self.union_bytes(resident, &references, |scene, bytes, unions| {
                scene.union_nested_assets(bytes, unions)
            });
        self.scene.resolve_unions(bytes, &mut resident.unions);
        warnings.extend(self.resolve_viewport_unions(resident));
        warnings
    }

    /// [`Loaded::resolve_unions`] for the unions in `ViewportFrame`s, free
    /// where none is left to join.
    fn resolve_viewport_unions(&mut self, resident: &mut Resident) -> Vec<String> {
        let Some(references) = self.scene.viewport_union_assets() else {
            return Vec::new();
        };
        let (bytes, warnings) =
            self.union_bytes(resident, &references, Scene::viewport_union_nested_assets);
        self.scene
            .resolve_viewport_unions(&bytes, &mut resident.unions);
        warnings
    }

    /// The bytes that have landed of the union assets `references`, and of
    /// the ones `nested` finds named inside those.
    fn union_bytes(
        &mut self,
        resident: &mut Resident,
        references: &[AssetRef],
        nested: impl Fn(&mut Scene, &Bytes, &UnionEvaluations) -> Vec<AssetRef>,
    ) -> (Bytes, Vec<String>) {
        self.want(references);
        // Only what was never carved needs its bytes: a known asset resolves
        // out of the evaluation an earlier scene left behind (see
        // `scene::union::resolve`), so a tick that has nothing new to carve
        // copies nothing out of the resident table at all.
        let uncarved: Vec<AssetRef> = references
            .iter()
            .filter(|reference| !resident.unions.is_known(reference))
            .cloned()
            .collect();
        let (mut bytes, mut warnings) = resident.bytes(&uncarved);
        // A tree can name further union assets of its own, found only once
        // the asset naming them is here; a few rounds reach any real depth.
        // One that failed for good is handed over empty, so the operation is
        // drawn as its box instead of the whole union waiting on it forever.
        for _ in 0..NESTED_ROUNDS {
            let nested = nested(&mut self.scene, &bytes, &resident.unions);
            if nested.is_empty() {
                break;
            }
            self.want(&nested);
            self.nested.extend(nested.iter().cloned());
            let (more, more_warnings) = resident.bytes(&nested);
            warnings.extend(more_warnings);
            let failed = resident.failed_bytes(&nested);
            if more.is_empty() && failed.is_empty() {
                break;
            }
            bytes.extend(more);
            bytes.extend(failed.into_iter().map(|asset| (asset, Vec::new())));
        }
        (bytes, warnings)
    }

    /// Downloads the texture packs of every `BasePart.Material` the scene
    /// uses.
    ///
    /// Runs after the two above, whose resolved instances carry a material of
    /// their own. Nothing here can fail the run: with `--no-materials` or with
    /// no network, a part keeps its colour and is drawn as plain plastic.
    fn resolve_materials(&mut self, resident: &mut Resident) -> Vec<String> {
        let references = if self.toggles.materials {
            self.scene.material_assets()
        } else {
            Vec::new()
        };
        self.want(&references);
        let (images, warnings) = resident.material_maps(&references);
        self.scene.resolve_materials(images);
        warnings
    }

    /// Joins what the DOM wanted painted to whatever downloaded.
    ///
    /// Nothing here can fail the run: with `--no-textures`, with no network,
    /// or with an asset that refuses to decode, the viewer falls back to the
    /// plain boxes it has always drawn.
    pub(crate) fn resolve_decor(&mut self, resident: &mut Resident) -> Vec<String> {
        let references = self.decor_plan.references();
        if references.is_empty() {
            return Vec::new();
        }
        self.want(&references);
        let (images, warnings) = resident.images(&references);
        self.decor = Decor::assemble(
            &self.decor_plan,
            &images,
            &self.scene.placements(),
            &self.scene.decal_meshes(),
        );
        warnings
    }

    /// Notes that `model` now wears `wardrobe`: `false` when that is what it
    /// was last painted wearing, so a write to a garment that changes no
    /// template or tint (a script touching one every frame) repaints
    /// nothing.
    pub(crate) fn rewear(&mut self, model: Ref, wardrobe: Option<Wardrobe>) -> bool {
        self.worn.insert(model, wardrobe.clone()) != Some(wardrobe)
    }

    /// Forgets what a model gone from the place wore.
    pub(crate) fn unwear(&mut self, model: Ref) {
        self.worn.remove(&model);
    }

    /// Asks for the images the renderer's own passes sample, `Beam`,
    /// `Trail` and `ParticleEmitter` textures, an `ImageHandleAdornment`'s
    /// own, and every `ImageLabel` in the place's GUIs.
    ///
    /// A pass here reads an answer instead of resolving one itself, see
    /// `Answered`, whose "no answer yet" is what keeps an emitter alive until
    /// its texture lands. That is also why the warnings have to be carried
    /// back out from here: by the time a pass sees `Some(None)`, the failure
    /// that produced it has been reduced to "no image", and the pass has
    /// nothing left to report. A streaming loader reports these through
    /// `Resident::poll` instead, so this return value is what a *blocking*
    /// one (the CLI viewer, and every test) would otherwise lose.
    pub(crate) fn resolve_effect_images(&mut self, resident: &mut Resident) -> Vec<String> {
        let mut references = self.effect_images();
        let mut seen: HashSet<AssetRef> = references.iter().cloned().collect();
        for reference in self.scene.gui_assets() {
            if reference != AssetRef::Empty && seen.insert(reference.clone()) {
                references.push(reference);
            }
        }

        if references.is_empty() {
            self.images.clear();
            return Vec::new();
        }
        self.want(&references);
        let (_, warnings) = resident.images(&references);
        self.images = resident.answered(&references);
        warnings
    }

    /// The images particles, beams, trails and adornments are drawn with.
    pub(super) fn effect_images(&self) -> Vec<AssetRef> {
        let mut references: Vec<AssetRef> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut push = |reference: &AssetRef| {
            if *reference != AssetRef::Empty && seen.insert(reference.clone()) {
                references.push(reference.clone());
            }
        };
        for emitter in self.scene.particle_emitters() {
            push(&emitter.texture);
            for layer in emitter.layers.iter().flat_map(|layers| layers.textures()) {
                push(layer);
            }
        }
        for beam in self.scene.beams() {
            push(&beam.texture);
        }
        for trail in self.scene.trails() {
            push(&trail.texture);
        }
        for reference in &self.scene.adornment_images() {
            push(reference);
        }
        references
    }

    /// Asks for the images the freshly re-planned GUI trees name, and joins
    /// whichever of them have already decoded, the GUI half of
    /// [`Loaded::resolve_effect_images`], on its own because a patched edit
    /// re-plans the GUI without touching the effect lists.
    ///
    /// Without this an `ImageLabel` pointed at an asset the place never
    /// showed would draw the placeholder for the rest of the session: the
    /// re-plan names the reference, but nothing asks for it, and a reference
    /// nobody asked for never lands (see `Headless::take_landed_assets`).
    /// Merged into `images` rather than replacing it, so the effect textures
    /// resolved beside them are left alone.
    ///
    /// Warnings are dropped like [`Loaded::resolve_fonts`]'s are: a
    /// streaming loader reports those through `Resident::poll`, and this
    /// path only ever runs on one.
    /// A re-planned `ViewportFrame` starts over with boxes: its meshes and
    /// unions are asked for and joined here the same way.
    pub(crate) fn resolve_gui_images(&mut self, resident: &mut Resident) {
        let (meshes, textures) = self.scene.viewport_mesh_assets();
        if !meshes.is_empty() {
            self.want(&meshes);
            self.want(&textures);
            let (meshes, _warnings) = resident.meshes(&meshes);
            let (images, _warnings) = match self.toggles.textures {
                true => resident.images(&textures),
                false => Default::default(),
            };
            self.scene.resolve_viewport_meshes(&meshes, &images);
        }
        let _warnings = self.resolve_viewport_unions(resident);
        let references = self.scene.gui_assets();
        if references.is_empty() {
            return;
        }
        self.want(&references);
        let (_, _warnings) = resident.images(&references);
        self.images.extend(resident.answered(&references));
    }

    /// Asks for the fonts the GUI trees' text wants, in the two stages a
    /// Roblox font takes: a family is a JSON file listing its faces, and only
    /// once that is in is it known which face file a weight and style come to
    /// (see `fonts::Family::closest`). A streaming loader answers the first
    /// stage on one landing and the second on the next; a blocking one runs
    /// both here.
    ///
    /// Warnings are dropped like the effect images' are. A face file that is
    /// gone for good is struck from its family, so the request lands on the
    /// family's next nearest face instead of the typesetter's fallback (a
    /// Roblox family can name a face its own packages don't ship). A family
    /// that is gone for good altogether is set in the default one, at the
    /// weight and style asked for, which is what Studio 0.751 draws.
    pub(crate) fn resolve_fonts(&mut self, resident: &mut Resident) {
        let faces = self.scene.gui_fonts();
        let families: Vec<AssetRef> = faces
            .iter()
            .map(|face| face.family.clone())
            .filter(|family| !self.fonts.families.contains_key(family))
            .collect();
        self.want(&families);
        let (answered, _) = resident.bytes(&families);
        for (reference, bytes) in answered {
            if let Some(family) = Family::parse(&bytes) {
                self.fonts.families.insert(reference, family);
            }
        }
        self.stand_in(resident.failed_bytes(&families), resident);

        let files: Vec<AssetRef> = faces
            .iter()
            .filter_map(|face| Some(self.fonts.entry_of(face)?.asset.clone()))
            .filter(|file| !self.fonts.faces.contains_key(file))
            .collect();
        self.want(&files);
        let (answered, _) = resident.bytes(&files);
        for (reference, bytes) in answered {
            self.fonts
                .faces
                .insert(reference, std::sync::Arc::new(bytes));
        }

        let gone = resident.failed_bytes(&files);
        if !gone.is_empty() {
            for family in self.fonts.families.values_mut() {
                family.faces.retain(|entry| !gone.contains(&entry.asset));
            }
            // Each round strikes at least one face, so this ends.
            self.resolve_fonts(resident);
        }
    }

    /// Serves every family of `gone` with the faces of the default one.
    fn stand_in(&mut self, mut gone: Vec<AssetRef>, resident: &mut Resident) {
        let default = Face::default().family;
        gone.retain(|family| *family != default);
        if gone.is_empty() {
            return;
        }
        if !self.fonts.families.contains_key(&default) {
            let wanted = [default.clone()];
            self.want(&wanted);
            let (answered, _) = resident.bytes(&wanted);
            let parsed = (answered.get(&default)).and_then(|bytes| Family::parse(bytes));
            let Some(family) = parsed else { return };
            self.fonts.families.insert(default.clone(), family);
        }
        let family = self.fonts.families[&default].clone();
        self.fonts.nowhere.extend(gone.iter().cloned());
        let stand_ins = gone.into_iter().map(|missing| (missing, family.clone()));
        self.fonts.families.extend(stand_ins);
    }

    fn want(&mut self, references: &[AssetRef]) {
        self.wanted.extend(references.iter().cloned());
    }
}
