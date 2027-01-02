//! Smooth terrain at run time: the voxels (read from `Terrain.SmoothGrid`
//! and written back after every edit, so replication and the renderer see
//! them), the `Terrain` API's edits, a collision mesh per chunk, and the
//! water that floats parts and swims characters.

use std::collections::{BTreeMap, BTreeSet};

use rapier3d::parry::query::{Ray, RayCullingMode};
use rapier3d::prelude::*;
use rbx_dom::{Ref, Variant, WeakDom};
use rbx_lua::server::{
    read_palette, terrain_voxels, write_palette, QueryHit, TerrainOp, TerrainReply,
};
use rbx_terrain::{mesh, shape, smooth_grid, Cell, ChunkKey, Material, Palette, VoxelGrid, CHUNK};
use rustc_hash::FxHashMap;

/// Studs along a voxel edge.
const CELL: Real = 4.0;

/// Studs along a chunk edge.
const CHUNK_STUDS: Real = CHUNK as Real * CELL;
/// How far a chunk's collision surface can reach out of it: its outermost
/// vertices sit between the centres of the voxels on either side.
const OVERHANG: Real = CELL / 2.0;
/// Slack on a chunk's box, for rounding and for a shape cast's tolerance.
const SLACK: Real = 0.5;
/// Terrain of up to this many stored chunks (1024 studs across, when flat)
/// has all its colliders in the world from the start.
const SMALL: usize = 64;

/// The collision shapes of one chunk, one per material, and the stamp of
/// their build.
pub(crate) type ChunkShapes = (u64, Vec<(Material, SharedShape)>);

#[derive(Default)]
pub(crate) struct Terrain {
    pub(crate) referent: Option<Ref>,
    pub(crate) grid: VoxelGrid,
    palette: Palette,
    encoder: smooth_grid::Encoder,
    /// The `SmoothGrid` bytes last read or written, to tell our own write
    /// from a replicated one.
    bytes: Vec<u8>,
    /// The `SmoothGrid` bytes last loaded or replicated in, which the next
    /// replicated copy is diffed against: a client's own edits elsewhere
    /// survive a server edit, as Roblox replicates terrain by region.
    remote: Vec<u8>,
    /// This side edited its voxels since they were last loaded.
    edited: bool,
    /// The collision shapes built so far, empty ones too. A chunk's are
    /// built when something first comes near it (a ray, a body) and dropped
    /// when an edit reaches it: a map several thousand studs across has
    /// millions of triangles, and a run gets close to few of them.
    shapes: FxHashMap<ChunkKey, ChunkShapes>,
    /// The stamp last given to a chunk's shapes.
    stamp: u64,
    /// The chunks that can hold a surface lie in this box, both ends
    /// included. Worked out again after an edit.
    bounds: Option<Option<(ChunkKey, ChunkKey)>>,
    /// Bumped whenever the voxels change.
    pub(crate) version: u64,
}

/// The voxels a chunk's collision surface is worked out from, its own and
/// two more on every side, in one block.
struct Block {
    min: [i32; 3],
    cells: Vec<Cell>,
}

impl Block {
    const MARGIN: i32 = 2;
    const SIDE: i32 = CHUNK + 2 * Self::MARGIN;

    fn read(grid: &VoxelGrid, key: ChunkKey) -> Block {
        let min = key.origin().map(|v| v - Self::MARGIN);
        Block {
            min,
            cells: grid.copy_box(min, [Self::SIDE; 3]),
        }
    }

    fn get(&self, v: [i32; 3]) -> Cell {
        let [x, y, z] = [0, 1, 2].map(|a| v[a] - self.min[a]);
        self.cells[(x + Self::SIDE * (z + Self::SIDE * y)) as usize]
    }
}

/// The part of `within` (a stretch of a ray from `from` along `dir`) between
/// `lo` and `hi` on one axis.
fn slab(
    from: Real,
    dir: Real,
    (lo, hi): (Real, Real),
    within: (Real, Real),
) -> Option<(Real, Real)> {
    if dir == 0.0 {
        return (lo..=hi).contains(&from).then_some(within);
    }
    let (a, b) = ((lo - from) / dir, (hi - from) / dir);
    let found = (within.0.max(a.min(b)), within.1.min(a.max(b)));
    (found.0 <= found.1).then_some(found)
}

/// The least and greatest chunk coordinate whose surface can reach between
/// `lo` and `hi` on one axis, of those from `least` to `most`.
fn span(lo: Real, hi: Real, least: i32, most: i32) -> std::ops::RangeInclusive<i32> {
    let first = ((lo - OVERHANG - SLACK) / CHUNK_STUDS).floor() as i32;
    let last = ((hi + OVERHANG + SLACK) / CHUNK_STUDS).floor() as i32;
    first.max(least)..=last.min(most)
}

/// The box a chunk's surface stays in along one axis, `more` wider.
fn reach(at: i32, more: Real) -> (Real, Real) {
    let origin = Real::from(at) * CHUNK_STUDS;
    let out = OVERHANG + SLACK + more;
    (origin - out, origin + CHUNK_STUDS + out)
}

/// A `BinaryString` property's bytes, whichever variant holds them.
fn blob(value: Option<&Variant>) -> &[u8] {
    match value {
        Some(Variant::String(text)) => text.as_bytes(),
        Some(Variant::Unknown { raw, .. }) => raw,
        _ => &[],
    }
}

/// Bytes as the binary format's `BinaryString` (type 1).
fn binary(bytes: Vec<u8>) -> Variant {
    Variant::Unknown {
        type_id: 1,
        raw: bytes.into(),
    }
}

/// The workspace's `Terrain`.
pub(crate) fn find(dom: &WeakDom) -> Option<Ref> {
    let workspace = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "Workspace"))?;
    dom.get(workspace)?
        .children()
        .iter()
        .copied()
        .find(|c| dom.get(*c).is_some_and(|i| i.class() == "Terrain"))
}

/// A ray against one collision mesh, seeing only one side of it.
fn cull(
    shape: &SharedShape,
    ray: &Ray,
    max: Real,
    culling: RayCullingMode,
) -> Option<rapier3d::parry::query::RayIntersection> {
    shape
        .as_trimesh()?
        .cast_local_ray_with_culling(ray, max, culling)
}

/// The collision meshes of one chunk, one per material: the one its slot is
/// made of, which is what a ray, a foot or a wheel finds.
fn chunk_shapes(
    grid: &VoxelGrid,
    palette: &Palette,
    key: ChunkKey,
) -> Vec<(Material, SharedShape)> {
    // Nothing on either side of its faces.
    let stored = |x, y, z| {
        grid.chunk(ChunkKey {
            x: key.x + x,
            y: key.y + y,
            z: key.z + z,
        })
        .is_some()
    };
    if !(stored(0, 0, 0) || stored(1, 0, 0) || stored(0, 1, 0) || stored(0, 0, 1)) {
        return Vec::new();
    }
    let block = Block::read(grid, key);
    let triangles = collision_triangles(&block, palette, key);
    if triangles.is_empty() {
        return Vec::new();
    }
    let mut by_material: BTreeMap<u8, (Vec<Vector>, Vec<[u32; 3]>)> = BTreeMap::new();
    for [a, b, c] in triangles {
        let material = palette.base(solid_near(&block, (a + b + c) / 3.0));
        let (points, indices) = by_material.entry(material.slot()).or_default();
        let base = points.len() as u32;
        points.extend([a, b, c]);
        indices.push([base, base + 1, base + 2]);
    }
    by_material
        .into_iter()
        .filter_map(|(slot, (points, indices))| {
            let material = Material::from_slot(slot)?;
            // Oriented, so a ray or a body inside knows it is inside.
            let shape = SharedShape::trimesh_with_flags(
                points.clone(),
                indices.clone(),
                TriMeshFlags::ORIENTED
                    | TriMeshFlags::MERGE_DUPLICATE_VERTICES
                    | TriMeshFlags::FIX_INTERNAL_EDGES,
            )
            .or_else(|_| {
                SharedShape::trimesh_with_flags(
                    points,
                    indices,
                    TriMeshFlags::MERGE_DUPLICATE_VERTICES,
                )
            })
            .ok()?;
            Some((material, shape))
        })
        .collect()
}

/// The collision surface of one chunk, as triangles in studs. It is not
/// the drawn surface: Roblox's collides half a cell further out
/// (TerrainRaycast: a slab filled to a cell boundary is hit 2 studs
/// above it, one filled 1, 2, 3 studs into its top cell 1, 0, -1 stud
/// above that boundary). That is a surface net over "any solid at all",
/// each crossing `f` of the way from a solid voxel's centre (`f` its
/// fill) toward the empty one, its vertex in each dual cell the mean of
/// its crossings. The faces between a voxel and the one above, north
/// or east of it belong to the voxel's chunk. A quad splits along one
/// diagonal, or along the other when its corners' materials (see
/// [`shape::leading`]) are not all the same (TerrainRaycast
/// `sand_ball`: a Sand ball on a Grass slab is hit 0.2 to 0.8 off along its
/// rim otherwise, where a Grass one matches throughout). Rock, planks and a
/// few more are not that round (see [`shape`]).
fn collision_triangles(block: &Block, palette: &Palette, key: ChunkKey) -> Vec<[Vector; 3]> {
    let fill = |v: [i32; 3]| block.get(v).solid_fraction();
    let centre = |v: [i32; 3]| (Vector::new(v[0] as Real, v[1] as Real, v[2] as Real) + 0.5) * CELL;
    const DUALS: i32 = CHUNK + 1;
    let mut vertices: Vec<Option<Option<(Vector, Material)>>> =
        vec![None; (DUALS * DUALS * DUALS) as usize];
    let origin = key.origin();
    // The vertex of the dual cell whose least corner is voxel `v`, and
    // its material.
    let mut vertex = |v: [i32; 3]| -> Option<(Vector, Material)> {
        let [x, y, z] = [0, 1, 2].map(|a| v[a] - origin[a] + 1);
        let at = (x + DUALS * (z + DUALS * y)) as usize;
        *vertices[at].get_or_insert_with(|| {
            let corner = |i: usize| {
                [
                    v[0] + (i & 1) as i32,
                    v[1] + ((i >> 1) & 1) as i32,
                    v[2] + ((i >> 2) & 1) as i32,
                ]
            };
            let (mut sum, mut n) = (Vector::ZERO, 0.0);
            let material = shape::leading(&std::array::from_fn(|i| block.get(corner(i))));
            for i in 0..8 {
                for bit in [1, 2, 4] {
                    let j = i | bit;
                    if j == i {
                        continue;
                    }
                    let (a, b) = (corner(i), corner(j));
                    let (fa, fb) = (fill(a), fill(b));
                    if (fa > 0.0) == (fb > 0.0) {
                        continue;
                    }
                    let (solid, empty, f) = if fa > 0.0 { (a, b, fa) } else { (b, a, fb) };
                    sum += centre(solid).lerp(centre(empty), Real::from(f));
                    n += 1.0;
                }
            }
            (n > 0.0).then(|| {
                let shared = v.map(|v| v + 1);
                let [x, y, z] = shared.map(|v| v as Real * CELL);
                let shared_at = Vector::new(x, y, z);
                let offset = (sum / n - shared_at).to_array();
                let offset = shape::shaped(palette.base(material), shared, offset);
                (shared_at + Vector::from_array(offset), material)
            })
        })
    };
    let mut triangles = Vec::new();
    for y in 0..CHUNK {
        for z in 0..CHUNK {
            for x in 0..CHUNK {
                let v = [origin[0] + x, origin[1] + y, origin[2] + z];
                let here = fill(v) > 0.0;
                for axis in 0..3 {
                    let mut n = v;
                    n[axis] += 1;
                    if (fill(n) > 0.0) == here {
                        continue;
                    }
                    let (b, c) = ((axis + 1) % 3, (axis + 2) % 3);
                    let cell = |db: i32, dc: i32| {
                        let mut m = v;
                        m[b] -= db;
                        m[c] -= dc;
                        m
                    };
                    let quad = [cell(0, 0), cell(1, 0), cell(1, 1), cell(0, 1)].map(&mut vertex);
                    // Wound to face the empty side.
                    if let [Some(q0), Some(q1), Some(q2), Some(q3)] = quad {
                        let mixed = [q1, q2, q3].iter().any(|q| q.1 != q0.1);
                        let [p0, p1, p2, p3] = if mixed {
                            [q1.0, q2.0, q3.0, q0.0]
                        } else {
                            [q0.0, q1.0, q2.0, q3.0]
                        };
                        if here {
                            triangles.push([p0, p1, p3]);
                            triangles.push([p1, p2, p3]);
                        } else {
                            triangles.push([p0, p3, p1]);
                            triangles.push([p1, p3, p2]);
                        }
                    }
                }
            }
        }
    }
    // Two steps that met in a point leave a triangle without an area.
    triangles.retain(|[a, b, c]| (*b - *a).cross(*c - *a).length_squared() > 1e-8);
    triangles
}

/// The solid material the surface at `p` belongs to: the fullest solid
/// voxel of the eight whose centres surround it.
fn solid_near(block: &Block, p: Vector) -> Material {
    let base = (p / CELL).floor();
    let mut best = (0.0, Real::MAX, Material::Air);
    for i in 0..27 {
        let v = [i % 3, (i / 3) % 3, i / 9].map(|d| d - 1);
        let v = [
            base.x as i32 + v[0],
            base.y as i32 + v[1],
            base.z as i32 + v[2],
        ];
        let cell = block.get(v);
        let fill = cell.solid_fraction();
        let far =
            ((Vector::new(v[0] as Real, v[1] as Real, v[2] as Real) + 0.5) * CELL).distance(p);
        if fill > best.0 || (fill == best.0 && fill > 0.0 && far < best.1) {
            best = (fill, far, cell.material);
        }
    }
    best.2
}

impl Terrain {
    /// Reads the workspace's terrain from `dom`.
    pub(crate) fn load(&mut self, dom: &WeakDom) {
        // The versions go on, or a world built from the last terrain would
        // take this one for it.
        *self = Terrain {
            version: self.version + 1,
            stamp: self.stamp,
            ..Terrain::default()
        };
        let Some(referent) = find(dom) else {
            return;
        };
        self.referent = Some(referent);
        let properties = dom.get(referent).map(|i| i.properties());
        self.palette = read_palette(dom, referent);
        self.reload(properties.map_or(&[][..], |p| blob(p.get("SmoothGrid"))));
    }

    fn reload(&mut self, bytes: &[u8]) {
        self.grid = smooth_grid::decode(bytes).unwrap_or_default();
        self.bytes = bytes.to_vec();
        self.remote = bytes.to_vec();
        self.edited = false;
        self.shapes.clear();
        self.grid.take_dirty();
        self.bounds = None;
        self.version += 1;
    }

    /// The slots changed from `before`: shapes are made per material.
    fn repaved(&mut self, before: &Palette) {
        if self.palette.differs_in_base(before) {
            self.shapes.clear();
            self.version += 1;
        }
    }

    /// Drops the shapes of the chunks edits have reached.
    fn outdate(&mut self) {
        for key in self.grid.take_dirty() {
            self.shapes.remove(&key);
        }
        self.bounds = None;
        self.version += 1;
    }

    /// `SmoothGrid` changed in the DOM (replicated from the server, or an
    /// editor's write): reads it unless it is what this side wrote. Over
    /// edits of this side's own only the voxels the new copy changed are
    /// taken, and `true` asks for the merged voxels to be written back.
    pub(crate) fn changed(&mut self, dom: &WeakDom, referent: Ref) -> bool {
        if Some(referent) != self.referent {
            return false;
        }
        let Some(instance) = dom.get(referent) else {
            return false;
        };
        let before = std::mem::replace(&mut self.palette, read_palette(dom, referent));
        self.repaved(&before);
        let bytes = blob(instance.properties().get("SmoothGrid"));
        if bytes == self.bytes.as_slice() {
            return false;
        }
        if smooth_grid::apply_delta(&mut self.grid, &self.remote, bytes).is_err() {
            let bytes = bytes.to_vec();
            self.reload(&bytes);
            return false;
        }
        self.remote = bytes.to_vec();
        self.outdate();
        if !self.edited {
            self.bytes = bytes.to_vec();
        }
        self.edited
    }

    /// The stamp of the shapes `key` has now, if they are built.
    pub(crate) fn stamp(&self, key: ChunkKey) -> Option<u64> {
        self.shapes.get(&key).map(|s| s.0)
    }

    /// Few enough chunks to have them all in the world from the start.
    pub(crate) fn is_small(&self) -> bool {
        self.grid.chunk_count() <= SMALL
    }

    /// Every chunk that can hold a surface.
    pub(crate) fn chunks(&self) -> BTreeSet<ChunkKey> {
        mesh::meshable_chunks(&self.grid)
    }

    fn bounds(&mut self) -> Option<(ChunkKey, ChunkKey)> {
        let grid = &self.grid;
        *self.bounds.get_or_insert_with(|| {
            let (min, max) = grid.chunk_bounds()?;
            let (min, max) = (
                ChunkKey::containing(min),
                ChunkKey::containing(max.map(|v| v - 1)),
            );
            // A chunk owns the faces against the ones above, north and east.
            Some((
                ChunkKey {
                    x: min.x - 1,
                    y: min.y - 1,
                    z: min.z - 1,
                },
                max,
            ))
        })
    }

    /// The chunks whose surface can reach into the box from `lo` to `hi`.
    pub(crate) fn chunks_in(
        &mut self,
        lo: Vector,
        hi: Vector,
    ) -> impl Iterator<Item = ChunkKey> + use<> {
        self.bounds().into_iter().flat_map(move |(min, max)| {
            let ys = span(lo.y, hi.y, min.y, max.y);
            let zs = span(lo.z, hi.z, min.z, max.z);
            span(lo.x, hi.x, min.x, max.x).flat_map(move |x| {
                let zs = zs.clone();
                ys.clone()
                    .flat_map(move |y| zs.clone().map(move |z| ChunkKey { x, y, z }))
            })
        })
    }

    /// The chunks a box of half size `half` can touch on its way from `from`
    /// along `dir`, up to `length` times it, each with where it gets there,
    /// nearest first.
    fn chunks_along(
        &mut self,
        from: Vector,
        dir: Vector,
        half: Vector,
        length: Real,
    ) -> Vec<(Real, ChunkKey)> {
        let Some((min, max)) = self
            .bounds()
            .filter(|_| from.is_finite() && dir.is_finite())
        else {
            return Vec::new();
        };
        // One axis at a time: the chunks the stretch left can touch on it,
        // and the shorter stretch inside each.
        let on = |axis: usize, (least, most): (i32, i32), within: (Real, Real)| {
            let (from, dir, half) = (from[axis], dir[axis], half[axis]);
            let whole = (reach(least, half).0, reach(most, half).1);
            slab(from, dir, whole, within)
                .into_iter()
                .flat_map(move |within| {
                    let (a, b) = (from + dir * within.0, from + dir * within.1);
                    span(a.min(b) - half, a.max(b) + half, least, most).filter_map(move |at| {
                        slab(from, dir, reach(at, half), within).map(|within| (at, within))
                    })
                })
        };
        let mut out = Vec::new();
        for (x, within) in on(0, (min.x, max.x), (0.0, length)) {
            for (z, within) in on(2, (min.z, max.z), within) {
                for (y, within) in on(1, (min.y, max.y), within) {
                    out.push((within.0, ChunkKey { x, y, z }));
                }
            }
        }
        out.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        out
    }

    /// The collision shapes of a chunk and the stamp of their build.
    pub(crate) fn shapes(&mut self, key: ChunkKey) -> &ChunkShapes {
        let (grid, palette, stamp) = (&self.grid, &self.palette, &mut self.stamp);
        self.shapes.entry(key).or_insert_with(|| {
            *stamp += 1;
            (*stamp, chunk_shapes(grid, palette, key))
        })
    }

    /// Builds what is missing of `keys`' shapes, on every core when there is
    /// enough of it.
    pub(crate) fn build(&mut self, keys: &[ChunkKey]) {
        let missing: Vec<ChunkKey> = keys
            .iter()
            .copied()
            .filter(|key| !self.shapes.contains_key(key))
            .collect();
        let threads = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(missing.len());
        if threads < 4 {
            return;
        }
        let (grid, palette) = (&self.grid, &self.palette);
        let next = std::sync::atomic::AtomicUsize::new(0);
        let built: Vec<_> = std::thread::scope(|scope| {
            let work = || {
                let mut built = Vec::new();
                while let Some(&key) =
                    missing.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    built.push((key, chunk_shapes(grid, palette, key)));
                }
                built
            };
            let threads: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
            threads
                .into_iter()
                .flat_map(|t| t.join().unwrap_or_default())
                .collect()
        });
        for (key, shapes) in built {
            self.stamp += 1;
            self.shapes.insert(key, (self.stamp, shapes));
        }
    }

    /// How much water is at `p`, 0 to 1: the voxels' water fractions
    /// blended between their centres, so 0.5 marks the surface.
    pub(crate) fn water_at(&self, p: Vector) -> Real {
        self.grid.water_at([p.x, p.y, p.z])
    }

    pub(crate) fn has_water(&self) -> bool {
        self.grid.has_water()
    }

    /// One `Terrain` method. Returns the reply and whether the voxels or
    /// the colours changed.
    pub(crate) fn apply(&mut self, op: TerrainOp) -> Result<(TerrainReply, bool), String> {
        let voxels = !op.is_palette();
        let before = (!voxels).then(|| self.palette.clone());
        let (reply, changed) = terrain_voxels::apply(&mut self.grid, &mut self.palette, op)?;
        if let Some(before) = before.filter(|_| changed) {
            self.repaved(&before);
        }
        if changed && voxels {
            self.outdate();
            self.edited = true;
        }
        Ok((reply, changed))
    }

    /// Writes the voxels and colours back to the DOM.
    pub(crate) fn write_back(&mut self, dom: &mut WeakDom) {
        let Some(referent) = self.referent else {
            return;
        };
        self.bytes = self.encoder.encode(&self.grid);
        let _ = dom.set_property(referent, "SmoothGrid", binary(self.bytes.clone()));
        let _ = write_palette(dom, referent, &self.palette);
    }

    /// The nearest terrain hit along `direction` (its whole length), against
    /// the collision mesh and, unless `ignore_water`, the water's surface.
    pub(crate) fn raycast(
        &mut self,
        origin: [f64; 3],
        direction: [f64; 3],
        ignore_water: bool,
    ) -> Option<QueryHit> {
        let referent = self.referent?;
        let (from, dir) = (Vector::from_array(origin), Vector::from_array(direction));
        let length = dir.length();
        if length <= 0.0 {
            return None;
        }
        let ray = Ray::new(from, dir);
        // The nearest hit; the first chunk's, where two meet right on it.
        let mut best: Option<(Real, Vector, Material, ChunkKey)> = None;
        for (enter, key) in self.chunks_along(from, dir, Vector::ZERO, 1.0) {
            if best.is_some_and(|b| enter > b.0) {
                break;
            }
            for (material, shape) in &self.shapes(key).1 {
                // Only surfaces it goes into: a ray from inside terrain
                // finds nothing there (TerrainRaycast `up_from_inside`).
                let hit = cull(shape, &ray, 1.0, RayCullingMode::IgnoreBackfaces);
                let nearer = |t: Real| best.is_none_or(|b| t < b.0 || (t == b.0 && key < b.3));
                if let Some(hit) = hit.filter(|h| nearer(h.time_of_impact)) {
                    best = Some((hit.time_of_impact, hit.normal, *material, key));
                }
            }
        }
        let mut best = best.map(|(t, normal, material, _)| (t, normal, material));
        if !ignore_water && self.has_water() {
            let limit = best.map_or(1.0, |b| b.0);
            if let Some(t) = self.water_entry(from, dir, limit) {
                best = Some((t, self.water_normal(from + dir * t), Material::Water));
            }
        }
        let (t, mut normal, material) = best?;
        if normal.dot(dir) > 0.0 {
            normal = -normal;
        }
        Some(QueryHit {
            part: referent,
            position: (from + dir * t).to_array(),
            normal: normal.to_array(),
            distance: t * length,
            material: Some(material.name()),
        })
    }

    /// How far below the collision surface `p` is, if it is inside terrain:
    /// straight up, the first surface met is one going out.
    pub(crate) fn depth(&mut self, p: Vector) -> Option<Real> {
        const FAR: Real = 1.0e4;
        let ray = Ray::new(p, Vector::Y);
        let (mut out, mut into) = (Real::MAX, Real::MAX);
        for (enter, key) in self.chunks_along(p, Vector::Y, Vector::ZERO, FAR) {
            if enter > out.min(into) {
                break;
            }
            for (_, shape) in &self.shapes(key).1 {
                let aabb = shape.compute_local_aabb();
                if p.x < aabb.mins.x
                    || p.x > aabb.maxs.x
                    || p.z < aabb.mins.z
                    || p.z > aabb.maxs.z
                    || p.y > aabb.maxs.y
                {
                    continue;
                }
                if let Some(hit) = cull(shape, &ray, FAR, RayCullingMode::IgnoreFrontfaces) {
                    out = out.min(hit.time_of_impact);
                }
                if let Some(hit) = cull(shape, &ray, FAR, RayCullingMode::IgnoreBackfaces) {
                    into = into.min(hit.time_of_impact);
                }
            }
        }
        (out < into).then_some(out)
    }

    /// `Blockcast`/`Spherecast` against the collision mesh (a part's own
    /// shape is not cast against terrain yet).
    pub(crate) fn shapecast(
        &mut self,
        shape: &rbx_lua::server::QueryShape,
        from: &Pose,
        direction: [f64; 3],
    ) -> Option<QueryHit> {
        use rbx_lua::server::QueryShape;
        let referent = self.referent?;
        let moving = match shape {
            QueryShape::Box(size) => {
                SharedShape::cuboid(size[0] / 2.0, size[1] / 2.0, size[2] / 2.0)
            }
            QueryShape::Ball(radius) => SharedShape::ball(*radius),
            QueryShape::Part(_) => return None,
        };
        let dir = Vector::from_array(direction);
        let options = rapier3d::parry::query::ShapeCastOptions {
            max_time_of_impact: 1.0,
            target_distance: 0.0,
            stop_at_penetration: false,
            compute_impact_geometry_on_penetration: true,
        };
        let mut best: Option<(Real, Vector, Vector, Material, ChunkKey)> = None;
        let aabb = moving.compute_aabb(from);
        for (enter, key) in self.chunks_along(aabb.center(), dir, aabb.half_extents(), 1.0) {
            if best.is_some_and(|b| enter > b.0) {
                break;
            }
            for (material, target) in &self.shapes(key).1 {
                let hit = rapier3d::parry::query::cast_shapes(
                    from,
                    dir,
                    &*moving,
                    &Pose::IDENTITY,
                    Vector::ZERO,
                    &**target,
                    options,
                );
                if let Ok(Some(hit)) = hit {
                    let t = hit.time_of_impact;
                    let nearer = |b: (Real, _, _, _, ChunkKey)| t < b.0 || (t == b.0 && key < b.4);
                    if t > 0.0 && best.is_none_or(nearer) {
                        best = Some((t, hit.witness2, hit.normal2, *material, key));
                    }
                }
            }
        }
        let (t, position, normal, material, _) = best?;
        Some(QueryHit {
            part: referent,
            position: position.to_array(),
            normal: normal.to_array(),
            distance: t * dir.length(),
            material: Some(material.name()),
        })
    }

    /// Where along `dir` (as a fraction of it, below `limit`) the ray first
    /// enters water from outside it.
    fn water_entry(&self, from: Vector, dir: Vector, limit: Real) -> Option<Real> {
        let step = 0.5 / dir.length();
        let wet = |t: Real| self.water_at(from + dir * t) >= 0.5;
        if wet(0.0) {
            return None;
        }
        let mut t = 0.0;
        while t < limit {
            let next = (t + step).min(limit);
            if wet(next) {
                let (mut lo, mut hi) = (t, next);
                for _ in 0..20 {
                    let mid = (lo + hi) / 2.0;
                    if wet(mid) {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                return Some(hi);
            }
            t = next;
        }
        None
    }

    fn water_normal(&self, p: Vector) -> Vector {
        let e = 0.25;
        let g = Vector::new(
            self.water_at(p - Vector::X * e) - self.water_at(p + Vector::X * e),
            self.water_at(p - Vector::Y * e) - self.water_at(p + Vector::Y * e),
            self.water_at(p - Vector::Z * e) - self.water_at(p + Vector::Z * e),
        );
        g.try_normalize().unwrap_or(Vector::Y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(terrain: &mut Terrain, y: f32, height: f64, material: &str) {
        let cframe = crate::humanoid::translated(crate::humanoid::identity(), [0.0, y, 0.0]);
        terrain
            .apply(TerrainOp::FillBlock {
                cframe,
                size: [32.0, height, 32.0],
                material: material.into(),
            })
            .unwrap();
    }

    /// A ray finds a slab of each material where Studio's does.
    #[test]
    fn slabs_are_as_high_as_in_studio() {
        let top = |material: &str| {
            let mut terrain = Terrain {
                referent: Some(Ref::new(1)),
                ..Terrain::default()
            };
            block(&mut terrain, -4.0, 8.0, material);
            let mut heights = (f64::MAX, f64::MIN);
            for i in -20..=20 {
                let from = [f64::from(i) * 0.37, 20.0, f64::from(i) * 0.29];
                let hit = terrain.raycast(from, [0.0, -40.0, 0.0], true).unwrap();
                heights = (
                    heights.0.min(hit.position[1]),
                    heights.1.max(hit.position[1]),
                );
            }
            heights
        };
        let near = |(low, high): (f64, f64), y: f64| {
            assert!(
                (low - y).abs() < 1e-3 && (high - y).abs() < 1e-3,
                "{low} {high}"
            );
        };
        near(top("Grass"), 2.0);
        near(top("Concrete"), 2.0);
        near(top("Cobblestone"), 1.8);
        near(top("WoodPlanks"), 0.0);
        let (low, high) = top("Rock");
        assert!(
            (0.8..1.9).contains(&low) && high <= 2.0 + 1e-3,
            "{low} {high}"
        );
    }

    fn lake() -> Terrain {
        let mut terrain = Terrain {
            referent: Some(Ref::new(1)),
            palette: terrain_voxels::engine_colors().into(),
            ..Terrain::default()
        };
        // Water down to -16, rock below it, surfaces at 0 and -16.
        block(&mut terrain, -8.0, 16.0, "Water");
        block(&mut terrain, -24.0, 16.0, "Rock");
        terrain
    }

    #[test]
    fn water_surface_and_rays() {
        let mut terrain = lake();
        assert!(terrain.has_water());
        assert!((terrain.water_at(Vector::new(0.0, 0.0, 0.0)) - 0.5).abs() < 0.05);
        assert!(terrain.water_at(Vector::new(0.0, -8.0, 0.0)) > 0.9);
        assert_eq!(terrain.water_at(Vector::new(0.0, 8.0, 0.0)), 0.0);
        let down = [0.0, -40.0, 0.0];
        let wet = terrain.raycast([0.5, 20.0, 0.5], down, false).unwrap();
        assert_eq!(wet.material, Some("Water"));
        assert!(wet.position[1].abs() < 0.1, "{wet:?}");
        // The rock under the water sits 2 above its fill, like in air.
        let dry = terrain.raycast([0.5, 20.0, 0.5], down, true).unwrap();
        assert_eq!(dry.material, Some("Rock"));
        assert!((dry.position[1] + 14.0).abs() < 0.1, "{dry:?}");
        // Nothing from inside the rock.
        assert!(terrain
            .raycast([0.5, -24.0, 0.5], [0.0, 40.0, 0.0], true)
            .is_none());
        assert!(terrain.depth(Vector::new(0.5, -20.0, 0.5)).is_some());
    }

    /// Hills, a lake and a cave over several chunks on both sides of zero,
    /// with a hole and a patch of sand edited in after.
    fn hills() -> Terrain {
        let mut terrain = Terrain {
            referent: Some(Ref::new(1)),
            palette: terrain_voxels::engine_colors().into(),
            ..Terrain::default()
        };
        let mut ball = |center, radius, material: &str| {
            let material = material.into();
            let op = TerrainOp::FillBall {
                center,
                radius,
                material,
            };
            terrain.apply(op).unwrap();
        };
        for i in 0..14 {
            let x = f64::from(i) * 45.0 - 300.0;
            ball([x, -30.0, x * 0.4], 40.0, "Grass");
            ball([-x, -25.0, 90.0 - x * 0.2], 35.0, "Rock");
        }
        ball([-128.0, 0.0, 0.0], 30.0, "Water");
        ball([128.0, -30.0, 60.0], 18.0, "Air");
        ball([0.0, 0.0, 64.0], 12.0, "Sand");
        terrain
    }

    /// The nearest hit among all of the terrain's shapes, in chunk order.
    fn nearest_of_all(terrain: &mut Terrain, from: [f64; 3], dir: [f64; 3]) -> Option<QueryHit> {
        let (from, dir) = (Vector::from_array(from), Vector::from_array(dir));
        let ray = Ray::new(from, dir);
        let mut best: Option<(Real, QueryHit)> = None;
        for key in terrain.chunks() {
            for (material, shape) in &terrain.shapes(key).1 {
                let hit = cull(shape, &ray, 1.0, RayCullingMode::IgnoreBackfaces);
                let Some(hit) = hit else { continue };
                let t = hit.time_of_impact;
                if best.as_ref().is_none_or(|b| t < b.0) {
                    let turn = if hit.normal.dot(dir) > 0.0 { -1.0 } else { 1.0 };
                    best = Some((
                        t,
                        QueryHit {
                            part: Ref::new(1),
                            position: (from + dir * t).to_array(),
                            normal: (hit.normal * turn).to_array(),
                            distance: t * dir.length(),
                            material: Some(material.name()),
                        },
                    ));
                }
            }
        }
        best.map(|b| b.1)
    }

    #[test]
    fn rays_find_what_a_look_at_every_chunk_does() {
        let mut terrain = hills();
        let mut hits = 0;
        for i in 0..600 {
            let i = f64::from(i);
            let from = [
                (i * 37.0) % 800.0 - 400.0,
                (i * 13.0) % 90.0 - 30.0,
                (i * 53.0) % 500.0 - 250.0,
            ];
            // Straight down on chunk seams too, along an axis, and any way.
            let (from, dir) = match i as u32 % 4 {
                0 => ([from[0], 200.0, from[2]], [0.0, -400.0, 0.0]),
                1 => (
                    [(from[0] / 128.0).round() * 128.0, 200.0, from[2]],
                    [0.0, -400.0, 0.0],
                ),
                2 => (
                    from,
                    [if i as u32 % 8 == 2 { 900.0 } else { -900.0 }, 0.0, 0.0],
                ),
                _ => (
                    from,
                    [i.sin() * 700.0, i.cos() * 90.0, (i * 1.7).cos() * 700.0],
                ),
            };
            let near = terrain.raycast(from, dir, true);
            // The chunks not built yet are built for this one.
            let all = nearest_of_all(&mut terrain, from, dir);
            assert_eq!(near, all, "{from:?} {dir:?}");
            hits += usize::from(near.is_some());
            if (i as u32).is_multiple_of(100) {
                terrain.shapes.clear();
            }
        }
        assert!(hits > 100, "{hits}");
    }

    #[test]
    fn a_ray_builds_only_what_it_passes() {
        let mut terrain = hills();
        assert!(terrain.shapes.is_empty());
        let down = [0.0, -300.0, 0.0];
        assert!(terrain
            .raycast([-300.0, 100.0, -120.0], down, true)
            .is_some());
        assert!((1..=4).contains(&terrain.shapes.len()));
        assert!(terrain.raycast([9.0e4, 100.0, 0.0], down, true).is_none());
        assert!(terrain
            .raycast([0.0; 3], [f64::INFINITY, 0.0, 0.0], true)
            .is_none());
        assert!(terrain.shapes.len() <= 4);
    }

    #[test]
    fn an_edit_reaches_shapes_already_built() {
        let mut terrain = hills();
        let ray = ([128.0, 100.0, 20.0], [0.0, -300.0, 0.0]);
        let before = terrain.raycast(ray.0, ray.1, true).unwrap();
        let block = |material: &str| TerrainOp::FillBlock {
            cframe: crate::humanoid::translated(crate::humanoid::identity(), [128.0, 40.0, 20.0]),
            size: [32.0, 32.0, 32.0],
            material: material.into(),
        };
        terrain.apply(block("Rock")).unwrap();
        let raised = terrain.raycast(ray.0, ray.1, true).unwrap();
        assert!(raised.position[1] > 50.0, "{raised:?}");
        terrain.apply(block("Air")).unwrap();
        assert_eq!(terrain.raycast(ray.0, ray.1, true), Some(before));
        terrain.apply(TerrainOp::Clear).unwrap();
        assert_eq!(terrain.raycast(ray.0, ray.1, true), None);
        assert_eq!(terrain.depth(Vector::new(128.0, -30.0, 20.0)), None);
    }

    /// A replicated copy only touches the chunks it changes, and leaves the
    /// voxels it was sent.
    #[test]
    fn a_replicated_edit_keeps_the_other_chunks() {
        let mut dom = WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        let referent = dom.new_instance("Terrain", "Terrain", Some(workspace));
        let mut server = hills();
        server.referent = Some(referent);
        server.write_back(&mut dom);
        let mut client = Terrain::default();
        client.load(&dom);
        assert!(client.grid == server.grid && client.has_water());
        // One by one: `build` leaves them for later on a machine with few cores.
        for key in client.chunks() {
            client.shapes(key);
        }
        let (built, version) = (client.shapes.len(), client.version);
        server
            .apply(TerrainOp::FillBall {
                center: [-60.0, 0.0, 60.0],
                radius: 8.0,
                material: "Ice".into(),
            })
            .unwrap();
        server.write_back(&mut dom);
        assert!(!client.changed(&dom, referent));
        assert!(client.grid == server.grid && client.version > version);
        assert!(client.shapes.len() < built && client.shapes.len() + 8 >= built);
        // The same bytes again are not a change.
        let version = client.version;
        assert!(!client.changed(&dom, referent));
        assert_eq!(client.version, version);
        let down = [0.0, -100.0, 0.0];
        assert_eq!(
            client.raycast([-60.0, 60.0, 60.0], down, true),
            server.raycast([-60.0, 60.0, 60.0], down, true)
        );
    }

    #[test]
    fn has_water_is_right_after_every_edit() {
        let mut terrain = hills();
        let mut check = |op: TerrainOp, wet: bool| {
            terrain.apply(op).unwrap();
            let scanned = terrain.grid.materials_in(None)[Material::Water.slot() as usize];
            assert_eq!((terrain.has_water(), scanned), (wet, wet));
        };
        let swap = |from: &str, to: &str| TerrainOp::ReplaceMaterial {
            min: [-100, -40, -100],
            max: [100, 40, 100],
            from: from.into(),
            to: to.into(),
        };
        let write = |material: &str, fill| TerrainOp::Write {
            min: [31, 0, 0],
            size: [2, 1, 1],
            materials: vec![material.into(); 2],
            occupancies: vec![fill; 2],
        };
        let block = |material: &str| TerrainOp::FillBlock {
            cframe: crate::humanoid::identity(),
            size: [40.0; 3],
            material: material.into(),
        };
        check(swap("Water", "Ice"), false);
        check(TerrainOp::Clear, false);
        check(block("Water"), true);
        check(block("Rock"), false);
        check(write("Water", 1.0), true);
        check(write("Air", 0.0), false);
        check(write("Water", 1.0), true);
        check(TerrainOp::Clear, false);
    }

    #[test]
    fn air_and_water_have_no_colour() {
        let mut terrain = lake();
        assert!(terrain.apply(TerrainOp::GetColor("Water".into())).is_err());
        let (reply, _) = terrain.apply(TerrainOp::GetColor("Grass".into())).unwrap();
        let TerrainReply::Color(c) = reply else {
            panic!("{reply:?}")
        };
        assert_eq!(c.map(|v| (v * 255.0).round() as u8), [106, 127, 63]);
    }
}
