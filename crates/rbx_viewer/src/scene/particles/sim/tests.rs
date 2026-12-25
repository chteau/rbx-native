use super::*;
use rbx_assets::AssetRef;
use rbx_dom::{NumberSequence, NumberSequenceKeypoint};

fn flat(value: f32) -> NumberSequence {
    NumberSequence {
        keypoints: vec![
            NumberSequenceKeypoint {
                time: 0.0,
                value,
                envelope: 0.0,
            },
            NumberSequenceKeypoint {
                time: 1.0,
                value,
                envelope: 0.0,
            },
        ],
    }
}

fn emitter(rate: f32, lifetime: (f32, f32)) -> Emitter {
    Emitter {
        rate,
        lifetime,
        speed: (5.0, 5.0),
        spread_degrees: (0.0, 0.0),
        acceleration: Vec3::ZERO,
        drag: 0.0,
        size: flat(1.0),
        transparency: flat(0.0),
        color: rbx_dom::ColorSequence {
            keypoints: vec![rbx_dom::ColorSequenceKeypoint {
                time: 0.0,
                color: rbx_dom::Color3Data {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                },
                envelope: 0.0,
            }],
        },
        texture: AssetRef::Empty,
        light_emission: 0.0,
        rotation_degrees: (0.0, 0.0),
        rot_speed_degrees: (0.0, 0.0),
        z_offset: 0.0,
        gain: 1.0,
        time_scale: 1.0,
        cap: super::super::emitter::PER_EMITTER_CAP,
        seed: 1,
        referent: rbx_dom::Ref::new(1),
        slot: 0,
        volume: Mat4::IDENTITY,
        pose: Mat4::IDENTITY,
        manner: super::super::manner::Manner::plain(Vec3::Y),
        layers: None,
    }
}

#[test]
fn a_step_spawns_rate_times_dt_particles() {
    let e = emitter(10.0, (100.0, 100.0));
    let mut sim = Simulation::new(1);
    sim.step(&e, 0.5);
    assert_eq!(sim.len(), 5);
}

#[test]
fn fractional_spawns_carry_over_instead_of_being_dropped() {
    let e = emitter(1.0, (100.0, 100.0));
    let mut sim = Simulation::new(1);
    // 0.9 owed four times is 3.6: three whole particles have spawned.
    for _ in 0..4 {
        sim.step(&e, 0.9);
    }
    assert_eq!(sim.len(), 3);
}

#[test]
fn a_particle_disappears_once_its_age_reaches_its_lifetime() {
    let mut e = emitter(1.0, (1.0, 1.0));
    let mut sim = Simulation::new(1);
    sim.step(&e, 1.0); // owed reaches exactly 1: spawns one, at age 0
    assert_eq!(sim.len(), 1);
    e.rate = 0.0; // isolate ageing from the next step's own spawn
    sim.step(&e, 1.0); // ages it past its 1s lifetime
    assert_eq!(sim.len(), 0);
}

#[test]
fn disabling_spawn_via_zero_rate_still_ages_existing_particles() {
    let mut e = emitter(1.0, (10.0, 10.0));
    let mut sim = Simulation::new(1);
    sim.step(&e, 1.0);
    assert_eq!(sim.len(), 1);
    e.rate = 0.0;
    sim.step(&e, 1.0);
    assert_eq!(sim.len(), 1, "existing particles keep ageing");
}

#[test]
fn a_zero_cap_spawns_nothing() {
    let mut e = emitter(100.0, (10.0, 10.0));
    e.cap = 0;
    let mut sim = Simulation::new(1);
    sim.step(&e, 1.0);
    assert_eq!(sim.len(), 0);
}

#[test]
fn prewarm_reaches_the_rate_times_mean_lifetime_steady_state() {
    let e = emitter(20.0, (2.0, 4.0));
    let mut sim = Simulation::new(1);
    sim.prewarm(&e);
    // Continuous spawning over a mean lifetime of 3s at 20/s settles near 60
    // alive particles; generous tolerance since Lifetime is itself random.
    let expected = e.rate * (e.lifetime.0 + e.lifetime.1) / 2.0;
    assert!(
        (sim.len() as f32 - expected).abs() < expected * 0.25,
        "got {}, expected close to {expected}",
        sim.len()
    );
}

#[test]
fn spread_direction_stays_within_the_combined_cone_angle() {
    let axis = Vec3::Y;
    for degrees_a in [0.0, 10.0, 45.0] {
        for degrees_b in [0.0, 20.0, 30.0] {
            let direction = spread_direction(axis, Vec3::X, degrees_a, degrees_b);
            assert!((direction.length() - 1.0).abs() < 1e-4);
            let bound = (degrees_a.abs() + degrees_b.abs()).to_radians().cos() - 1e-3;
            assert!(
                direction.dot(axis) >= bound,
                "direction {direction:?} strayed past the {degrees_a}/{degrees_b} cone"
            );
        }
    }
}

#[test]
fn zero_spread_never_deviates_from_the_emission_axis() {
    assert_eq!(spread_direction(Vec3::Y, Vec3::X, 0.0, 0.0), Vec3::Y);
}

#[test]
fn render_snapshot_reads_appearance_at_age_over_lifetime() {
    let mut e = emitter(1.0, (2.0, 2.0));
    e.transparency = NumberSequence {
        keypoints: vec![
            NumberSequenceKeypoint {
                time: 0.0,
                value: 0.0,
                envelope: 0.0,
            },
            NumberSequenceKeypoint {
                time: 1.0,
                value: 1.0,
                envelope: 0.0,
            },
        ],
    };
    let mut sim = Simulation::new(1);
    sim.step(&e, 1.0); // owed reaches exactly 1: spawns one, at age 0
    e.rate = 0.0; // isolate the snapshot from the next step's own spawn
    sim.step(&e, 1.0); // now half-way through its 2s lifetime
    let snapshot: Vec<_> = sim.particles(&e).collect();
    assert_eq!(snapshot.len(), 1);
    assert!((snapshot[0].alpha - 0.5).abs() < 0.1);
}

fn enveloped(value: f32, envelope: f32) -> NumberSequence {
    let mut seq = flat(value);
    for keypoint in &mut seq.keypoints {
        keypoint.envelope = envelope;
    }
    seq
}

#[test]
fn an_envelope_spreads_each_particle_once_and_ties_size_to_opacity() {
    let mut e = emitter(50.0, (10.0, 10.0));
    e.size = enveloped(1.0, 0.8);
    e.transparency = enveloped(0.5, 0.5);
    let mut sim = Simulation::new(7);
    sim.step(&e, 1.0);
    e.rate = 0.0;
    let born: Vec<_> = sim.particles(&e).map(|p| (p.extent.x, p.alpha)).collect();
    assert_eq!(born.len(), 50);
    assert!(born.iter().all(|&(size, _)| (0.2..=1.8).contains(&size)));
    let (min, max) = born
        .iter()
        .fold((f32::MAX, f32::MIN), |(lo, hi), &(size, _)| {
            (lo.min(size), hi.max(size))
        });
    assert!(max - min > 1.0, "sizes barely spread: {min}..{max}");

    let mut by_size = born.clone();
    by_size.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(by_size.windows(2).all(|pair| pair[0].1 <= pair[1].1));

    sim.step(&e, 5.0);
    let aged: Vec<_> = sim.particles(&e).map(|p| (p.extent.x, p.alpha)).collect();
    assert_eq!(aged, born);
}

/// Studio, straight up at 8 studs a second for a second: 8 studs
/// without drag, about 5.8 at Drag 1, 4.3 at 2, 2.2 at 5.
#[test]
fn more_drag_stops_a_particle_sooner() {
    let travelled = |drag: f32| {
        let mut e = emitter(0.0, (2.0, 2.0));
        e.volume = Mat4::from_scale(Vec3::ZERO);
        e.speed = (8.0, 8.0);
        e.drag = drag;
        let mut sim = Simulation::new(1);
        sim.burst(&e, 1);
        for _ in 0..240 {
            sim.step(&e, 1.0 / 240.0);
        }
        let height = sim.particles(&e).next().unwrap().position.y;
        height
    };
    for (drag, studs) in [(0.0, 8.0), (1.0, 5.77), (2.0, 4.33), (5.0, 2.24)] {
        let got = travelled(drag);
        assert!((got - studs).abs() < 0.05, "Drag {drag}: {got}");
    }
}

#[test]
fn wind_carries_what_drag_slows() {
    let mut e = emitter(0.0, (100.0, 100.0));
    e.speed = (0.0, 0.0);
    e.drag = 4.0;
    e.manner.wind = Vec3::X * 10.0;
    let mut sim = Simulation::new(1);
    sim.burst(&e, 1);
    (0..300).for_each(|_| sim.step(&e, 0.01));
    let velocity = sim.particles(&e).next().unwrap().velocity;
    assert!((velocity - Vec3::X * 10.0).length() < 0.05, "{velocity}");
}

#[test]
fn a_locked_particle_rides_along_and_a_free_one_stays() {
    let moved_by = |locked| {
        let mut e = emitter(0.0, (100.0, 100.0));
        e.speed = (0.0, 0.0);
        e.manner.locked = locked;
        let mut sim = Simulation::new(1);
        sim.burst(&e, 1);
        sim.step(&e, 0.01);
        let before = sim.particles(&e).next().unwrap().position;
        e.pose = Mat4::from_translation(Vec3::X * 3.0);
        sim.step(&e, 0.01);
        let after = sim.particles(&e).next().unwrap().position;
        after - before
    };
    assert!((moved_by(true) - Vec3::X * 3.0).length() < 1e-4);
    assert_eq!(moved_by(false), Vec3::ZERO);
}

#[test]
fn a_particle_leaves_with_its_share_of_the_parents_velocity() {
    let mut e = emitter(0.0, (100.0, 100.0));
    e.speed = (0.0, 0.0);
    e.manner.inheritance = 0.5;
    let mut sim = Simulation::new(1);
    // The game moves the parent on every other frame drawn.
    for frame in 0..10 {
        e.pose = Mat4::from_translation(Vec3::X * (frame / 2) as f32);
        sim.step(&e, 0.01);
    }
    sim.burst(&e, 1);
    let velocity = sim.particles(&e).next().unwrap().velocity;
    assert!((velocity - Vec3::X * 25.0).length() < 0.1, "{velocity}");
}
