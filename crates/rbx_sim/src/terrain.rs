//! Smooth terrain at run time: the voxels (read from `Terrain.SmoothGrid`
//! and written back after every edit, so replication and the renderer see
//! them), the `Terrain` API's edits, a collision mesh per chunk, and the
//! water that floats parts and swims characters.

use std::collections::BTreeMap;

use rapier3d::parry::query::{Ray, RayCullingMode};
use rapier3d::prelude::*;
use rbx_dom::{Ref, Variant, WeakDom};
use rbx_lua::server::{terrain_voxels, QueryHit, TerrainOp, TerrainReply};
use rbx_terrain::{mesh, smooth_grid, ChunkKey, Material, MaterialColors, VoxelGrid};

/// Studs along a voxel edge.
const CELL: Real = 4.0;

/// The collision shapes of one chunk, one per material, and the stamp of
/// their build.
pub(crate) type ChunkShapes = (u64, Vec<(Material, SharedShape)>);

#[derive(Default)]
pub(crate) struct Terrain {
    pub(crate) referent: Option<Ref>,
    pub(crate) grid: VoxelGrid,
    colors: MaterialColors,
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
    pub(crate) shapes: BTreeMap<ChunkKey, ChunkShapes>,
    /// Chunks edited since `shapes` were last brought up to date.
    pending: std::collections::BTreeSet<ChunkKey>,
    /// Bumped whenever `shapes` change.
    pub(crate) version: u64,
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
        raw: bytes,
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

impl Terrain {
    /// Reads the workspace's terrain from `dom`.
    pub(crate) fn load(&mut self, dom: &WeakDom) {
        *self = Terrain::default();
        let Some(referent) = find(dom) else {
            return;
        };
        self.referent = Some(referent);
        let properties = dom.get(referent).map(|i| i.properties());
        let colors = properties.and_then(|p| p.get("MaterialColors").cloned());
        self.colors = MaterialColors::decode(blob(colors.as_ref()))
            .unwrap_or_else(terrain_voxels::engine_colors);
        self.reload(properties.map_or(&[][..], |p| blob(p.get("SmoothGrid"))));
    }

    fn reload(&mut self, bytes: &[u8]) {
        self.grid = smooth_grid::decode(bytes).unwrap_or_default();
        self.bytes = bytes.to_vec();
        self.remote = bytes.to_vec();
        self.edited = false;
        self.shapes.clear();
        self.pending = mesh::meshable_chunks(&self.grid);
        self.grid.take_dirty();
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
        if let Some(colors) =
            MaterialColors::decode(blob(instance.properties().get("MaterialColors")))
        {
            self.colors = colors;
        }
        let bytes = blob(instance.properties().get("SmoothGrid"));
        if bytes == self.bytes.as_slice() {
            return false;
        }
        if !self.edited {
            let bytes = bytes.to_vec();
            self.reload(&bytes);
            return false;
        }
        if smooth_grid::apply_delta(&mut self.grid, &self.remote, bytes).is_err() {
            let bytes = bytes.to_vec();
            self.reload(&bytes);
            return false;
        }
        self.remote = bytes.to_vec();
        self.pending.extend(self.grid.take_dirty());
        self.version += 1;
        true
    }

    /// Rebuilds the collision shapes of the chunks edited since the last
    /// call: once a frame, not once an edit.
    pub(crate) fn flush(&mut self) {
        for key in std::mem::take(&mut self.pending) {
            let shapes = self.chunk_shapes(key);
            self.version += 1;
            if shapes.is_empty() {
                self.shapes.remove(&key);
            } else {
                self.shapes.insert(key, (self.version, shapes));
            }
        }
    }

    fn chunk_shapes(&self, key: ChunkKey) -> Vec<(Material, SharedShape)> {
        let triangles = self.collision_triangles(key);
        if triangles.is_empty() {
            return Vec::new();
        }
        let mut by_material: BTreeMap<u8, (Vec<Vector>, Vec<[u32; 3]>)> = BTreeMap::new();
        for [a, b, c] in triangles {
            let material = self.solid_near((a + b + c) / 3.0);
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
    /// diagonal, or along the other when its corners' materials (each the
    /// fullest voxel around it) are not all the same (TerrainRaycast
    /// `sand_ball`: a Sand ball on a Grass slab is hit 0.2 to 0.8 off along its
    /// rim otherwise, where a Grass one matches throughout).
    fn collision_triangles(&self, key: ChunkKey) -> Vec<[Vector; 3]> {
        let fill = |v: [i32; 3]| self.grid.get(v).solid_fraction();
        let centre =
            |v: [i32; 3]| (Vector::new(v[0] as Real, v[1] as Real, v[2] as Real) + 0.5) * CELL;
        let mut vertices: std::collections::HashMap<[i32; 3], Option<(Vector, Material)>> =
            Default::default();
        // The vertex of the dual cell whose least corner is voxel `v`, and
        // its material.
        let mut vertex = |v: [i32; 3]| -> Option<(Vector, Material)> {
            *vertices.entry(v).or_insert_with(|| {
                let corner = |i: usize| {
                    [
                        v[0] + (i & 1) as i32,
                        v[1] + ((i >> 1) & 1) as i32,
                        v[2] + ((i >> 2) & 1) as i32,
                    ]
                };
                let (mut sum, mut n) = (Vector::ZERO, 0.0);
                let mut fullest = (0.0, Material::Air);
                for i in 0..8 {
                    let cell = self.grid.get(corner(i));
                    if cell.solid_fraction() > fullest.0 {
                        fullest = (cell.solid_fraction(), cell.material);
                    }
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
                (n > 0.0).then(|| (sum / n, fullest.1))
            })
        };
        let origin = key.origin();
        let mut triangles = Vec::new();
        for y in 0..rbx_terrain::CHUNK {
            for z in 0..rbx_terrain::CHUNK {
                for x in 0..rbx_terrain::CHUNK {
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
                        let quad =
                            [cell(0, 0), cell(1, 0), cell(1, 1), cell(0, 1)].map(&mut vertex);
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
        triangles
    }

    /// The solid material the surface at `p` belongs to: the fullest solid
    /// voxel of the eight whose centres surround it.
    pub(crate) fn solid_near(&self, p: Vector) -> Material {
        let base = (p / CELL).floor();
        let mut best = (0.0, Real::MAX, Material::Air);
        for i in 0..27 {
            let v = [i % 3, (i / 3) % 3, i / 9].map(|d| d - 1);
            let v = [
                base.x as i32 + v[0],
                base.y as i32 + v[1],
                base.z as i32 + v[2],
            ];
            let cell = self.grid.get(v);
            let fill = cell.solid_fraction();
            let far =
                ((Vector::new(v[0] as Real, v[1] as Real, v[2] as Real) + 0.5) * CELL).distance(p);
            if fill > best.0 || (fill == best.0 && fill > 0.0 && far < best.1) {
                best = (fill, far, cell.material);
            }
        }
        best.2
    }

    /// How much water is at `p`, 0 to 1: the voxels' water fractions
    /// blended between their centres, so 0.5 marks the surface.
    pub(crate) fn water_at(&self, p: Vector) -> Real {
        self.grid.water_at([p.x, p.y, p.z])
    }

    pub(crate) fn has_water(&self) -> bool {
        self.grid.materials_in(None)[Material::Water.slot() as usize]
    }

    /// One `Terrain` method. Returns the reply and whether the voxels or
    /// the colours changed.
    pub(crate) fn apply(&mut self, op: TerrainOp) -> Result<(TerrainReply, bool), String> {
        let voxels = !matches!(op, TerrainOp::SetColor(..));
        let (reply, changed) = terrain_voxels::apply(&mut self.grid, &mut self.colors, op)?;
        if changed && voxels {
            let dirty = self.grid.take_dirty();
            self.pending.extend(dirty);
            self.version += 1;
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
        let _ = dom.set_property(referent, "MaterialColors", binary(self.colors.encode()));
    }

    /// The nearest terrain hit along `direction` (its whole length), against
    /// the collision mesh and, unless `ignore_water`, the water's surface.
    pub(crate) fn raycast(
        &self,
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
        let mut best: Option<(Real, Vector, Material)> = None;
        for (_, shapes) in self.shapes.values() {
            for (material, shape) in shapes {
                // Only surfaces it goes into: a ray from inside terrain
                // finds nothing there (TerrainRaycast `up_from_inside`).
                let hit = cull(shape, &ray, 1.0, RayCullingMode::IgnoreBackfaces);
                if let Some(hit) = hit.filter(|h| best.is_none_or(|b| h.time_of_impact < b.0)) {
                    best = Some((hit.time_of_impact, hit.normal, *material));
                }
            }
        }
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
    pub(crate) fn depth(&self, p: Vector) -> Option<Real> {
        let ray = Ray::new(p, Vector::Y);
        let (mut out, mut into) = (Real::MAX, Real::MAX);
        for (_, shapes) in self.shapes.values() {
            for (_, shape) in shapes {
                let aabb = shape.compute_local_aabb();
                if p.x < aabb.mins.x
                    || p.x > aabb.maxs.x
                    || p.z < aabb.mins.z
                    || p.z > aabb.maxs.z
                    || p.y > aabb.maxs.y
                {
                    continue;
                }
                if let Some(hit) = cull(shape, &ray, 1.0e4, RayCullingMode::IgnoreFrontfaces) {
                    out = out.min(hit.time_of_impact);
                }
                if let Some(hit) = cull(shape, &ray, 1.0e4, RayCullingMode::IgnoreBackfaces) {
                    into = into.min(hit.time_of_impact);
                }
            }
        }
        (out < into).then_some(out)
    }

    /// `Blockcast`/`Spherecast` against the collision mesh (a part's own
    /// shape is not cast against terrain yet).
    pub(crate) fn shapecast(
        &self,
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
        let mut best: Option<(Real, Vector, Vector, Material)> = None;
        for (_, shapes) in self.shapes.values() {
            for (material, target) in shapes {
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
                    if hit.time_of_impact > 0.0 && best.is_none_or(|b| hit.time_of_impact < b.0) {
                        best = Some((hit.time_of_impact, hit.witness2, hit.normal2, *material));
                    }
                }
            }
        }
        let (t, position, normal, material) = best?;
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

    fn lake() -> Terrain {
        let mut terrain = Terrain {
            referent: Some(Ref::new(1)),
            colors: terrain_voxels::engine_colors(),
            ..Terrain::default()
        };
        // Water down to -16, rock below it, surfaces at 0 and -16.
        block(&mut terrain, -8.0, 16.0, "Water");
        block(&mut terrain, -24.0, 16.0, "Rock");
        terrain.flush();
        terrain
    }

    #[test]
    fn water_surface_and_rays() {
        let terrain = lake();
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
