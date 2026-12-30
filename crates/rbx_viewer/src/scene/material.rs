//! What a part is made of: the built-in texture pack behind its
//! `Enum.Material`, or the `MaterialVariant` a place substituted for it.
//!
//! Pure DOM extraction, like `scene::filemesh`: the assets named here are
//! downloaded by `crate::assets` and uploaded by `renderer::material`. Every
//! distinct material in a scene becomes one [`Slot`], whose `layer` is the
//! texture-array layer the renderer gives it.
//!
//! A `MeshPart` wearing a `SurfaceAppearance` still gets a slot here, its
//! `Kind` is what keeps Neon and ForceField procedural, but none of its maps
//! are projected: see `scene::filemesh::appearance`.

use crate::hash::FastSet;
use std::collections::HashMap;
use std::sync::Arc;

use crate::assets::Image;
use crate::textures::asset_uri;
use rbx_assets::AssetRef;
use rbx_dom::{Ref, Variant, WeakDom};
use rbx_materials::{MapKind, Set};
use rbx_reflection::ReflectionDatabase;

mod variant;

pub use variant::set_variant_alpha_modes;
pub(crate) use variant::VariantAlpha;
use variant::{base_of, variant};

const MATERIAL_SERVICE: &str = "MaterialService";
const MATERIAL_VARIANT: &str = "MaterialVariant";
const MATERIAL_ENUM: &str = "Material";
/// What a part with no `Material` property at all is made of.
const DEFAULT_MATERIAL: &str = "Plastic";

/// How the fragment shader treats a material. The discriminants are what the
/// instance buffer carries, so they have to match the `KIND_*` constants in
/// `renderer/material.wgsl`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Untextured: the part's own colour with Roblox's plastic constants, which
    /// is also where anything whose texture pack failed to download lands.
    Plastic = 0,
    Textured = 1,
    Neon = 2,
    ForceField = 3,
    Glass = 4,
    /// Terrain water: no pack, a procedural rippling surface that bends what
    /// is under it the way glass does.
    Water = 5,
}

/// One scene material, as the instance buffer carries it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Slot {
    pub(crate) layer: u32,
    pub(crate) kind: Kind,
    pub(crate) studs_per_tile: f32,
    pub(crate) alpha: VariantAlpha,
    /// Tiled without a visible repeat, `Enum.MaterialPattern.Organic`.
    pub(crate) organic: bool,
    /// Drawn with our picture because Roblox's couldn't be had.
    pub(crate) stands_in: bool,
}

/// Set in the kind's own byte for an organic slot, `KIND_ORGANIC` in
/// `renderer/material.wgsl`.
const KIND_ORGANIC: u32 = 0x80;

impl Slot {
    /// The kind as the shaders read it, with the pattern in its top bit.
    pub(crate) fn kind_byte(&self) -> u32 {
        self.kind as u32 | if self.organic { KIND_ORGANIC } else { 0 }
    }

    /// [`Slot::kind_byte`] and, in the byte above it, what the colour map's
    /// alpha does: `VARIANT_ALPHA_SHIFT` in `renderer/material.wgsl`.
    pub(crate) fn shading(&self) -> u32 {
        self.kind_byte() | (self.alpha as u32) << 8
    }

    /// Whether the colour map's alpha leaves holes in what wears it.
    pub(crate) fn cuts_out(&self) -> bool {
        self.alpha == VariantAlpha::Transparency
    }
}

/// The maps of one material, indexed by [`MapKind::ALL`].
pub(crate) type Maps = [Option<AssetRef>; 4];

struct Def {
    kind: Kind,
    studs_per_tile: f32,
    maps: Maps,
    alpha: VariantAlpha,
    organic: bool,
}

/// `MaterialService`: which texture set the place asks for, the variants it
/// carries, and which built-in materials they have been substituted for.
pub(super) struct Service {
    set: Set,
    /// Material name -> variant name, only where they differ (`WoodName =
    /// "MyWood"`); a service that leaves `WoodName = "Wood"` overrides nothing.
    overrides: HashMap<String, String>,
    /// Keyed by base material and name: a variant only stands in for the
    /// material it is based on, wherever it sits under the service.
    variants: HashMap<(String, String), Def>,
    /// The service and every variant in it, so a reader can tell an edit
    /// to one of them from any other.
    pub(super) referents: FastSet<Ref>,
}

/// Every distinct material a scene uses, deduplicated into texture-array layers.
pub(crate) struct Catalog {
    service: Service,
    defs: Vec<Def>,
    /// Behind `Arc`s: the same decoded pack the loader keeps across reloads
    /// (see `load::Resident`), not a copy of it per scene.
    images: HashMap<AssetRef, Arc<Image>>,
}

impl Slot {
    /// The plain plastic every part falls back to: layer 0, which the renderer
    /// always fills with neutral maps.
    pub(crate) fn plastic() -> Self {
        Slot {
            layer: 0,
            kind: Kind::Plastic,
            studs_per_tile: rbx_materials::DEFAULT_STUDS_PER_TILE,
            alpha: VariantAlpha::Ignored,
            organic: false,
            stands_in: false,
        }
    }
}

impl Catalog {
    pub(crate) fn new(dom: &WeakDom, database: &ReflectionDatabase) -> Self {
        Self::build(dom, database, variant::alpha_modes())
    }

    /// [`Catalog::new`] with the alpha-mode switch given rather than read.
    fn build(dom: &WeakDom, database: &ReflectionDatabase, alpha_modes: bool) -> Self {
        Catalog {
            service: service(dom, database, alpha_modes),
            // Layer 0 is plastic, so an empty scene still has the fallback every
            // unresolved part points at.
            defs: vec![Def {
                kind: Kind::Plastic,
                studs_per_tile: rbx_materials::DEFAULT_STUDS_PER_TILE,
                maps: Maps::default(),
                alpha: VariantAlpha::Ignored,
                organic: false,
            }],
            images: HashMap::new(),
        }
    }

    /// The slot one part's properties ask for, adding a layer if this material
    /// has not been seen yet.
    pub(crate) fn slot_for(
        &mut self,
        properties: &rbx_dom::Properties,
        database: &ReflectionDatabase,
    ) -> Slot {
        let def = self.define(properties, database);
        self.claim(def)
    }

    /// The slot one face of the ground made of built-in material `name` asks
    /// for, `None` where that is the one a part of it would.
    pub(crate) fn ground_slot(&mut self, name: &str, face: rbx_materials::Face) -> Option<Slot> {
        if crate::look::material(name).is_some() {
            return None;
        }
        let set = self.service.set;
        let material = rbx_materials::terrain(name, set, face)?;
        Some(self.claim(ground(material, set)))
    }

    fn claim(&mut self, def: Def) -> Slot {
        let layer = match self.defs.iter().position(|known| same(known, &def)) {
            Some(layer) => layer,
            None => {
                self.defs.push(def);
                self.defs.len() - 1
            }
        };

        self.slot(u32::try_from(layer).unwrap_or(0))
    }

    /// The slot one layer draws as *right now*: a textured layer whose pack
    /// has not arrived shades as plain plastic, and starts shading as itself
    /// the moment it has.
    ///
    /// Read off the layer's own maps rather than remembered, so that asking
    /// again after more of them have landed answers the newer truth. A
    /// demotion written into the definition would be permanent, and a
    /// streaming load, which asks once with nothing resolved and again with
    /// everything, would leave every material plastic forever.
    pub(crate) fn slot(&self, layer: u32) -> Slot {
        let Some(def) = self.defs.get(layer as usize) else {
            return Slot::plastic();
        };

        let kind = match def.kind {
            Kind::Textured if !self.has_maps(def) => Kind::Plastic,
            kind => kind,
        };
        // The mode describes the colour map's alpha, so without that map
        // (not downloaded yet, or never named) there is nothing for it to do.
        let color = def.maps[MapKind::Color.index()].as_ref();
        let colored = color.is_some_and(|reference| self.images.contains_key(reference));
        let ours = color.and_then(crate::look::stood_in);
        Slot {
            layer,
            kind,
            studs_per_tile: ours.map_or(def.studs_per_tile, |ours| ours.studs_per_tile),
            // Ours are pale and take the whole of the part's colour, whatever
            // the picture they stand in for does with it: ground of before
            // 2022 is a finished picture, and ours came out white as one.
            alpha: match kind {
                Kind::Textured if colored && ours.is_none() => def.alpha,
                _ => VariantAlpha::Ignored,
            },
            organic: ours.map_or(def.organic, |ours| ours.organic),
            stands_in: ours.is_some(),
        }
    }

    /// Whether a layer is the built-in material `name` rather than a variant
    /// standing in for it.
    pub(crate) fn is_built_in(&self, layer: u32, name: &str) -> bool {
        self.defs
            .get(layer as usize)
            .is_some_and(|def| same(def, &builtin(name, self.service.set)))
    }

    /// The same for the ground, whose faces may have packs of their own.
    pub(crate) fn is_ground(&self, layer: u32, name: &str) -> bool {
        let own = |face| rbx_materials::terrain(name, self.service.set, face);
        self.is_built_in(layer, name)
            || self.defs.get(layer as usize).is_some_and(|def| {
                rbx_materials::Face::ALL
                    .into_iter()
                    .filter_map(own)
                    .any(|material| same(def, &ground(material, self.service.set)))
            })
    }

    /// Whether any of a layer's maps actually decoded, with `--no-materials`,
    /// or with no network, that is none of them for every layer.
    fn has_maps(&self, def: &Def) -> bool {
        def.maps
            .iter()
            .flatten()
            .any(|reference| self.images.contains_key(reference))
    }

    /// Every map every layer needs, in first-seen order and without duplicates.
    pub(crate) fn asset_refs(&self) -> Vec<AssetRef> {
        let mut refs: Vec<AssetRef> = Vec::new();
        for reference in self.defs.iter().flat_map(|def| def.maps.iter().flatten()) {
            if !refs.contains(reference) {
                refs.push(reference.clone());
            }
        }
        refs
    }

    /// Joins the layers to whatever downloaded. A textured layer left without a
    /// map falls back to plastic, with `--no-materials`, or with no network,
    /// that is every one of them; see [`Catalog::slot`], which is where that
    /// fallback is decided rather than written down.
    pub(crate) fn resolve(&mut self, images: HashMap<AssetRef, Arc<Image>>) {
        self.images = images;
    }

    /// Which generation of the built-in materials the place asks for.
    pub(crate) fn set(&self) -> Set {
        self.service.set
    }

    pub(crate) fn layers(&self) -> usize {
        self.defs.len()
    }

    /// One layer's maps, for a caller that has to fetch them, a single-part
    /// edit naming a material the place had not used before, whose pack is
    /// not resident and has to be asked for.
    pub(crate) fn maps_of(&self, layer: u32) -> Vec<AssetRef> {
        let Some(def) = self.defs.get(layer as usize) else {
            return Vec::new();
        };
        def.maps.iter().flatten().cloned().collect()
    }

    /// Every layer's maps in layer order, `None` where a layer has no such map
    /// or its download failed, and ours where that stands in for it. This is
    /// exactly, and only, what
    /// `renderer::material` reads through [`Catalog::image`] when it uploads
    /// the texture arrays. Two catalogs answering the same thing would upload
    /// identical texels, so a scene rebuild compares this before deciding
    /// whether the arrays it already holds can stay (see
    /// `renderer::material::Materials::holds`). The kind and studs-per-tile of
    /// a layer are deliberately left out: they ride in the instance buffer,
    /// not in the arrays.
    pub(crate) fn resolved_maps(&self) -> Vec<Maps> {
        self.defs
            .iter()
            .map(|def| {
                def.maps
                    .clone()
                    .map(|map| map.filter(|reference| self.images.contains_key(reference)))
                    .map(|map| map.map(crate::look::drawn_from))
            })
            .collect()
    }

    /// The image of one layer's map, `None` where the material has no such map
    /// or it failed to download.
    pub(crate) fn image(&self, layer: usize, kind: MapKind) -> Option<&Image> {
        self.shared_image(layer, kind).map(Arc::as_ref)
    }

    /// [`Catalog::image`] as the shared handle itself, for a holder that
    /// outlives the catalog, an export's (see `crate::pick::Meshes`).
    pub(crate) fn shared_image(&self, layer: usize, kind: MapKind) -> Option<&Arc<Image>> {
        let reference = self.defs.get(layer)?.maps[kind.index()].as_ref()?;
        self.images.get(reference)
    }

    /// Builds the definition a part's `Material`/`MaterialVariantSerialized`
    /// pair stands for, without adding it to the catalog.
    fn define(&self, properties: &rbx_dom::Properties, database: &ReflectionDatabase) -> Def {
        let name = material_name(properties, database);
        match self.service.variant_for(name, properties) {
            Some(def) => Def {
                kind: def.kind,
                studs_per_tile: def.studs_per_tile,
                maps: def.maps.clone(),
                alpha: def.alpha,
                organic: def.organic,
            },
            None => builtin(name, self.service.set),
        }
    }
}

impl Service {
    /// The variant a part draws with: the one it names, else the one the
    /// service substitutes for its material. A part naming a variant wins
    /// over the service-wide substitution, which is what Studio does:
    /// `MaterialVariantSerialized` is per part. Either only counts when its
    /// `BaseMaterial` is the part's material (Studio ignores
    /// `SetBaseMaterialOverride(Wood, "BrickVariant")`), and a name nothing
    /// matches falls through to the substitution.
    fn variant_for(&self, material: &str, properties: &rbx_dom::Properties) -> Option<&Def> {
        let find = |name: &str| self.variants.get(&(material.to_owned(), name.to_owned()));
        properties
            .get("MaterialVariantSerialized")
            .and_then(asset_uri)
            .filter(|text| !text.is_empty())
            .and_then(find)
            .or_else(|| self.overrides.get(material).and_then(|name| find(name)))
    }

    /// The maps of the variant a part with these properties draws with;
    /// none for a built-in material.
    pub(super) fn variant_maps(
        &self,
        properties: &rbx_dom::Properties,
        database: &ReflectionDatabase,
    ) -> Vec<AssetRef> {
        self.variant_for(material_name(properties, database), properties)
            .map(|def| def.maps.iter().flatten().cloned().collect())
            .unwrap_or_default()
    }
}

fn material_name<'a>(
    properties: &rbx_dom::Properties,
    database: &'a ReflectionDatabase,
) -> &'a str {
    match properties.get(MATERIAL_ENUM) {
        Some(&Variant::Enum(value)) => database
            .enum_name(MATERIAL_ENUM, value)
            .unwrap_or(DEFAULT_MATERIAL),
        _ => DEFAULT_MATERIAL,
    }
}

/// The definition of a built-in material, which is a row of [`rbx_materials`]
/// turned into asset references.
fn builtin(name: &str, set: Set) -> Def {
    let Some(material) = rbx_materials::material(name, set) else {
        return Def {
            kind: Kind::Plastic,
            studs_per_tile: rbx_materials::DEFAULT_STUDS_PER_TILE,
            maps: Maps::default(),
            alpha: VariantAlpha::Ignored,
            organic: false,
        };
    };

    let kind = match material.flavor() {
        rbx_materials::Flavor::Neon => Kind::Neon,
        rbx_materials::Flavor::ForceField => Kind::ForceField,
        rbx_materials::Flavor::Glass => Kind::Glass,
        // A colour map, not "any map at all", is what makes a material textured:
        // `Plastic` ships a lone normal map, and shading it from that map's
        // colour instead of the part's `Color` would repaint every plastic part.
        rbx_materials::Flavor::Solid if material.map(MapKind::Color).is_none() => Kind::Plastic,
        rbx_materials::Flavor::Solid => Kind::Textured,
    };

    if let Some(own) = crate::look::material(material.name()) {
        return Def {
            kind,
            studs_per_tile: own.studs_per_tile,
            maps: MapKind::ALL.map(|map| crate::look::map_of(own, map)),
            alpha: VariantAlpha::Ignored,
            organic: own.organic,
        };
    }

    pack(kind, material, set)
}

/// One face of the ground, see [`rbx_materials::terrain`].
fn ground(material: &rbx_materials::Material, set: Set) -> Def {
    let mut def = pack(Kind::Textured, material, set);
    if set == Set::Legacy {
        def.alpha = VariantAlpha::Recolored;
    }
    def
}

fn pack(kind: Kind, material: &rbx_materials::Material, set: Set) -> Def {
    Def {
        kind,
        studs_per_tile: material.studs_per_tile(),
        maps: MapKind::ALL.map(|map| material.map(map).map(AssetRef::Id)),
        // Filmed on the real client over all 39 and the ground: the alpha of
        // a 2022 colour map says where the part's colour tints it, which is
        // what keeps the mortar between bricks pale.
        alpha: match set {
            Set::Current if material.map(MapKind::Color).is_some() => VariantAlpha::TintMask,
            _ => VariantAlpha::Ignored,
        },
        organic: false,
    }
}

/// Reads `MaterialService`. Roblox takes `Use2022MaterialsXml` as off unless
/// the file says otherwise, so a place without the property, or without the
/// service, has the materials of before 2022: filmed in the real client. A
/// model on its own says nothing about the place it will go in, and shows the
/// 2022 ones. `alpha_modes` is whether each variant's `AlphaMode` is honoured
/// (see [`set_variant_alpha_modes`]).
pub(super) fn service(dom: &WeakDom, database: &ReflectionDatabase, alpha_modes: bool) -> Service {
    let mut service = Service {
        set: Set::Current,
        overrides: HashMap::new(),
        variants: HashMap::new(),
        referents: FastSet::default(),
    };

    let find = |class: &str| {
        super::descendants(dom)
            .find(|&referent| dom.get(referent).is_some_and(|i| i.class() == class))
    };
    let Some(referent) = find(MATERIAL_SERVICE) else {
        if find("Workspace").is_some() {
            service.set = Set::Legacy;
        }
        return service;
    };
    let Some(instance) = dom.get(referent) else {
        return service;
    };
    service.referents.insert(referent);

    let current = instance.properties().get("Use2022MaterialsXml");
    if !matches!(current, Some(Variant::Bool(true))) {
        service.set = Set::Legacy;
    }
    for (property, value) in instance.properties() {
        let (Some(material), Variant::String(variant)) = (property.strip_suffix("Name"), value)
        else {
            continue;
        };
        // The default value of `WoodName` is "Wood": a substitution is only one
        // when it names something else.
        if variant != material && !variant.is_empty() {
            service
                .overrides
                .insert(material.to_string(), variant.clone());
        }
    }

    // Studio finds a variant anywhere under the service, a `Folder` included.
    for child in super::descendants_of(dom, referent).skip(1) {
        let Some(child_instance) = dom.get(child) else {
            continue;
        };
        if child_instance.class() != MATERIAL_VARIANT {
            continue;
        }
        service.referents.insert(child);
        let properties = child_instance.properties();
        service.variants.insert(
            (
                base_of(properties, database).to_owned(),
                child_instance.name().to_owned(),
            ),
            variant(properties, database, alpha_modes),
        );
    }

    service
}

/// `pub(super)`: a `SurfaceAppearance` serializes its own four maps under
/// exactly these names, and `scene::filemesh::appearance` reads them.
pub(super) fn property_of(kind: MapKind) -> &'static str {
    match kind {
        MapKind::Color => "ColorMap",
        MapKind::Normal => "NormalMap",
        MapKind::Metalness => "MetalnessMap",
        MapKind::Roughness => "RoughnessMap",
    }
}

/// Two definitions share a layer when they would upload the same texels and
/// shade identically.
fn same(left: &Def, right: &Def) -> bool {
    left.kind == right.kind
        && left.studs_per_tile.to_bits() == right.studs_per_tile.to_bits()
        && left.maps == right.maps
        && left.alpha == right.alpha
        && left.organic == right.organic
}

#[cfg(test)]
#[path = "material/tests.rs"]
mod tests;
