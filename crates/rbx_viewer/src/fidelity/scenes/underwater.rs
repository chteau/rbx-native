//! Scenes seen from under terrain water: how far the water lets the eye
//! see and what colour it fades to, by `WaterColor`, `WaterTransparency`
//! and depth, and the surface seen from below. The waves are stilled
//! (`WaterWaveSize` 0) so both sides draw the same surface.

use super::super::{float, rgb, Builder, Scene};

/// The pool: 48 studs deep, its surface at y = 0, a sand floor under it.
fn pool(b: &mut Builder) {
    b.water([-128.0, -48.0, -192.0], [128.0, 0.0, 64.0]);
    b.block([256.0, 4.0, 256.0], [0.0, -50.0, -64.0], [205, 186, 140]);
    b.terrain("WaterWaveSize", float(0.0));
}

/// Pillars standing on the floor 12, 24, 48 and 96 studs ahead of an eye
/// at the origin looking down -Z, and a block floating over the surface.
fn pillars(b: &mut Builder) {
    for (x, z, colour) in [
        (-5.0, -12.0, [196, 40, 28]),
        (3.0, -24.0, [248, 248, 248]),
        (-9.0, -48.0, [75, 151, 75]),
        (10.0, -96.0, [13, 105, 172]),
    ] {
        b.block([4.0, 48.0, 4.0], [x, -24.0, z], colour);
    }
    b.block([6.0, 6.0, 6.0], [0.0, 6.0, -14.0], [245, 205, 48]);
}

fn world(b: &mut Builder) {
    pool(b);
    pillars(b);
}

/// What an eye 12 studs under looks at: the two nearest pillars' faces, the
/// floor between them at four distances, a side wall and the surface.
const LEVEL_PROBES: [(&str, [f32; 3]); 8] = [
    ("red pillar", [-5.0, -12.0, -10.0]),
    ("white pillar", [3.0, -12.0, -22.0]),
    ("floor 40", [25.0, -48.0, -40.0]),
    ("floor 80", [25.0, -48.0, -80.0]),
    ("floor 120", [25.0, -48.0, -120.0]),
    ("floor 170", [25.0, -48.0, -170.0]),
    ("left wall", [-128.0, -12.0, -60.0]),
    ("surface", [8.0, 0.0, -20.0]),
];

pub(super) fn scenes() -> Vec<Scene> {
    let level = |name, about, eye_y: f32, build: fn(&mut Builder)| Scene {
        name,
        about,
        eye: [0.0, eye_y, 0.0],
        look_at: [0.0, eye_y, -40.0],
        fov: 70.0,
        lighting: vec![],
        probes: LEVEL_PROBES.to_vec(),
        build,
    };
    vec![
        level(
            "underwater_default",
            "12 studs under water with Terrain's default WaterColor and WaterTransparency 0.3",
            -12.0,
            world,
        ),
        level(
            "underwater_clear",
            "12 studs under water at WaterTransparency 1",
            -12.0,
            |b| {
                world(b);
                b.terrain("WaterTransparency", float(1.0));
            },
        ),
        level(
            "underwater_murky",
            "12 studs under water at WaterTransparency 0",
            -12.0,
            |b| {
                world(b);
                b.terrain("WaterTransparency", float(0.0));
            },
        ),
        level(
            "underwater_t10",
            "12 studs under water at WaterTransparency 0.1",
            -12.0,
            |b| {
                world(b);
                b.terrain("WaterTransparency", float(0.1));
            },
        ),
        level(
            "underwater_t45",
            "12 studs under water at WaterTransparency 0.45",
            -12.0,
            |b| {
                world(b);
                b.terrain("WaterTransparency", float(0.45));
            },
        ),
        level(
            "underwater_red",
            "12 studs under water, WaterColor 200 40 40, WaterTransparency 0.6",
            -12.0,
            |b| {
                world(b);
                b.terrain("WaterColor", rgb(200, 40, 40));
                b.terrain("WaterTransparency", float(0.6));
            },
        ),
        level(
            "underwater_deep",
            "Near the floor, 44 studs under water, Terrain's default water",
            -44.0,
            world,
        ),
        Scene {
            name: "underwater_up",
            about: "6 studs under, looking up through the still surface at a yellow block over it",
            eye: [0.0, -6.0, 0.0],
            look_at: [0.0, 6.0, -14.0],
            fov: 70.0,
            lighting: vec![],
            probes: vec![
                ("block", [0.0, 3.0, -11.0]),
                ("surface 10", [-6.0, 0.0, -10.0]),
                ("surface 40", [0.0, 0.0, -40.0]),
                ("red pillar", [-3.0, -4.0, -10.0]),
            ],
            build: world,
        },
        Scene {
            name: "water_from_above",
            about: "The same pool from 10 studs over its still surface",
            eye: [0.0, 10.0, 10.0],
            look_at: [0.0, -8.0, -30.0],
            fov: 70.0,
            lighting: vec![],
            probes: vec![
                ("water near", [-6.0, 0.0, -4.0]),
                ("water far", [-30.0, 0.0, -60.0]),
                ("block", [0.0, 6.0, -11.0]),
            ],
            build: world,
        },
    ]
}
