//! `MeshPart` collision: the mesh's geometry fitted to the part's `Size`,
//! shaped per `CollisionFidelity`.
//!
//! Geometry comes from meshes scripts made at runtime (`register`) or from
//! the part's `MeshId`, read from the local asset cache only: building the
//! world never waits on the network. A part whose geometry isn't available
//! collides as its `Size` box.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

use rapier3d::parry::transformation::vhacd::VHACDParameters;
use rapier3d::prelude::*;
use rbx_assets::{AssetCache, AssetRef};
use rbx_dom::Ref;

use super::part::PartData;

/// Triangles of one mesh, vertices in the mesh's own space.
pub(crate) struct Geometry {
    id: u64,
    vertices: Vec<[f32; 3]>,
    triangles: Vec<[u32; 3]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Fidelity {
    Default,
    Hull,
    Box,
    Precise,
}

impl Fidelity {
    pub(crate) fn from_name(name: &str) -> Fidelity {
        match name {
            "Hull" => Fidelity::Hull,
            "Box" => Fidelity::Box,
            "PreciseConvexDecomposition" => Fidelity::Precise,
            _ => Fidelity::Default,
        }
    }
}

type ShapeKey = (u64, [u32; 3], Fidelity);

type Cache<K, V> = LazyLock<Mutex<HashMap<K, Arc<OnceLock<V>>>>>;

/// How many entries one cache holds before half of them go: a script that
/// grows a mesh a little every frame asks for a new shape each time. All of
/// them can be worked out again.
const KEPT: usize = 8192;

// Process-wide, so the geometry `warm` works out on other threads is what
// the run's own thread finds.
static REGISTERED: LazyLock<Mutex<HashMap<Ref, Arc<Geometry>>>> = LazyLock::new(Default::default);
static ASSETS: Cache<String, Option<Arc<Geometry>>> = LazyLock::new(Default::default);
static SHAPES: Cache<ShapeKey, SharedShape> = LazyLock::new(Default::default);
static PIECES: Cache<(u64, Fidelity), Arc<Pieces>> = LazyLock::new(Default::default);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// `key`'s entry in `cache`, made by `make` the first time. The lock isn't
/// held while making, so a slow decomposition doesn't hold up others; a
/// thread after the same entry waits for it instead of making it again.
fn cached<K: Hash + Eq, V: Clone>(cache: &Cache<K, V>, key: K, make: impl FnOnce() -> V) -> V {
    let slot = {
        let mut all = cache.lock().unwrap();
        if all.len() >= KEPT && !all.contains_key(&key) {
            let mut keep = false;
            all.retain(|_, _| {
                keep = !keep;
                keep
            });
        }
        all.entry(key).or_default().clone()
    };
    slot.get_or_init(make).clone()
}

/// A geometry's id from what it is made of, so the clones of a union, or
/// many parts made from one mesh, are decomposed once between them.
fn content_id(vertices: &[[f32; 3]], triangles: &[[u32; 3]]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for v in vertices {
        v.map(f32::to_bits).hash(&mut hasher);
    }
    triangles.hash(&mut hasher);
    // Apart from the counted ids of `share`.
    hasher.finish() | (1 << 63)
}

/// A mesh's convex decomposition in its own space: each piece's hull
/// vertices and triangles.
type Pieces = Vec<(Vec<Vector>, Vec<[u32; 3]>)>;

/// Remembers the geometry of a mesh a script made for `part`.
pub(crate) fn register(part: Ref, vertices: Vec<[f32; 3]>, triangles: Vec<[u32; 3]>) {
    let id = content_id(&vertices, &triangles);
    remember(&[part], id, vertices, triangles);
}

/// Remembers one geometry for all of `parts`, decomposed once.
pub(crate) fn share(parts: &[Ref], vertices: Vec<[f32; 3]>, triangles: Vec<[u32; 3]>) {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    remember(parts, id, vertices, triangles);
}

fn remember(parts: &[Ref], id: u64, vertices: Vec<[f32; 3]>, triangles: Vec<[u32; 3]>) {
    let geometry = Arc::new(Geometry {
        id,
        vertices,
        triangles,
    });
    let mut all = REGISTERED.lock().unwrap();
    for part in parts {
        all.insert(*part, geometry.clone());
    }
}

thread_local! {
    static UNREMEMBERED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `read` with every union's mesh taken from its own data, none
/// remembered. A place open in the editor needs that: the geometry is kept
/// by `Ref`, and the next place opened reuses those for other parts.
pub(crate) fn unremembered<T>(read: impl FnOnce() -> T) -> T {
    let was = UNREMEMBERED.replace(true);
    let result = read();
    UNREMEMBERED.set(was);
    result
}

/// A union's (or intersection's) carved mesh, in its own space at its
/// `InitialSize`: the one a script made it with, or read back from its
/// `MeshData2`, remembered either way so it decomposes once.
pub(crate) fn operation(part: Ref, instance: &rbx_dom::Instance) -> Option<Arc<Geometry>> {
    if UNREMEMBERED.get() {
        return carved(instance);
    }
    if let Some(known) = registered(part) {
        return Some(known);
    }
    let geometry = carved(instance)?;
    REGISTERED.lock().unwrap().insert(part, geometry.clone());
    Some(geometry)
}

fn carved(instance: &rbx_dom::Instance) -> Option<Arc<Geometry>> {
    let (vertices, indices) = rbx_lua::csg::local_mesh(instance)?;
    let triangles = indices.as_chunks::<3>().0.to_vec();
    Some(Arc::new(Geometry {
        id: content_id(&vertices, &triangles),
        vertices,
        triangles,
    }))
}

/// Works out the shape a part made from this mesh collides with, once
/// [`register`]ed.
pub(crate) fn warm_mesh(
    vertices: Vec<[f32; 3]>,
    triangles: Vec<[u32; 3]>,
    size: [f32; 3],
    fidelity: &str,
) {
    let geometry = Geometry {
        id: content_id(&vertices, &triangles),
        vertices,
        triangles,
    };
    let _ = shape(&geometry, size, Fidelity::from_name(fidelity));
}

/// Works out the shape `part` (read from `instance`) collides with, for a
/// part some world may hold later. Remembers nothing by `Ref`, as it may be
/// of a DOM the run only copies from, and nothing about a mesh that isn't
/// on disk yet, which the run may find there by then.
pub(super) fn warm(part: &PartData, instance: &rbx_dom::Instance) {
    let geometry = match part.shape {
        super::part::Shape::Operation { .. } => carved(instance),
        super::part::Shape::Mesh => {
            let known = ASSETS.lock().unwrap().get(&part.mesh_id).cloned();
            match known.as_ref().and_then(|slot| slot.get()) {
                Some(known) => known.clone(),
                None => load_asset(&part.mesh_id)
                    .and_then(|read| cached(&ASSETS, part.mesh_id.clone(), || Some(read))),
            }
        }
        _ => None,
    };
    if let Some(geometry) = geometry {
        let size = [part.size.x, part.size.y, part.size.z];
        let _ = shape(&geometry, size, Fidelity::from_name(&part.fidelity));
    }
}

fn registered(part: Ref) -> Option<Arc<Geometry>> {
    REGISTERED.lock().unwrap().get(&part).cloned()
}

/// Where a `MeshPart`'s mass sits in its own space: the middle of its
/// mesh's bounding box fitted to `Size` (a fragment's mesh lies off the
/// part's origin, the CsgApi golden), the origin with no mesh.
pub(crate) fn mass_centre(part: &PartData) -> Vector {
    let Some(geometry) = geometry_of(part) else {
        return Vector::ZERO;
    };
    let (min, max) = bounds(&geometry);
    let scale = scale_of(&geometry, [part.size.x, part.size.y, part.size.z]);
    Vector::new(
        ((min[0] + max[0]) / 2.0 * scale[0]).into(),
        ((min[1] + max[1]) / 2.0 * scale[1]).into(),
        ((min[2] + max[2]) / 2.0 * scale[2]).into(),
    )
}

impl Geometry {
    /// Volume, centroid and bounding-box extent in the mesh's own space,
    /// by the divergence theorem over its triangles.
    pub(crate) fn mass(&self) -> (f64, [f64; 3], [f64; 3]) {
        let v = |i: u32| self.vertices[i as usize].map(f64::from);
        let (mut volume, mut moment) = (0.0, [0.0; 3]);
        for [a, b, c] in self.triangles.iter().map(|t| t.map(v)) {
            let dv = (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0;
            volume += dv;
            for axis in 0..3 {
                moment[axis] += dv * (a[axis] + b[axis] + c[axis]) / 4.0;
            }
        }
        let (min, max) = bounds(self);
        let centroid = if volume.abs() > f64::EPSILON {
            moment.map(|m| m / volume)
        } else {
            [0.0; 3]
        };
        (
            volume.abs(),
            centroid,
            std::array::from_fn(|i| f64::from(max[i] - min[i])),
        )
    }
}

fn asset_geometry(mesh_id: &str) -> Option<Arc<Geometry>> {
    cached(&ASSETS, mesh_id.to_owned(), || load_asset(mesh_id))
}

fn load_asset(mesh_id: &str) -> Option<Arc<Geometry>> {
    let cache = AssetCache::new(None).ok()?;
    let bytes = match AssetRef::parse(mesh_id).ok()? {
        AssetRef::Id(id) => cache.get_id(id)?,
        AssetRef::Native(path) => cache.get_native(&path)?,
        AssetRef::Thumb(_) | AssetRef::Empty => return None,
    };
    let mesh = rbx_mesh::parse(&bytes).ok()?;
    let vertices: Vec<_> = mesh.vertices.iter().map(|v| v.position).collect();
    let triangles = mesh.indices.as_chunks::<3>().0.to_vec();
    Some(Arc::new(Geometry {
        id: content_id(&vertices, &triangles),
        vertices,
        triangles,
    }))
}

fn geometry_of(part: &PartData) -> Option<Arc<Geometry>> {
    registered(part.referent).or_else(|| asset_geometry(&part.mesh_id))
}

fn bounds(geometry: &Geometry) -> ([f32; 3], [f32; 3]) {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for v in &geometry.vertices {
        for axis in 0..3 {
            min[axis] = min[axis].min(v[axis]);
            max[axis] = max[axis].max(v[axis]);
        }
    }
    (min, max)
}

fn scale_of(geometry: &Geometry, size: [f32; 3]) -> [f32; 3] {
    let (min, max) = bounds(geometry);
    std::array::from_fn(|i| {
        let extent = max[i] - min[i];
        if extent > 0.0 {
            size[i] / extent
        } else {
            1.0
        }
    })
}

/// The mesh's vertices scaled from their own bounding box to `size`, about
/// the mesh's own origin, which stays the part's origin.
fn fitted(geometry: &Geometry, size: [f32; 3]) -> Vec<Vector> {
    let scale = scale_of(geometry, size);
    geometry
        .vertices
        .iter()
        .map(|v| {
            Vector::new(
                (v[0] * scale[0]).into(),
                (v[1] * scale[1]).into(),
                (v[2] * scale[2]).into(),
            )
        })
        .collect()
}

/// `Size` as a box around where the mesh's bounding box sits.
fn bounding_box(geometry: &Geometry, size: [f32; 3]) -> SharedShape {
    let (min, max) = bounds(geometry);
    let scale = scale_of(geometry, size);
    let centre = Vector::new(
        ((min[0] + max[0]) / 2.0 * scale[0]).into(),
        ((min[1] + max[1]) / 2.0 * scale[1]).into(),
        ((min[2] + max[2]) / 2.0 * scale[2]).into(),
    );
    SharedShape::compound(vec![(Pose::from_translation(centre), cuboid(size))])
}

fn cuboid(size: [f32; 3]) -> SharedShape {
    let half = |v: f32| Real::from(v) / 2.0;
    SharedShape::cuboid(half(size[0]), half(size[1]), half(size[2]))
}

fn build(geometry: &Geometry, size: [f32; 3], fidelity: Fidelity) -> SharedShape {
    if geometry.vertices.is_empty() {
        return cuboid(size);
    }
    if fidelity == Fidelity::Box {
        return bounding_box(geometry, size);
    }
    let points = fitted(geometry, size);
    let shape = match fidelity {
        Fidelity::Box => None,
        Fidelity::Hull => SharedShape::convex_hull(&points),
        Fidelity::Default | Fidelity::Precise => {
            if geometry.triangles.is_empty() {
                None
            } else {
                let scale = scale_of(geometry, size).map(Real::from);
                let pieces: Vec<_> = pieces(geometry, fidelity)
                    .iter()
                    .filter_map(|(vertices, indices)| {
                        let scaled = vertices
                            .iter()
                            .map(|v| Vector::new(v.x * scale[0], v.y * scale[1], v.z * scale[2]))
                            .collect();
                        SharedShape::convex_mesh(scaled, indices)
                    })
                    .map(|piece| (Pose::IDENTITY, piece))
                    .collect();
                (!pieces.is_empty()).then(|| SharedShape::compound(pieces))
            }
        }
    };
    shape.unwrap_or_else(|| cuboid(size))
}

/// The mesh's decomposition, worked out once per mesh and fidelity in the
/// mesh's own space and scaled to each part's size after: a convex piece
/// stays convex under a scale, and a map of one rock at a hundred sizes
/// decomposes it once (the swim game's first frame spent most of its time
/// here). Like Roblox, whose collision geometry belongs to the mesh.
fn pieces(geometry: &Geometry, fidelity: Fidelity) -> Arc<Pieces> {
    cached(&PIECES, (geometry.id, fidelity), || {
        Arc::new(decompose(geometry, fidelity))
    })
}

fn decompose(geometry: &Geometry, fidelity: Fidelity) -> Pieces {
    let points: Vec<Vector> = geometry
        .vertices
        .iter()
        .map(|v| Vector::new(v[0].into(), v[1].into(), v[2].into()))
        .collect();
    let params = if fidelity == Fidelity::Default {
        VHACDParameters {
            resolution: 32,
            max_convex_hulls: 16,
            ..Default::default()
        }
    } else {
        VHACDParameters {
            resolution: 64,
            concavity: 0.0025,
            max_convex_hulls: 64,
            ..Default::default()
        }
    };
    // parry's own `convex_decomposition_with_params`, minus its panic when
    // no piece survives (a degenerate mesh).
    let decomposed = rapier3d::parry::transformation::vhacd::VHACD::decompose(
        &params,
        &points,
        &geometry.triangles,
        true,
    );
    decomposed.compute_exact_convex_hulls(&points, &geometry.triangles)
}

fn shape(geometry: &Geometry, size: [f32; 3], fidelity: Fidelity) -> SharedShape {
    let key = (geometry.id, size.map(f32::to_bits), fidelity);
    cached(&SHAPES, key, || build(geometry, size, fidelity))
}

/// The collider of a `MeshPart`; physics and spatial queries both build
/// through this, so a ray sees what the solver collides with.
pub(crate) fn collider(part: &PartData) -> ColliderBuilder {
    let size = [part.size.x, part.size.y, part.size.z];
    let shape = match geometry_of(part) {
        Some(geometry) => shape(&geometry, size, Fidelity::from_name(&part.fidelity)),
        None => cuboid(size),
    };
    ColliderBuilder::new(shape)
}

/// Whether `part`'s collision shape is made already.
#[cfg(test)]
pub(crate) fn shape_made(part: &PartData) -> bool {
    geometry_of(part).is_some_and(|geometry| made(part, &geometry))
}

/// [`shape_made`] for the union `instance`, by its own mesh.
#[cfg(test)]
pub(crate) fn carved_made(part: &PartData, instance: &rbx_dom::Instance) -> bool {
    carved(instance).is_some_and(|geometry| made(part, &geometry))
}

#[cfg(test)]
fn made(part: &PartData, geometry: &Geometry) -> bool {
    let size = [part.size.x, part.size.y, part.size.z].map(f32::to_bits);
    let key = (geometry.id, size, Fidelity::from_name(&part.fidelity));
    (SHAPES.lock().unwrap().get(&key)).is_some_and(|slot| slot.get().is_some())
}

#[cfg(test)]
mod tests {
    use rapier3d::parry::query::Ray;

    use super::*;

    fn cube(min: [f32; 3], max: [f32; 3], vertices: &mut Vec<[f32; 3]>, tris: &mut Vec<[u32; 3]>) {
        let base = vertices.len() as u32;
        for i in 0..8 {
            vertices.push([
                if i & 4 != 0 { max[0] } else { min[0] },
                if i & 2 != 0 { max[1] } else { min[1] },
                if i & 1 != 0 { max[2] } else { min[2] },
            ]);
        }
        for q in [
            [0, 1, 3, 2],
            [4, 6, 7, 5],
            [0, 4, 5, 1],
            [2, 3, 7, 6],
            [0, 2, 6, 4],
            [1, 5, 7, 3],
        ] {
            tris.push([base + q[0], base + q[1], base + q[2]]);
            tris.push([base + q[0], base + q[2], base + q[3]]);
        }
    }

    fn two_cubes() -> Geometry {
        let mut vertices = Vec::new();
        let mut triangles = Vec::new();
        cube(
            [-3.0, -1.0, -1.0],
            [-1.0, 1.0, 1.0],
            &mut vertices,
            &mut triangles,
        );
        cube(
            [1.0, 1.0, -1.0],
            [3.0, 3.0, 1.0],
            &mut vertices,
            &mut triangles,
        );
        Geometry {
            id: u64::MAX,
            vertices,
            triangles,
        }
    }

    fn hits(shape: &SharedShape, x: Real) -> bool {
        let ray = Ray::new(Vector::new(x, 10.0, 0.0), Vector::new(0.0, -20.0, 0.0));
        shape
            .cast_ray_and_get_normal(&Pose::IDENTITY, &ray, 1.0, true)
            .is_some()
    }

    #[test]
    fn hull_fills_the_gap() {
        let shape = build(&two_cubes(), [6.0, 4.0, 2.0], Fidelity::Hull);
        assert!(hits(&shape, 0.0));
        assert!(hits(&shape, 2.0));
    }

    #[test]
    fn box_fills_the_gap() {
        let shape = build(&two_cubes(), [6.0, 4.0, 2.0], Fidelity::Box);
        assert!(hits(&shape, 0.0));
    }

    #[test]
    fn decomposition_keeps_the_gap() {
        for fidelity in [Fidelity::Default, Fidelity::Precise] {
            let shape = build(&two_cubes(), [6.0, 4.0, 2.0], fidelity);
            assert!(!hits(&shape, 0.0), "{fidelity:?} filled the gap");
            assert!(hits(&shape, 2.0), "{fidelity:?} lost a cube");
        }
    }

    #[test]
    fn a_flat_mesh_that_decomposes_to_nothing_falls_back_to_its_box() {
        let geometry = Geometry {
            id: 0,
            vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]],
            triangles: vec![[0, 1, 2]],
        };
        let shape = build(&geometry, [2.0, 1.0, 1.0], Fidelity::Default);
        assert!(shape.as_cuboid().is_some() || shape.as_compound().is_some());
    }

    #[test]
    fn two_threads_after_one_entry_make_it_once() {
        static COUNTED: Cache<u8, u32> = LazyLock::new(Default::default);
        let made = AtomicU64::new(0);
        let (entered, waits) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            let made = &made;
            scope.spawn(move || {
                cached(&COUNTED, 1, || {
                    entered.send(()).unwrap();
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    made.fetch_add(1, Ordering::Relaxed);
                    7
                })
            });
            waits.recv().unwrap();
            assert_eq!(cached(&COUNTED, 1, || unreachable!("made twice")), 7);
        });
        assert_eq!(made.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_cache_that_is_full_drops_half() {
        static FULL: Cache<usize, usize> = LazyLock::new(Default::default);
        for i in 0..=KEPT {
            assert_eq!(cached(&FULL, i, || i), i);
        }
        assert_eq!(FULL.lock().unwrap().len(), KEPT / 2 + 1);
    }
}
