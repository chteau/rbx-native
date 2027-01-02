//! Where blades grow: the grassy, upward-facing, dry triangles of a chunk's
//! solid surface ([`patches`]), and blades scattered over them ([`scatter`]).
//!
//! Everything random is seeded from a triangle's own corners, so a chunk
//! re-meshed into the same triangles grows the same blades, and an edit to
//! one chunk never moves a blade in another.

use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use rbx_terrain::mesh::{Blend, ChunkMesh};
use rbx_terrain::{Material, VoxelGrid, CHUNK, VOXEL_STUDS};

/// Blades per square stud of surface at full density: about as many as show
/// the ground in as much of a film of the real client from straight above.
const BLADES_PER_STUD: f32 = 5.5;
/// Below this upward component a slope grows nothing; full density from
/// `FLAT` up. Roblox's grass thins out on hillsides and leaves cliffs bare.
const STEEP: f32 = 0.6;
const FLAT: f32 = 0.8;
/// The Grass weight band a blade's odds rise across: the terrain shader
/// draws the material border about where Grass crosses one half, and the
/// blades stop with it.
const BORDER: Range<f32> = 0.35..0.65;
/// Side of the square columns a chunk's blades are grouped into, in studs:
/// the unit of culling and of distance thinning.
const TILE: f32 = 16.0;
const TILES: usize = (CHUNK as f32 * VOXEL_STUDS / TILE) as usize;

/// The grassy triangles of one chunk's solid surface: a big map's are kept
/// for as long as it is open, so each corner once.
#[derive(Debug, Clone, Default, PartialEq)]
pub(in crate::renderer::terrain) struct Patches {
    /// Corners and their Grass weight, 0 to 1.
    points: Vec<(Vec3, f32)>,
    /// Three of `points`, how flat they lie ([`Patch::up`]), and the slot
    /// that is most of the grass there.
    triangles: Vec<([u32; 3], f32, u8)>,
}

impl Patches {
    pub(in crate::renderer::terrain) fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    fn iter(&self) -> impl Iterator<Item = Patch> + '_ {
        self.triangles.iter().map(|&(corners, up, slot)| {
            let points = corners.map(|i| self.points[i as usize]);
            Patch {
                corners: points.map(|(at, _)| at),
                grass: points.map(|(_, grass)| grass),
                up,
                slot,
            }
        })
    }
}

/// One grassy triangle.
struct Patch {
    corners: [Vec3; 3],
    /// Each corner's Grass weight, 0 to 1.
    grass: [f32; 3],
    /// How flat it is, as the mean of its normals' upward components.
    up: f32,
    slot: u8,
}

/// One blade, as the grass shader's per-instance record.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(super) struct BladeRaw {
    pub(super) root: [f32; 3],
    /// Yaw, height variation, sway offset and rank, each 0 to 255. A blade
    /// is drawn while its rank is under the density wanted where it stands.
    pub(super) shape: [u8; 4],
}

/// A column of blades, a contiguous range of the chunk's instance buffer
/// sorted by rank so any prefix of it is an even thinning.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Tile {
    /// The terrain slot the blades grow on, which colours them.
    pub(super) slot: u8,
    pub(super) blades: Range<u32>,
    pub(super) min: Vec3,
    pub(super) max: Vec3,
}

fn grass_weight(blend: &Blend, grassy: u64) -> f32 {
    blend
        .materials
        .iter()
        .zip(blend.weights)
        .filter(|(m, _)| is_grassy(**m, grassy))
        .map(|(_, w)| w)
        .sum()
}

fn is_grassy(material: Material, grassy: u64) -> bool {
    grassy >> material.slot() & 1 != 0
}

fn smoothstep(edge: Range<f32>, x: f32) -> f32 {
    let t = ((x - edge.start) / (edge.end - edge.start)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The triangles of `mesh` that can grow grass. Water above a triangle
/// drowns it: Roblox draws no grass on a lake bed. `grassy` has a bit set for
/// every slot that is made of Grass.
pub(in crate::renderer::terrain) fn patches(
    mesh: &ChunkMesh,
    grid: &VoxelGrid,
    grassy: u64,
) -> Patches {
    let surface = &mesh.solid;
    let mut made = Patches::default();
    // Where in `points` each of the surface's is.
    let mut kept = vec![u32::MAX; surface.positions.len()];
    let growing = (surface.indices.as_chunks::<3>().0.iter()).filter_map(|triangle| {
        let [a, b, c] = triangle.map(|i| i as usize);
        let grass = [a, b, c].map(|i| grass_weight(&mesh.blends[i], grassy));
        let up = [a, b, c]
            .iter()
            .map(|&i| surface.normals[i][1])
            .sum::<f32>()
            / 3.0;
        if grass.iter().all(|&w| w <= BORDER.start) || up <= STEEP {
            return None;
        }
        let corners = [a, b, c].map(|i| Vec3::from(surface.positions[i]));
        let above = (corners[0] + corners[1] + corners[2]) / 3.0 + Vec3::Y;
        let voxel = (above / VOXEL_STUDS).floor().as_ivec3().to_array();
        (grid.get(voxel).water_fraction() == 0.0).then(|| {
            let slot = most_of([a, b, c].map(|i| &mesh.blends[i]), grassy);
            (*triangle, grass, up, slot)
        })
    });
    for (triangle, grass, up, slot) in growing {
        let mut corners = triangle;
        for (corner, grass) in corners.iter_mut().zip(grass) {
            let point = *corner as usize;
            if kept[point] == u32::MAX {
                kept[point] = made.points.len() as u32;
                (made.points).push((Vec3::from(surface.positions[point]), grass));
            }
            *corner = kept[point];
        }
        made.triangles.push((corners, up, slot));
    }
    made.points.shrink_to_fit();
    made.triangles.shrink_to_fit();
    made
}

/// The slot that is most of the grass on a triangle.
fn most_of(corners: [&Blend; 3], grassy: u64) -> u8 {
    let mut shares = [0.0f32; Material::SLOTS];
    for blend in corners {
        for (material, weight) in blend.materials.iter().zip(blend.weights) {
            if is_grassy(*material, grassy) {
                shares[usize::from(material.slot())] += weight;
            }
        }
    }
    let most = (0..Material::SLOTS).max_by(|a, b| shares[*a].total_cmp(&shares[*b]));
    most.unwrap_or_default() as u8
}

/// SplitMix64: tiny, and plenty for scattering.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }

    fn byte(&mut self) -> u8 {
        (self.next() >> 56) as u8
    }
}

/// A seed from the triangle's corners in any order, so the index order the
/// mesher happened to emit never matters.
fn seed(corners: &[Vec3; 3]) -> u64 {
    corners
        .iter()
        .map(|c| {
            let q = (*c * 16.0).round().as_ivec3();
            let mut rng = Rng(q.x as u64 ^ ((q.y as u64) << 21) ^ ((q.z as u64) << 42));
            rng.next()
        })
        .fold(0u64, u64::wrapping_add)
}

/// Every blade `patches` grows at full density, grouped into tiles of the
/// chunk whose surface starts at `origin` (in studs).
pub(super) fn scatter(patches: &Patches, origin: Vec3) -> (Vec<BladeRaw>, Vec<Tile>) {
    let mut blades: Vec<((usize, u8), BladeRaw)> = Vec::new();
    for patch in patches.iter() {
        let [a, b, c] = patch.corners;
        let area = 0.5 * (b - a).cross(c - a).length();
        let mut rng = Rng(seed(&patch.corners));
        let count = (area * BLADES_PER_STUD + rng.unit()) as usize;
        let slope = smoothstep(STEEP..FLAT, patch.up);
        for _ in 0..count {
            // Uniform over the triangle.
            let (r1, r2) = (rng.unit().sqrt(), rng.unit());
            let w = [1.0 - r1, r1 * (1.0 - r2), r1 * r2];
            let grass = w[0] * patch.grass[0] + w[1] * patch.grass[1] + w[2] * patch.grass[2];
            let keep = smoothstep(BORDER, grass) * slope;
            let root = a * w[0] + b * w[1] + c * w[2];
            let shape = [rng.byte(), rng.byte(), rng.byte(), rng.byte()];
            if rng.unit() >= keep {
                continue;
            }
            let local = ((root - origin) / TILE).floor();
            let column = |v: f32| (v.max(0.0) as usize).min(TILES - 1);
            let tile = column(local.x) + column(local.z) * TILES;
            blades.push((
                (tile, patch.slot),
                BladeRaw {
                    root: root.to_array(),
                    shape,
                },
            ));
        }
    }
    blades.sort_by_key(|(tile, blade)| (*tile, blade.shape[3]));

    let mut tiles: Vec<Tile> = Vec::new();
    let mut last = (usize::MAX, 0);
    for (i, (tile, blade)) in blades.iter().enumerate() {
        let root = Vec3::from(blade.root);
        if *tile != last {
            last = *tile;
            tiles.push(Tile {
                slot: tile.1,
                blades: i as u32..i as u32,
                min: root,
                max: root,
            });
        }
        if let Some(open) = tiles.last_mut() {
            open.blades.end = i as u32 + 1;
            open.min = open.min.min(root);
            open.max = open.max.max(root);
        }
    }
    (blades.into_iter().map(|(_, blade)| blade).collect(), tiles)
}

/// The share of blades drawn `studs` from the eye: all of `density` out to
/// a third of `reach`, thinning to none at `reach`. `grass.wgsl`'s
/// `grass_density` is the same curve, per blade.
pub(super) fn density_at(studs: f32, reach: f32, density: f32) -> f32 {
    if reach <= 0.0 {
        return 0.0;
    }
    density * ((reach - studs) / (reach * (2.0 / 3.0))).clamp(0.0, 1.0)
}

#[cfg(test)]
#[path = "scatter/tests.rs"]
mod tests;
