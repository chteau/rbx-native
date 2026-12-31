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
fn the_sky_reaches_into_a_wall_and_no_further() {
    let center = Vec3::new(-142.0, 0.0, -330.0);
    let origin = origin_for(center);
    let texels = texels(&Occupancy::build(origin, &room(center)), SUN);
    // The wall's own cell keeps about half of the open side's sky (one of 16
    // studs has 0.46 of it in the real client), and nothing gets past it.
    let (wall, _) = at(&texels, origin, center + Vec3::new(19.5, 3.0, 0.0));
    let (inside, _) = at(&texels, origin, center + Vec3::new(14.0, 3.0, 0.0));
    assert!((100..165).contains(&wall), "{wall}");
    assert_eq!(inside, 0);
}

#[test]
fn the_sky_thins_toward_the_foot_of_a_wall_the_higher_it_is() {
    let origin = origin_for(Vec3::new(0.0, 30.0, 0.0));
    // The share of the sky the real client leaves 2, 6 and 10 studs from the
    // foot of a wall this high.
    for (height, client) in [
        (8.0, [0.955, 1.0, 1.0]),
        (32.0, [0.817, 0.984, 1.0]),
        (128.0, [0.568, 0.861, 0.963]),
        (432.0, [0.554, 0.85, 0.963]),
    ] {
        let wall = [block(
            Vec3::new(-4.0, height / 2.0, 0.0),
            Vec3::new(8.0, height, 160.0),
        )];
        let texels = texels(&Occupancy::build(origin, &wall), SUN);
        for (out, client) in [2.0, 6.0, 10.0].into_iter().zip(client) {
            let (sky, _) = at(&texels, origin, Vec3::new(out, 2.0, 0.0));
            let sky = f32::from(sky) / 255.0;
            assert!(
                (sky - client).abs() < 0.065,
                "{sky} against {client}, {out} studs from {height}"
            );
        }
    }
}

/// The share of the sky the real client leaves between two walls of 160
/// studs, at the foot and 6 studs from one of them.
#[test]
fn the_sky_hardly_gets_into_a_narrow_alley() {
    let origin = origin_for(Vec3::new(0.0, 30.0, 0.0));
    for (height, gap, client) in [
        (128.0, 16.0, 0.133),
        (128.0, 24.0, 0.42),
        (128.0, 32.0, 0.68),
        (64.0, 16.0, 0.457),
        (32.0, 16.0, 0.89),
    ] {
        let wall = |x: f32| {
            block(
                Vec3::new(x, height * 0.5, 0.0),
                Vec3::new(8.0, height, 160.0),
            )
        };
        let walls = [wall(-4.0), wall(gap + 4.0)];
        let texels = texels(&Occupancy::build(origin, &walls), SUN);
        let sky = f32::from(at(&texels, origin, Vec3::new(6.0, 2.0, 2.0)).0) / 255.0;
        assert!(
            (sky - client).abs() < 0.08,
            "{sky} against {client}, {gap} studs between {height}"
        );
    }
}

/// The air over a floor is as open wherever the floor's top is in the grid's
/// layer, and what stands there isn't dark up to the next one.
#[test]
fn a_floor_off_the_grid_does_not_darken_the_air_over_it() {
    let origin = origin_for(Vec3::ZERO);
    for top in [0.0, 0.5, 1.0, 1.9] {
        let slab = block(Vec3::new(0.0, top - 1.0, 0.0), Vec3::new(200.0, 2.0, 200.0));
        let noob = block(Vec3::new(0.0, top + 2.5, 0.0), Vec3::new(4.0, 5.0, 2.0));
        let texels = texels(&Occupancy::build(origin, &[slab, noob]), SUN);
        for x in [6.0, 40.0] {
            let (sky, sun) = at(&texels, origin, Vec3::new(x, 2.0, 0.0));
            assert!(sky > 245, "{sky} at {x} over a floor at {top}");
            assert_eq!(sun, 255, "at {x} over a floor at {top}");
        }
        // Under it, it is as dark as ever.
        let (sky, _) = at(&texels, origin, Vec3::new(40.0, -6.0, 0.0));
        assert!(sky < 20, "{sky} under a floor at {top}");
    }
}

#[test]
fn a_thin_post_hardly_shades_the_air_beside_it() {
    let origin = origin_for(Vec3::ZERO);
    let post = [block(Vec3::new(2.0, 20.0, 2.0), Vec3::new(0.7, 40.0, 0.7))];
    let texels = texels(&Occupancy::build(origin, &post), SUN);
    let (sky, _) = at(&texels, origin, Vec3::new(6.0, 2.0, 2.0));
    assert!(sky > 250, "{sky}");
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
fn a_part_thinner_than_half_a_stud_only_dims_the_sky_beside_it() {
    let origin = origin_for(Vec3::ZERO);
    let filled = |center, size| texels(&Occupancy::build(origin, &[block(center, size)]), Vec3::Y);
    let under = Vec3::new(2.0, 14.0, 2.0);

    let roof = |thick| filled(Vec3::new(0.0, 18.0, 0.0), Vec3::new(32.0, thick, 32.0));
    assert_eq!(at(&roof(0.4), origin, under), (255, 255));
    assert_eq!(at(&roof(1.0), origin, under), (0, 0));

    let wall = filled(Vec3::new(2.0, 10.0, 2.0), Vec3::new(0.4, 20.0, 40.0));
    let (sky, sun) = at(&wall, origin, Vec3::new(6.0, 2.0, 2.0));
    assert!((215..250).contains(&sky), "{sky}");
    assert_eq!(sun, 255);
}

/// A roof is darkest right under itself, and the sky comes back in from the
/// sides further down, more on the ones nearer its edge.
#[test]
fn the_sky_comes_back_below_a_roof() {
    let origin = origin_for(Vec3::ZERO);
    let roof = [block(Vec3::new(0.0, 18.0, 0.0), Vec3::new(32.0, 1.0, 32.0))];
    let texels = texels(&Occupancy::build(origin, &roof), Vec3::Y);
    let sky = |x: f32, y: f32| at(&texels, origin, Vec3::new(x, y, 2.0)).0;
    assert_eq!(sky(2.0, 14.0), 0);
    let down = [6.0, 2.0, -2.0, -6.0, -10.0].map(|y| sky(2.0, y));
    assert!(down.windows(2).all(|pair| pair[0] <= pair[1]), "{down:?}");
    assert!(down[0] < 10 && down[4] > 60, "{down:?}");
    assert!(sky(10.0, 6.0) > sky(2.0, 6.0) + 40);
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
fn a_part_in_the_open_leaves_hardly_a_dark_rim_at_its_foot() {
    let origin = origin_for(Vec3::ZERO);
    let noob = [block(Vec3::new(0.0, 2.5, 0.0), Vec3::new(4.0, 5.0, 2.0))];
    let texels = texels(&Occupancy::build(origin, &noob), SUN);
    // Its own cell too: the ground beside it reads that one filtered.
    for x in [0.0, 3.0, 6.0] {
        let (sky, _) = at(&texels, origin, Vec3::new(x, 2.0, 0.0));
        assert!(sky > 160, "{sky} at {x}");
    }
}

/// Ten-storey blocks of floors and walls a hundred studs apart, around the
/// camera: what a big city puts in the grid.
fn city() -> Vec<Blocker> {
    let mut blockers = Vec::new();
    for bx in 0..6 {
        for bz in 0..6 {
            for q in 0..4 {
                let cx = bx as f32 * 100.0 - 300.0 + (q % 2) as f32 * 40.0;
                let cz = bz as f32 * 100.0 - 300.0 + (q / 2) as f32 * 40.0;
                for floor in 0..10 {
                    let y = 1.0 + floor as f32 * 10.0;
                    blockers.push(block(
                        Vec3::new(cx, y + 1.0, cz),
                        Vec3::new(30.0, 2.0, 30.0),
                    ));
                    for (dx, dz, sx, sz) in [
                        (14.5, 0.0, 1.0, 30.0),
                        (-14.5, 0.0, 1.0, 30.0),
                        (0.0, 14.5, 28.0, 1.0),
                        (0.0, -14.5, 28.0, 1.0),
                    ] {
                        let at = Vec3::new(cx + dx, y + 6.0, cz + dz);
                        blockers.push(block(at, Vec3::new(sx, 8.0, sz)));
                    }
                }
            }
        }
    }
    blockers
}

// Pinned, so a fill may get quicker and never different: a byte anywhere
// would show as a seam. The sky's moved once, when it started coming down
// the grid a layer at a time.
#[test]
fn a_city_fills_byte_for_byte_as_it_always_has() {
    let occupancy = Occupancy::build(origin_for(Vec3::new(10.0, 5.0, 10.0)), &city());
    let fnv = |bytes: &[u8]| {
        bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, &byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
    };
    let channel = |toward: Vec3, at: usize| -> Vec<u8> {
        let texels = texels(&occupancy, toward);
        texels.into_iter().skip(at).step_by(2).collect()
    };
    let low = Vec3::new(0.9, 0.2, 0.1);
    assert_eq!(
        [
            fnv(&channel(SUN, 0)),
            fnv(&channel(SUN, 1)),
            fnv(&channel(low, 1))
        ],
        [
            0xab7f_5632_4451_b9f2,
            0x0028_060c_be54_2414,
            0x1cb1_d6b3_b3e5_0810,
        ]
    );
}

/// A chunk that is `fill` in every voxel `within` holds, air elsewhere.
fn ground(fill: impl Fn([i32; 3]) -> f32) -> Vec<Ground> {
    let mut grid = rbx_terrain::VoxelGrid::new();
    for x in 0..CHUNK {
        for y in 0..CHUNK {
            for z in 0..CHUNK {
                let full = fill([x, y, z]);
                if full > 0.0 {
                    let cell = rbx_terrain::Cell::with_fraction(rbx_terrain::Material::Rock, full);
                    grid.set([x, y, z], cell);
                }
            }
        }
    }
    (grid.chunk_keys())
        .filter_map(|key| Some((key, grid.chunk(key)?.clone())))
        .collect()
}

#[test]
fn ground_shades_what_is_under_it() {
    let origin = origin_for(Vec3::splat(64.0));
    let mut occupancy = Occupancy::build(origin, &[]);
    // A slab 32 studs up, over the whole chunk.
    occupancy.add_ground(origin, &ground(|[_, y, _]| f32::from(y == 8)));
    let texels = texels(&occupancy, Vec3::Y);
    let under = at(&texels, origin, Vec3::new(66.0, 10.0, 66.0));
    let over = at(&texels, origin, Vec3::new(66.0, 46.0, 66.0));
    assert_eq!(under, (0, 0));
    assert_eq!(over, (255, 255));
}

#[test]
fn ground_reaches_half_a_voxel_into_the_air_beside_it() {
    let slab = |full: f32| ground(move |[_, y, _]| if y == 5 { full } else { 0.0 });
    let mask = |full, y| ground_mask(&slab(full)[0].1, [3, y, 3]);
    let [lower, upper] = HALVES[1];
    assert_eq!(
        (mask(1.0, 4), mask(1.0, 5), mask(1.0, 6)),
        (upper, u8::MAX, lower)
    );
    // Half full, its surface stops where its own voxel does.
    assert_eq!((mask(0.5, 4), mask(0.5, 5), mask(0.5, 6)), (0, u8::MAX, 0));
    // A wisp keeps no light out.
    assert_eq!(mask(0.1, 5), 0);
}
