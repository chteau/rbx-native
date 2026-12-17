//! What `Terrain`'s methods do to the voxels and colours themselves: the
//! one implementation a running server (Local Run) and Edit (the command
//! bar, plugins) share. Each caller keeps its own grid and writes it back
//! to `Terrain.SmoothGrid` its own way.

use glam::{DMat3, DQuat, DVec3};
use rbx_dom::CFrameData;
use rbx_terrain::{Cell, Material, MaterialColors, VoxelGrid};

use super::{TerrainOp, TerrainReply};

/// Studs along a voxel edge.
const CELL: f64 = 4.0;

fn material(name: &str) -> Result<Material, String> {
    Material::from_name(name).ok_or_else(|| format!("{name} is not a terrain material"))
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

/// How full a cell is of a shape whose signed distance (studs, negative
/// inside, the largest of the per-axis distances for a box) is `d` at its
/// centre: a cell half covered along an axis is half full, as Studio's
/// `FillBlock` leaves it (TerrainFill `block`, `rotated`, `ball`).
fn coverage(d: f64) -> f64 {
    (0.5 - d / CELL).clamp(0.0, 1.0)
}

fn box_distance(p: DVec3, half: DVec3) -> f64 {
    (p.abs() - half).max_element()
}

/// A shape in its own frame: half extents for the cells it can reach, and
/// how full it makes a cell whose centre is at a local point.
struct Shape {
    rotation: DMat3,
    position: DVec3,
    reach: DVec3,
    fill: Box<dyn Fn(DVec3) -> f64>,
}

/// A `CFrame`'s rotation (re-orthonormalised, as a quaternion would be) and
/// position.
fn pose(cframe: &CFrameData) -> (DMat3, DVec3) {
    let r = cframe.rotation.map(f64::from);
    let matrix = DMat3::from_cols(
        DVec3::new(r[0], r[3], r[6]),
        DVec3::new(r[1], r[4], r[7]),
        DVec3::new(r[2], r[5], r[8]),
    );
    let p = cframe.position;
    (
        DMat3::from_quat(DQuat::from_mat3(&matrix).normalize()),
        DVec3::new(p.x.into(), p.y.into(), p.z.into()),
    )
}

impl Shape {
    fn of(op: &TerrainOp) -> Option<(Shape, &str)> {
        let ((rotation, position), reach, fill, material): (_, _, Box<dyn Fn(DVec3) -> f64>, _) =
            match op {
                TerrainOp::FillBlock {
                    cframe,
                    size,
                    material,
                } => {
                    let half = DVec3::from_array(*size) / 2.0;
                    let fill = move |p| coverage(box_distance(p, half));
                    (pose(cframe), half, Box::new(fill), material)
                }
                TerrainOp::FillBall {
                    center,
                    radius,
                    material,
                } => {
                    let r = *radius;
                    let fill = move |p: DVec3| coverage(p.length() - r);
                    let at = (DMat3::IDENTITY, DVec3::from_array(*center));
                    (at, DVec3::splat(r), Box::new(fill), material)
                }
                // Measured, not derived (TerrainFill `cylinder*`, `cyl_*`):
                // any cell the height overlaps at all is in, and across the
                // axis a cell is (radius - r) / 4 full, r its centre's
                // distance from the axis (a ball's rule less half a cell).
                TerrainOp::FillCylinder {
                    cframe,
                    height,
                    radius,
                    material,
                } => {
                    let (r, h) = (*radius, *height / 2.0);
                    let fill = move |p: DVec3| {
                        if p.y.abs() >= h + CELL / 2.0 {
                            return 0.0;
                        }
                        ((r - DVec3::new(p.x, 0.0, p.z).length()) / CELL).clamp(0.0, 1.0)
                    };
                    (pose(cframe), DVec3::new(r, h, r), Box::new(fill), material)
                }
                // A WedgePart's shape: full height at +Z, nothing at -Z. A
                // cell is filled as a block would be up to the slope's height
                // at its low edge (half a cell toward -Z), and not at all once
                // that edge is past the wedge's high end (TerrainFill
                // `wedge*`, TerrainProfile `voxels*`).
                TerrainOp::FillWedge {
                    cframe,
                    size,
                    material,
                } => {
                    let half = DVec3::from_array(*size) / 2.0;
                    let fill = move |p: DVec3| {
                        let low = p.z - CELL / 2.0;
                        if low >= half.z {
                            return 0.0;
                        }
                        let top = if half.z > 0.0 {
                            half.y * low / half.z
                        } else {
                            half.y
                        };
                        let sides = (p.x.abs() - half.x).max(p.y.abs() - half.y);
                        coverage(sides).min(coverage(p.y - top))
                    };
                    (pose(cframe), half, Box::new(fill), material)
                }
                _ => return None,
            };
        Some((
            Shape {
                rotation,
                position,
                reach,
                fill,
            },
            material,
        ))
    }

    /// The cells whose centres it can reach, `max` exclusive.
    fn cells(&self) -> ([i32; 3], [i32; 3]) {
        let (mut lo, mut hi) = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
        for i in 0..8 {
            let corner = DVec3::new(
                if i & 1 == 0 { -1.0 } else { 1.0 },
                if i & 2 == 0 { -1.0 } else { 1.0 },
                if i & 4 == 0 { -1.0 } else { 1.0 },
            ) * (self.reach + DVec3::splat(CELL / 2.0));
            let p = self.rotation * corner + self.position;
            lo = lo.min(p);
            hi = hi.max(p);
        }
        (
            (lo / CELL).floor().to_array().map(|v| v as i32),
            (hi / CELL).ceil().to_array().map(|v| v as i32),
        )
    }

    fn coverage(&self, v: [i32; 3]) -> f32 {
        let centre = (DVec3::new(v[0].into(), v[1].into(), v[2].into()) + 0.5) * CELL;
        (self.fill)(self.rotation.transpose() * (centre - self.position)) as f32
    }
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
    colors: &mut MaterialColors,
    op: TerrainOp,
) -> Result<(TerrainReply, bool), String> {
    match &op {
        TerrainOp::Read { min, max } => {
            let (size, cells) = read(grid, *min, *max);
            return Ok((
                TerrainReply::Voxels {
                    size,
                    materials: cells.iter().map(|c| c.material.name().to_owned()).collect(),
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
                    materials: cells
                        .iter()
                        .map(|c| solid_of(*c).name().to_owned())
                        .collect(),
                    solid: cells
                        .iter()
                        .map(|c| f64::from(c.solid_fraction()))
                        .collect(),
                    liquid: cells
                        .iter()
                        .map(|c| f64::from(c.water_fraction()))
                        .collect(),
                },
                false,
            ));
        }
        TerrainOp::WriteChannels {
            min,
            size,
            materials,
            solid,
            liquid,
            keep,
        } => {
            let count: usize = size.iter().product();
            let names = match materials {
                Some(list) => Some(
                    list.iter()
                        .map(|n| material(n))
                        .collect::<Result<Vec<_>, _>>()?,
                ),
                None => None,
            };
            let max = [0, 1, 2].map(|a| min[a] + size[a] as i32);
            each(grid, *min, max, |v, cell| {
                let i = slot(v, *min, *size);
                if i >= count || keep.as_ref().is_some_and(|k| k[i]) {
                    return None;
                }
                let m = names.as_ref().map_or(solid_of(cell), |n| n[i]);
                let s = solid
                    .as_ref()
                    .map_or(f64::from(cell.solid_fraction()), |v| v[i]);
                let w = liquid
                    .as_ref()
                    .map_or(f64::from(cell.water_fraction()), |v| v[i]);
                Some(if m == Material::Air || s <= 0.0 {
                    Cell::with_fraction(Material::Water, w as f32)
                } else if s >= 1.0 {
                    Cell::full(m)
                } else {
                    Cell::new(
                        m,
                        rbx_terrain::quantize(s as f32),
                        (w.clamp(0.0, 1.0) * 255.0).round() as u8,
                    )
                })
            });
        }
        TerrainOp::GetColor(name) | TerrainOp::SetColor(name, _)
            if matches!(name.as_str(), "Air" | "Water") =>
        {
            // Neither has a colour (TerrainProfile `_colors`).
            return Err(format!("{name} is not a valid terrain material"));
        }
        TerrainOp::GetColor(name) => {
            let [r, g, b] = colors.get(material(name)?);
            return Ok((
                TerrainReply::Color([r, g, b].map(|c| f32::from(c) / 255.0)),
                false,
            ));
        }
        TerrainOp::SetColor(name, color) => {
            let m = material(name)?;
            colors.set(m, color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8));
        }
        TerrainOp::Clear => grid.clear(),
        TerrainOp::FillRegion {
            min,
            max,
            material: m,
        } => {
            let m = material(m)?;
            each(grid, *min, *max, |_, _| Some(Cell::full(m)));
        }
        TerrainOp::ReplaceMaterial { min, max, from, to } => {
            let (from, to) = (material(from)?, material(to)?);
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
            let mut written = Vec::with_capacity(materials.len());
            for (name, occ) in materials.iter().zip(occupancies) {
                written.push(Cell::with_fraction(material(name)?, *occ as f32));
            }
            each(grid, *min, max, |v, _| Some(written[slot(v, *min, *size)]));
        }
        _ => {
            let (shape, name) = Shape::of(&op).ok_or("unknown terrain edit")?;
            let m = material(name)?;
            let (lo, hi) = shape.cells();
            each(grid, lo, hi, |v, cell| merged(cell, m, shape.coverage(v)));
        }
    }
    Ok((TerrainReply::Done, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_coverage_is_measured_per_cell() {
        assert_eq!(coverage(-2.0), 1.0);
        assert_eq!(coverage(2.0), 0.0);
        assert_eq!(coverage(0.0), 0.5);
        // A quarter of solid leaves a full water cell water; a full cell
        // takes it over.
        let water = Cell::full(Material::Water);
        assert!(merged(water, Material::Rock, 0.25).is_none());
        assert_eq!(
            merged(water, Material::Rock, 1.0).map(|c| c.material),
            Some(Material::Rock)
        );
    }
}
