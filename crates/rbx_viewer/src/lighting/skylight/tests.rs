use super::*;
use glam::Quat;

fn block(center: Vec3, size: Vec3) -> Blocker {
    Blocker::new(Mat4::from_translation(center), size, 1.0).expect("opaque")
}

/// A closed 40 by 15 by 40 room of one-stud walls standing on `floor_y`,
/// centred on `center`, the shape the indoor repro is built from.
fn room(center: Vec3) -> Vec<Blocker> {
    let (w, h) = (40.0, 15.0);
    let at = |x: f32, y: f32, z: f32| center + Vec3::new(x, y, z);
    vec![
        block(at(0.0, 0.5, 0.0), Vec3::new(w, 1.0, w)),
        block(at(0.0, h + 0.5, 0.0), Vec3::new(w, 1.0, w)),
        block(at(w / 2.0 - 0.5, h / 2.0 + 0.5, 0.0), Vec3::new(1.0, h, w)),
        block(at(-w / 2.0 + 0.5, h / 2.0 + 0.5, 0.0), Vec3::new(1.0, h, w)),
        block(at(0.0, h / 2.0 + 0.5, w / 2.0 - 0.5), Vec3::new(w, h, 1.0)),
        block(at(0.0, h / 2.0 + 0.5, -w / 2.0 + 0.5), Vec3::new(w, h, 1.0)),
    ]
}

/// The (sky, sun) bytes of the voxel holding `point`.
fn at(texels: &[u8], origin: Vec3, point: Vec3) -> (u8, u8) {
    let cell = ((point - origin) / VOXEL).floor();
    let i = index(cell.x as usize, cell.y as usize, cell.z as usize);
    (texels[2 * i], texels[2 * i + 1])
}

const SUN: Vec3 = Vec3::new(0.4, 0.8, 0.3);

#[test]
fn open_air_sees_all_of_the_sky_and_the_sun() {
    let origin = origin_for(Vec3::ZERO);
    let texels = texels(&Occupancy::build(origin, &[]), SUN);
    assert!(texels.iter().all(|&value| value == 255));
}

#[test]
fn a_closed_room_of_one_stud_walls_is_dark_in_the_middle_and_lit_outside() {
    let center = Vec3::new(-142.0, 0.0, -330.0);
    let origin = origin_for(center);
    let texels = texels(&Occupancy::build(origin, &room(center)), SUN);

    for inside in [Vec3::new(0.0, 3.0, 0.0), Vec3::new(6.0, 10.0, -6.0)] {
        assert_eq!(at(&texels, origin, center + inside), (0, 0), "{inside}");
    }
    let (sky, sun) = at(&texels, origin, center + Vec3::new(0.0, 18.0, 0.0));
    assert_eq!((sky, sun), (255, 255), "on the roof");
    let (sky, sun) = at(&texels, origin, center + Vec3::new(60.0, 2.0, 0.0));
    assert_eq!((sky, sun), (255, 255), "well away from it");
}

#[test]
fn the_sky_reaches_a_little_way_in_past_the_walls() {
    let center = Vec3::new(-142.0, 0.0, -330.0);
    let origin = origin_for(center);
    let texels = texels(&Occupancy::build(origin, &room(center)), SUN);
    // The wall's own cell takes the open side's sky, the first one in from
    // it some of it, and further in less again.
    let (wall, _) = at(&texels, origin, center + Vec3::new(19.5, 3.0, 0.0));
    let (edge, _) = at(&texels, origin, center + Vec3::new(14.0, 3.0, 0.0));
    let (middle, _) = at(&texels, origin, center + Vec3::new(6.0, 3.0, 0.0));
    assert_eq!(wall, 255);
    assert!(edge > 10 && edge < 200, "{edge}");
    assert!(middle < edge, "{middle} against {edge}");
}

#[test]
fn a_wall_out_in_the_open_shades_no_sky_beside_it() {
    let origin = origin_for(Vec3::ZERO);
    let wall = [block(Vec3::new(20.0, 7.5, 0.0), Vec3::new(1.0, 15.0, 40.0))];
    let texels = texels(&Occupancy::build(origin, &wall), SUN);
    let (sky, _) = at(&texels, origin, Vec3::new(22.0, 2.0, 0.0));
    assert_eq!(sky, 255);
}

#[test]
fn a_roof_shades_what_is_under_it_from_the_sun_and_not_beyond() {
    let origin = origin_for(Vec3::ZERO);
    let roof = [block(Vec3::new(0.0, 20.5, 0.0), Vec3::new(40.0, 1.0, 40.0))];
    let texels = texels(&Occupancy::build(origin, &roof), Vec3::Y);
    assert_eq!(at(&texels, origin, Vec3::new(0.0, 2.0, 0.0)).1, 0);
    assert_eq!(at(&texels, origin, Vec3::new(40.0, 2.0, 0.0)).1, 255);
}

#[test]
fn a_turned_roof_still_closes_the_room() {
    let origin = origin_for(Vec3::ZERO);
    let model = Mat4::from_rotation_translation(
        Quat::from_rotation_y(std::f32::consts::FRAC_PI_4),
        Vec3::new(0.0, 20.5, 0.0),
    ) * Mat4::from_scale(Vec3::new(60.0, 1.0, 60.0));
    let roof = [Blocker::new(model, Vec3::new(60.0, 1.0, 60.0), 1.0).expect("opaque")];
    let texels = texels(&Occupancy::build(origin, &roof), Vec3::Y);
    assert_eq!(at(&texels, origin, Vec3::new(0.0, 2.0, 0.0)), (0, 0));
}

#[test]
fn a_part_thinner_than_half_a_stud_blocks_nothing() {
    let model = Mat4::from_translation(Vec3::new(0.0, 8.2, 0.0));
    assert!(Blocker::new(model, Vec3::new(16.0, 0.4, 20.0), 1.0).is_none());
    assert!(Blocker::new(model, Vec3::new(16.0, 1.0, 20.0), 1.0).is_some());
}

#[test]
fn a_see_through_part_blocks_nothing() {
    assert!(Blocker::new(Mat4::IDENTITY, Vec3::ONE, 0.3).is_none());
    assert!(Blocker::new(Mat4::IDENTITY, Vec3::ONE, 1.0).is_some());
}

#[test]
fn the_grid_follows_the_camera_on_a_fixed_lattice() {
    let a = origin_for(Vec3::new(1000.0, 30.0, -500.0));
    let b = origin_for(Vec3::new(1003.0, 31.0, -502.0));
    assert_eq!(a, b);
    assert_eq!(a % SNAP, Vec3::ZERO);
    let middle = a + extent() * 0.5;
    assert!((middle.x - 1000.0).abs() <= SNAP && (middle.z + 500.0).abs() <= SNAP);
}

#[test]
fn the_air_behind_a_wall_from_the_sun_is_shaded_even_where_it_shares_the_voxel() {
    let center = Vec3::new(-142.0, 0.0, -330.0);
    let origin = origin_for(center);
    // Low in the west, the way 14:36 puts it: the west wall's voxel is half
    // outside, half inside the room.
    let sun = Vec3::new(-0.6, 0.74, 0.31);
    let texels = texels(&Occupancy::build(origin, &room(center)), sun);
    assert_eq!(
        at(&texels, origin, center + Vec3::new(-19.0, 3.0, 0.0)).1,
        0
    );
    assert_eq!(
        at(&texels, origin, center + Vec3::new(-26.0, 3.0, 0.0)).1,
        255
    );
}

#[test]
fn a_part_in_the_open_leaves_no_dark_rim_at_its_foot() {
    let origin = origin_for(Vec3::ZERO);
    let noob = [block(Vec3::new(0.0, 2.5, 0.0), Vec3::new(4.0, 5.0, 2.0))];
    let texels = texels(&Occupancy::build(origin, &noob), SUN);
    // Its own cell too: the ground beside it reads that one filtered.
    for x in [0.0, 3.0, 6.0] {
        assert_eq!(at(&texels, origin, Vec3::new(x, 2.0, 0.0)).0, 255, "{x}");
    }
}
