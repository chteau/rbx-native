//! Everything a frame is drawn from, read once from a place file: the scene,
//! the decals and textures painted on it, the place's `Lighting` and its local
//! lights. The windowed, offscreen and embedded paths all start here.

mod fetcher;
mod join;
mod resident;
mod resolve;

use crate::hash::{FastMap, FastSet};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use rbx_assets::AssetRef;
use rbx_dom::{Ref, WeakDom};
use rbx_reflection::ReflectionDatabase;

use crate::fonts::{Face, Library};
use crate::lighting::{self, Lighting, LocalLight};
use crate::renderer::World;
use crate::scene::{unknown_part_types, Scene};
use crate::textures::{self, Decor};
pub(crate) use fetcher::Source;
pub(crate) use resident::{Answered, Resident};

/// Part `shape` values already reported this process, so a place that is
/// reloaded (or a second place with the same stray value) does not repeat the
/// warning in Output.
static REPORTED_PART_TYPES: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());

/// One warning per unknown `Enum.PartType` value in `dom` not yet reported
/// by this process.
fn unknown_part_type_warnings(dom: &WeakDom) -> Vec<String> {
    let mut reported = REPORTED_PART_TYPES
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    unknown_part_types(dom)
        .into_iter()
        .filter(|raw| reported.insert(*raw))
        .map(|raw| {
            format!(
                "Part shape {raw} is not an Enum.PartType this build knows (Ball, Block, Cylinder, Wedge, CornerWedge); drawn as a block"
            )
        })
        .collect()
}

/// Reads `path` and parses it into a DOM tree, sniffing whether the bytes are
/// the XML place/model format or the binary one.
///
/// The one shared spot every entry point that opens a place file goes through,
/// so `rbxview`, `rbxstudio` and their embedders never re-implement the sniff.
pub fn read_place(path: &Path) -> Result<WeakDom, String> {
    read_place_repairing(path).map(|(dom, _)| dom)
}

/// [`read_place`], also saying which instances' ContentIds it brought into
/// line with their `Content` twins (see
/// [`ReflectionDatabase::reconcile_content_twins`]), for an editor to warn
/// about.
pub fn read_place_repairing(path: &Path) -> Result<(WeakDom, Vec<(Ref, String)>), String> {
    let bytes =
        std::fs::read(path).map_err(|err| format!("failed to read {}: {err}", path.display()))?;
    parse(&bytes, path)
}

/// [`read_place`] for bytes already in memory, what a browser, which has a
/// dropped file's contents but no path to read, starts from. `path` only
/// names the file in an error.
pub fn parse_place(bytes: &[u8], path: &Path) -> Result<WeakDom, String> {
    parse(bytes, path).map(|(dom, _)| dom)
}

fn parse(bytes: &[u8], path: &Path) -> Result<(WeakDom, Vec<(Ref, String)>), String> {
    let database = ReflectionDatabase::shared();
    // Both parsers keep a property under whatever name the file used, and a
    // hand-written place may say `Color` or `Size` where Studio saves
    // `Color3uint8` and `size`. Renamed once here, so nothing that reads the
    // tree needs to know both, for a binary place by the names its
    // per-class property chunks carry, rather than by visiting every
    // instance.
    let mut dom = if rbx_xml::is_xml(bytes) {
        let text = std::str::from_utf8(bytes)
            .map_err(|err| format!("{} is not valid UTF-8 XML: {err}", path.display()))?;
        let mut dom = rbx_xml::deserialize(text)
            .map_err(|err| format!("failed to parse {}: {err}", path.display()))?;
        database.normalize_names(&mut dom);
        dom
    } else {
        let (mut dom, names) = rbx_binary::deserialize_with_names(bytes)
            .map_err(|err| format!("failed to parse {}: {err}", path.display()))?;
        database.normalize_spellings(
            &mut dom,
            names
                .iter()
                .map(|(class, property)| (class.as_str(), property.as_str())),
        );
        dom
    };
    // Studio refuses a file whose ContentId and `Content` twin disagree,
    // and the two halves would draw different textures here.
    let repaired = database.reconcile_content_twins(&mut dom);
    // A parser builds the tree through the same `insert`/`set_parent` an edit
    // uses, so the DOM comes back with a change log of its own construction
    // one entry per instance in the file. The log is what happened *since*
    // the tree stood, and to a caller feeding it to `Headless::apply_changes`
    // a whole place's worth of "new" instances would be an edit of the whole
    // place; it starts empty here instead.
    dom.take_changes();
    Ok((dom, repaired))
}

/// What a load is allowed to download, the hour its sky is lit at, and the
/// one place property a command line may force.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Toggles {
    pub(crate) textures: bool,
    pub(crate) materials: bool,
    pub(crate) lights: bool,
    pub(crate) clock_time: Option<f32>,
    /// Force every `StarterGui.ShowDevelopmentGui` on, see
    /// [`show_development_gui`]. Only [`Loaded::read`] can honour it: it is
    /// an edit of the tree, and every other entry point owns the DOM it
    /// hands in and shows the place as saved.
    pub(crate) show_development_gui: bool,
}

/// Turns `ShowDevelopmentGui` on for every `StarterGui` in `dom`, so a place
/// that saved the flag off still shows its screens, what `rbxview`'s
/// `--show-development-gui` asks for, since the flag is a Studio view toggle
/// and a screenshot is often wanted of what a player would see.
pub(crate) fn show_development_gui(dom: &mut WeakDom) {
    // A service is never subclassed, so the exact class name is the whole
    // test and no reflection database is needed here. Collected first
    // because the walk borrows the DOM the writes need.
    let services: Vec<Ref> = crate::scene::descendants(dom)
        .filter(|&referent| {
            dom.get(referent)
                .is_some_and(|instance| instance.class() == "StarterGui")
        })
        .collect();
    for service in services {
        let _ = dom.set_property(service, "ShowDevelopmentGui", rbx_dom::Variant::Bool(true));
    }
}

/// A place file turned into the four pieces every render path needs.
///
/// Owning them together is what lets [`Loaded::world`] hand out a `World` whose
/// four borrows are guaranteed to come from the same file.
///
/// It also owns the *plans* those pieces were joined from, not just the
/// result. A streaming loader (see [`Resident`]) answers a first build with
/// whatever happened to be decoded already and fetches the rest in the
/// background, so the join has to be redoable, and redoable without the DOM,
/// which is sixty milliseconds to clone on a real place and is gone by the
/// time an asset lands. See [`Loaded::resolve`].
pub(crate) struct Loaded {
    scene: Scene,
    decor: Decor,
    /// What the DOM asked to be painted: the `Decal`/`Texture` faces, the six
    /// sky panels, the sun and the moon. Kept so a later landing can be joined
    /// to it again.
    decor_plan: textures::Plan,
    lighting: Lighting,
    lights: Vec<LocalLight>,
    /// The parts the lights hang on, see [`lighting::local_lights_on`].
    light_holders: Vec<rbx_dom::Ref>,
    holds_lights: FastSet<rbx_dom::Ref>,
    /// Every image the renderer's own passes fetch for themselves,
    /// `ParticleEmitter`, `Beam` and `Trail` textures and the GUI atlas, as
    /// far as the loader has an answer for them. They are asked for here
    /// rather than inside those passes so that no pass ever resolves an asset
    /// on the thread that draws.
    images: Answered,
    /// Every font face the GUI trees' text asked for, as far as the loader
    /// has answered: a two-stage fetch (the family's JSON, then the face file
    /// it names) that the renderer's typesetter reads its faces out of.
    fonts: Library,
    toggles: Toggles,
    /// Every reference this place has asked the loader for. What
    /// `Headless` checks a landing against before re-resolving anything: a
    /// result for an asset the place stopped naming is filed and ignored.
    wanted: std::collections::HashSet<AssetRef>,
    /// The union assets found named inside others, see `resolve_unions`.
    nested: std::collections::HashSet<AssetRef>,
    /// What each character was last painted wearing, see
    /// [`Loaded::rewear`].
    worn: FastMap<rbx_dom::Ref, Option<textures::clothing::Wardrobe>>,
    /// Asset-fetch/decode warnings collected while building this `Loaded`,
    /// still empty until [`Loaded::take_warnings`] drains them, see
    /// `Headless`, which accumulates them across reloads for the Output dock.
    warnings: Vec<String>,
}

impl Loaded {
    /// Parses `path`, builds the reflection database it needs and downloads
    /// everything it asks for. Blocks on the network: callers with a UI
    /// thread must run this before showing one.
    ///
    /// Callers that reload repeatedly (an embedder replaying script or
    /// Properties-panel edits) should keep the `ReflectionDatabase` this
    /// builds and call [`Loaded::from_dom`] directly instead: it parses the
    /// several-megabyte embedded API dump (see
    /// [`rbx_reflection::ReflectionDatabase::embedded`]), and re-parsing it on
    /// every edit is pure waste.
    pub(crate) fn read(path: &Path, toggles: Toggles) -> Result<Self, String> {
        let mut dom = read_place(path)?;
        if toggles.show_development_gui {
            show_development_gui(&mut dom);
        }
        let database = ReflectionDatabase::embedded();
        Self::from_dom(&dom, &database, toggles, &mut Resident::default())
            .map_err(|err| format!("nothing to show in {}: {err}", path.display()))
    }

    /// The same pipeline as [`Loaded::read`], starting from a DOM and a
    /// reflection database already in memory instead of a path, what the
    /// command bar's reload takes after a script mutates the tree, since
    /// re-serializing it to disk just to re-parse it would be wasted work.
    ///
    /// `resident` is where every asset this decodes stays: hand the same one
    /// to every reload of the same place and only an asset the place never
    /// showed before, or whose fetch failed for a reason that may since
    /// have passed, is fetched and decoded again; see [`Resident`]. A
    /// streaming one makes this return without waiting for any of them; see
    /// [`Loaded::resolve`] for what finishes the job afterwards.
    pub(crate) fn from_dom(
        dom: &WeakDom,
        database: &ReflectionDatabase,
        toggles: Toggles,
        resident: &mut Resident,
    ) -> Result<Self, String> {
        Loaded::from_dom_on(dom, database, toggles, resident, None)
    }

    /// [`Loaded::from_dom`] with the ground of the scene this one replaces.
    pub(crate) fn from_dom_on(
        dom: &WeakDom,
        database: &ReflectionDatabase,
        toggles: Toggles,
        resident: &mut Resident,
        ground: Option<crate::scene::terrain::Terrain>,
    ) -> Result<Self, String> {
        let scene = Scene::from_dom_on(dom, database, ground).map_err(|err| err.to_string())?;
        // Here and not deeper: one load is the unit a transient failure is
        // retried per, and every pass below asks through the same `resident`.
        resident.forget_failures();
        // Planned against the parts as built, before any mesh has suppressed
        // one: a face on a part a mesh later replaces is dropped at assembly
        // instead (see `Decor::assemble`), which is the same set of faces a
        // cold load with every asset resident ends up with.
        let decor_plan = if toggles.textures {
            textures::plan(dom, database, &scene.placements())
        } else {
            textures::Plan::default()
        };

        let mut loaded = Loaded {
            scene,
            decor: Decor::default(),
            decor_plan,
            lighting: Lighting::from_dom(dom, database, toggles.clock_time),
            lights: Vec::new(),
            light_holders: Vec::new(),
            holds_lights: Default::default(),
            images: Answered::default(),
            fonts: Library::default(),
            toggles,
            wanted: Default::default(),
            nested: Default::default(),
            worn: Default::default(),
            warnings: Vec::new(),
        };
        let (lights, holders) = local_lights(dom, database, &loaded.scene, toggles.lights);
        loaded.lights = lights;
        loaded.set_light_holders(holders);
        loaded.warnings = loaded.resolve(resident);
        loaded.warnings.extend(unknown_part_type_warnings(dom));
        Ok(loaded)
    }

    /// Drains the asset warnings this `Loaded` collected while it was built,
    /// see the struct's `warnings` field. Left empty by a second call: a
    /// caller that keeps several `Loaded`s alive (`Headless::reload` replaces
    /// its own) takes each exactly once.
    pub(crate) fn take_warnings(&mut self) -> Vec<String> {
        std::mem::take(&mut self.warnings)
    }

    /// Whether any of `references` is something this place actually draws
    /// through.
    ///
    /// The whole of the "an asset landed, is it worth re-resolving?"
    /// decision. A background fetch cannot be cancelled, so an edit that
    /// moves on (a `MeshId` typed, corrected and typed again) leaves results
    /// arriving for references nothing names any more; answering `false` for
    /// those is what keeps them from costing a rebuild, and keeps a stale
    /// mesh from being uploaded for an instance that no longer wants it.
    pub(crate) fn wants_any(&self, references: &[AssetRef]) -> bool {
        references
            .iter()
            .any(|reference| self.wanted.contains(reference))
    }

    /// Records that the place is now also waiting on `references`, what a
    /// single-instance edit adds when it names an asset the scene has never
    /// asked for, so [`Loaded::wants_any`] recognises the landing when it
    /// comes.
    pub(crate) fn also_wants(&mut self, references: &[AssetRef]) {
        self.wanted.extend(references.iter().cloned());
    }

    /// The parts an edit patches in place, see `Headless::apply_changes`.
    pub(crate) fn scene_mut(&mut self) -> &mut Scene {
        &mut self.scene
    }

    pub(crate) fn scene(&self) -> &Scene {
        &self.scene
    }

    /// The faces the GUI text wants that never landed, whose text the
    /// typesetter sets in the default family instead, or in the system's
    /// sans-serif where that one is missing too. A family missing
    /// from every source (Builder Sans is in no Studio content package, only
    /// in an installed client) lands here, not in the warnings.
    pub(crate) fn missing_fonts(&self) -> Vec<Face> {
        self.scene
            .gui_fonts()
            .into_iter()
            .filter(|face| {
                self.fonts.nowhere.contains(&face.family)
                    || (self.fonts.entry_of(face))
                        .is_none_or(|entry| !self.fonts.faces.contains_key(&entry.asset))
            })
            .collect()
    }

    /// [`Loaded::replan_faces`] for a part only moved, to `model`: its faces
    /// as they now project, none where it held none.
    pub(crate) fn move_faces(
        &mut self,
        part: Ref,
        model: glam::Mat4,
    ) -> Vec<(AssetRef, textures::FaceInstance)> {
        self.decor_plan.move_faces(part, model)
    }

    /// Forgets the faces of a part that is gone, answering with the cuts of
    /// clothing among them.
    pub(crate) fn drop_faces(&mut self, part: Ref) -> Vec<(AssetRef, textures::FaceInstance)> {
        let cuts = self.decor_plan.cuts_on(part);
        self.decor_plan.replace_faces(part, Vec::new());
        cuts
    }

    /// Re-reads every `Decal`/`Texture` hanging off `part` into the decor
    /// plan, against the placement this scene now draws that part at,
    /// keeping the plan in step the way `Renderer::sync_part` keeps the GPU
    /// in step.
    ///
    /// Owed by both halves of an edit that reaches a face: the part moving
    /// under it, and the face's own properties changing (a new image,
    /// another `Face`, a different tint, one added or taken away). The
    /// renderer is patched with the face there and then, but the *plan* is
    /// what every later asset landing re-assembles the decals from, so a
    /// plan left as the file was read would quietly undo the edit the moment
    /// anything else lands, including the very image the edit just asked
    /// for. A part this scene draws no box for has nothing to project onto
    /// and keeps whatever the plan holds, exactly as `Decor::assemble`
    /// already drops such a face.
    pub(crate) fn replan_faces(&mut self, dom: &WeakDom, database: &ReflectionDatabase, part: Ref) {
        if !self.toggles.textures {
            return;
        }
        // `_any`: a part an isolation hides still gets its plan kept in
        // step, or its decals would come back where it stood before the edit
        // once the isolation ends. Assembly is what leaves them undrawn.
        let Some(placement) = self
            .scene
            .placement_of_any(part)
            .or_else(|| Some(self.scene.decal_mesh(part)?.0))
        else {
            return;
        };
        let faces = textures::faces(dom, database, part, &placement);
        self.decor_plan.replace_faces(part, faces);
    }

    /// Limits the scene to `roots` (see `scene::isolation`), or lifts the
    /// limit with `None`, and joins the decals again against what is drawn
    /// now: a face is assembled only onto a part `Scene::placements` keeps,
    /// so this is what takes the decals of a hidden part out of the picture
    /// and puts them back. Every image is already resident by then, so
    /// nothing is fetched; the warnings are whatever the join reports.
    pub(crate) fn isolate(
        &mut self,
        roots: Option<&[Ref]>,
        hidden: &[Ref],
        stage: bool,
        parent_of: impl Fn(Ref) -> Option<Ref>,
        resident: &mut Resident,
    ) -> Vec<String> {
        self.scene.isolate(roots, hidden, stage, parent_of);
        self.resolve_decor(resident)
    }

    /// Replaces the constant lighting terms wholesale, what
    /// `Headless::apply_changes` recomputes off a mutated DOM for a
    /// `Lighting` edit, without touching `self.scene`/`self.decor` at all.
    pub(crate) fn set_lighting(&mut self, lighting: Lighting) {
        self.lighting = lighting;
    }

    pub(crate) fn lights(&self) -> &[LocalLight] {
        &self.lights
    }

    /// Replaces the local lights wholesale, the same, for a `Light` (or the
    /// part one hangs off) that changed.
    pub(crate) fn set_lights(&mut self, lights: Vec<LocalLight>) {
        self.lights = lights;
    }

    pub(crate) fn light_holders(&self) -> &[rbx_dom::Ref] {
        &self.light_holders
    }

    pub(crate) fn set_light_holders(&mut self, holders: Vec<rbx_dom::Ref>) {
        self.holds_lights = holders.iter().copied().collect();
        self.light_holders = holders;
    }

    /// Brings the light holders in step with `lit`, the parts a light was
    /// made, changed or dropped on, without walking the workspace: each is
    /// listed where the walk would list it if it holds lights now, and
    /// dropped if it holds none. `false`, with the walk left to do, where
    /// a part cannot be placed among the others.
    pub(crate) fn relight(
        &mut self,
        dom: &rbx_dom::WeakDom,
        database: &rbx_reflection::ReflectionDatabase,
        lit: &FastSet<rbx_dom::Ref>,
    ) -> bool {
        for &part in lit {
            let holds = lighting::holds_lights(dom, database, part);
            let held = self.holds_lights.contains(&part);
            if holds && !held {
                if !crate::scene::place_in_walk_order(
                    dom,
                    &mut self.light_holders,
                    |held| *held,
                    part,
                ) {
                    return false;
                }
                self.holds_lights.insert(part);
            } else if !holds && held {
                self.light_holders.retain(|held| *held != part);
                self.holds_lights.remove(&part);
            }
        }
        true
    }

    /// Whether `part` held lights at the last full collection.
    pub(crate) fn holds_lights(&self, part: rbx_dom::Ref) -> bool {
        self.holds_lights.contains(&part)
    }

    pub(crate) fn world(&self) -> World<'_> {
        World {
            scene: &self.scene,
            decor: &self.decor,
            lighting: &self.lighting,
            lights: &self.lights,
            images: &self.images,
            fonts: &self.fonts,
        }
    }
}

/// Collects the place's own `PointLight`s, `SpotLight`s and `SurfaceLight`s.
///
/// The scene's centre only matters to a place with more lights than the GPU
/// buffer holds, where it decides which of them are kept (see
/// [`lighting::local_lights`]).
fn local_lights(
    dom: &rbx_dom::WeakDom,
    database: &rbx_reflection::ReflectionDatabase,
    scene: &Scene,
    enabled: bool,
) -> (Vec<LocalLight>, Vec<rbx_dom::Ref>) {
    if !enabled {
        return (Vec::new(), Vec::new());
    }
    lighting::local_lights_and_holders(dom, database, scene.bounds().center())
}

#[cfg(test)]
#[path = "load/tests.rs"]
mod tests;
