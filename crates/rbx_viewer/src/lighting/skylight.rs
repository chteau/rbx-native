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
//! - the sky comes down through the grid one layer at a time, every voxel
//!   taking the mean of the nine over it, and each letting on only what the
//!   parts in it leave open (see [`coming_down`]). That one rule gives all the
//!   real client shows: black right under a roof and lighter further down, a
//!   room lit through its one-stud walls, a pillar's soft skirt, a wall that
//!   darkens the air beside it more the higher it is, and a dark alley;
//! - a voxel is as closed as the largest silhouette of what is in it, seen
//!   along any of the three axes: a thin wall or roof right across it closes
//!   it, a post hardly does;
//! - for the lamps, occupancy is kept at half a voxel (eight octants each), so
//!   a one-stud roof closes a room off, while a ray that only grazes the empty
//!   half of a voxel a wall sits in still gets through;
//! - its sun value is a walk toward the lamp, bilinear between the voxels the
//!   ray crosses, which softens the shadow over a voxel or so the way the
//!   engine's coarse one is soft;
//! - a voxel a part sits in takes the sun of the open air beside it, so the
//!   filtered read at the foot of a part doesn't dip into the part's own.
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

/// Below this a part is too thin to stop a lamp, or the sky coming down on it
/// as a roof. The real client leaves a room of 0.4-stud walls and roof as open
/// to the sky as the floor outside (the `game_retro_room` fidelity scene) and
/// closes one of 1-stud walls. A thin wall does dim the sky beside it.
const MIN_THICKNESS: f32 = 0.5;

/// A component of a direction smaller than this, against its largest one,
/// counts as travelling along the voxel's middle plane rather than through
/// one half of it.
const ALONG_PLANE: f32 = 1e-3;

/// Keeps a part that only touches a cell's face out of it.
const TOUCH: f32 = 1e-3;

/// How soon a surface is fully lit: what gets down to it goes into its light
/// as `1 - (1 - sky)^this`, so a third of the sky is most of it already.
/// Fitted on the real client with the rest of the rule: roofs 4 to 32 studs
/// wide and 0.6 to 16 thick, one over another, walls, posts and a cut-open
/// room, at 8,600 points on a screen behind them.
const FILLING: f32 = 4.4;

/// How many rays across a voxel find a turned part's silhouette in it.
const SILHOUETTE_RAYS: usize = 4;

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
    /// Too thin to stop a lamp, see [`MIN_THICKNESS`].
    thin: bool,
}

impl Blocker {
    /// The box `model` places a unit shape of `size` in, or `None` for a part
    /// too transparent to block anything.
    pub(crate) fn new(model: Mat4, size: Vec3, alpha: f32) -> Option<Self> {
        if alpha < OPAQUE_ALPHA || size.min_element() <= 0.0 {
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
            thin: size.min_element() < MIN_THICKNESS,
        })
    }

    /// Whether the box's bounds reach into the world box `min`..`max`.
    pub(crate) fn overlaps_box(&self, min: Vec3, max: Vec3) -> bool {
        self.min.cmplt(max).all() && self.max.cmpgt(min).all()
    }

    /// Adds how far the box closes each voxel of the grid at `origin`, 255
    /// being right across it.
    fn fill(&self, origin: Vec3, filled: &mut [u8]) {
        let (min, max) = ((self.min - origin) / VOXEL, (self.max - origin) / VOXEL);
        let range = |axis: usize| {
            let low = min[axis].floor().max(0.0) as usize;
            low..(max[axis].ceil().max(0.0) as usize).min(DIMS[axis])
        };
        let along = |axis: usize, at: usize| {
            (max[axis].min(at as f32 + 1.0) - min[axis].max(at as f32)).max(0.0)
        };
        let roof = !self.thin || self.max.y - self.min.y >= MIN_THICKNESS;
        for z in range(2) {
            for y in range(1) {
                for x in range(0) {
                    let closed = if self.aligned {
                        let [w, h, d] = [along(0, x), along(1, y), along(2, z)];
                        let side = (w * h).max(d * h);
                        if roof {
                            side.max(w * d)
                        } else {
                            side
                        }
                    } else {
                        let cell = Vec3::new(x as f32, y as f32, z as f32);
                        self.silhouette(origin + (cell + 0.5) * VOXEL)
                    };
                    let filled = &mut filled[index(x, y, z)];
                    *filled = filled.saturating_add((closed * 255.0).round() as u8);
                }
            }
        }
    }

    /// How much of the voxel centred at `centre` the box covers, seen along
    /// whichever axis shows the most of it.
    fn silhouette(&self, centre: Vec3) -> f32 {
        let offset = centre - self.center;
        let (mut inside, mut outside) = (true, false);
        for (axis, half) in self.axes.iter().zip(self.half.to_array()) {
            let radius = VOXEL * 0.5 * (axis.x.abs() + axis.y.abs() + axis.z.abs());
            let away = offset.dot(*axis).abs();
            inside &= away + radius <= half;
            outside |= away - radius >= half;
        }
        if inside || outside {
            return f32::from(u8::from(inside));
        }
        let step = VOXEL / SILHOUETTE_RAYS as f32;
        let place = |i: usize| (i as f32 + 0.5) * step - VOXEL * 0.5;
        let mut most = 0;
        for along in 0..3 {
            let mut hits = 0;
            for i in 0..SILHOUETTE_RAYS * SILHOUETTE_RAYS {
                let mut from = offset;
                from[(along + 1) % 3] += place(i % SILHOUETTE_RAYS);
                from[(along + 2) % 3] += place(i / SILHOUETTE_RAYS);
                let through = self.crossing(from, along);
                let thick = (through[1] - through[0]).max(0.0);
                let here = through[1].min(VOXEL * 0.5) > through[0].max(-VOXEL * 0.5);
                if here && (along != 1 || thick >= MIN_THICKNESS) {
                    hits += 1;
                }
            }
            most = most.max(hits);
        }
        most as f32 / (SILHOUETTE_RAYS * SILHOUETTE_RAYS) as f32
    }

    /// Where the line through `from` (from the box's centre) along a world
    /// axis goes into the box and out of it, in that order if it does at all.
    fn crossing(&self, from: Vec3, along: usize) -> [f32; 2] {
        let mut through = [f32::NEG_INFINITY, f32::INFINITY];
        for (axis, half) in self.axes.iter().zip(self.half.to_array()) {
            let (at, slope) = (from.dot(*axis), axis[along]);
            if slope.abs() < 1e-5 {
                if at.abs() >= half {
                    return [0.0, 0.0];
                }
                continue;
            }
            let ends = [(-half - at) / slope, (half - at) / slope];
            through[0] = through[0].max(ends[0].min(ends[1]));
            through[1] = through[1].min(ends[0].max(ends[1]));
        }
        through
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
    /// How far each voxel is closed to the sky coming down, from 0 to 255 for
    /// right across (see [`coming_down`]).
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

/// How far ground in these octants closes its voxel, 255 being right across.
fn ground_silhouette(mask: u8) -> u8 {
    let most = (0..3).map(|axis| {
        let [low, high] = HALVES[axis];
        let folded = (mask & low) | ((mask & high) >> (1 << axis));
        folded.count_ones()
    });
    (most.max().unwrap_or(0) * 64).saturating_sub(1) as u8
}

/// Whether the upper half of a voxel is all air: empty, or a floor in its
/// lower half with what stands on it above. The sun comes into that air as
/// into an empty voxel's.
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
                            let filled = &mut self.filled[index(x, y, z)];
                            *filled = (*filled).max(ground_silhouette(mask));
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
            if blocker.thin {
                continue;
            }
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

/// The sky as it comes down: each voxel gets the mean of the nine over it, of
/// what those let through. A closed voxel's own value is still what comes down
/// on it, so a surface reading the air over a floor doesn't dip into the
/// floor.
fn coming_down(occupancy: &Occupancy) -> Vec<f32> {
    let [width, height, depth] = DIMS;
    let mut sky = vec![1.0f32; occupancy.filled.len()];
    // What the layer above lets through, with its nearest columns again past
    // the grid's sides.
    let stride = width + 2;
    let mut above = vec![1.0f32; stride * (depth + 2)];
    let mut across = above.clone();
    for y in (0..height).rev() {
        for z in 0..depth + 2 {
            let from = z.clamp(1, depth) * stride;
            above[from] = above[from + 1];
            above[from + width + 1] = above[from + width];
            for x in 1..=width {
                across[z * stride + x] =
                    above[from + x - 1] + above[from + x] + above[from + x + 1];
            }
        }
        for z in 0..depth {
            let row = index(0, y, z);
            let sums: [&[f32]; 3] =
                std::array::from_fn(|i| &across[(z + i) * stride + 1..][..width]);
            let next = &mut above[(z + 1) * stride + 1..][..width];
            for x in 0..width {
                let light = (sums[0][x] + sums[1][x] + sums[2][x]) * (1.0 / 9.0);
                sky[row + x] = light;
                next[x] = light * (1.0 - f32::from(occupancy.filled[row + x]) / 255.0);
            }
        }
    }
    sky
}

/// `values` with every voxel holding a part raised to the brightest open
/// voxel beside it. A surface reads the grid
/// filtered, and otherwise the ground at the foot of every part would dip
/// toward the part's own dark cell.
fn open_beside(occupancy: &Occupancy, values: &[f32]) -> Vec<f32> {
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
                        values[n]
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
    let sky = coming_down(occupancy);
    let toward = if toward.y > 0.0 { toward } else { Vec3::Y };
    let sun = propagate(occupancy, toward);
    let mut sun = open_beside(occupancy, &sun);
    for (value, &mask) in sun.iter_mut().zip(&occupancy.masks) {
        if walled_off(mask, toward) {
            *value = 0.0;
        }
    }
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    sky.iter()
        .zip(&sun)
        .flat_map(|(&sky, &sun)| [byte(1.0 - (1.0 - sky).max(0.0).powf(FILLING)), byte(sun)])
        .collect()
}

#[cfg(test)]
#[path = "skylight/tests.rs"]
mod tests;
