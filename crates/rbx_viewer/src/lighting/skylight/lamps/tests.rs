use super::*;
use crate::lighting::skylight::{origin_for, Blocker};
use glam::Mat4;

fn block(center: Vec3, size: Vec3) -> Blocker {
    Blocker::new(Mat4::from_translation(center), size, 1.0).expect("opaque")
}

fn point(position: Vec3, range: f32) -> LocalLight {
    LocalLight {
        position,
        color: Vec3::ONE,
        range,
        face_u: Vec3::ZERO,
        face_v: 0.0,
        direction: Vec3::ZERO,
        cos_outer: -2.0,
        cos_inner: -1.0,
        shadows: false,
        holder: Vec3::ZERO,
    }
}

fn at(texels: &[u8], origin: Vec3, point: Vec3) -> u8 {
    let cell = ((point - origin) / VOXEL).floor();
    texels[index(cell.x as usize, cell.y as usize, cell.z as usize)]
}

/// The repro's room: 40 by 15 by 40 inside one-stud walls and roof.
fn room() -> Vec<Blocker> {
    vec![
        block(Vec3::new(0.0, 0.5, 0.0), Vec3::new(40.0, 1.0, 40.0)),
        block(Vec3::new(0.0, 15.5, 0.0), Vec3::new(40.0, 1.0, 40.0)),
        block(Vec3::new(19.5, 8.0, 0.0), Vec3::new(1.0, 15.0, 40.0)),
        block(Vec3::new(-19.5, 8.0, 0.0), Vec3::new(1.0, 15.0, 40.0)),
        block(Vec3::new(0.0, 8.0, 19.5), Vec3::new(40.0, 15.0, 1.0)),
        block(Vec3::new(0.0, 8.0, -19.5), Vec3::new(40.0, 15.0, 1.0)),
    ]
}

#[test]
fn open_air_and_unlit_air_read_as_fully_reached() {
    let origin = origin_for(Vec3::ZERO);
    let empty = Occupancy::build(origin, &[]);
    assert!(texels(&empty, origin, &[]).iter().all(|&v| v == 255));
    let lit = texels(&empty, origin, &[point(Vec3::new(2.0, 6.0, 2.0), 20.0)]);
    assert!(lit.iter().all(|&v| v == 255));
}

#[test]
fn a_lamp_in_a_closed_room_lights_the_room_and_not_the_ground_outside() {
    let origin = origin_for(Vec3::ZERO);
    let occupancy = Occupancy::build(origin, &room());
    let texels = texels(
        &occupancy,
        origin,
        &[point(Vec3::new(0.0, 10.0, 0.0), 20.0)],
    );
    for inside in [Vec3::new(6.0, 3.0, 6.0), Vec3::new(-14.0, 3.0, 10.0)] {
        assert_eq!(at(&texels, origin, inside), 255, "{inside}");
    }
    for outside in [Vec3::new(23.0, 3.0, 0.0), Vec3::new(0.0, 6.0, -23.0)] {
        assert_eq!(at(&texels, origin, outside), 0, "{outside}");
    }
}

#[test]
fn the_air_behind_a_box_still_takes_most_of_the_lamp() {
    // What lights the faces of a box turned away from the lamp: the air
    // beside and behind it, which the light bends into.
    let origin = origin_for(Vec3::ZERO);
    let boxed = [block(Vec3::new(6.0, 3.0, 6.0), Vec3::splat(4.0))];
    let occupancy = Occupancy::build(origin, &boxed);
    let texels = texels(
        &occupancy,
        origin,
        &[point(Vec3::new(0.0, 10.0, 0.0), 20.0)],
    );
    assert_eq!(at(&texels, origin, Vec3::new(10.0, 6.0, 6.0)), 255);
    let behind = at(&texels, origin, Vec3::new(10.0, 2.0, 10.0));
    assert!(behind > 128, "{behind}");
}

#[test]
fn a_thick_wall_shades_the_air_straight_behind_it() {
    let origin = origin_for(Vec3::ZERO);
    let wall = [block(Vec3::new(8.0, 10.0, 0.0), Vec3::new(4.0, 20.0, 40.0))];
    let occupancy = Occupancy::build(origin, &wall);
    let texels = texels(&occupancy, origin, &[point(Vec3::new(0.0, 6.0, 0.0), 20.0)]);
    assert_eq!(at(&texels, origin, Vec3::new(14.0, 6.0, 0.0)), 0);
    assert_eq!(at(&texels, origin, Vec3::new(-6.0, 6.0, 0.0)), 255);
}

#[test]
fn a_lamp_hung_inside_its_own_part_still_gets_out() {
    let origin = origin_for(Vec3::ZERO);
    let holder = [block(Vec3::new(2.0, 10.0, 2.0), Vec3::new(4.0, 1.0, 4.0))];
    let occupancy = Occupancy::build(origin, &holder);
    let texels = texels(
        &occupancy,
        origin,
        &[point(Vec3::new(2.0, 10.0, 2.0), 20.0)],
    );
    assert_eq!(at(&texels, origin, Vec3::new(2.0, 2.0, 2.0)), 255);
}

#[test]
fn a_lamp_against_a_wall_in_its_own_voxel_stays_on_its_side() {
    let origin = origin_for(Vec3::ZERO);
    let occupancy = Occupancy::build(origin, &room());
    // On the wall's own voxel, a stud off its face: a lamp on the wall, or a
    // surface light on a panel there.
    let texels = texels(
        &occupancy,
        origin,
        &[point(Vec3::new(17.0, 6.0, 0.0), 20.0)],
    );
    assert_eq!(at(&texels, origin, Vec3::new(10.0, 6.0, 0.0)), 255);
    assert_eq!(at(&texels, origin, Vec3::new(22.0, 6.0, 0.0)), 0);
}
