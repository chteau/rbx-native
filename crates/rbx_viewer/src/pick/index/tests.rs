use glam::Vec3;
use rbx_assets::AssetRef;
use rbx_dom::{Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::*;
use crate::pick::parts_along;
use crate::pick::tests::{add_part, names, tetrahedron_meshes, workspace_with, BALL};

/// A row of rocks (the corner tetrahedron, fitted to 2 studs), balls and
/// boxes, some rotated, some overlapping, so rays cross every kind of
/// surface and plenty of boxes they never touch.
fn crowd() -> WeakDom {
    workspace_with(|dom, workspace| {
        for i in 0..30u32 {
            let at = Vec3::new(i as f32 * 1.7 - 25.0, (i % 3) as f32, (i % 5) as f32 - 2.0);
            let (class, name) = match i % 3 {
                0 => ("MeshPart", "Rock"),
                1 => ("Part", "Ball"),
                _ => ("Part", "Block"),
            };
            let part = add_part(dom, workspace, i + 1, class, name, at, Vec3::splat(2.0));
            match i % 3 {
                0 => {
                    dom.set_property(part, "MeshId", Variant::String("rbxassetid://7".into()))
                        .unwrap();
                }
                1 => {
                    dom.set_property(part, "shape", Variant::Enum(BALL))
                        .unwrap();
                }
                _ => {}
            }
        }
    })
}

fn rays() -> impl Iterator<Item = Ray> {
    (0..400).map(|step| {
        let t = step as f32 * 0.37;
        let origin = Vec3::new(t.sin() * 30.0, 6.0 + (t * 0.7).cos() * 4.0, 12.0);
        let toward = Vec3::new(
            (t * 1.9).sin() * 28.0,
            (t * 2.3).cos() * 2.0,
            (t * 0.5).sin() * 3.0,
        );
        Ray::new(origin, toward - origin)
    })
}

#[test]
fn the_box_check_never_turns_away_a_part_the_ray_reaches() {
    let dom = crowd();
    let database = ReflectionDatabase::embedded();
    let meshes = tetrahedron_meshes(AssetRef::Id(7));
    let index = Index::of(&dom, &database, &meshes);
    assert_eq!(index.targets.len(), 30);
    let mut hits = 0;
    for ray in rays() {
        let every: Vec<(f32, Ref)> = index
            .targets
            .iter()
            .filter_map(|target| Some((target.surface.distance(ray)?, target.referent)))
            .collect();
        assert_eq!(index.along(ray).collect::<Vec<_>>(), every, "{ray:?}");
        hits += every.len();
    }
    assert!(
        hits > 100,
        "the rays have to hit often to prove anything: {hits}"
    );
}

#[test]
fn rays_against_an_unchanged_dom_reuse_one_index() {
    let dom = crowd();
    let database = ReflectionDatabase::embedded();
    let meshes = tetrahedron_meshes(AssetRef::Id(7));
    let first = Index::of(&dom, &database, &meshes);
    assert!(Arc::ptr_eq(
        &first,
        &Index::of(&dom, &database, &meshes.clone())
    ));
}

#[test]
fn an_edit_is_seen_by_the_very_next_ray() {
    let mut dom = workspace_with(|dom, workspace| {
        add_part(
            dom,
            workspace,
            1,
            "Part",
            "Block",
            Vec3::ZERO,
            Vec3::splat(2.0),
        );
    });
    let database = ReflectionDatabase::embedded();
    let meshes = tetrahedron_meshes(AssetRef::Id(7));
    let down = Ray::new(Vec3::new(10.0, 10.0, 0.0), Vec3::NEG_Y);
    assert!(parts_along(&dom, &database, &meshes, down).is_empty());

    dom.set_property(
        Ref::new(1),
        "CFrame",
        Variant::CFrame(rbx_dom::CFrameData {
            position: rbx_dom::Vector3Data {
                x: 10.0,
                y: 0.0,
                z: 0.0,
            },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        }),
    )
    .unwrap();
    assert_eq!(
        names(&dom, &parts_along(&dom, &database, &meshes, down)),
        ["Block"]
    );
}

#[test]
fn a_box_is_crossed_ahead_of_the_ray_or_from_inside_never_behind() {
    let (min, max) = (Vec3::splat(-1.0), Vec3::splat(1.0));
    assert!(crosses(
        min,
        max,
        Ray::new(Vec3::new(0.0, 0.0, 5.0), Vec3::NEG_Z)
    ));
    assert!(crosses(min, max, Ray::new(Vec3::ZERO, Vec3::X)));
    assert!(!crosses(
        min,
        max,
        Ray::new(Vec3::new(0.0, 0.0, 5.0), Vec3::Z)
    ));
    assert!(!crosses(
        min,
        max,
        Ray::new(Vec3::new(3.0, 0.0, 5.0), Vec3::NEG_Z)
    ));
    // Parallel to a pair of faces, outside them.
    assert!(!crosses(
        min,
        max,
        Ray::new(Vec3::new(0.0, 2.0, 5.0), Vec3::NEG_Z)
    ));
}

#[test]
fn a_degenerate_box_is_left_to_the_exact_test() {
    let (min, max) = world_box([Vec3::NAN; 8]);
    assert!(crosses(min, max, Ray::new(Vec3::splat(1e6), Vec3::X)));
}
