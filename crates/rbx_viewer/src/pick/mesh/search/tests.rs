use glam::{Mat4, Quat, Vec3};
use rbx_mesh::{Aabb, Mesh, Vertex};

use super::*;
use crate::pick::Ray;

fn vertex(position: Vec3) -> Vertex {
    Vertex {
        position: position.to_array(),
        normal: [0.0; 3],
        uv: [0.0; 2],
        color: [255; 4],
    }
}

fn mesh(vertices: Vec<Vertex>, indices: Vec<u32>) -> Mesh {
    Mesh {
        version: (2, 0),
        vertices,
        indices,
        lods: Vec::new(),
        bounds: Aabb {
            min: [0.0; 3],
            max: [0.0; 3],
        },
    }
}

/// A bumpy `side`×`side` sheet of quads, well past [`TREE_FROM`], with its
/// first quad repeated at the end (two triangles at exactly the distance of
/// two earlier ones, which the lower index has to win) and one triangle
/// naming a vertex that is not there.
fn bumpy_sheet(side: u32) -> Mesh {
    let mut vertices = Vec::new();
    for z in 0..=side {
        for x in 0..=side {
            let (fx, fz) = (x as f32, z as f32);
            vertices.push(vertex(Vec3::new(
                fx,
                (fx * 0.7).sin() * (fz * 0.4).cos(),
                fz,
            )));
        }
    }
    let at = |x: u32, z: u32| z * (side + 1) + x;
    let mut indices = Vec::new();
    for z in 0..side {
        for x in 0..side {
            indices.extend([at(x, z), at(x + 1, z), at(x + 1, z + 1)]);
            indices.extend([at(x, z), at(x + 1, z + 1), at(x, z + 1)]);
        }
    }
    indices.extend_from_within(0..6);
    indices.extend([0, 1, 999_999]);
    mesh(vertices, indices)
}

fn rays(mesh: &Mesh) -> Vec<Ray> {
    let extent = Extent::of(mesh);
    let (centre, reach) = (
        (extent.min + extent.max) * 0.5,
        (extent.max - extent.min).length(),
    );
    (0..600)
        .map(|step| {
            let t = step as f32 * 0.61;
            let from =
                centre + Vec3::new(t.sin(), (t * 0.37).cos() * 0.8, (t * 1.3).cos()) * reach * 0.6;
            let toward = centre
                + Vec3::new((t * 2.3).sin(), (t * 0.9).cos() * 0.3, (t * 1.7).sin()) * reach * 0.5;
            Ray::new(from, toward - from)
        })
        .collect()
}

#[test]
fn the_tree_answers_exactly_what_testing_every_triangle_answers() {
    let sheet = bumpy_sheet(40);
    let pickable = Pickable::of(&sheet);
    pickable.grow(&sheet);
    let model = Mat4::from_scale_rotation_translation(
        Vec3::new(0.5, 2.0, 1.5),
        Quat::from_euler(glam::EulerRot::XYZ, 0.4, -0.9, 0.2),
        Vec3::new(-3.0, 7.0, 2.0),
    );
    let mut hits = 0;
    for world in rays(&sheet) {
        let world = Ray::new(
            model.transform_point3(world.origin),
            model.transform_vector3(world.direction),
        );
        let local = Local::of(model, world).unwrap();
        let every = nearest_of_all(&sheet, &local);
        assert_eq!(pickable.nearest(&sheet, &local), every, "{world:?}");
        hits += usize::from(every.is_some());
    }
    assert!(
        hits > 150,
        "the rays have to hit often to prove anything: {hits}"
    );
}

#[test]
fn a_tie_goes_to_the_lower_triangle_as_the_full_walk_has_it() {
    let sheet = bumpy_sheet(20);
    let local = Local::of(
        Mat4::IDENTITY,
        Ray::new(Vec3::new(0.7, 5.0, 0.2), Vec3::NEG_Y),
    )
    .unwrap();
    let pickable = Pickable::of(&sheet);
    pickable.grow(&sheet);
    let (.., index) = pickable.nearest(&sheet, &local).unwrap();
    // The first quad's lower triangle, not its repeat at the very end.
    assert_eq!(index, 0);
}

#[test]
fn a_ray_before_the_tree_has_grown_walks_every_triangle_and_waits_for_nothing() {
    let sheet = bumpy_sheet(40);
    let pickable = Pickable::of(&sheet);
    for world in rays(&sheet) {
        let local = Local::of(Mat4::IDENTITY, world).unwrap();
        assert_eq!(
            pickable.nearest(&sheet, &local),
            nearest_of_all(&sheet, &local)
        );
    }
    assert!(pickable.tree.get().is_none(), "a ray never grows the tree");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn planting_grows_every_big_tree_on_another_thread_and_skips_what_was_dropped() {
    let big = Arc::new(rbx_mesh::SkinnedMesh::from(bumpy_sheet(40)));
    let small = Arc::new(rbx_mesh::SkinnedMesh::from(
        crate::pick::tests::corner_tetrahedron().mesh,
    ));
    let gone = Arc::new(rbx_mesh::SkinnedMesh::from(bumpy_sheet(30)));
    let (big_pick, small_pick, gone_pick) = (
        Arc::new(Pickable::of(&big)),
        Arc::new(Pickable::of(&small)),
        Arc::new(Pickable::of(&gone)),
    );
    let planted = plant([
        (&big, &big_pick),
        (&small, &small_pick),
        (&gone, &gone_pick),
    ]);
    drop(gone_pick);
    planted.expect("a big mesh wants a tree").join().unwrap();
    assert!(big_pick.tree.get().is_some());
    assert!(small_pick.tree.get().is_none(), "too small to want one");
    assert!(
        plant([(&big, &big_pick), (&small, &small_pick)]).is_none(),
        "nothing left to grow, no thread"
    );
}

#[test]
fn a_small_mesh_is_walked_and_a_ray_beside_any_mesh_tests_nothing() {
    let tetrahedron = crate::pick::tests::corner_tetrahedron().mesh;
    let small = Pickable::of(&tetrahedron);
    for ray in rays(&tetrahedron) {
        let local = Local::of(Mat4::IDENTITY, ray).unwrap();
        assert_eq!(
            small.nearest(&tetrahedron, &local),
            nearest_of_all(&tetrahedron, &local)
        );
    }
    assert!(
        small.tree.get().is_none(),
        "no tree for a handful of triangles"
    );

    let sheet = bumpy_sheet(40);
    let big = Pickable::of(&sheet);
    let beside = Local::of(
        Mat4::IDENTITY,
        Ray::new(Vec3::new(-5.0, 0.0, 0.0), Vec3::NEG_X),
    )
    .unwrap();
    assert_eq!(big.nearest(&sheet, &beside), None);
    assert!(
        big.tree.get().is_none(),
        "the box alone turned that ray away"
    );
}

#[test]
fn a_mesh_of_nothing_but_broken_triangles_is_never_hit() {
    let broken = mesh(
        vec![vertex(Vec3::ZERO), vertex(Vec3::X), vertex(Vec3::Z)],
        [0, 1, 7].repeat(TREE_FROM + 1),
    );
    let local = Local::of(
        Mat4::IDENTITY,
        Ray::new(Vec3::new(0.2, 1.0, 0.2), Vec3::NEG_Y),
    )
    .unwrap();
    assert_eq!(Pickable::of(&broken).nearest(&broken, &local), None);
}

#[test]
fn the_box_enters_ahead_of_the_ray_or_at_once_from_inside() {
    let unit = Extent {
        min: Vec3::ZERO,
        max: Vec3::ONE,
    };
    let local = |origin: Vec3, direction: Vec3| {
        Local::of(Mat4::IDENTITY, Ray::new(origin, direction)).unwrap()
    };
    let entry = unit
        .entry(&local(Vec3::new(0.5, 0.5, 5.0), Vec3::NEG_Z))
        .unwrap();
    assert!((entry - 4.0).abs() < 1e-3, "{entry}");
    assert_eq!(unit.entry(&local(Vec3::splat(0.5), Vec3::X)), Some(0.0));
    assert_eq!(unit.entry(&local(Vec3::new(0.5, 0.5, 5.0), Vec3::Z)), None);
    assert_eq!(
        unit.entry(&local(Vec3::new(3.0, 0.5, 5.0), Vec3::NEG_Z)),
        None
    );
}

#[test]
fn the_box_is_the_vertices_as_they_stand_not_the_stored_bounds() {
    // A posed skinned mesh keeps its rest pose's `bounds` (see
    // `Meshes::drawn`), all zero here: a box taken from those would turn
    // away every ray that meets the triangle where it was posed to.
    let posed = mesh(
        vec![
            vertex(Vec3::new(10.0, 10.0, 0.0)),
            vertex(Vec3::new(11.0, 10.0, 0.0)),
            vertex(Vec3::new(10.0, 11.0, 0.0)),
        ],
        vec![0, 1, 2],
    );
    assert_eq!(
        Extent::of(&posed),
        Extent {
            min: Vec3::new(10.0, 10.0, 0.0),
            max: Vec3::new(11.0, 11.0, 0.0),
        }
    );
    let local = Local::of(
        Mat4::IDENTITY,
        Ray::new(Vec3::new(10.2, 10.2, 5.0), Vec3::NEG_Z),
    )
    .unwrap();
    assert!(Pickable::of(&posed).nearest(&posed, &local).is_some());
}
