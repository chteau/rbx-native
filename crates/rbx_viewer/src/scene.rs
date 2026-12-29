//! Turns a parsed DOM into the shaped instances the renderer draws.

mod adornment;
mod beam;
mod bounds;
mod canvases;
mod effects;
mod filemesh;
mod gui;
mod highlight;
mod identity;
mod isolation;
mod join;
mod material;
mod order;
mod particles;
mod patch;
pub mod perf;
mod props;
mod resync;
mod shape;
pub(crate) mod terrain;
mod trail;
mod union;

use crate::hash::{FastMap, FastSet};
use std::collections::HashMap;
use std::sync::Arc;

use crate::fonts::Face;
use glam::{Mat4, Vec3, Vec4};
use rbx_assets::AssetRef;
use rbx_dom::{CFrameData, Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

pub(crate) use adornment::{
    Adornment, Mesh as AdornMesh, Picture as AdornPicture, Piece as AdornPiece,
};
pub(crate) use beam::{Beam, TextureMode};
#[cfg(test)]
pub(crate) use bounds::tests_support;
pub(crate) use effects::EffectKind;
// Only a test (`renderer::beam::ribbon`'s) constructs a `Curve` directly,
// everything else reaches one through `Beam::curve`.
#[cfg(test)]
pub(crate) use beam::Curve;
pub(crate) use bounds::{of_box, of_part, Bounds};
use canvases::Canvases;
pub(crate) use filemesh::join::Reached as MeshReach;
pub(crate) use filemesh::skinned::key as skinned_mesh_key;
pub(crate) use filemesh::{
    fit_of as file_mesh_fit, hides_face, AlphaMode, Appearance, Resolved, ResolvedInstance,
};
pub(crate) use gui::gui_image_placeholder;
pub(crate) use gui::{gui_read_text, gui_script_bounds};
pub(crate) use gui::{
    overflows as gui_text_overflows, resolve_canvas_with as gui_canvas_layout_with,
    resolve_inset as gui_layout_inset, screen_frame as gui_screen_frame,
    scroll_target as gui_scroll_target, span_face as gui_span_face, Align as GuiAlign,
    Anchor as GuiAnchor, Element as GuiElement, GradientKind as GuiGradientKind,
    GradientPx as GuiGradient, Grouped as GuiGroup, ImageScale as GuiImageScale, Join as GuiJoin,
    Painted, ParticlesPx as GuiParticles, PixelRect as GuiPixelRect, Rect as GuiRect,
    Screen as GuiScreen, ScrollWindow as GuiScrollWindow, ShadowPx as GuiShadow, SpaceGui,
    StrokePx as GuiStroke, Text as GuiText, TextMeasure as GuiTextMeasure, TextSpan as GuiTextSpan,
    Tile as GuiTile, Typeset as GuiTypeset, ViewCamera as GuiViewCamera, Viewport as GuiViewport,
    BLUR_SIGMAS as GUI_BLUR_SIGMAS,
};
#[cfg(test)]
pub(crate) use gui::{
    plan as gui_plan, resolve_with as gui_layout_with, BlurPx as GuiBlur, GroupTint as GuiGroupTint,
};
pub use gui::{
    player_gui, pseudo_localize, rich_runs, set_player_gui, set_ui_blur, shows_screen, GuiScrolls,
    PseudoLocale, RichRun, SafeInsets, ScrollTarget, ThumbGrab, Translations, NO_PLAYER_GUI,
};
#[cfg(test)]
pub(crate) use gui::{
    resolve as gui_layout, resolve_canvas as gui_canvas_layout, WHOLE_PLANS as WHOLE_GUI_PLANS,
};
pub(crate) use highlight::{DepthMode, Highlight, MAX_HIGHLIGHTS};
pub(crate) use identity::PartId;
pub use isolation::STAGE_REACH;
pub(crate) use isolation::{within as isolation_within, Isolation};
pub(crate) use join::Joined as SceneJoined;
pub use material::set_variant_alpha_modes;
#[cfg(test)]
pub(crate) use material::VariantAlpha;
pub(crate) use material::{Catalog, Kind, Maps, Slot};
pub(crate) use order::insert_last_first as place_in_walk_order;
#[cfg(test)]
pub(crate) use particles::flat::read as read_gui_emitter;
#[cfg(test)]
pub(crate) use particles::flat::{FlatFrame, GuiEmitter};
pub(crate) use particles::flat::{FlatParticle, FlatSim};
pub(crate) use particles::layers::{Layer as ParticleLayer, LayerFrame, LayerState};
pub(crate) use particles::sequence::{eval_color, eval_number};
pub use particles::set_particle_layers;
#[cfg(test)]
pub(crate) use particles::Manner;
pub(crate) use particles::{Emitter, Simulation};
use resync::Standing;
pub(crate) use resync::{Drawn, PartSync};
pub(crate) use shape::{resolve as resolve_shape, unknown_part_types, ShapeKind};
pub(crate) use trail::{segments as trail_segments, Recorder as TrailRecorder, Trail};
pub(crate) use union::fit as union_fit;
// Read by the mesh export, which leaves out what these say draws nothing.
pub(crate) use shape::draws_nothing;
pub(crate) use union::is_empty as union_is_empty;
pub(crate) use union::is_painted as is_painted_union;
pub(crate) use union::triangles as union_triangles;
pub(crate) use union::{unit_mesh, Evaluations as UnionEvaluations};

use crate::assets::Image;

// Roblox's own "Medium stone grey", the default part color.
pub(crate) const FALLBACK_COLOR: [u8; 3] = [163, 162, 165];
const PART_ANCESTOR: &str = "BasePart";
// Terrain is a BasePart whose `size` covers the whole voxel region, so drawing it as a
// box would swallow the rest of the scene and wreck the camera framing.
pub(crate) const EXCLUDED_CLASS: &str = "Terrain";
/// How solid a `ForceField` part is drawn, whatever its `Transparency`.
const FORCE_FIELD_ALPHA: f32 = 0.5;

/// Whether a surface reads the opaque scene behind it: `Glass` bends it,
/// and anything else see-through but a `ForceField` blends over it the way
/// the real client does, in the square root of radiance, which no
/// fixed-function blend can (see `material.wgsl`'s `see_through` and
/// `NEON_SEE_THROUGH_CAP`).
pub(crate) fn reads_behind(material: &Slot, alpha: f32) -> bool {
    match material.kind {
        Kind::Glass => true,
        Kind::ForceField => false,
        _ => alpha < 1.0,
    }
}

/// One BasePart reduced to a unit mesh instance.
///
/// Everything starts out as one of these, a `UnionOperation`, a `MeshPart` and
/// a `SpecialMesh` FileMesh child included (see `shape::resolve`), and that box
/// doubles as the fallback for whichever of them fails to resolve real geometry
/// see `id` and `suppressed`. A union that resolves is either one computed
/// mesh or, where its boolean could not be run, several of these: one per
/// additive piece recovered from its operation tree, each with an id of its own
/// (see [`PartId`]).
///
/// `Clone`/`Copy`: `Scene::resync_part` hands a value copy back to the
/// renderer rather than a borrow, so the caller is free of `Scene`'s own
/// borrow by the time it reaches into `Renderer`/`Offscreen`, both behind
/// other fields.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Part {
    pub(crate) kind: ShapeKind,
    /// Which texture-array layer shades it, and how, see `scene::material`.
    pub(crate) material: Slot,
    pub(crate) transform: Mat4,
    pub(crate) color: [f32; 3],
    /// `1 - Transparency`. Zero means the part is not drawn at all; anything
    /// below one sends it to the renderer's blended pass.
    pub(crate) alpha: f32,
    pub(crate) reflectance: f32,
    /// The `*Surface` pattern on each face of a block (see [`surfaces`]).
    pub(crate) surfaces: u32,
    /// `BasePart.CastShadow`. A part that answers false is still drawn and
    /// still *receives* shadows; it simply never reaches the depth pass.
    casts_shadow: bool,
    /// Extent the unit mesh is scaled to, i.e. the scale folded into
    /// `transform`. Kept apart from it because a `Texture`'s studs-per-tile is a
    /// physical length along the part, which a full matrix no longer spells out.
    size: Vec3,
    /// Where the unit mesh sits in the part's own frame (a `SpecialMesh`'s
    /// `Offset`), the rest of what `transform` folds in besides `CFrame`,
    /// kept so a part only moved is placed again without re-reading it.
    offset: Vec3,
    /// Which box in the picture this is: the DOM instance it stands in for,
    /// so a later-resolved file mesh can find and hide it instead of drawing
    /// both on top of each other, plus which piece of that instance it is
    /// where one instance draws as several (see [`PartId`]). The renderer's
    /// own per-instance patch maps (`renderer::shaped`,
    /// `renderer::translucent`, `renderer::shadow::casters`) key themselves
    /// off the same id [`Scene::resync_part`] looks it up by.
    pub(crate) id: PartId,
    /// Set by [`Scene::resolve_file_meshes`] once a real mesh has taken over
    /// drawing this part; left `false` forever if that resolution fails, which
    /// is exactly what keeps this box as the fallback.
    suppressed: bool,
    /// Set while the scene is isolated to roots this part does not stand
    /// under (see `scene::isolation`): kept, placed and selectable like any
    /// other part, just not painted by any shaded pass or shadow map.
    isolated_out: bool,
}

/// Where a face instance has to be projected: the unit mesh a part draws as,
/// the matrix that places it, and the extent that matrix scales it to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Placement {
    pub(crate) kind: ShapeKind,
    pub(crate) model: Mat4,
    pub(crate) size: Vec3,
}

impl Part {
    /// The DOM instance this box belongs to, the same referent for every
    /// recovered piece of one union, since the union is what the DOM knows.
    pub(crate) fn referent(&self) -> Ref {
        self.id.referent()
    }

    /// Whether a real file mesh has replaced this box; the renderer skips
    /// drawing it when true so the two never overlap.
    pub(crate) fn is_suppressed(&self) -> bool {
        self.suppressed
    }

    /// Whether the renderer paints this part at all. `Transparency` 1 is how a
    /// place says "invisible", and Roblox draws nothing for it, but a `Decal`
    /// pinned to such a part still shows, which is why the part keeps its
    /// placement (see [`Scene::placements`]) even when nothing draws it.
    ///
    /// Isolation folds in here too, so every pass that already asks this,
    /// opaque, blended, shadow casters, highlight masks, leaves a part
    /// outside the isolated roots alone without a test of its own.
    pub(crate) fn is_drawn(&self) -> bool {
        !self.suppressed && !self.isolated_out && self.alpha > 0.0
    }

    /// Whether the shadow map has to draw it. Roblox lets a part with a
    /// `Transparency` below 1 cast a full shadow, so the only things left out
    /// are the invisible ones and those that opted out.
    pub(crate) fn casts_shadow(&self) -> bool {
        self.is_drawn() && self.casts_shadow
    }

    /// Whether the sky grid counts it as something light cannot pass: the
    /// same opt-out as the shadow map's, but a `MeshPart` whose mesh drew in
    /// its place still counts, by its box.
    pub(crate) fn blocks_light(&self) -> bool {
        self.casts_shadow && !self.isolated_out
    }

    /// Whether it has to wait for the blended pass instead of going in with the
    /// opaque geometry.
    pub(crate) fn is_translucent(&self) -> bool {
        self.alpha < 1.0
    }

    /// Where this box is drawn, the entry [`Scene::placements`] would hold
    /// for it, for a renderer keeping its own copy of that map in step with
    /// a single edit.
    pub(crate) fn placement(&self) -> Placement {
        Placement {
            kind: self.kind,
            model: self.transform,
            size: self.size,
        }
    }
}

/// Where parts are drawn, by referent: [`Scene::placements`] whole, or the
/// scene itself asked part by part, which a re-plan of one canvas needs a
/// handful of rather than every part of the place copied into a map.
pub(crate) trait Placements {
    fn placement(&self, part: Ref) -> Option<Placement>;
}

impl Placements for FastMap<Ref, Placement> {
    fn placement(&self, part: Ref) -> Option<Placement> {
        self.get(&part).copied()
    }
}

/// Where the parts a `BillboardGui`, a `SurfaceGui` or an adornment hangs
/// off stand, over the two fields that takes, so it can be lent while the
/// rest of the scene is borrowed mutably.
///
/// Unlike [`Scene::placement_of`], a suppressed box counts: a `MeshPart`
/// whose mesh landed no longer draws its box, but its `Size` and `CFrame`
/// are still what a name tag hangs off.
pub(crate) struct Standings<'a> {
    parts: &'a [Part],
    standing: &'a FastMap<Ref, Standing>,
}

impl Placements for Standings<'_> {
    fn placement(&self, part: Ref) -> Option<Placement> {
        let standing = self.standing.get(&part)?;
        let drawn = self.parts.get(standing.whole?)?;
        (!drawn.isolated_out).then(|| drawn.placement())
    }
}

/// A scene: the boxes to draw, their bounding extent, and the file meshes
/// (`MeshPart`/`SpecialMesh` FileMesh) waiting on network resolution.
///
/// Terrain is excluded to avoid swallowing other parts; everything else that inherits
/// from BasePart becomes a box, file meshes included, that box is also their fallback
/// (see [`Part::is_suppressed`]) until [`Scene::resolve_file_meshes`] runs.
pub(crate) struct Scene {
    parts: Vec<Part>,
    /// Where each referent stands in `parts`, so an edit finds its box
    /// without a scan of the place, see [`Standing`]. Kept in step by
    /// [`Scene::push_part`] and `Scene::remove_part`, the only two places
    /// `parts` changes length.
    standing: FastMap<Ref, Standing>,
    /// The extent as it stands, grown on the spot by every part that moved
    /// past it since [`Scene::refresh_bounds`] last ran, see
    /// `Scene::note_extent`.
    bounds: Bounds,
    /// `bounds` as [`Scene::refresh_bounds`] last answered with, so it can
    /// say whether the extent moved since.
    reported: Bounds,
    /// A part that may have been holding an edge moved or went, so `bounds`
    /// is only known to be too large: the next [`Scene::refresh_bounds`]
    /// recounts every part instead of trusting it.
    extent_stale: bool,
    materials: Catalog,
    file_mesh_plan: filemesh::Plan,
    /// Empty until [`Scene::resolve_file_meshes`] runs. `Renderer::new` only
    /// ever sees a `Scene` after that call, so this is where its GPU-ready
    /// mesh/texture data has to live, `Renderer::new`'s signature has no room
    /// for a third, network-dependent argument.
    resolved_file_meshes: filemesh::Resolved,
    /// The `HiddenSurfaceRemovalAsset`s that have arrived, read, by asset:
    /// kept here rather than in the plan, which an edit rebuilds.
    hidden_surfaces: HashMap<AssetRef, Arc<filemesh::Hsr>>,
    /// Every `ParticleEmitter` parented to a drawn `BasePart`; see
    /// [`Scene::particle_emitters`].
    emitters: Vec<Emitter>,
    /// Every placeable `Beam`; see [`Scene::beams`].
    beams: Vec<Beam>,
    /// Every placeable `Trail`; see [`Scene::trails`].
    trails: Vec<Trail>,
    /// Every enabled `Highlight` that covers something drawn; see
    /// [`Scene::highlights`].
    highlights: Vec<Highlight>,
    /// Every 3D adornment this scene draws; see [`Scene::adornments`].
    adornments: Vec<Adornment>,
    /// By `EffectKind`: the instances each list above is planned from, once
    /// a re-plan has found them; see [`Scene::replan_effect`].
    effect_candidates: [Option<Vec<Ref>>; effects::EFFECT_KINDS],
    /// Every enabled `ScreenGui`; see [`Scene::gui_screens`].
    gui: Vec<GuiScreen>,
    /// The roots drawing is limited to, if any, see `scene::isolation`.
    isolation: Option<Isolation>,
    /// Every placeable `BillboardGui`/`SurfaceGui`; see [`Scene::gui_spaces`].
    gui_spaces: Canvases,
    union_plan: union::Plan,
    /// Mesh parts a patch could not draw from what is resolved though their
    /// mesh is: what they want has to be made first, see [`Scene::join`].
    owed: FastSet<Ref>,
    /// What every [`Scene::resolve_unions`] so far contributed to the resolved
    /// set, kept apart from it because [`Scene::resolve_file_meshes`] rebuilds
    /// that set from the file mesh plan alone and would otherwise drop it.
    /// The recovered *parts* need no such copy: they are appended to `parts`
    /// once and nothing rebuilds those.
    unions_resolved: union::Merged,
    /// Cloned once so [`Scene::resolve_unions`] can classify the `BasePart`s a
    /// downloaded union's operation tree turns out to hold, that only runs
    /// once network results are in, long after the `&ReflectionDatabase`
    /// `Scene::from_dom`'s caller lent us has gone out of scope.
    database: ReflectionDatabase,
    /// `Workspace.Terrain`, when the place has one (every place made by
    /// Studio does, empty or not).
    terrain: Option<terrain::Terrain>,
}

/// Half the size of the world an empty place is framed on.
const EMPTY_EXTENT: f32 = 32.0;

impl Scene {
    /// Extracts drawable parts from a DOM, with the ground of the scene this
    /// one replaces, if any (see [`terrain::Terrain::plan`]).
    ///
    /// A place with no parts and no terrain frames an [`EMPTY_EXTENT`] box
    /// round the origin. The `Result` is kept for the callers' sake.
    pub(crate) fn from_dom_on(
        dom: &WeakDom,
        database: &ReflectionDatabase,
        ground: Option<terrain::Terrain>,
    ) -> Result<Self, String> {
        let mut materials = Catalog::new(dom, database);
        let parts: Vec<Part> = workspace_descendants(dom, database)
            .filter(|&referent| is_drawable(dom, database, referent))
            .filter_map(|referent| build_part(dom, database, referent, &mut materials))
            .collect();

        let terrain = terrain::Terrain::plan(dom, database, &mut materials, ground);
        let bounds = [
            bounds::of(&parts),
            terrain.as_ref().and_then(terrain::Terrain::extent),
        ]
        .into_iter()
        .flatten()
        .reduce(Bounds::union)
        // A place with nothing drawn yet (a scripts-only Argon project, or
        // one whose parts were all deleted) opens on an empty world framed
        // round the origin, as Studio opens it, rather than not at all.
        .unwrap_or(Bounds {
            min: Vec3::splat(-EMPTY_EXTENT),
            max: Vec3::splat(EMPTY_EXTENT),
        });
        let file_mesh_plan = filemesh::plan(dom, database, &mut materials);
        let union_plan = union::plan(dom, database, &mut materials);
        let standing = parts
            .iter()
            .enumerate()
            .map(|(index, part)| (part.referent(), Standing::whole(index)))
            .collect();
        // After the workspace, the file meshes and the unions have claimed
        // their layers: a `ViewportFrame`'s parts share the catalog.
        let gui = gui::plan(dom, database, &mut materials);
        let mut scene = Scene {
            parts,
            standing,
            bounds,
            reported: bounds,
            extent_stale: false,
            materials,
            file_mesh_plan,
            resolved_file_meshes: filemesh::Resolved::default(),
            hidden_surfaces: HashMap::new(),
            emitters: Vec::new(),
            beams: Vec::new(),
            trails: Vec::new(),
            highlights: Vec::new(),
            adornments: Vec::new(),
            effect_candidates: Default::default(),
            gui,
            isolation: None,
            gui_spaces: Canvases::default(),
            union_plan,
            owed: FastSet::default(),
            unions_resolved: union::Merged::default(),
            database: database.clone(),
            terrain,
        };
        // Needs the parts placed, which they only are once `parts` is set,
        // an emitter's spawn volume is its parent's own placement, and a
        // `SurfaceGui`'s canvas covers one face of the part as drawn.
        scene.emitters = particles::plan(dom, database, &scene.emitter_placements());
        let placements = Standings {
            parts: &scene.parts,
            standing: &scene.standing,
        };
        scene.gui_spaces = Canvases::of(gui::plan_space(
            dom,
            database,
            &placements,
            &mut scene.materials,
        ));
        // A beam resolves its own attachment chain straight off the DOM
        // instead (see `scene::beam::attachment`), so it needs no placement.
        scene.beams = beam::plan(dom, database);
        // Same attachment-chain resolution as beams, and the same reason it
        // needs no placement either.
        scene.trails = trail::plan(dom, database);
        // Resolves referents rather than geometry, so it needs no placement
        // either, the renderer looks each part up for itself.
        scene.highlights = highlight::plan(dom, database);
        // Placed against whatever their adornee is drawn as, so this needs
        // the same placements the emitters did.
        scene.adornments = adornment::plan(dom, database, &placements);
        Ok(scene)
    }

    #[cfg(test)]
    pub(crate) fn from_dom(dom: &WeakDom, database: &ReflectionDatabase) -> Result<Self, String> {
        Scene::from_dom_on(dom, database, None)
    }

    pub(crate) fn parts(&self) -> &[Part] {
        &self.parts
    }

    /// Studs along `ray` to the first drawn part's box it meets, for the
    /// wheel's dolly to stop short of (see `controller::Room`). A box the
    /// eye already stands in does not count: zooming has to work inside a
    /// big zone part.
    pub(crate) fn distance_ahead(&self, ray: crate::pick::Ray) -> Option<f32> {
        self.parts
            .iter()
            .filter(|part| !part.is_suppressed())
            .filter_map(|part| crate::pick::ray_hits_box(ray, part.transform))
            .filter(|&distance| distance > 0.0)
            .min_by(f32::total_cmp)
    }

    pub(crate) fn bounds(&self) -> &Bounds {
        &self.bounds
    }

    pub(crate) fn materials(&self) -> &Catalog {
        &self.materials
    }

    pub(crate) fn terrain(&self) -> Option<&terrain::Terrain> {
        self.terrain.as_ref()
    }

    /// Every `ParticleEmitter` this scene found parented to a drawn `BasePart`.
    ///
    /// Static definitions only, the renderer owns the per-frame simulation
    /// state (`Simulation`) that steps them, since a `Scene` has no GPU handle
    /// and no notion of `dt`.
    pub(crate) fn particle_emitters(&self) -> &[Emitter] {
        &self.emitters
    }

    /// Every `Beam` this scene could place: both `Attachment0`/`Attachment1`
    /// resolved to a world CFrame. The renderer owns per-frame ribbon
    /// building (`FaceCamera` needs the eye, which a `Scene` never has).
    pub(crate) fn beams(&self) -> &[Beam] {
        &self.beams
    }

    /// Every `Trail` this scene could place: both `Attachment0`/`Attachment1`
    /// resolved to a world position. The renderer owns the per-frame history
    /// (`Recorder`) those positions feed, a `Scene` never sees a second
    /// frame to record one itself.
    pub(crate) fn trails(&self) -> &[Trail] {
        &self.trails
    }

    /// Every enabled `Highlight` that covers at least one drawn part, each
    /// already resolved to the referents it covers. The renderer turns those
    /// into a silhouette; a `Scene` has no viewport to trace one against.
    pub(crate) fn highlights(&self) -> &[Highlight] {
        &self.highlights
    }

    /// Whether anything here reads the scene behind itself (see
    /// [`reads_behind`]), and so makes a frame pay for the copy it reads (see
    /// `renderer::post::Targets`).
    pub(crate) fn reads_behind(&self) -> bool {
        // Terrain water bends what is under it too, but the renderer knows
        // that from its own water meshes (see `Renderer::draw`), without a
        // walk of every voxel here on each edit.
        self.parts
            .iter()
            .any(|part| reads_behind(&part.material, part.alpha))
            || self
                .resolved_file_meshes
                .instances
                .iter()
                .any(|instance| reads_behind(&instance.material, instance.alpha))
    }

    /// Whether anything here is cut out by its material's colour map, which
    /// is what the surface shaders keep a `discard` for (see
    /// `renderer::lean::Look`).
    pub(crate) fn cuts_out(&self) -> bool {
        self.parts.iter().any(|part| part.material.cuts_out())
            || self
                .resolved_file_meshes
                .instances
                .iter()
                .any(|instance| instance.material.cuts_out())
    }

    /// Every 3D adornment this scene draws, the `Handles`/`*Adornment`/
    /// `Selection*` family, already resolved to world-space primitives.
    /// The renderer turns those into triangles; a `Scene` has no GPU handle
    /// and, for the one camera-facing piece among them, no eye either.
    pub(crate) fn adornments(&self) -> &[Adornment] {
        &self.adornments
    }

    /// Every image the adornments sample, an `ImageHandleAdornment`'s own
    /// without repeats, for the loader to fetch alongside the other
    /// effect textures.
    pub(crate) fn adornment_images(&self) -> Vec<AssetRef> {
        let mut references = Vec::new();
        for adornment in &self.adornments {
            for piece in &adornment.pieces {
                if let AdornPiece::Picture(picture) = piece {
                    if picture.texture != AssetRef::Empty && !references.contains(&picture.texture)
                    {
                        references.push(picture.texture.clone());
                    }
                }
            }
        }
        references
    }

    /// Whether any 3D adornment was placed against the part at `referent`,
    /// so an edit that moves it has to re-plan them. False in a place with
    /// no adornments at all, which is what keeps a drag there free.
    ///
    /// Distinct from [`Scene::adorns`], which answers the same question for
    /// the `SurfaceGui`/`BillboardGui` canvases.
    pub(crate) fn adornments_cover(&self, referent: Ref) -> bool {
        self.adornments
            .iter()
            .any(|adornment| adornment.covers.contains(&referent))
    }

    /// Every enabled `ScreenGui` this scene found, as resolution-independent
    /// trees. The renderer owns their pixel layout: a `UDim2` only becomes a
    /// rectangle against a viewport, and a `Scene` never sees one.
    pub(crate) fn gui_screens(&self) -> &[GuiScreen] {
        &self.gui
    }

    /// Every image the GUI trees sample, in first-seen paint order and
    /// without repeats across the three container kinds, one download for
    /// an `ImageLabel` image that a screen and a surface both show.
    pub(crate) fn gui_assets(&self) -> Vec<AssetRef> {
        let mut references = Vec::new();
        for screen in &self.gui {
            screen.assets(&mut references);
        }
        for gui in self.gui_spaces.iter() {
            gui.assets(&mut references);
        }
        // A script's `EditableImage` the renderer uploads from memory.
        references.retain(|reference| crate::textures::editable_of(reference).is_none());
        // Wanted only once something has an image to fall back from: a place
        // with no `ImageLabel` at all never downloads it.
        if !references.is_empty() {
            references.push(gui_image_placeholder());
        }
        references
    }

    /// Every font face the GUI trees' text wants, in first-seen paint order
    /// and without repeats, see [`Scene::gui_assets`].
    pub(crate) fn gui_fonts(&self) -> Vec<Face> {
        let mut faces = Vec::new();
        for screen in &self.gui {
            screen.fonts(&mut faces);
        }
        for gui in self.gui_spaces.iter() {
            gui.fonts(&mut faces);
        }
        faces
    }

    /// Every material map the scene needs before [`Scene::resolve_materials`].
    pub(crate) fn material_assets(&self) -> Vec<AssetRef> {
        self.materials.asset_refs()
    }

    /// Joins the material layers to whatever downloaded, then re-reads every
    /// part's slot: a layer whose pack never arrived has just become plastic.
    ///
    /// Runs after [`Scene::resolve_file_meshes`] and [`Scene::resolve_unions`],
    /// which are what create the resolved/recovered parts patched here
    /// alongside the rest.
    pub(crate) fn resolve_materials(&mut self, images: HashMap<AssetRef, Arc<Image>>) {
        self.materials.resolve(images);
        for part in &mut self.parts {
            part.material = self.materials.slot(part.material.layer);
        }
        for instance in &mut self.resolved_file_meshes.instances {
            instance.material = self.materials.slot(instance.material.layer);
        }
        // A `ViewportFrame`'s parts point at the same layers, so they go
        // plastic-then-textured on the same schedule.
        let materials = &self.materials;
        let mut reslot = |viewport: &mut GuiViewport| {
            for part in &mut viewport.parts {
                part.material = materials.slot(part.material.layer);
            }
            let meshes = viewport.meshes.instances.iter_mut();
            for instance in meshes.chain(&mut viewport.unions.instances) {
                instance.material = materials.slot(instance.material.layer);
            }
        };
        viewports_of(&mut self.gui, &mut self.gui_spaces, &mut reslot);
    }

    pub(crate) fn each_viewport(&mut self, apply: &mut impl FnMut(&mut GuiViewport)) {
        viewports_of(&mut self.gui, &mut self.gui_spaces, apply);
    }

    /// `referent`, which a game only moved inside the `ViewportFrame`
    /// `frame`, drawn where it is now, see `Viewport::repose`.
    pub(crate) fn repose_viewport(
        &mut self,
        dom: &WeakDom,
        database: &ReflectionDatabase,
        frame: Ref,
        referent: Ref,
    ) -> Option<bool> {
        let materials = &mut self.materials;
        let viewport = (self.gui.iter_mut())
            .find_map(|screen| screen.viewport_mut(frame))
            .or_else(|| (self.gui_spaces.iter_mut()).find_map(|gui| gui.viewport_mut(frame)))?;
        viewport.repose(dom, database, materials, frame, referent)
    }

    /// The mesh and texture assets the `ViewportFrame`s want, see
    /// [`Scene::resolve_viewport_meshes`].
    pub(crate) fn viewport_mesh_assets(&mut self) -> (Vec<AssetRef>, Vec<AssetRef>) {
        let (mut meshes, mut textures) = (Vec::new(), Vec::new());
        self.each_viewport(&mut |viewport| viewport.meshes.assets(&mut meshes, &mut textures));
        meshes.sort_by_key(|key| format!("{key:?}"));
        meshes.dedup();
        textures.sort_by_key(|key| format!("{key:?}"));
        textures.dedup();
        (meshes, textures)
    }

    /// Joins every `ViewportFrame`'s meshes to whichever of `meshes` and
    /// `images` it names, the way [`Scene::resolve_file_meshes`] does the
    /// workspace's: a GUI re-plan starts a frame over with boxes, and this
    /// puts back what has already downloaded.
    pub(crate) fn resolve_viewport_meshes(
        &mut self,
        meshes: &HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>,
        images: &HashMap<AssetRef, Arc<Image>>,
    ) {
        self.each_viewport(&mut |viewport| {
            viewport.meshes.resolve(&mut viewport.parts, meshes, images);
        });
    }

    /// The assets the unions in `ViewportFrame`s are still waiting on, none
    /// of them for one carrying its own geometry. `None` when no frame has a
    /// union left to join.
    pub(crate) fn viewport_union_assets(&mut self) -> Option<Vec<AssetRef>> {
        let mut wanted: Option<Vec<AssetRef>> = None;
        self.each_viewport(&mut |viewport| {
            if let Some(plan) = viewport.unions.pending() {
                let assets = plan.assets().into_iter().map(|(_, asset)| asset);
                wanted.get_or_insert_default().extend(assets);
            }
        });
        wanted
    }

    /// [`Scene::union_nested_assets`] for the unions in `ViewportFrame`s.
    pub(crate) fn viewport_union_nested_assets(
        &mut self,
        assets: &HashMap<AssetRef, Vec<u8>>,
        evaluations: &UnionEvaluations,
    ) -> Vec<AssetRef> {
        let database = &self.database;
        let mut missing = Vec::new();
        viewports_of(&mut self.gui, &mut self.gui_spaces, &mut |viewport| {
            if let Some(plan) = viewport.unions.pending() {
                missing.extend(union::missing(plan, assets, database, evaluations));
            }
        });
        missing
    }

    /// Joins every `ViewportFrame`'s unions to what is carved, or can be from
    /// `assets`, the way [`Scene::resolve_unions`] does the workspace's and
    /// out of the same `evaluations`: a union drawn in several places is
    /// carved once.
    pub(crate) fn resolve_viewport_unions(
        &mut self,
        assets: &HashMap<AssetRef, Vec<u8>>,
        evaluations: &mut UnionEvaluations,
    ) {
        let (database, materials) = (&self.database, &mut self.materials);
        let mut join = |viewport: &mut GuiViewport| {
            let parts = &mut viewport.parts;
            (viewport.unions).resolve(parts, assets, database, materials, evaluations);
        };
        viewports_of(&mut self.gui, &mut self.gui_spaces, &mut join);
    }

    /// Every part's unit-mesh placement, keyed by DOM referent so the texture
    /// planner can project a face instance onto the geometry actually drawn.
    ///
    /// One entry per referent, always the instance's own box and never one of
    /// a union's recovered pieces: the pieces are what the union is *drawn*
    /// as, while the union is the one thing an outline, a decal, an emitter's
    /// spawn volume or a `SurfaceGui`'s adornee addresses, and the box those
    /// pieces stand inside is the very shape `pick` hit-tests it as.
    ///
    /// Suppressed parts are left out, with that one exception: a `MeshPart`
    /// whose real mesh resolved no longer draws the box its decal would be
    /// projected on, and a decal floating in the air where that box used to
    /// be is worse than none. A union drawn as its pieces keeps its box's
    /// placement precisely because those pieces fill it.
    ///
    /// A part an isolation hides is left out for the same reason: its
    /// decals, emitters and canvases must not be drawn where nothing else
    /// of it is.
    pub(crate) fn placements(&self) -> FastMap<Ref, Placement> {
        let pieced: FastSet<Ref> = self
            .parts
            .iter()
            .filter(|part| !part.id.is_whole())
            .map(Part::referent)
            .collect();
        self.parts
            .iter()
            .filter(|part| {
                part.id.is_whole()
                    && !part.isolated_out
                    && (!part.suppressed || pieced.contains(&part.referent()))
            })
            .map(|part| (part.referent(), part.placement()))
            .collect()
    }

    /// Where each emitter's parent part stands: [`Scene::placements`] with
    /// suppressed parts kept. An emitter spawns from its part's box whatever
    /// draws that box, a `MeshPart` whose mesh landed is suppressed, yet its
    /// sparks still fly from its `Size` and `CFrame`. Planning off
    /// [`Scene::placements`] instead lost every such emitter on the first
    /// re-plan after the mesh arrived, which a pose triggers on every frame.
    pub(crate) fn emitter_placements(&self) -> FastMap<Ref, Placement> {
        self.parts
            .iter()
            .filter(|part| part.id.is_whole() && !part.isolated_out)
            .map(|part| (part.referent(), part.placement()))
            .collect()
    }

    /// The same, suppressed parts included, what the selection outline and
    /// the transform gizmo stand on.
    ///
    /// The opposite call from [`Scene::placements`]' for the opposite reason:
    /// a `MeshPart` or a union whose real mesh replaced its box is still a
    /// `BasePart` with a `Size` and a `CFrame`, is still what a click selects
    /// and a drag moves, and Studio outlines exactly that box around it,
    /// while a *decal* projected onto a box nothing draws would float in the
    /// air. Leaving them out here left every mesh in a place unable to show a
    /// gizmo at all, and put the handles the editor hit-tests (which read the
    /// DOM, not this map) somewhere the renderer drew nothing.
    pub(crate) fn all_placements(&self) -> FastMap<Ref, Placement> {
        self.parts
            .iter()
            .map(|part| (part.referent(), part.placement()))
            .collect()
    }

    /// Every mesh and texture asset a caller needs to download before calling
    /// [`Scene::resolve_file_meshes`].
    pub(crate) fn file_mesh_assets(&mut self) -> (Vec<AssetRef>, Vec<AssetRef>) {
        let (mut meshes, mut textures) = (
            self.file_mesh_plan.mesh_refs(),
            self.file_mesh_plan.texture_refs(),
        );
        let (viewport_meshes, viewport_textures) = self.viewport_mesh_assets();
        meshes.extend(
            viewport_meshes
                .into_iter()
                .filter(|m| !meshes.contains(m))
                .collect::<Vec<_>>(),
        );
        textures.extend(
            viewport_textures
                .into_iter()
                .filter(|t| !textures.contains(t))
                .collect::<Vec<_>>(),
        );
        (meshes, textures)
    }

    /// Every `HiddenSurfaceRemovalAsset` a caller still needs to download
    /// before [`Scene::resolve_hidden_surfaces`]: the bytes are handed over
    /// once, so one already read is not asked for again.
    pub(crate) fn hidden_surface_assets(&self) -> Vec<AssetRef> {
        let mut wanted = self.file_mesh_plan.hsr_refs();
        wanted.retain(|asset| !self.hidden_surfaces.contains_key(asset));
        wanted
    }

    /// Reads the hidden surface assets that downloaded; the next
    /// [`Scene::resolve_file_meshes`] hides the faces they cover. One that
    /// does not read hides nothing.
    pub(crate) fn resolve_hidden_surfaces(&mut self, assets: HashMap<AssetRef, Vec<u8>>) {
        for (asset, bytes) in assets {
            if let Some(hsr) = filemesh::Hsr::from_asset(&bytes) {
                self.hidden_surfaces.insert(asset, Arc::new(hsr));
            }
        }
    }

    pub(crate) fn resolved_file_meshes(&self) -> &Resolved {
        &self.resolved_file_meshes
    }

    /// Joins the file mesh plan to whatever actually downloaded, then hides
    /// the fallback box of every instance that got real geometry.
    ///
    /// Always safe to call with empty or partial maps: anything that fails to
    /// resolve simply leaves its box alone. Safe to call *again* over a larger
    /// map, which is what a streaming load does every time more meshes land:
    /// the resolved set is rebuilt from the plan, the unions already merged in
    /// are put back on top of it, and suppression only ever grows, a part
    /// whose mesh resolved once never goes back to drawing its box on its own.
    pub(crate) fn resolve_file_meshes(
        &mut self,
        meshes: HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>,
        images: HashMap<AssetRef, Arc<Image>>,
    ) {
        self.owed.clear();
        self.file_mesh_plan
            .surfaces
            .clone_from(&self.hidden_surfaces);
        self.resolve_viewport_meshes(&meshes, &images);
        let (mut resolved, hidden) = filemesh::resolve(&self.file_mesh_plan, meshes, images);
        resolved.skins_on_gpu = self.resolved_file_meshes.skins_on_gpu;
        for part in &mut self.parts {
            if hidden.contains(&part.referent()) {
                part.suppressed = true;
            }
        }
        self.unions_resolved.refresh(&self.resolved_file_meshes);
        self.resolved_file_meshes = resolved;
        self.apply_resolved_unions();
        // A landing mid-pose rebuilt every rig at rest; put each back where
        // its parts stand now.
        self.pose_all_skins();
    }

    /// Re-poses every skinned mesh whose parts moved since the last call
    /// (see `filemesh::skinned`), answering with the derived meshes that
    /// changed, what the renderer has to re-upload. Free when no part a
    /// skinned mesh binds to has moved.
    pub(crate) fn pose_skins(&mut self) -> Vec<AssetRef> {
        // Rigs a patch (re)built since: their derived mesh was replaced
        // under a key the GPU may already hold.
        let mut changed = std::mem::take(&mut self.file_mesh_plan.rebound);
        if self.file_mesh_plan.poses.take_dirty() {
            let moved = self.file_mesh_plan.poses.take_moved();
            changed.extend(self.pose_skins_that(|rig| rig.follows(&moved)));
        }
        changed.sort_unstable();
        changed.dedup();
        changed
    }

    /// Mesh parts still owed a re-bind because their model's parts changed
    /// (see [`filemesh::Plan::rebind_models`]), each re-patched by the
    /// caller, which takes it off the list.
    pub(crate) fn skin_rebinds(&self) -> Vec<Ref> {
        let mut parts: Vec<Ref> = self.file_mesh_plan.rebinds.iter().copied().collect();
        parts.sort();
        parts
    }

    /// `referent` needs no re-bind any more (it was re-patched, or is gone).
    pub(crate) fn rebound_skin(&mut self, referent: Ref) {
        self.file_mesh_plan.rebinds.remove(&referent);
    }

    fn pose_all_skins(&mut self) -> Vec<AssetRef> {
        self.pose_skins_that(|_| true)
    }

    fn pose_skins_that(
        &mut self,
        wanted: impl Fn(&filemesh::skinned::Rig) -> bool,
    ) -> Vec<AssetRef> {
        let poses = &self.file_mesh_plan.poses;
        let resolved = &mut self.resolved_file_meshes;
        let mut changed = Vec::new();
        for rig in resolved.rigs.values_mut() {
            if !wanted(rig) || !rig.repose(poses) {
                continue;
            }
            // On the GPU path only the matrices change; the renderer takes
            // them from the rig.
            if !resolved.skins_on_gpu {
                resolved.meshes.insert(rig.key.clone(), rig.posed());
            }
            changed.push(rig.key.clone());
        }
        changed
    }

    /// Says whether the renderer deforms skinned meshes on the GPU (see
    /// [`Resolved::skins_on_gpu`]), answering with every rig's key, whose
    /// mesh under it changed between posed and rest.
    pub(crate) fn set_skins_on_gpu(&mut self, on: bool) -> Vec<AssetRef> {
        let resolved = &mut self.resolved_file_meshes;
        if resolved.skins_on_gpu == on {
            return Vec::new();
        }
        resolved.skins_on_gpu = on;
        let mut keys = Vec::new();
        for rig in resolved.rigs.values() {
            let mesh = match on {
                true => rig.source().clone(),
                false => rig.posed(),
            };
            resolved.meshes.insert(rig.key.clone(), mesh);
            keys.push(rig.key.clone());
        }
        keys.sort_by_key(|key| format!("{key:?}"));
        keys
    }

    /// Puts the unions' own meshes and instances back into the resolved set
    /// after [`Scene::resolve_file_meshes`] has rebuilt it from the file mesh
    /// plan, which knows nothing about them.
    ///
    /// Idempotent, because a streaming tick calls it twice over a growing
    /// `unions_resolved`: once when the file mesh pass rebuilds the resolved
    /// set, and again when the union pass absorbs whatever bytes landed since.
    /// The instances are a `Vec`, so the second call would otherwise append a
    /// union already put back by the first and draw it twice, for good, since
    /// nothing later prunes the set.
    fn apply_resolved_unions(&mut self) {
        for part in &mut self.parts {
            if self.unions_resolved.hidden.contains(&part.referent()) {
                part.suppressed = true;
            }
        }
        let resolved = &mut self.resolved_file_meshes;
        resolved.meshes.extend(
            self.unions_resolved
                .meshes
                .iter()
                .map(|(reference, mesh)| (reference.clone(), Arc::clone(mesh))),
        );
        // By referent, which is the union part the instance draws in place of
        // and is unique across the whole resolved set: whatever an earlier
        // call put there is dropped, and the accumulated set goes back on top
        // in the order a cold load would have produced it.
        resolved.replace(self.unions_resolved.instances());
        // Both callers have just rebuilt or appended to the lists an
        // isolation flags, with no DOM in hand to ask again.
        if self.isolation.is_some() {
            self.flag_isolated();
        }
    }

    /// One `(referent, asset)` pair per legacy union/negate found, to download
    /// before calling [`Scene::resolve_unions`].
    pub(crate) fn union_assets(&self) -> Vec<(Ref, AssetRef)> {
        self.union_plan.assets()
    }

    /// The nested union assets the trees in `assets` (and the inline trees
    /// `evaluations` has not carved yet) point at and `assets` does not hold
    /// the next round to download.
    pub(crate) fn union_nested_assets(
        &self,
        assets: &HashMap<AssetRef, Vec<u8>>,
        evaluations: &UnionEvaluations,
    ) -> Vec<AssetRef> {
        union::missing(&self.union_plan, assets, &self.database, evaluations)
    }

    /// Joins the union plan to whatever actually downloaded: a union whose
    /// boolean geometry computed joins the resolved file meshes (same upload
    /// path as a `MeshPart`), one that did not gets a `Part` per recovered
    /// additive piece instead, and either way its fallback box is hidden.
    ///
    /// Must run after [`Scene::resolve_file_meshes`] (which replaces the
    /// resolved set this appends to) and before [`Scene::resolve_materials`],
    /// which is what re-reads the material slot of everything added here.
    /// Always safe to call with an empty or partial map: anything that fails
    /// to resolve simply leaves its box alone.
    ///
    /// Safe to call again every tick of a streaming load, which is what one
    /// does: `assets` need only carry the bytes of what has not been carved
    /// yet, and a union already merged in is ignored however many times
    /// `union::resolve` answers for it again, see `union::Merged::absorb`,
    /// without which a failed boolean's recovered pieces would be appended to
    /// the parts a second time.
    pub(crate) fn resolve_unions(
        &mut self,
        assets: HashMap<AssetRef, Vec<u8>>,
        evaluations: &mut UnionEvaluations,
    ) {
        let resolution = union::resolve(
            &self.union_plan,
            &assets,
            &self.database,
            &mut self.materials,
            evaluations,
        );
        self.unions_resolved.refresh(&self.resolved_file_meshes);
        self.unions_resolved.absorb(resolution);
        // `push_part`, not a raw extend: `self.standing` has to know every
        // one of these by referent too, the same as any other part, or a
        // later edit of one (`Scene::resync_part`) finds nothing standing
        // for it.
        for piece in std::mem::take(&mut self.unions_resolved.fresh_parts) {
            self.push_part(piece);
        }
        self.apply_resolved_unions();
    }

    /// Appends `part`, keeping [`Scene::standing`] in step: a part that is
    /// not its referent's own box is one of a failed union's recovered
    /// pieces (see `union::tree`), which stand under the same referent as
    /// the box they fill.
    pub(super) fn push_part(&mut self, part: Part) {
        let index = self.parts.len();
        let standing = self.standing.entry(part.referent()).or_default();
        match part.id.is_whole() {
            true => standing.whole = Some(index),
            false => standing.pieces += 1,
        }
        self.parts.push(part);
    }
}

/// Every `ViewportFrame` on screens and canvases, for a caller that has the
/// rest of the scene to read meanwhile.
fn viewports_of(
    screens: &mut [GuiScreen],
    canvases: &mut Canvases,
    apply: &mut impl FnMut(&mut GuiViewport),
) {
    for screen in screens {
        screen.viewports(apply);
    }
    for gui in canvases.iter_mut() {
        gui.viewports(apply);
    }
}

/// Builds the model matrix of a part: its CFrame, then its shape's offset (if
/// any) in the part's own frame, then the shape's size as a scale.
///
/// Returns `None` when either CFrame or size is missing: we cannot draw a part
/// without both its position and its extent.
fn build_part(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    referent: Ref,
    materials: &mut Catalog,
) -> Option<Part> {
    let instance = dom.get(referent)?;
    let properties = instance.properties();

    let Some(Variant::Vector3(size)) = properties.get("size") else {
        return None;
    };
    let Some(Variant::CFrame(cframe)) = properties.get("CFrame") else {
        return None;
    };
    let size = Vec3::new(size.x, size.y, size.z);
    let transform = cframe_matrix(cframe);
    // A NaN or infinite placement (a script's 0/0) is not drawn: Roblox
    // shows nothing there either, and every bound and fit downstream would
    // inherit the NaN.
    if !transform.is_finite() || !size.is_finite() {
        return None;
    }
    let geometry = shape::resolve(dom, database, instance, size);

    let mut part = assemble_part(
        properties,
        database,
        materials,
        geometry,
        transform,
        PartId::whole(referent),
    );
    // A union with no geometry anywhere, or a part wearing a deprecated
    // `SpecialMesh` type, draws nothing in Studio; a box in its place would
    // be invented.
    part.suppressed =
        union::is_empty(dom, database, referent) || shape::draws_nothing(dom, instance);
    Some(part)
}

/// The debug label `build_part` (via `shape::resolve`) would give `referent`'s
/// shape, read the same way the real render path does: off the instance's own
/// `size` (`None` when it's missing, matching `build_part`). A narrow, `pub`
/// bridge so `rbx_studio`'s Part-insert tests can assert against the exact
/// render-time shape instead of duplicating the `Enum.PartType`/class mapping
/// `ShapeKind` itself stays crate-private, since its `Truss` variant carries
/// `crate::shapes`-private fields.
pub fn resolved_shape_label(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    referent: Ref,
) -> Option<&'static str> {
    let instance = dom.get(referent)?;
    let Some(Variant::Vector3(size)) = instance.properties().get("size") else {
        return None;
    };
    let size = Vec3::new(size.x, size.y, size.z);
    Some(match shape::resolve(dom, database, instance, size).kind {
        ShapeKind::Box => "Box",
        ShapeKind::Ball => "Ball",
        ShapeKind::CylinderX => "CylinderX",
        ShapeKind::CylinderY => "CylinderY",
        ShapeKind::Wedge => "Wedge",
        ShapeKind::CornerWedge => "CornerWedge",
        ShapeKind::Truss { .. } => "Truss",
    })
}

/// The tail of [`build_part`] once placement and shape are known; also how a
/// union's recovered leaf becomes a part, whose `cframe` is composed from its
/// operation tree rather than read off any instance.
pub(super) fn assemble_part(
    properties: &rbx_dom::Properties,
    database: &ReflectionDatabase,
    materials: &mut Catalog,
    geometry: shape::Geometry,
    cframe: Mat4,
    id: PartId,
) -> Part {
    let color = match properties.get("Color3uint8") {
        Some(&Variant::Color3uint8 { r, g, b }) => [r, g, b],
        _ => FALLBACK_COLOR,
    };
    let material = materials.slot_for(properties, database);
    let transform = geometry.model(cframe);

    Part {
        kind: geometry.kind,
        material,
        transform,
        color: color.map(|channel| srgb_to_linear(f32::from(channel) / 255.0)),
        alpha: alpha(properties, material.kind),
        reflectance: number(properties.get("Reflectance")).clamp(0.0, 1.0),
        surfaces: match geometry.kind {
            ShapeKind::Box => surfaces(properties),
            _ => 0,
        },
        casts_shadow: casts_shadow(properties),
        size: geometry.size,
        offset: geometry.offset,
        id,
        suppressed: false,
        isolated_out: false,
    }
}

/// `1 - Transparency`, faded further by `LocalTransparencyModifier`: the
/// client's own see-through, on parts and decals alike (a character up close
/// to the camera, a wall in the way).
pub(crate) fn opacity(properties: &rbx_dom::Properties) -> f32 {
    let shown = |name| 1.0 - number(properties.get(name)).clamp(0.0, 1.0);
    shown("Transparency") * shown("LocalTransparencyModifier")
}

/// The [`opacity`] a part is drawn with, except on a ForceField: Roblox draws one as a shell however solid the part claims
/// to be, so it is capped at half-opaque, which also routes it through the
/// renderer's blended pass, a file mesh's as much as a box's.
pub(super) fn alpha(properties: &rbx_dom::Properties, kind: Kind) -> f32 {
    let alpha = opacity(properties);
    match kind {
        Kind::ForceField => alpha.min(FORCE_FIELD_ALPHA),
        _ => alpha,
    }
}

/// `BasePart.CastShadow`, which Studio only serializes when a builder has turned
/// it off: its absence means the part casts, like everything else in a place.
/// A block's six `*Surface` properties packed three bits a face, in
/// `Enum.NormalId` order (Right, Top, Back, Left, Bottom, Front), for
/// `material.wgsl`'s `surface_relief`. Only the patterns the real client
/// paints on a face are kept (Glue, Weld, Studs, Inlet, Universal); Smooth,
/// the hinges and motors are left flat. The real client paints them on
/// Plastic only: a SmoothPlastic or Metal floor saved with studded tops
/// shows none.
fn surfaces(properties: &rbx_dom::Properties) -> u32 {
    const PLASTIC: u32 = 256;
    if properties
        .get("Material")
        .is_some_and(|m| !matches!(m, Variant::Enum(PLASTIC)))
    {
        return 0;
    }
    const FACES: [&str; 6] = [
        "RightSurface",
        "TopSurface",
        "BackSurface",
        "LeftSurface",
        "BottomSurface",
        "FrontSurface",
    ];
    FACES
        .iter()
        .enumerate()
        .fold(0, |packed, (face, name)| match properties.get(name) {
            Some(&Variant::Enum(kind @ 1..=5)) => packed | kind << (3 * face),
            _ => packed,
        })
}

pub(super) fn casts_shadow(properties: &rbx_dom::Properties) -> bool {
    !matches!(properties.get("CastShadow"), Some(Variant::Bool(false)))
}

/// A `BasePart` float property, or 0 when the file leaves it out, which is what
/// both `Transparency` and `Reflectance` mean by their absence.
fn number(value: Option<&Variant>) -> f32 {
    let value = match value {
        Some(Variant::Float32(value)) => *value,
        Some(Variant::Float64(value)) => *value as f32,
        _ => return 0.0,
    };
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

/// Converts a CFrame to a column-major model matrix for glam.
///
/// CFrameData stores rotation in row-major order (R[i][j] at `rotation[i*3+j]`).
/// Roblox applies `R * local_point + position`, so each glam column must hold one column of R,
/// not one row: this ensures the rotation encodes the correct basis vectors.
pub(crate) fn cframe_matrix(cframe: &CFrameData) -> Mat4 {
    let r = cframe.rotation;
    let position = cframe.position;

    Mat4::from_cols(
        Vec4::new(r[0], r[3], r[6], 0.0),
        Vec4::new(r[1], r[4], r[7], 0.0),
        Vec4::new(r[2], r[5], r[8], 0.0),
        Vec4::new(position.x, position.y, position.z, 1.0),
    )
}

// Colors come out of a place file in sRGB while the render targets are `*Srgb`
// formats, which re-encode on write: shading has to happen on linearized values.
pub(crate) fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// The inverse of [`srgb_to_linear`], for a linear colour that has to be
/// stored in 8 bits again without banding in the darks: a gradient's ramp
/// texture, an export's baked image.
pub(crate) fn linear_to_srgb(value: f32) -> f32 {
    if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

/// Checks if an instance is renderable: a BasePart that is not Terrain.
pub(crate) fn is_drawable(dom: &WeakDom, database: &ReflectionDatabase, referent: Ref) -> bool {
    dom.get(referent).is_some_and(|instance| {
        instance.class() != EXCLUDED_CLASS
            && database.is_subclass_of(instance.class(), PART_ANCESTOR)
    })
}

pub(crate) fn descendants(dom: &WeakDom) -> impl Iterator<Item = Ref> + '_ {
    walk(dom, dom.root_refs().to_vec())
}

/// `root` and everything under it, in the same pre-order as [`descendants`].
pub(crate) fn descendants_of(dom: &WeakDom, root: Ref) -> impl Iterator<Item = Ref> + '_ {
    walk(dom, vec![root])
}

fn walk(dom: &WeakDom, mut pending: Vec<Ref>) -> impl Iterator<Item = Ref> + '_ {
    std::iter::from_fn(move || {
        let referent = pending.pop()?;
        if let Some(instance) = dom.get(referent) {
            pending.extend_from_slice(instance.children());
        }
        Some(referent)
    })
}

pub(super) const WORKSPACE_CLASS: &str = "Workspace";

/// Every descendant of the DOM's `Workspace` service, `Workspace` itself
/// included, real Studio only ever draws what is actually parented under it,
/// so a `Part` staged in `ServerStorage`/`ReplicatedStorage`/etc. (extremely
/// common in real places: spare parts, templates, tool prefabs) must never
/// reach the renderer. Locates `Workspace` the same way `Lighting::from_dom`
/// locates the `Lighting` service, rather than walking the whole DOM and
/// filtering.
///
/// What a `ViewportFrame` holds is left out, see [`FRAMED_CLASS`].
///
/// A file missing its `Workspace` (a bare `.rbxm` model, say) yields an empty
/// iterator: there is nothing to draw.
pub(crate) fn workspace_descendants<'a>(
    dom: &'a WeakDom,
    database: &ReflectionDatabase,
) -> impl Iterator<Item = Ref> + 'a {
    let root = dom.root_refs().iter().copied().find(|&referent| {
        dom.get(referent)
            .is_some_and(|instance| database.is_subclass_of(instance.class(), WORKSPACE_CLASS))
    });

    let mut pending: Vec<Ref> = root.into_iter().collect();
    std::iter::from_fn(move || {
        let referent = pending.pop()?;
        if let Some(instance) = dom.get(referent) {
            if instance.class() != FRAMED_CLASS {
                pending.extend_from_slice(instance.children());
            }
        }
        Some(referent)
    })
}

/// What sits under one is drawn inside it and nowhere else, wherever it is
/// in the tree: a `SurfaceGui` on a wall showing a model would stand that
/// model in the street as well.
pub(super) const FRAMED_CLASS: &str = "ViewportFrame";

#[cfg(test)]
#[path = "scene/tests.rs"]
mod tests;
