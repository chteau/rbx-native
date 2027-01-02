//! What `Terrain`'s methods do to the voxels and colours themselves: the
//! one implementation a running server (Local Run) and Edit (the command
//! bar, plugins) share. Each caller keeps its own grid and writes it back
//! to `Terrain.SmoothGrid` its own way.

use rbx_terrain::{Cell, Material, MaterialColors, Palette, VoxelGrid};

use super::shape::Shape;
use super::{ChannelMaterials, TerrainOp, TerrainReply};

/// A terrain material by `Enum.Material` name: Studio 0.751 fills, writes
/// and replaces with Grass for a material terrain has not got (TerrainEdit
/// `mapped`: Plastic, Wood, Neon, Glass, ... all land as Grass).
fn material(name: &str) -> Material {
    Material::from_name(name).unwrap_or(Material::Grass)
}

/// A material with a colour of its own (TerrainEdit `err_color_*`).
fn colored(name: &str) -> Result<Material, String> {
    match Material::from_name(name) {
        Some(Material::Air | Material::Water) => Err("Unsupported terrain material".into()),
        Some(m) => Ok(m),
        None => Err("Invalid terrain material".into()),
    }
}

/// The colours a terrain whose `MaterialColors` was never set has, which
/// are not what Studio writes into a new place (TerrainProfile `_colors`).
pub fn engine_colors() -> MaterialColors {
    const COLORS: [(&str, [u8; 3]); 21] = [
        ("WoodPlanks", [139, 109, 79]),
        ("Basalt", [30, 30, 37]),
        ("Slate", [63, 127, 107]),
        ("CrackedLava", [232, 156, 74]),
        ("Concrete", [127, 102, 63]),
        ("Limestone", [206, 173, 148]),
        ("Pavement", [148, 148, 140]),
        ("Brick", [138, 86, 62]),
        ("Cobblestone", [132, 123, 90]),
        ("Rock", [102, 108, 111]),
        ("Sandstone", [137, 90, 71]),
        ("Grass", [106, 127, 63]),
        ("LeafyGrass", [115, 132, 74]),
        ("Sand", [143, 126, 95]),
        ("Snow", [195, 199, 218]),
        ("Mud", [58, 46, 36]),
        ("Ground", [102, 92, 59]),
        ("Asphalt", [115, 123, 107]),
        ("Salt", [198, 189, 181]),
        ("Ice", [129, 194, 224]),
        ("Glacier", [101, 176, 234]),
    ];
    let mut colors = MaterialColors::default();
    for (name, rgb) in COLORS {
        if let Some(material) = Material::from_name(name) {
            colors.set(material, rgb);
        }
    }
    colors
}

/// A cell `fraction` full as the shape fills store it: the byte nearest
/// `fraction * 255` (TerrainFill: a 0.375 overlap reads back 97/256), where
/// `WriteVoxels` truncates (`Cell::with_fraction`).
fn filled(material: Material, fraction: f32) -> Cell {
    let byte = (fraction.clamp(0.0, 1.0) * 255.0).round();
    if byte <= 0.0 {
        Cell::AIR
    } else {
        Cell::new(material, byte as u8, 0)
    }
}

/// What `cell` becomes when a fill covers `fill` of it with `material`:
/// the region fill's rule (never emptier than it was), Air carving away
/// (TerrainFill `carved`: 0.75 of Air leaves 65/256).
fn merged(cell: Cell, material: Material, fill: f32) -> Option<Cell> {
    if fill <= 0.0 {
        return None;
    }
    if material == Material::Air {
        if cell.is_air() || fill < 1.0 - cell.fraction() {
            return None;
        }
        return Some(filled(cell.material, 1.0 - fill));
    }
    // A full cell of solid takes a full cell of water over; less leaves it
    // water (Swim's shelf, rock filled into the lake: its top cell, a
    // quarter rock, stays water).
    let over = fill > cell.fraction()
        || (fill >= 1.0 && cell.material == Material::Water && material != Material::Water);
    if over || cell.material == material {
        Some(filled(material, fill.max(cell.fraction())))
    } else {
        None
    }
}

/// A cell's own solid material: Air for water or nothing.
fn solid_of(cell: Cell) -> Material {
    if cell.material.is_solid() {
        cell.material
    } else {
        Material::Air
    }
}

/// The most cells a shape's bounds may hold. Studio 0.751 fills a
/// 550 x 1 x 550 cell cylinder and refuses a 550-cell-wide ball or a
/// 1000-cell cube ("Extents are too large", TerrainEdit `big_*`); where
/// between the two its limit sits was not measured, this keeps clear of
/// both.
const MAX_SHAPE: i64 = 1 << 26;

/// A channel's value of a stored byte `b` (the file's `b + 1` 256ths):
/// Studio 0.751 reads channels in 255ths (TerrainEdit `c_*`: a byte that
/// `ReadVoxels` gives as 63/256 is 63/255 here).
fn channel(b: u8) -> f64 {
    ((f64::from(b) + 1.0) / 255.0).min(1.0)
}

/// `SolidOccupancy`.
fn solid_channel(cell: Cell) -> f64 {
    if cell.material.is_solid() {
        channel(cell.occupancy)
    } else {
        0.0
    }
}

/// `LiquidOccupancy`: a water cell's fill, or the water a solid cell holds,
/// which is not capped by its solid (TerrainEdit `w_rock_on_water`: half
/// rock in a full water cell reads 0.502 solid and 1 liquid).
fn liquid_channel(cell: Cell) -> f64 {
    match cell.material {
        Material::Water => channel(cell.occupancy),
        m if m.is_solid() => f64::from(cell.liquid) / 255.0,
        _ => 0.0,
    }
}

/// A channel value as a byte of 255ths, truncated as Studio stores it
/// (TerrainEdit `writechannels`: 0.5 solid reads back 127/255).
fn channel_byte(v: f64) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 1e-6) as u8
}

/// The cell `WriteVoxelChannels` makes of a solid material, its fill and
/// the water in it. Without solid it is water alone, at most 254/255 of a
/// cell (TerrainEdit `c_liquid_over`); a full solid keeps no water.
fn from_channels(m: Material, solid: f64, liquid: f64) -> Cell {
    if solid >= 1.0 && m != Material::Air {
        return Cell::full(m);
    }
    match channel_byte(solid) {
        b if b > 0 && m != Material::Air => Cell::new(m, b - 1, channel_byte(liquid)),
        _ => match channel_byte(liquid).min(254) {
            0 => Cell::AIR,
            b => Cell::new(Material::Water, b - 1, 0),
        },
    }
}

/// What `WriteVoxels` leaves in `cell` for `m` at `occupancy` (TerrainEdit
/// `w_*`): water short of full goes into a solid cell as its liquid, a
/// solid written into a water cell keeps that water, and anything else
/// replaces the cell.
fn written(cell: Cell, m: Material, occupancy: f64) -> Cell {
    let new = Cell::with_fraction(m, occupancy as f32);
    let water = f64::from(cell.fraction());
    match (cell.material, new.material) {
        (old, Material::Water) if old.is_solid() && occupancy < 1.0 => {
            Cell::new(old, cell.occupancy, channel_byte(occupancy))
        }
        (Material::Water, new_material) if new_material.is_solid() => {
            Cell::new(new_material, new.occupancy, channel_byte(water))
        }
        _ => new,
    }
}

/// The cells from `min` (inclusive) to `max` (exclusive), X fastest, then
/// Y, then Z.
fn read(grid: &VoxelGrid, min: [i32; 3], max: [i32; 3]) -> ([usize; 3], Vec<Cell>) {
    let size = [0, 1, 2].map(|a| (max[a] - min[a]).max(0) as usize);
    let mut cells = Vec::with_capacity(size.iter().product());
    for z in min[2]..max[2] {
        for y in min[1]..max[1] {
            for x in min[0]..max[0] {
                cells.push(grid.get([x, y, z]));
            }
        }
    }
    (size, cells)
}

/// Every cell from `min` (inclusive) to `max` (exclusive) `f` returns a
/// new value for.
fn each(
    grid: &mut VoxelGrid,
    min: [i32; 3],
    max: [i32; 3],
    mut f: impl FnMut([i32; 3], Cell) -> Option<Cell>,
) {
    for y in min[1]..max[1] {
        for z in min[2]..max[2] {
            for x in min[0]..max[0] {
                let v = [x, y, z];
                if let Some(cell) = f(v, grid.get(v)) {
                    grid.set(v, cell);
                }
            }
        }
    }
}

/// The index of cell `v` in an X-fastest array of `size` from `min`.
fn slot(v: [i32; 3], min: [i32; 3], size: [usize; 3]) -> usize {
    let [x, y, z] = [0, 1, 2].map(|a| (v[a] - min[a]) as usize);
    x + size[0] * (y + size[1] * z)
}

/// One `Terrain` method. Returns the reply and whether it changed the
/// voxels or the colours.
pub fn apply(
    grid: &mut VoxelGrid,
    palette: &mut Palette,
    op: TerrainOp,
) -> Result<(TerrainReply, bool), String> {
    match &op {
        TerrainOp::Read { min, max } => {
            let (size, cells) = read(grid, *min, *max);
            return Ok((
                TerrainReply::Voxels {
                    size,
                    materials: cells.iter().map(|c| c.material.name()).collect(),
                    occupancies: cells.iter().map(|c| f64::from(c.fraction())).collect(),
                },
                false,
            ));
        }
        TerrainOp::Count => {
            let n = grid.voxels().filter(|(_, c)| !c.is_air()).count();
            return Ok((TerrainReply::Count(n), false));
        }
        TerrainOp::ReadChannels { min, max } => {
            let (size, cells) = read(grid, *min, *max);
            return Ok((
                TerrainReply::Channels {
                    size,
                    materials: cells.iter().map(|c| solid_of(*c)).collect(),
                    solid: cells.iter().map(|c| solid_channel(*c)).collect(),
                    liquid: cells.iter().map(|c| liquid_channel(*c)).collect(),
                },
                false,
            ));
        }
        TerrainOp::Copy { min, max } => {
            let (size, cells) = read(grid, *min, *max);
            return Ok((TerrainReply::Cells { size, cells }, false));
        }
        TerrainOp::Paste {
            min,
            size,
            cells,
            empty,
        } => {
            let max = [0, 1, 2].map(|a| min[a] + size[a] as i32);
            each(grid, *min, max, |v, _| {
                let cell = cells[slot(v, *min, *size)];
                (*empty || !cell.is_air()).then_some(cell)
            });
        }
        TerrainOp::WriteChannels {
            min,
            size,
            materials,
            solid,
            liquid,
        } => {
            if let Some(ChannelMaterials::Slots(slots)) = materials {
                // Nothing is written then (Studio 0.751).
                if slots.iter().any(|m| !palette.is_set(*m)) {
                    return Err("Empty slot can not be written".into());
                }
            }
            let max = [0, 1, 2].map(|a| min[a] + size[a] as i32);
            each(grid, *min, max, |v, cell| {
                let i = slot(v, *min, *size);
                let m = match materials {
                    Some(ChannelMaterials::Named(names)) => material(&names[i]),
                    Some(ChannelMaterials::Slots(slots)) => slots[i],
                    None => solid_of(cell),
                };
                let s = solid.as_ref().map_or(solid_channel(cell), |v| v[i]);
                let w = liquid.as_ref().map_or(liquid_channel(cell), |v| v[i]);
                Some(from_channels(m, s, w))
            });
        }
        TerrainOp::GetColor(name) => {
            let [r, g, b] = palette.colors().get(colored(name)?);
            return Ok((
                TerrainReply::Color([r, g, b].map(|c| f32::from(c) / 255.0)),
                false,
            ));
        }
        TerrainOp::SetColor(name, color) => {
            let m = colored(name)?;
            palette.set_color(m, color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8));
        }
        TerrainOp::GetSlot(slot) => {
            return Ok((TerrainReply::Slot(palette.look(*slot).cloned()), false));
        }
        TerrainOp::SetSlot(slot, look) => palette.set(*slot, look.clone()),
        TerrainOp::ResetSlot(slot) => palette.reset(*slot),
        TerrainOp::Clear => grid.clear(),
        TerrainOp::FillRegion {
            min,
            max,
            material: m,
        } => {
            let m = material(m);
            each(grid, *min, *max, |_, _| Some(Cell::full(m)));
        }
        TerrainOp::ReplaceMaterial { min, max, from, to } => {
            let (from, to) = (material(from), material(to));
            each(grid, *min, *max, |_, cell| {
                (cell.material == from).then(|| match (from, to) {
                    (_, Material::Air) => Cell::AIR,
                    (Material::Air, to) => Cell::full(to),
                    (_, to) => Cell::new(to, cell.occupancy, cell.liquid),
                })
            });
        }
        TerrainOp::Write {
            min,
            size,
            materials,
            occupancies,
        } => {
            let max = [0, 1, 2].map(|a| min[a] + size[a] as i32);
            each(grid, *min, max, |v, cell| {
                let i = slot(v, *min, *size);
                Some(written(cell, material(&materials[i]), occupancies[i]))
            });
        }
        _ => {
            let (shape, name) = Shape::of(&op)?.ok_or("unknown terrain edit")?;
            let m = material(name);
            let (lo, hi) = shape.cells();
            let span: i64 = (0..3).map(|a| i64::from(hi[a] - lo[a]).max(0)).product();
            if span > MAX_SHAPE {
                return Err("Extents are too large".into());
            }
            each(grid, lo, hi, |v, cell| merged(cell, m, shape.coverage(v)));
        }
    }
    Ok((TerrainReply::Done, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fill_takes_water_over_only_when_full() {
        let water = Cell::full(Material::Water);
        assert!(merged(water, Material::Rock, 0.25).is_none());
        assert_eq!(
            merged(water, Material::Rock, 1.0).map(|c| c.material),
            Some(Material::Rock)
        );
    }
}
