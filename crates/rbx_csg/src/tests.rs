use glam::{DVec3, Mat4, Vec3};

use super::{shapes, Failure, Solid};

fn block(at: Vec3, size: Vec3) -> Solid {
    Solid::from_mesh(
        &shapes::block(),
        Mat4::from_translation(at) * Mat4::from_scale(size),
    )
}

#[test]
fn intersecting_two_overlapping_blocks_keeps_their_common_box() {
    let a = block(Vec3::ZERO, Vec3::splat(4.0));
    let b = block(Vec3::new(2.0, 0.0, 0.0), Vec3::splat(4.0));
    let common = a.intersect(b).unwrap().finish(None).unwrap();
    assert!((common.volume() - 32.0).abs() < 1e-6);
    let centre = common.centroid().unwrap();
    assert!((centre - DVec3::new(1.0, 0.0, 0.0)).length() < 1e-6);
    let (lo, hi) = common.bounds().unwrap();
    assert!((lo - DVec3::new(0.0, -2.0, -2.0)).length() < 1e-6);
    assert!((hi - DVec3::new(2.0, 2.0, 2.0)).length() < 1e-6);
}

#[test]
fn disjoint_blocks_intersect_to_nothing() {
    let a = block(Vec3::ZERO, Vec3::ONE);
    let b = block(Vec3::splat(5.0), Vec3::ONE);
    assert_eq!(
        a.intersect(b).unwrap().finish(None).unwrap_err(),
        Failure::Empty
    );
}

#[test]
fn the_centroid_of_an_l_shape_leans_into_its_heavier_arm() {
    let long = block(Vec3::new(1.0, 0.0, 0.0), Vec3::new(4.0, 1.0, 1.0));
    let foot = block(Vec3::new(-0.5, 1.0, 0.0), Vec3::new(1.0, 1.0, 1.0));
    let l = long.union(foot).unwrap().finish(None).unwrap();
    assert!((l.volume() - 5.0).abs() < 1e-6);
    // (4 * (1, 0) + 1 * (-0.5, 1)) / 5
    let centre = l.centroid().unwrap();
    assert!((centre - DVec3::new(0.7, 0.2, 0.0)).length() < 1e-6);
}

#[test]
fn moving_a_solid_moves_its_centroid_and_keeps_its_volume() {
    let a = block(Vec3::ZERO, Vec3::new(1.0, 2.0, 3.0));
    let mirror = glam::DMat4::from_translation(DVec3::X * 3.0)
        * glam::DMat4::from_scale(DVec3::new(-1.0, 1.0, 1.0));
    let moved = a.transformed(mirror);
    assert!((moved.volume() - 6.0).abs() < 1e-9);
    assert!((moved.centroid().unwrap() - DVec3::X * 3.0).length() < 1e-9);
}

#[test]
fn uniting_many_blocks_at_once_gives_what_one_by_one_gives() {
    // A fence: posts apart, a rail through each pair, and one pair that only touches.
    let mut solids = Vec::new();
    for i in 0..6 {
        let x = i as f32 * 10.0;
        solids.push(block(Vec3::new(x, 0.0, 0.0), Vec3::new(1.0, 4.0, 1.0)));
        solids.push(block(Vec3::new(x, 1.0, 0.0), Vec3::new(6.0, 0.5, 0.5)));
    }
    solids.push(block(Vec3::new(51.0, 0.0, 3.0), Vec3::ONE));
    solids.push(block(Vec3::new(52.0, 0.0, 3.0), Vec3::ONE));
    let mut one_by_one = solids.clone().into_iter();
    let first = one_by_one.next().unwrap();
    let slow = one_by_one
        .try_fold(first, Solid::union)
        .unwrap()
        .finish(None)
        .unwrap();
    let fast = Solid::union_all(solids).unwrap().finish(None).unwrap();
    // 6 * (4 + 1.5 - 0.25) + 2
    assert!((fast.volume() - 33.5).abs() < 1e-6);
    assert!((slow.volume() - fast.volume()).abs() < 1e-6);
    assert!(fast.polygons.len() <= slow.polygons.len());
}

#[test]
fn blocks_between_two_others_hold_them_in_one_group() {
    let at = |x: f32| block(Vec3::new(x, 0.0, 0.0), Vec3::new(2.0, 1.0, 1.0));
    // 0 and 3 stand apart until the last one bridges them; 20 stays alone.
    let groups = super::meeting(vec![at(0.0), at(3.0), at(20.0), at(1.5)]);
    assert_eq!(groups.iter().map(Vec::len).collect::<Vec<_>>(), [3, 1]);
}

#[test]
fn turned_bars_side_by_side_are_apart_though_their_bounds_overlap() {
    let turn = Mat4::from_rotation_y(0.7);
    let bar = |x: f32| {
        Solid::from_mesh(
            &shapes::block(),
            turn * Mat4::from_translation(Vec3::new(x, 0.0, 0.0))
                * Mat4::from_scale(Vec3::new(0.5, 0.1, 40.0)),
        )
    };
    assert_eq!(super::meeting(vec![bar(0.0), bar(2.0)]).len(), 2);
    assert_eq!(super::meeting(vec![bar(0.0), bar(0.4)]).len(), 1);
}
