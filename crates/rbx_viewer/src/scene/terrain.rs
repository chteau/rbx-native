//! The place's smooth terrain: `Workspace.Terrain`'s voxels decoded from
//! `SmoothGrid`, the tint of each material from `MaterialColors`, and how its
//! water looks.
//!
//! Pure DOM extraction; the chunk meshes are built and uploaded by
//! `renderer::terrain`. A `SmoothGrid` this cannot read draws no terrain and
//! says why, rather than guessing at bytes.

use std::collections::{BTreeSet, HashMap};

use glam::Vec3;
use rbx_dom::{Blob, Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;
use rbx_terrain::{ChunkKey, Material, MaterialColors, Palette, VoxelGrid, VOXEL_STUDS};

use rbx_materials::Face;

use super::material::{Catalog, Kind, Slot, VariantAlpha};
use super::props::{bool_or, float_or, linear_color_or, vector3_or, Properties};
use super::Bounds;

pub(crate) const TERRAIN_CLASS: &str = "Terrain";

/// Ground of a slot that was reset: Studio draws it glowing magenta.
const INVALID: Slot = Slot {
    layer: 0,
    kind: Kind::Neon,
    studs_per_tile: rbx_materials::DEFAULT_STUDS_PER_TILE,
    alpha: VariantAlpha::Ignored,
    organic: false,
    stands_in: false,
};
const INVALID_COLOR: [u8; 3] = [0xff, 0x00, 0xfe];

/// How the place's water looks: `Terrain`'s Water* properties.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Water {
    /// Linear.
    pub(crate) color: [f32; 3],
    pub(crate) transparency: f32,
    pub(crate) reflectance: f32,
    pub(crate) wave_size: f32,
    pub(crate) wave_speed: f32,
}

/// `Terrain.Decoration`'s animated grass, and the wind it sways in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Grass {
    pub(crate) enabled: bool,
    /// `GrassLength`, 0.1 to 1.
    pub(crate) length: f32,
    /// `Workspace.GlobalWind`, in studs per second.
    pub(crate) wind: Vec3,
}

pub(crate) struct Terrain {
    pub(crate) referent: Ref,
    /// The `SmoothGrid` bytes `grid` was decoded from, so a write that left
    /// them alone (a colour edit) skips the decode and the diff.
    source: Blob,
    /// Where each chunk sits in `source`, so the next write decodes only the
    /// chunks whose bytes changed (see [`Terrain::resync`]).
    index: rbx_terrain::smooth_grid::Index,
    pub(crate) grid: VoxelGrid,
    /// What each slot of the voxels is made of, and its colour.
    pub(crate) palette: Palette,
    /// The last [`Terrain::resync`] found other slots.
    repaved: bool,
    pub(crate) water: Water,
    pub(crate) grass: Grass,
    /// The texture-array slot each solid material present draws with.
    slots: HashMap<Material, [Slot; 3]>,
    /// Which generation of the built-in materials those are.
    set: rbx_materials::Set,
    /// Why the voxels could not be read, when they could not.
    pub(crate) error: Option<String>,
}

/// The `Terrain` directly under `Workspace`, the only one Roblox draws.
pub(crate) fn find(dom: &WeakDom) -> Option<Ref> {
    // A service, so a root in all but a hand-built tree: the walk of
    // everything is the fallback, not the way there. A game writes to
    // `Workspace` all the time, and each write asks this.
    let is_workspace = |&r: &Ref| dom.get(r).is_some_and(|i| i.class() == "Workspace");
    let workspace = (dom.root_refs().iter().copied())
        .find(is_workspace)
        .or_else(|| super::descendants(dom).find(is_workspace))?;
    dom.get(workspace)?
        .children()
        .iter()
        .copied()
        .find(|&child| dom.get(child).is_some_and(|i| i.class() == TERRAIN_CLASS))
}

/// The bytes of a `BinaryString` property, whichever variant the reader
/// chose for it (valid UTF-8 comes back as a `String`).
pub(crate) fn blob<'a>(properties: &'a Properties, key: &str) -> Option<&'a [u8]> {
    match properties.get(key)? {
        Variant::String(text) => Some(text.as_bytes()),
        Variant::Unknown { raw, .. } => Some(raw),
        _ => None,
    }
}

/// The voxels, sharing the DOM's own bytes where it can.
fn ground(properties: &Properties) -> Blob {
    match properties.get("SmoothGrid") {
        Some(Variant::Unknown { raw, .. }) => raw.clone(),
        _ => blob(properties, "SmoothGrid").unwrap_or_default().into(),
    }
}

impl Terrain {
    /// The terrain `dom` has, or `None` without one. `before` is the ground
    /// an earlier scene of the same place held: what is still the same in
    /// it is taken over instead of read again.
    pub(crate) fn plan(
        dom: &WeakDom,
        database: &ReflectionDatabase,
        catalog: &mut Catalog,
        before: Option<Terrain>,
    ) -> Option<Terrain> {
        let referent = find(dom)?;
        let properties = dom.get(referent)?.properties();
        if let Some(mut terrain) = before.filter(|before| before.referent == referent) {
            terrain.resync(properties);
            terrain.grass.wind = read_wind(dom);
            // Layers are the catalog's, and this one is new.
            terrain.slots.clear();
            terrain.set = catalog.set();
            terrain.claim_slots(catalog, database, None);
            return Some(terrain);
        }
        let source = ground(properties);
        let mut grid = VoxelGrid::new();
        let (index, error) = match apply_blob(&mut grid, &source, &[], &[]) {
            Ok(index) => (index, None),
            Err(error) => (Vec::new(), Some(error)),
        };
        grid.take_dirty();
        let mut terrain = Terrain {
            referent,
            source,
            index,
            grid,
            palette: read_palette(properties),
            repaved: false,
            water: read_water(properties),
            grass: read_grass(properties, read_wind(dom)),
            slots: HashMap::new(),
            set: catalog.set(),
            error,
        };
        terrain.claim_slots(catalog, database, None);
        Some(terrain)
    }

    /// Re-reads the terrain from its (edited) `properties`, answering which
    /// chunks need new meshes. A colour or water edit needs none.
    pub(crate) fn resync(&mut self, properties: &Properties) -> BTreeSet<ChunkKey> {
        let palette = read_palette(properties);
        // Colours alone are read where they are drawn.
        let made_of = |p: &Palette, m| p.look(m).map(|l| (l.base, l.variant.clone()));
        self.repaved = Material::slots().any(|m| made_of(&palette, m) != made_of(&self.palette, m));
        self.palette = palette;
        self.water = read_water(properties);
        self.grass = read_grass(properties, self.grass.wind);
        let source = ground(properties);
        // The very same bytes for as long as nobody touches the ground: a big
        // map's are megabytes, and a game may change the water every frame.
        if source.shares(&self.source) {
            return BTreeSet::new();
        }
        if source == self.source {
            self.source = source;
            return BTreeSet::new();
        }
        match apply_blob(&mut self.grid, &source, &self.source, &self.index) {
            Ok(index) => {
                self.index = index;
                self.error = None;
            }
            Err(error) => {
                self.grid.clear();
                self.index = Vec::new();
                self.error = Some(error);
            }
        }
        self.source = source;
        self.grid.take_dirty()
    }

    /// An editor's live preview of chunks it is still changing: put straight
    /// into the grid, without a `SmoothGrid` round trip, answering the chunks
    /// to re-mesh. The finished write lands later through [`Terrain::resync`],
    /// which then finds those chunks already in place.
    pub(crate) fn preview(
        &mut self,
        chunks: Vec<(ChunkKey, Option<std::sync::Arc<rbx_terrain::Cells>>)>,
    ) -> BTreeSet<ChunkKey> {
        for (key, cells) in chunks {
            self.grid.replace_chunk(key, cells);
        }
        self.grid.take_dirty()
    }

    /// Gives every solid material the grid holds a texture-array layer,
    /// through the same catalog parts use, so a `MaterialService` override
    /// of Grass repaints terrain grass too. Returns whether any layer was
    /// new to the catalog (which a running renderer cannot add on the fly).
    /// `within` limits the look to the chunks an edit changed; a material
    /// already claimed stays claimed, so only new ones matter.
    pub(crate) fn claim_slots(
        &mut self,
        catalog: &mut Catalog,
        database: &ReflectionDatabase,
        within: Option<&BTreeSet<ChunkKey>>,
    ) -> bool {
        let before = catalog.layers();
        let present = self.grid.materials_in(within);
        for material in Material::slots().filter(|m| m.is_solid() && present[usize::from(m.slot())])
        {
            let Some(look) = self.palette.look(material) else {
                self.slots.remove(&material);
                continue;
            };
            let mut properties = rbx_dom::Properties::from([(
                "Material".into(),
                Variant::Enum(look.base.enum_value()),
            )]);
            if !look.variant.is_empty() {
                let variant = Variant::String(look.variant.as_str().into());
                properties.insert("MaterialVariantSerialized".into(), variant);
            }
            let base = look.base.name();
            let part = catalog.slot_for(&properties, database);
            // A variant standing in for the material covers every face.
            let built_in = catalog.is_built_in(part.layer, base);
            let faces = Face::ALL.map(|face| {
                let own = built_in.then(|| catalog.ground_slot(base, face));
                own.flatten().unwrap_or(part)
            });
            self.slots.insert(material, faces);
        }
        catalog.layers() > before
    }

    /// The slots `material` draws its top, sides and underside with right
    /// now (plastic until their packs arrive, see `Catalog::slot`).
    pub(crate) fn slots(&self, catalog: &Catalog, material: Material) -> [Slot; 3] {
        if material.is_solid() && self.palette.look(material).is_none() {
            return [INVALID; 3];
        }
        let Some(claimed) = self.slots.get(&material) else {
            return [catalog.slot(0); 3];
        };
        let base = self.palette.base(material);
        let slots = claimed.map(|claimed| {
            let mut slot = catalog.slot(claimed.layer);
            // Roblox's own materials never show their repeat on terrain,
            // though they do on parts. A variant's pattern is its author's.
            slot.organic |= Self::is_loose(base) && catalog.is_ground(claimed.layer, base.name());
            slot
        });
        // All three are coloured the way the top is, which goes wrong for one
        // whose picture is ours, or not there yet, where the top's isn't.
        let top = slots[0];
        slots.map(
            |slot| match top.stands_in || slot.stands_in || slot.kind != top.kind {
                true => top,
                false => slot,
            },
        )
    }

    /// The slot water draws with: no texture pack (Roblox's water is
    /// procedural), its own shading kind.
    pub(crate) fn water_slot(&self) -> Slot {
        Slot {
            layer: 0,
            kind: Kind::Water,
            studs_per_tile: rbx_materials::DEFAULT_STUDS_PER_TILE,
            alpha: VariantAlpha::Ignored,
            organic: false,
            stands_in: false,
        }
    }

    /// What `material` drawn with `slot` is coloured by: its linear tint, or
    /// how to turn a picture of its own to the place's colour.
    pub(crate) fn tint_for(&self, material: Material, slot: Slot) -> [f32; 3] {
        let base = self.palette.base(material);
        if slot.kind == Kind::Neon {
            return self.tint(material);
        }
        if slot.alpha != VariantAlpha::Recolored {
            let gain = crate::look::on_ground(base.name(), self.set, slot.stands_in);
            let tint = self.tint(material);
            return std::array::from_fn(|c| tint[c] * gain[c]);
        }
        let drawn_for = MaterialColors::BEFORE_2022.get(base);
        recolor(self.color(material), drawn_for)
    }

    /// The linear colour of the blades standing on `material`, whose ground is
    /// drawn with `slot`: the ground's own, or over a picture recoloured to the
    /// place's colour, [`BLADE`] taken through the same change. A pure red
    /// comes out pink and a pure green leans to yellow, like the ground.
    pub(crate) fn blade_tint(&self, material: Material, slot: Slot) -> [f32; 3] {
        if slot.alpha != VariantAlpha::Recolored {
            return self.tint(material);
        }
        recolored(self.tint_for(material, slot), BLADE)
            .map(|c| super::srgb_to_linear(c.clamp(0.0, 1.0)))
    }

    /// The linear tint `material` is drawn with.
    pub(crate) fn tint(&self, material: Material) -> [f32; 3] {
        self.color(material)
            .map(|c| super::srgb_to_linear(f32::from(c) / 255.0))
    }

    fn color(&self, material: Material) -> [u8; 3] {
        match self.palette.look(material) {
            Some(look) => look.color,
            None if material.is_solid() => INVALID_COLOR,
            None => [0; 3],
        }
    }

    /// The slots grass grows on, as a bit each: every one made of Grass.
    pub(crate) fn grassy(&self) -> u64 {
        Material::slots()
            .filter(|m| {
                self.palette
                    .look(*m)
                    .is_some_and(|l| l.base == Material::Grass)
            })
            .fold(0, |bits, m| bits | 1 << m.slot())
    }

    /// The extent the stored chunks span, in studs: loose by up to a chunk,
    /// but read without walking every voxel of a large map.
    pub(crate) fn extent(&self) -> Option<Bounds> {
        let (min, max) = self.grid.chunk_bounds()?;
        if self.grid.is_empty() {
            return None;
        }
        Some(Bounds {
            min: Vec3::from(min.map(|v| v as f32 * VOXEL_STUDS)),
            max: Vec3::from(max.map(|v| v as f32 * VOXEL_STUDS)),
        })
    }

    /// Whether `material` has no laid pattern an organic tiling would break up.
    fn is_loose(material: Material) -> bool {
        !matches!(
            material,
            Material::Brick | Material::Cobblestone | Material::Pavement | Material::WoodPlanks
        )
    }

    #[cfg(test)]
    pub(crate) fn has_water(&self) -> bool {
        self.grid
            .voxels()
            .any(|(_, cell)| cell.water_fraction() > 0.0)
    }
}

/// Brings `grid` in line with the `SmoothGrid` bytes `new`, given the bytes
/// (`old`) and index it last followed: only chunks whose bytes differ are
/// decoded, and only voxels that differ dirty a mesh. Answers the new index.
fn apply_blob(
    grid: &mut VoxelGrid,
    new: &[u8],
    old: &[u8],
    old_index: &[(ChunkKey, std::ops::Range<usize>)],
) -> Result<rbx_terrain::smooth_grid::Index, String> {
    use rbx_terrain::smooth_grid;
    let index = if new.is_empty() {
        Vec::new()
    } else {
        smooth_grid::index(new).map_err(|error| error.to_string())?
    };
    let previous: HashMap<ChunkKey, &std::ops::Range<usize>> =
        old_index.iter().map(|(key, range)| (*key, range)).collect();
    let mut present = std::collections::HashSet::new();
    for (key, range) in &index {
        present.insert(*key);
        let same = previous
            .get(key)
            .is_some_and(|before| old.get((*before).clone()) == new.get(range.clone()));
        if same {
            continue;
        }
        let cells =
            smooth_grid::decode_chunk(new, range.clone()).map_err(|error| error.to_string())?;
        grid.replace_chunk(*key, Some(cells));
    }
    // Chunks the new bytes no longer hold, and any a preview added that the
    // write did not keep.
    let stale: Vec<ChunkKey> = grid
        .chunk_keys()
        .filter(|key| !present.contains(key))
        .collect();
    for key in stale {
        grid.replace_chunk(key, None);
    }
    Ok(index)
}

fn read_palette(properties: &Properties) -> Palette {
    let colors = blob(properties, "MaterialColors").and_then(MaterialColors::decode);
    let materials = blob(properties, "Materials").unwrap_or_default();
    Palette::new(colors.unwrap_or_default(), materials)
}

fn read_grass(properties: &Properties, wind: Vec3) -> Grass {
    Grass {
        // What a fresh place stores; a file without them predates grass.
        enabled: bool_or(properties, "Decoration", true),
        length: float_or(properties, "GrassLength", 0.7).clamp(0.1, 1.0),
        wind,
    }
}

/// `GlobalWind` lives on `Workspace`; an edit to it re-reads the terrain
/// (see `Patcher::present`), which with its voxels unchanged reads nothing
/// else.
pub(crate) fn read_wind(dom: &WeakDom) -> Vec3 {
    find(dom)
        .and_then(|terrain| dom.get(dom.parent(terrain)?))
        .map_or(Vec3::ZERO, |workspace| {
            vector3_or(workspace.properties(), "GlobalWind", Vec3::ZERO)
        })
}

fn read_water(properties: &Properties) -> Water {
    Water {
        // Roblox's defaults, as a fresh place stores them.
        color: linear_color_or(
            properties,
            "WaterColor",
            [12.0 / 255.0, 84.0 / 255.0, 92.0 / 255.0],
        ),
        transparency: float_or(properties, "WaterTransparency", 0.3).clamp(0.0, 1.0),
        reflectance: float_or(properties, "WaterReflectance", 1.0).clamp(0.0, 1.0),
        wave_size: float_or(properties, "WaterWaveSize", 0.15).clamp(0.0, 1.0),
        wave_speed: float_or(properties, "WaterWaveSpeed", 10.0).clamp(0.0, 100.0),
    }
}

impl super::Scene {
    /// See [`Terrain::preview`]; `None` with no terrain to preview into.
    pub(crate) fn preview_terrain(
        &mut self,
        chunks: Vec<(ChunkKey, Option<std::sync::Arc<rbx_terrain::Cells>>)>,
    ) -> Option<BTreeSet<ChunkKey>> {
        let keys = self.terrain.as_mut()?.preview(chunks);
        if !keys.is_empty() {
            self.extent_stale = true;
        }
        Some(keys)
    }

    /// Brings the terrain in line with `dom` after an edit to the `Terrain`
    /// instance, answering the chunks to re-mesh. A material the place had
    /// never drawn takes a new layer in the catalog, which the renderer has
    /// to be given before it draws them.
    pub(crate) fn resync_terrain(
        &mut self,
        dom: &WeakDom,
        database: &ReflectionDatabase,
    ) -> BTreeSet<ChunkKey> {
        let changed = match (find(dom), self.terrain.as_mut()) {
            (Some(referent), Some(terrain)) if terrain.referent == referent => {
                let properties = dom.get(referent).map(|i| i.properties());
                let (grassy, palette) = (terrain.grassy(), terrain.palette.clone());
                let mut changed = properties.map(|p| terrain.resync(p)).unwrap_or_default();
                terrain.grass.wind = read_wind(dom);
                let within = (!terrain.repaved).then_some(&changed);
                terrain.claim_slots(&mut self.materials, database, within);
                if terrain.grassy() != grassy || terrain.palette.differs_in_base(&palette) {
                    // What a slot is made of shapes its ground, and the blades
                    // are scattered with the meshes.
                    changed.extend(rbx_terrain::mesh::meshable_chunks(&terrain.grid));
                }
                changed
            }
            (found, _) => {
                let mut changed = self
                    .terrain
                    .take()
                    .map(|old| rbx_terrain::mesh::meshable_chunks(&old.grid))
                    .unwrap_or_default();
                if found.is_some() {
                    self.terrain = Terrain::plan(dom, database, &mut self.materials, None);
                    if let Some(terrain) = &self.terrain {
                        changed.extend(rbx_terrain::mesh::meshable_chunks(&terrain.grid));
                    }
                }
                changed
            }
        };
        if !changed.is_empty() {
            self.extent_stale = true;
        }
        changed
    }

    /// The ground, for the scene that takes this one's place.
    pub(crate) fn take_terrain(&mut self) -> Option<Terrain> {
        self.terrain.take()
    }
}

#[cfg(test)]
mod tests;

/// The most a picture is brightened or its colour strengthened. Mud and
/// Basalt, the two darkest, stop at twice their own brightness in the real
/// client however light their colour is.
const MOST: f32 = 2.0;

/// How the ground of before 2022 takes a colour: its brightness against the
/// brightness of the colour it was `drawn_for`, then what its chroma is
/// multiplied by, as a turn of the hue (a cosine and a sine, scaled by the
/// saturation). Fitted to all 21 materials filmed on the real client in three
/// colours each: the ones they were drawn for, light ones and plain grey.
fn recolor(color: [u8; 3], drawn_for: [u8; 3]) -> [f32; 3] {
    let ([hue, saturation, value], [own_hue, own_saturation, own_value]) =
        (hsv(color), hsv(drawn_for));
    let ratio = |new: f32, own: f32| (new / own.max(1.0 / 255.0)).min(MOST);
    let brightness = ratio(value, own_value);
    let chroma = brightness * ratio(saturation, own_saturation);
    let (sin, cos) = ((hue - own_hue) * std::f32::consts::TAU).sin_cos();
    [brightness, chroma * cos, chroma * sin]
}

/// The blades' colour on ground in the colour it was drawn for, in sRGB:
/// fitted with [`recolor`] to Studio's in seven colours of ground.
const BLADE: [f32; 3] = [104.0 / 255.0, 114.0 / 255.0, 44.0 / 255.0];

/// `recolored_albedo` in `material.wgsl`, for one sRGB colour and into sRGB.
fn recolored([brightness, along, across]: [f32; 3], picture: [f32; 3]) -> [f32; 3] {
    let luma = |c: [f32; 3]| c[0] * 0.25 + c[1] * 0.5 + c[2] * 0.25;
    let light = luma(picture);
    let [r, g, b] = picture.map(|c| c - light);
    let side = across / 3f32.sqrt();
    let turned = [
        r * along + (b - g) * side,
        g * along + (r - b) * side,
        b * along + (g - r) * side,
    ];
    let level = light * brightness - luma(turned);
    turned.map(|c| level + c)
}

/// Hue, saturation and value, 0 to 1 each.
fn hsv(color: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = color.map(|c| f32::from(c) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let spread = max - min;
    if spread <= 0.0 {
        return [0.0, 0.0, max];
    }
    let sixth = if max == r {
        (g - b) / spread
    } else if max == g {
        (b - r) / spread + 2.0
    } else {
        (r - g) / spread + 4.0
    };
    [(sixth / 6.0).rem_euclid(1.0), spread / max, max]
}
