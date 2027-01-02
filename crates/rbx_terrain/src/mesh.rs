//! Turns voxels into triangles, one chunk at a time.
//!
//! Roblox's own mesher is not public. This one is a Surface Nets mesher over
//! voxel fill: the solid surface passes between any solid voxel and an empty
//! one, its fill's share of the way from the one's centre to the other's.
//! That puts the top of a slab of full voxels 2 studs over the voxel
//! boundary, which is where the real client both draws it and collides with
//! it (filmed against a ruler from straight above). Water crosses at one
//! half, and lies flat at `fill × 4` studs up its voxel. Each surface vertex
//! sits at the average crossing in its cell, which rounds corners the way
//! smooth terrain does, and its normal is the fill gradient, so shading is
//! smooth too. Rock, planks and a few more are not round: see
//! [`crate::shape`].
//!
//! The solid surface is one mesh whatever it is made of: each vertex carries
//! weights for the materials around it (see [`Blend`]), so the renderer can
//! blend across a border rather than step along the voxel grid. Water gets
//! its own mesh, kept only where water meets air.

mod blend;

use crate::grid::{index_in_chunk, ChunkKey, CHUNK};
use crate::{shape, Cell, Material, Palette, VoxelGrid, VOXEL_STUDS};
use blend::Shares;
pub use blend::{Blend, BLEND};

/// Triangles in world studs, indices into `positions`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surface {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

impl Surface {
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChunkMesh {
    pub solid: Surface,
    /// `solid`'s material weights, one per vertex.
    pub blends: Vec<Blend>,
    pub water: Surface,
}

impl ChunkMesh {
    pub fn is_empty(&self) -> bool {
        self.solid.is_empty() && self.water.is_empty()
    }
}

/// Samples per side: the chunk plus one voxel on each side.
const SIDE: i32 = CHUNK + 2;

/// The chunk's voxels and the one-voxel layer around it, copied once so the
/// mesher never goes back to the chunk map.
struct Block {
    cells: Vec<Cell>,
}

impl Block {
    fn read(grid: &VoxelGrid, key: ChunkKey) -> Block {
        let origin = key.origin();
        let mut cells = vec![Cell::AIR; (SIDE * SIDE * SIDE) as usize];
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let neighbour = ChunkKey {
                        x: key.x + dx,
                        y: key.y + dy,
                        z: key.z + dz,
                    };
                    let Some(source) = grid.chunk(neighbour) else {
                        continue;
                    };
                    // The part of the sample block this neighbour covers,
                    // in local coordinates (-1..=CHUNK).
                    let span = |d: i32| match d {
                        -1 => (-1, -1),
                        0 => (0, CHUNK - 1),
                        _ => (CHUNK, CHUNK),
                    };
                    let (sx, sy, sz) = (span(dx), span(dy), span(dz));
                    for y in sy.0..=sy.1 {
                        for z in sz.0..=sz.1 {
                            for x in sx.0..=sx.1 {
                                let world = [origin[0] + x, origin[1] + y, origin[2] + z];
                                cells[Self::index([x, y, z])] = source.get(index_in_chunk(world));
                            }
                        }
                    }
                }
            }
        }
        Block { cells }
    }

    fn index(local: [i32; 3]) -> usize {
        ((local[0] + 1) + SIDE * ((local[2] + 1) + SIDE * (local[1] + 1))) as usize
    }

    fn get(&self, local: [i32; 3]) -> Cell {
        self.cells[Self::index(local)]
    }
}

/// Which field a pass meshes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Solid,
    /// Water alone. Its surface is kept only where water meets air: a field
    /// of water and solid together would follow the shore up the slope, and
    /// the water vertices beside it would rise out of the sand.
    Water,
}

fn density(cell: Cell, field: Field) -> f32 {
    match field {
        Field::Solid => cell.solid_fraction(),
        Field::Water => cell.water_fraction(),
    }
}

/// Where water's surface crosses.
const ISO: f32 = 0.5;

/// Whether a voxel this full of the field is on its inside.
fn inside(fill: f32, field: Field) -> bool {
    match field {
        Field::Solid => fill > 0.0,
        Field::Water => fill >= ISO,
    }
}

/// Meshes one chunk. Its surfaces are the faces between each of its voxels
/// and the voxel above, north or east of it; together with its neighbours'
/// meshes that covers every face exactly once, with matching vertices on
/// both sides of a chunk seam. `palette` says what the slots are made of.
pub fn mesh_chunk(grid: &VoxelGrid, palette: &Palette, key: ChunkKey) -> ChunkMesh {
    let block = Block::read(grid, key);
    if block.cells.iter().all(|c| c.is_air()) {
        return ChunkMesh::default();
    }
    let origin = key.origin();
    let mut solid = Builder::default();
    let mut solid_net = Net::new(&block, palette, Field::Solid, origin);
    let mut water = Builder::default();
    let mut wet_net = Net::new(&block, palette, Field::Water, origin);
    for y in 0..CHUNK {
        for z in 0..CHUNK {
            for x in 0..CHUNK {
                let v = [x, y, z];
                for axis in 0..3 {
                    let mut n = v;
                    n[axis] += 1;
                    let (a, b) = (block.get(v), block.get(n));
                    // Solid surface.
                    let (da, db) = (density(a, Field::Solid), density(b, Field::Solid));
                    let within = inside(da, Field::Solid);
                    if within != inside(db, Field::Solid) {
                        solid_net.quad(&mut solid, v, axis, within);
                    }
                    // Water surface: the water field crosses into a voxel
                    // that is not mostly solid (water against terrain is
                    // hidden inside it).
                    let (wa, wb) = (density(a, Field::Water), density(b, Field::Water));
                    if (wa >= ISO) != (wb >= ISO) {
                        let outside = if wa >= ISO { b } else { a };
                        if outside.solid_fraction() < ISO {
                            wet_net.quad(&mut water, v, axis, wa >= ISO);
                        }
                    }
                }
            }
        }
    }
    ChunkMesh {
        solid: solid.surface,
        blends: solid.blends,
        water: water.surface,
    }
}

/// Every chunk that can hold a surface: each stored chunk, and the chunk
/// below, south and west of it, which owns the faces against it.
pub fn meshable_chunks(grid: &VoxelGrid) -> std::collections::BTreeSet<ChunkKey> {
    let mut keys = std::collections::BTreeSet::new();
    for key in grid.chunk_keys() {
        keys.insert(key);
        keys.insert(ChunkKey {
            x: key.x - 1,
            ..key
        });
        keys.insert(ChunkKey {
            y: key.y - 1,
            ..key
        });
        keys.insert(ChunkKey {
            z: key.z - 1,
            ..key
        });
    }
    keys
}

#[derive(Default)]
struct Builder {
    surface: Surface,
    /// Left empty by the water pass.
    blends: Vec<Blend>,
    /// (Cell, the quad's blend materials) → vertex index in this builder, so
    /// quads share vertices wherever they agree on what to blend.
    vertices: std::collections::HashMap<([i32; 3], [Material; BLEND]), u32>,
}

/// A cell's surface vertex.
#[derive(Clone, Copy)]
struct Dual {
    position: [f32; 3],
    /// Outward.
    normal: [f32; 3],
    /// Zero in the water pass, which blends nothing.
    shares: Shares,
    /// The slot that shapes it. Air in the water pass.
    slot: Material,
    /// Lit as part of the flat triangle it is a corner of.
    faceted: bool,
}

/// The dual vertices of one field: one per cell (cube of 8 voxel centres)
/// the surface crosses, computed on first use.
struct Net<'a> {
    block: &'a Block,
    palette: &'a Palette,
    field: Field,
    origin: [i32; 3],
    cache: std::collections::HashMap<[i32; 3], Dual>,
}

impl<'a> Net<'a> {
    fn new(block: &'a Block, palette: &'a Palette, field: Field, origin: [i32; 3]) -> Net<'a> {
        Net {
            block,
            palette,
            field,
            origin,
            cache: std::collections::HashMap::new(),
        }
    }

    /// The cell whose lowest corner is voxel `c`, in studs.
    fn vertex(&mut self, c: [i32; 3]) -> Dual {
        if let Some(found) = self.cache.get(&c) {
            return *found;
        }
        let corners: [Cell; 8] = std::array::from_fn(|i| {
            self.block.get([
                c[0] + (i & 1) as i32,
                c[1] + (i >> 1 & 1) as i32,
                c[2] + (i >> 2 & 1) as i32,
            ])
        });
        let d = corners.map(|cell| density(cell, self.field));
        let mut sum = [0.0f32; 3];
        let mut crossings = 0.0;
        for (i, j) in EDGES {
            let (a, b) = (d[i], d[j]);
            if inside(a, self.field) == inside(b, self.field) {
                continue;
            }
            let t = match self.field {
                Field::Solid if a > 0.0 => a,
                Field::Solid => 1.0 - b,
                Field::Water => {
                    let (a, b) = (water_extent(a, i, j), water_extent(b, j, i));
                    (ISO - a) / (b - a)
                }
            };
            for (axis, s) in sum.iter_mut().enumerate() {
                let pa = (i >> axis & 1) as f32;
                let pb = (j >> axis & 1) as f32;
                *s += pa + (pb - pa) * t;
            }
            crossings += 1.0;
        }
        let local = if crossings > 0.0 {
            sum.map(|s| s / crossings)
        } else {
            [0.5; 3]
        };
        let slot = match self.field {
            Field::Solid => shape::leading(&corners),
            Field::Water => Material::Air,
        };
        let material = self.palette.base(slot);
        let corner: [i32; 3] = std::array::from_fn(|a| self.origin[a] + c[a] + 1);
        let offset = local.map(|l| f64::from((l - 0.5) * VOXEL_STUDS));
        let offset = shape::shaped(material, corner, offset);
        let position = std::array::from_fn(|a| corner[a] as f32 * VOXEL_STUDS + offset[a] as f32);
        // Fill falls outward, so the outward normal is minus its gradient.
        let g = [
            (d[1] + d[3] + d[5] + d[7]) - (d[0] + d[2] + d[4] + d[6]),
            (d[2] + d[3] + d[6] + d[7]) - (d[0] + d[1] + d[4] + d[5]),
            (d[4] + d[5] + d[6] + d[7]) - (d[0] + d[1] + d[2] + d[3]),
        ];
        let len = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt();
        let normal = if len > 1e-6 {
            g.map(|v| -v / len)
        } else {
            [0.0, 1.0, 0.0]
        };
        let shares = match self.field {
            Field::Solid => blend::shares(corners.into_iter()),
            Field::Water => [0.0; Material::SLOTS],
        };
        let dual = Dual {
            position,
            normal,
            shares,
            slot,
            faceted: shape::is_faceted(material),
        };
        self.cache.insert(c, dual);
        dual
    }

    /// The quad across the face between voxel `v` and its neighbour along
    /// `axis`, wound so its front faces out of the filled side.
    fn quad(&mut self, builder: &mut Builder, v: [i32; 3], axis: usize, inside_first: bool) {
        let (u, w) = ((axis + 1) % 3, (axis + 2) % 3);
        let mut cells = [v; 4];
        cells[1][u] -= 1;
        cells[2][u] -= 1;
        cells[2][w] -= 1;
        cells[3][w] -= 1;
        let duals = cells.map(|cell| self.vertex(cell));
        let materials = match self.field {
            Field::Solid => blend::pick(duals.each_ref().map(|d| &d.shares)),
            Field::Water => [Material::Air; BLEND],
        };
        // Split along one diagonal, or along the other where its corners are
        // not all of one slot, as the collision mesh is.
        let mixed = duals.iter().any(|d| d.slot != duals[0].slot);
        let halves = match mixed {
            true => [[0, 1, 2], [0, 2, 3]],
            false => [[0, 1, 3], [1, 2, 3]],
        };
        for [a, b, c] in halves {
            // (axis, u, w) is right-handed, so a→b→c turns counter-clockwise
            // seen from +axis.
            let corners = if inside_first { [a, b, c] } else { [a, c, b] };
            let face = match duals.iter().any(|d| d.faceted) {
                true => match facing(corners.map(|i| duals[i].position)) {
                    Some(face) => face,
                    // Two steps met in a point: nothing to draw.
                    None => continue,
                },
                false => [0.0; 3],
            };
            for i in corners {
                let id = match duals[i].faceted {
                    true => self.push(builder, &duals[i], face, materials),
                    false => match builder.vertices.get(&(cells[i], materials)) {
                        Some(id) => *id,
                        None => {
                            let id = self.push(builder, &duals[i], duals[i].normal, materials);
                            builder.vertices.insert((cells[i], materials), id);
                            id
                        }
                    },
                };
                builder.surface.indices.push(id);
            }
        }
    }

    fn push(
        &self,
        builder: &mut Builder,
        dual: &Dual,
        normal: [f32; 3],
        materials: [Material; BLEND],
    ) -> u32 {
        builder.surface.positions.push(dual.position);
        builder.surface.normals.push(normal);
        if self.field == Field::Solid {
            builder.blends.push(blend::blend(&dual.shares, materials));
        }
        builder.surface.positions.len() as u32 - 1
    }
}

/// The way a triangle faces, `None` for one without an area.
fn facing([a, b, c]: [[f32; 3]; 3]) -> Option<[f32; 3]> {
    let side = |p: [f32; 3]| [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let (u, v) = (side(b), side(c));
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    (length > 1e-4).then(|| n.map(|v| v / length))
}

/// The fill a water corner stands for on the edge from corner `from` to
/// `to`. Water lies in its voxel like a liquid: across all of it and up
/// from its floor, so it reads as full toward the sides and below, and as
/// its own fill only toward the voxel above. Read as a plain fill, the
/// half-full rim Studio's `FillBlock` leaves around a block pulls every
/// side and the bottom in to the voxel centres, and a 6-stud block draws as
/// a sheet; this way it keeps its 6 studs and its full width, as in Studio.
/// Only the crossing moves: which edges cross is still decided by the fill.
fn water_extent(fill: f32, from: usize, to: usize) -> f32 {
    let upward = from & 2 == 0 && to & 2 != 0;
    if fill < ISO || upward {
        fill
    } else {
        1.0
    }
}

/// The 12 edges of a cell as pairs of corner indices (bit 0 = x, 1 = y,
/// 2 = z).
const EDGES: [(usize, usize); 12] = [
    (0, 1),
    (2, 3),
    (4, 5),
    (6, 7),
    (0, 2),
    (1, 3),
    (4, 6),
    (5, 7),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
];

#[cfg(test)]
mod tests;
