//! How much of the sky and of the sun each four-stud block of air around the
//! camera can see, which is what keeps an interior dark under `Ambient` alone.
//!
//! Roblox's surface shaders (the `DefaultUnified*` sources in the Roblox
//! Client Tracker's `shaders/`) read a camera-centred voxel texture,
//! `LightGridSkylightTexture`, next to the local light grid. Its first channel
//! scales `OutdoorAmbient` and the sky's own diffuse and specular light, its
//! second scales the sun (on top of the shadow map where there is one), and
//! anything outside the grid reads as fully open. The engine fills it on the
//! CPU from what parts occupy each voxel, and none of that is published, so
//! everything below is this renderer's own:
//!
//! - occupancy is kept at half a voxel (eight octants each), so a one-stud
//!   roof still closes a room off, while a ray that only grazes the empty half
//!   of a voxel a wall sits in still gets through;
//! - a part under half a stud thick blocks nothing, as a room of 0.4-stud
//!   walls stays open to the sky in the real client;
//! - a voxel's sky value is whether straight up reaches the top of the grid,
//!   raised by the same spread sideways over a couple of voxels. That is what
//!   Studio shows in a closed room of one-stud walls: the middle of the floor
//!   and the ceiling go dark, while a band along the walls, and the walls
//!   themselves, still take some `OutdoorAmbient` through them;
//! - out in the open the sky also thins toward a wall, a few percent beside a
//!   low one and close to half at the foot of a tower (see [`beside_walls`]),
//!   and is mostly gone between two close to each other (see [`in_alleys`]);
//! - its sun value is a walk toward the lamp, bilinear between the voxels the
//!   ray crosses, which softens the shadow over a voxel or so the way the
//!   engine's coarse one is soft;
//! - a voxel a part sits in takes the open air beside it, so the filtered
//!   read at the foot of a part doesn't dip into the part's own dark cell.
//!
//! Smooth terrain shares the light grid's own four-stud voxels, so each of
//! them says straight away which of its halves are ground. Filmed on the real client, the underside of
//! a block of ground and a tunnel through one are as dark as a part's.

use std::sync::Arc;

use glam::{Mat4, Vec3};
use rbx_terrain::{Cells, ChunkKey, CHUNK};

pub(crate) mod lamps;

/// Studs per voxel, the size Roblox's own light grid uses.
pub(crate) const VOXEL: f32 = 4.0;
/// Voxels along x, y and z: 512 by 192 by 512 studs around the camera.
pub(crate) const DIMS: [usize; 3] = [128, 48, 128];
/// Where the camera sits in the grid's height: more air above it than below,
/// since what shades a room is its roof.
const BELOW_EYE: f32 = 64.0;
/// What the grid's corner is snapped to, so a camera moving a few studs does
/// not shift every voxel boundary under the scene.
const SNAP: f32 = 16.0;

/// Below this a part lets enough light through to be left out. The engine's
/// own cut-off is not documented.
const OPAQUE_ALPHA: f32 = 0.5;

/// Below this a part is too thin to block anything. The real client leaves a
/// room of 0.4-stud walls and roof as open to the sky as the floor outside
/// (the `game_retro_room` fidelity scene) and closes one of 1-stud walls.
const MIN_THICKNESS: f32 = 0.5;

/// A component of a direction smaller than this, against its largest one,
/// counts as travelling along the voxel's middle plane rather than through
/// one half of it. Only the sky's straight-up walk does: the sun's, however
/// steep, crosses the half its slant points into, which is what stops a
/// one-stud wall from letting a high sun through sideways.
const ALONG_PLANE: f32 = 1e-3;

/// Keeps a part that only touches a cell's face out of it.
const TOUCH: f32 = 1e-3;

/// The tent the sky value is spread sideways with, one voxel a step: what
/// lights the band along a closed room's walls in Studio, some eight studs
/// wide.
const SKY_SPREAD: [f32; 5] = [1.0 / 9.0, 2.0 / 9.0, 3.0 / 9.0, 2.0 / 9.0, 1.0 / 9.0];

/// What a layer of air takes from each of the four columns beside it, and
/// from each of the four at its corners, as the sky comes down through it.
/// These three are fitted on the real client: walls 8 to 432 studs high and 8
/// to 400 wide, at 13 distances.
const SIDE_SHARE: f32 = 0.025;
const CORNER_SHARE: f32 = 0.0125;
/// What a layer of a part's own cells lets through of that.
const THROUGH_PART: f32 = 0.8;
/// How many layers from the grid's bottom that starts: 64 studs over the eye,
/// where a taller wall stops making a difference in the real client.
const SHADING_LAYERS: usize = 32;

/// The same three for light that spreads a lot more and hardly gets through a
/// part. One wall doesn't show in it, for there is open air beside it, but
/// between two it goes with the height over the square of the width: 16 studs
/// between two walls of 128 are close to black at the foot, 48 are as light as
/// beside one of them. Fitted to 36 walls and alleys filmed on the real
/// client, 8 to 48 studs wide, 8 to 256 high and 8 to 160 long.
const ALLEY_SIDE_SHARE: f32 = 0.1659;
const ALLEY_CORNER_SHARE: f32 = 0.0818;
const ALLEY_THROUGH_PART: f32 = 0.037;
/// How much more of it there is than it takes to light a place fully, how it
/// falls off from there, and what the darkest alley keeps.
const ALLEY_GAIN: f32 = 2.45;
const ALLEY_FALL: f32 = 0.663;
const ALLEY_LEAST: f32 = 0.052;
/// How much of [`beside_walls`]'s own shade goes on top, as a power of it.
const WALL_FALL: f32 = 0.289;
/// What a part's own voxel keeps at least, for the ground beside one that
/// only takes a bit of it.
const WALL_LEAST: f32 = 0.3;

/// One part's box, as far as blocking light goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Blocker {
    center: Vec3,
    /// Unit axes, each with its half extent along it.
    axes: [Vec3; 3],
    half: Vec3,
    /// World-space bounds of the box.
    min: Vec3,
    max: Vec3,
    /// Whether the box lines up with the world axes, where its bounds are
    /// already exact and no cell needs testing against the axes.
    aligned: bool,
}

impl Blocker {
    /// The box `model` places a unit shape of `size` in, or `None` for a part
    /// too transparent or too thin to block anything.
    pub(crate) fn new(model: Mat4, size: Vec3, alpha: f32) -> Option<Self> {
        if alpha < OPAQUE_ALPHA || size.min_element() < MIN_THICKNESS {
            return None;
        }
        let axes = [model.x_axis, model.y_axis, model.z_axis]
            .map(|axis| axis.truncate().normalize_or_zero());
        let half = size * 0.5;
        let reach = Vec3::new(
            (0..3).map(|i| (axes[i].x * half[i]).abs()).sum(),
            (0..3).map(|i| (axes[i].y * half[i]).abs()).sum(),
            (0..3).map(|i| (axes[i].z * half[i]).abs()).sum(),
        );
        let center = model.w_axis.truncate();
        let aligned = axes
            .iter()
            .all(|axis| axis.abs().max_element() > 1.0 - 1e-4);
        Some(Blocker {
            center,
            axes,
            half,
            min: center - reach,
            max: center + reach,
            aligned,
        })
    }

    /// Whether the box's bounds reach into the world box `min`..`max`.
    pub(crate) fn overlaps_box(&self, min: Vec3, max: Vec3) -> bool {
        self.min.cmplt(max).all() && self.max.cmpgt(min).all()
    }

    /// Adds how much of each voxel of the grid at `origin` the box takes, 255
    /// being a quarter: a one-stud wall darkens the air beside it as much as a
    /// thick one in the real client, and a thin post hardly at all.
    fn fill(&self, origin: Vec3, filled: &mut [u8]) {
        let (min, max) = ((self.min - origin) / VOXEL, (self.max - origin) / VOXEL);
        // A turned box takes only its share of its bounds.
        let bounds = (self.max - self.min).max(Vec3::splat(f32::EPSILON));
        let share = (self.half * 2.0 / bounds).element_product().min(1.0);
        let range = |axis: usize| {
            let low = min[axis].floor().max(0.0) as usize;
            low..(max[axis].ceil().max(0.0) as usize).min(DIMS[axis])
        };
        let along = |axis: usize, at: usize| {
            (max[axis].min(at as f32 + 1.0) - min[axis].max(at as f32)).max(0.0)
        };
        for z in range(2) {
            for y in range(1) {
                let slab = along(2, z) * along(1, y) * share * 4.0 * 255.0;
                for x in range(0) {
                    let filled = &mut filled[index(x, y, z)];
                    *filled = filled.saturating_add((slab * along(0, x)) as u8);
                }
            }
        }
    }

    /// Whether the box overlaps a cube of half-size `extent` at `point`: the
    /// world axes are settled by the caller's range, this tests the box's own.
    fn overlaps(&self, point: Vec3, extent: f32) -> bool {
        if self.aligned {
            return true;
        }
        let offset = point - self.center;
        (0..3).all(|i| {
            let axis = self.axes[i];
            let radius = extent * (axis.x.abs() + axis.y.abs() + axis.z.abs());
            offset.dot(axis).abs() < self.half[i] + radius - TOUCH
        })
    }
}

/// Where the grid's lowest corner goes for a camera at `eye`.
pub(crate) fn origin_for(eye: Vec3) -> Vec3 {
    let extent = extent();
    let corner = Vec3::new(
        eye.x - extent.x * 0.5,
        eye.y - BELOW_EYE,
        eye.z - extent.z * 0.5,
    );
    (corner / SNAP).round() * SNAP
}

/// The grid's size in studs.
pub(crate) fn extent() -> Vec3 {
    Vec3::new(DIMS[0] as f32, DIMS[1] as f32, DIMS[2] as f32) * VOXEL
}

/// Which octants of every voxel some part reaches into, one bit each
/// (`x | y << 1 | z << 2`, a set bit for the upper half along that axis).
pub(crate) struct Occupancy {
    masks: Vec<u8>,
    /// How far each voxel counts as a part for the air beside it, from 0 to
    /// 255 at a quarter full (see [`beside_walls`]).
    filled: Vec<u8>,
}

/// One chunk of smooth terrain, as far as blocking light goes.
pub(crate) type Ground = (ChunkKey, Arc<Cells>);

/// The world box a chunk fills.
pub(crate) fn chunk_box(key: ChunkKey) -> (Vec3, Vec3) {
    let min = Vec3::from(key.origin().map(|v| v as f32)) * VOXEL;
    (min, min + Vec3::splat(CHUNK as f32 * VOXEL))
}

/// The octants of a voxel on one side of it, by axis: the half nearer its
/// lower neighbour, then the half nearer the upper one.
const HALVES: [[u8; 2]; 3] = [
    [0b0101_0101, 0b1010_1010],
    [0b0011_0011, 0b1100_1100],
    [0b0000_1111, 0b1111_0000],
];

/// The octants of the voxel at `local` that are ground. Its surface runs a
/// solid voxel's fill of the way from its centre to an empty one's (see
/// `rbx_terrain::mesh`), and an octant is ground if its middle is: past a
/// quarter of the way it is in the solid voxel, past three quarters in the
/// empty one too.
fn ground_mask(cells: &Cells, local: [i32; 3]) -> u8 {
    let fill = cells.at(local).solid_fraction();
    if fill > 0.25 {
        return u8::MAX;
    }
    // Little enough of its own keeps only what is not toward the air; an
    // empty one gets what its neighbours reach in.
    let mut mask = if fill > 0.0 { u8::MAX } else { 0 };
    for (axis, halves) in HALVES.iter().enumerate() {
        for (half, step) in halves.iter().zip([-1, 1]) {
            let mut beside = local;
            beside[axis] += step;
            // Past a chunk's own edge nothing is known, and nothing changes.
            if !(0..CHUNK).contains(&beside[axis]) {
                continue;
            }
            let other = cells.at(beside).solid_fraction();
            if fill > 0.0 && other == 0.0 {
                mask &= !half;
            } else if fill == 0.0 && other > 0.75 {
                mask |= half;
            }
        }
    }
    mask
}

/// Whether the upper half of a voxel is all air: empty, or a floor in its
/// lower half with what stands on it above. The sky comes into that air as
/// into an empty voxel's, and only stops below it.
fn open_above(mask: u8) -> bool {
    mask & HALVES[1][1] == 0
}

impl Occupancy {
    /// Adds the ground that reaches into the grid at `origin`, whose corner
    /// is always on a voxel's.
    pub(crate) fn add_ground(&mut self, origin: Vec3, ground: &[Ground]) {
        let corner = (origin / VOXEL).round().as_ivec3().to_array();
        for (key, cells) in ground {
            let base = key.origin();
            let range = |axis: usize| {
                let start = corner[axis] - base[axis];
                start.max(0)..(start + DIMS[axis] as i32).min(CHUNK)
            };
            for y in range(1) {
                for z in range(2) {
                    for x in range(0) {
                        let mask = ground_mask(cells, [x, y, z]);
                        if mask != 0 {
                            let at = [x, y, z];
                            let [x, y, z] = std::array::from_fn(|axis| {
                                (base[axis] + at[axis] - corner[axis]) as usize
                            });
                            self.masks[index(x, y, z)] |= mask;
                            self.filled[index(x, y, z)] = u8::MAX;
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn build<'a>(origin: Vec3, blockers: impl IntoIterator<Item = &'a Blocker>) -> Self {
        let mut masks = vec![0u8; DIMS[0] * DIMS[1] * DIMS[2]];
        let mut filled = vec![0u8; masks.len()];
        let cell = VOXEL * 0.5;
        let cells = DIMS.map(|n| (n * 2) as i64);
        for blocker in blockers {
            blocker.fill(origin, &mut filled);
            let range = |axis: usize| {
                let low = ((blocker.min[axis] - origin[axis]) / cell + TOUCH).floor() as i64;
                let high = ((blocker.max[axis] - origin[axis]) / cell - TOUCH).ceil() as i64;
                low.max(0)..high.min(cells[axis])
            };
            let (xs, ys, zs) = (range(0), range(1), range(2));
            for z in zs {
                for y in ys.clone() {
                    for x in xs.clone() {
                        let point = origin + (Vec3::new(x as f32, y as f32, z as f32) + 0.5) * cell;
                        if !blocker.overlaps(point, cell * 0.5) {
                            continue;
                        }
                        let (x, y, z) = (x as usize, y as usize, z as usize);
                        let bit = (x & 1) | (y & 1) << 1 | (z & 1) << 2;
                        masks[index(x / 2, y / 2, z / 2)] |= 1 << bit;
                    }
                }
            }
        }
        Occupancy { masks, filled }
    }

    fn mask(&self, x: usize, y: usize, z: usize) -> u8 {
        self.masks[index(x, y, z)]
    }
}

fn index(x: usize, y: usize, z: usize) -> usize {
    x + DIMS[0] * (y + DIMS[1] * z)
}

/// The octants a ray travelling along `signs` occupies in the half of a voxel
/// it leaves through. A zero sign is a ray on that axis' middle plane, which
/// both halves have to block together.
fn exit_octants(signs: [i8; 3]) -> u8 {
    (0u8..8)
        .filter(|&octant| {
            (0..3).all(|axis| {
                let upper = octant >> axis & 1 == 1;
                match signs[axis] {
                    0 => true,
                    sign => upper == (sign > 0),
                }
            })
        })
        .fold(0, |set, octant| set | 1 << octant)
}

/// One walk toward the light along `toward` (any length, pointing up): for
/// every voxel, the share of that light reaching its centre, 0 to 1.
fn propagate(occupancy: &Occupancy, toward: Vec3) -> Vec<f32> {
    let main = toward.abs().max_element();
    let axis = (0..3).find(|&i| toward[i].abs() == main).unwrap_or(1);
    let step = toward / main;
    let signs = step.to_array().map(|component| {
        if component.abs() < ALONG_PLANE {
            0
        } else {
            component.signum() as i8
        }
    });
    let leaving = exit_octants(signs);
    let entering = exit_octants(signs.map(|sign| -sign));
    let blocks = |mask: u8, set: u8| mask & set == set;

    let (b, c) = match axis {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    let forward = step[axis] > 0.0;
    let strides = [1, DIMS[0], DIMS[0] * DIMS[1]];
    // Where each row and each column of a slice reads the slice before it,
    // and with what weights: the same for every slice, so worked out once.
    let taps = |n: usize, along: f32| -> Vec<(i64, f32, f32)> {
        (0..n)
            .map(|i| {
                let p = i as f32 + along;
                let p0 = p.floor();
                let f = p - p0;
                (p0 as i64, 1.0 - f, f)
            })
            .collect()
    };
    let (rows, columns) = (taps(DIMS[b], step[b]), taps(DIMS[c], step[c]));
    let masks = &occupancy.masks;
    let mut light = vec![0.0f32; masks.len()];
    let slices: Box<dyn Iterator<Item = usize>> = if forward {
        Box::new((0..DIMS[axis]).rev())
    } else {
        Box::new(0..DIMS[axis])
    };
    for slice in slices {
        let next = slice as i64 + if forward { 1 } else { -1 };
        let edge = next < 0 || next >= DIMS[axis] as i64;
        let (base, before) = (slice * strides[axis], next.max(0) as usize * strides[axis]);
        for (j, &(c0, wc0, wc1)) in columns.iter().enumerate() {
            for (i, &(b0, wb0, wb1)) in rows.iter().enumerate() {
                let at = base + i * strides[b] + j * strides[c];
                if blocks(masks[at], leaving) {
                    continue;
                }
                if edge {
                    light[at] = 1.0;
                    continue;
                }
                let mut sum = 0.0;
                for (db, wb) in [(0, wb0), (1, wb1)] {
                    for (dc, wc) in [(0, wc0), (1, wc1)] {
                        let weight = wb * wc;
                        if weight <= 0.0 {
                            continue;
                        }
                        let (nb, nc) = (b0 + db, c0 + dc);
                        if nb < 0 || nc < 0 || nb >= DIMS[b] as i64 || nc >= DIMS[c] as i64 {
                            sum += weight;
                            continue;
                        }
                        let near = before + nb as usize * strides[b] + nc as usize * strides[c];
                        let mask = masks[near];
                        if blocks(mask, entering) || blocks(mask, leaving) {
                            continue;
                        }
                        sum += weight * light[near];
                    }
                }
                light[at] = sum;
            }
        }
    }
    light
}

/// Whether a voxel has a wall standing in its half away from the lamp: then
/// the walk toward the lamp from its centre gets out on the lamp's side, but
/// the air past the wall is in its shadow, and a surface there reading the
/// voxel would see sunlight leak through the wall.
fn walled_off(mask: u8, toward: Vec3) -> bool {
    let wall = |axis: usize, across: usize| {
        if toward[axis].abs() < ALONG_PLANE {
            return false;
        }
        let away = u8::from(toward[axis] < 0.0) << axis;
        (0..2u8).any(|side| {
            let column = away | side << across;
            let both = 1 << column | 1 << (column | 0b010);
            mask & both == both
        })
    };
    wall(0, 2) || wall(2, 0)
}

/// `values` blurred along x (`axis` 0) or z (2) with [`SKY_SPREAD`], what
/// lies past the grid's side counting as open sky.
fn spread(values: &[f32], axis: usize) -> Vec<f32> {
    let reach = SKY_SPREAD.len() / 2;
    let stride = if axis == 0 { 1 } else { DIMS[0] * DIMS[1] };
    let mut out = vec![0.0; values.len()];
    for z in 0..DIMS[2] {
        for y in 0..DIMS[1] {
            for x in 0..DIMS[0] {
                let i = index(x, y, z);
                let along = if axis == 0 { x } else { z };
                let mut sum = 0.0;
                for (k, weight) in SKY_SPREAD.iter().enumerate() {
                    sum += match (along + k).checked_sub(reach) {
                        Some(at) if at < DIMS[axis] => {
                            weight * values[i + at * stride - along * stride]
                        }
                        _ => *weight,
                    };
                }
                out[i] = sum;
            }
        }
    }
    out
}

/// The sky channel from the straight-up walk: the sky leaks sideways in
/// past a wall but never darkens open air, so a voxel keeps the brighter of
/// its own walk and the spread one.
fn open_sideways(occupancy: &Occupancy, vertical: &[f32]) -> Vec<f32> {
    let spread = spread(&spread(vertical, 0), 2);
    let lit: Vec<f32> = vertical
        .iter()
        .zip(&spread)
        .map(|(a, b)| a.max(*b))
        .collect();
    open_beside(occupancy, &lit, vertical)
}

/// How much of the open sky each voxel keeps for what stands around it.
/// Coming down, every layer mixes a little of the columns beside it, and
/// parts dim their own, so the air beside a wall gets darker with every layer
/// of wall over it.
fn beside_walls(occupancy: &Occupancy) -> Vec<f32> {
    let shares = [SIDE_SHARE, CORNER_SHARE, THROUGH_PART];
    coming_down(occupancy, SHADING_LAYERS, shares)
}

/// The most of the open sky each voxel can have between walls close to each
/// other, 1 anywhere else.
fn in_alleys(occupancy: &Occupancy) -> Vec<f32> {
    let shares = [ALLEY_SIDE_SHARE, ALLEY_CORNER_SHARE, ALLEY_THROUGH_PART];
    let light = coming_down(occupancy, DIMS[1], shares);
    let mut light = spread(&spread(&light, 0), 2);
    for value in &mut light {
        let lit = *value * ALLEY_GAIN;
        *value = match lit < 1.0 {
            true => ALLEY_LEAST + (1.0 - ALLEY_LEAST) * lit.powf(ALLEY_FALL),
            false => 1.0,
        };
    }
    light
}

/// The sky as it comes down through the lowest `layers`, each voxel taking
/// `side` from the four columns beside the one over it and `corner` from the
/// four at its corners, and a part's own keeping `through` of that.
fn coming_down(
    occupancy: &Occupancy,
    layers: usize,
    [side, corner, through]: [f32; 3],
) -> Vec<f32> {
    let mut open = vec![1.0f32; occupancy.masks.len()];
    let own = 1.0 - 4.0 * (side + corner);
    let mut above = vec![1.0f32; DIMS[0] * DIMS[2]];
    let mut layer = above.clone();
    for y in (0..layers.min(DIMS[1])).rev() {
        for z in 0..DIMS[2] {
            // Past the grid's side the nearest column stands in.
            let rows = [z.saturating_sub(1), z, (z + 1).min(DIMS[2] - 1)]
                .map(|z| &above[z * DIMS[0]..(z + 1) * DIMS[0]]);
            for x in 0..DIMS[0] {
                let (west, east) = (x.saturating_sub(1), (x + 1).min(DIMS[0] - 1));
                let sides = rows[1][west] + rows[1][east] + rows[0][x] + rows[2][x];
                let corners = rows[0][west] + rows[0][east] + rows[2][west] + rows[2][east];
                let mixed = own * rows[1][x] + side * sides + corner * corners;
                let at = index(x, y, z);
                let filled = f32::from(occupancy.filled[at]) / 255.0;
                let under = mixed * (1.0 - (1.0 - through) * filled);
                open[at] = match open_above(occupancy.masks[at]) {
                    true => mixed,
                    false => under,
                };
                layer[z * DIMS[0] + x] = under;
            }
        }
        std::mem::swap(&mut above, &mut layer);
    }
    open
}

/// `values` with every voxel holding a part raised to the brightest open
/// voxel beside it, as `beside` has that one. A surface reads the grid
/// filtered, and otherwise the ground at the foot of every part would dip
/// toward the part's own dark cell. The sky passes on only its own straight-up
/// walk, so a table in a dark room doesn't pass the band of sky along the
/// wall on to the middle of the room.
fn open_beside(occupancy: &Occupancy, values: &[f32], beside: &[f32]) -> Vec<f32> {
    let mut out = values.to_vec();
    for z in 0..DIMS[2] {
        for y in 0..DIMS[1] {
            for x in 0..DIMS[0] {
                let i = index(x, y, z);
                if occupancy.masks[i] == 0 {
                    continue;
                }
                for (dx, dz) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                    let (nx, nz) = (x as i64 + dx, z as i64 + dz);
                    let open = if nx < 0 || nz < 0 || nx >= DIMS[0] as i64 || nz >= DIMS[2] as i64 {
                        1.0
                    } else {
                        let n = index(nx as usize, y, nz as usize);
                        if !open_above(occupancy.masks[n]) {
                            continue;
                        }
                        beside[n]
                    };
                    out[i] = out[i].max(open);
                }
            }
        }
    }
    out
}

/// The grid's two channels for one placement, as the texture stores them:
/// red the sky, green the lamp `toward` points at.
pub(crate) fn texels(occupancy: &Occupancy, toward: Vec3) -> Vec<u8> {
    let mut sky = open_sideways(occupancy, &propagate(occupancy, Vec3::Y));
    let alleys = in_alleys(occupancy);
    let alleys = open_beside(occupancy, &alleys, &alleys);
    let walls = beside_walls(occupancy);
    for (i, value) in sky.iter_mut().enumerate() {
        *value = value.min(alleys[i]);
        if walls[i] < 1.0 {
            // A part's own voxel keeps more of that shade, the air beside it
            // only what the alleys' leaves out.
            *value *= match open_above(occupancy.masks[i]) {
                true => walls[i].powf(WALL_FALL),
                false => walls[i].max(WALL_LEAST),
            };
        }
    }
    let toward = if toward.y > 0.0 { toward } else { Vec3::Y };
    let sun = propagate(occupancy, toward);
    let mut sun = open_beside(occupancy, &sun, &sun);
    for (value, &mask) in sun.iter_mut().zip(&occupancy.masks) {
        if walled_off(mask, toward) {
            *value = 0.0;
        }
    }
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    sky.iter()
        .zip(&sun)
        .flat_map(|(&sky, &sun)| [byte(sky), byte(sun)])
        .collect()
}

#[cfg(test)]
#[path = "skylight/tests.rs"]
mod tests;
