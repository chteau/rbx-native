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

/// Runs `simulation` at 60 a second for `seconds`, in view or out of it.
fn run(simulation: &mut Simulation, emitter: &Emitter, seconds: f32, seen: bool) {
    for _ in 0..(seconds * 60.0).round() as u32 {
        simulation.pass(emitter, 1.0 / 60.0, seen);
    }
}

fn heights(simulation: &Simulation, emitter: &Emitter) -> Vec<f32> {
    let mut all: Vec<f32> = (simulation.particles(emitter))
        .map(|particle| particle.position.y)
        .collect();
    all.sort_by(f32::total_cmp);
    all
}

#[test]
fn an_emitter_out_of_view_costs_nothing_and_comes_back_as_if_it_had_run() {
    let emitter = emitter(20.0, (2.0, 2.0));
    let mut watched = Simulation::new(1);
    let mut unseen = Simulation::new(1);
    for simulation in [&mut watched, &mut unseen] {
        run(simulation, &emitter, 3.0, true);
    }
    for away in [0.5, 30.0] {
        run(&mut watched, &emitter, away, true);
        let before = heights(&unseen, &emitter);
        run(&mut unseen, &emitter, away, false);
        assert!(unseen.is_behind());
        assert_eq!(heights(&unseen, &emitter), before, "nothing was stepped");

        unseen.catch_up(&emitter);
        assert!(!unseen.is_behind());
        let (there, here) = (heights(&watched, &emitter), heights(&unseen, &emitter));
        assert!(there.len().abs_diff(here.len()) <= 2, "as many in the air");
        let far = |all: &[f32]| all.last().copied().unwrap_or_default();
        assert!((far(&there) - far(&here)).abs() < 0.6, "and as far out");
        let mean = |all: &[f32]| all.iter().sum::<f32>() / all.len() as f32;
        assert!((mean(&there) - mean(&here)).abs() < 0.6);
    }
}

#[test]
fn a_burst_nobody_saw_is_over_when_its_time_is_up() {
    let emitter = emitter(0.0, (1.0, 1.0));
    let mut simulation = Simulation::new(1);
    run(&mut simulation, &emitter, 1.5, true);
    simulation.burst(&emitter, 5);
    run(&mut simulation, &emitter, 0.5, false);
    simulation.catch_up(&emitter);
    assert_eq!(simulation.len(), 5);
    run(&mut simulation, &emitter, 1.0, false);
    simulation.catch_up(&emitter);
    assert_eq!(simulation.len(), 0);
}

#[test]
fn an_emitter_on_the_move_leaves_its_trail_out_of_view_too() {
    let mut emitter = emitter(20.0, (1.0, 1.0));
    let mut simulation = Simulation::new(1);
    run(&mut simulation, &emitter, 2.0, true);
    for _ in 0..30 {
        let on = Mat4::from_translation(Vec3::X);
        emitter.pose = on * emitter.pose;
        emitter.volume = on * emitter.volume;
        simulation.pass(&emitter, 1.0 / 60.0, false);
        assert!(!simulation.is_behind());
    }
    // Stopped, it goes on for as long as some of the trail is in the air.
    simulation.pass(&emitter, 1.0 / 60.0, false);
    assert!(!simulation.is_behind());
    run(&mut simulation, &emitter, 1.1, false);
    assert!(simulation.is_behind());
}

#[test]
fn the_time_missed_is_spent_as_the_emitter_was() {
    let busy = emitter(20.0, (2.0, 2.0));
    let mut simulation = Simulation::new(1);
    run(&mut simulation, &busy, 3.0, true);
    run(&mut simulation, &busy, 10.0, false);
    simulation.changed(&busy);
    assert!(!simulation.is_behind());
    assert!(simulation.len().abs_diff(40) <= 2);
    // What it is now has to hold for a particle's life before it rests.
    simulation.pass(&busy, 1.0 / 60.0, false);
    assert!(!simulation.is_behind());
}

#[test]
fn no_particle_leaves_the_reach_of_its_emitter() {
    let mut emitter = Emitter {
        spread_degrees: (180.0, 180.0),
        acceleration: Vec3::new(0.0, 9.0, 3.0),
        size: enveloped(2.0, 1.0),
        volume: Mat4::from_scale_rotation_translation(
            Vec3::new(8.0, 2.0, 4.0),
            Quat::from_rotation_y(0.7),
            Vec3::new(50.0, 0.0, 0.0),
        ),
        ..emitter(60.0, (0.5, 3.0))
    };
    emitter.manner.wind = Vec3::new(4.0, 0.0, 0.0);
    emitter.drag = 0.5;
    let (center, radius) = emitter.reach();
    assert!(radius.is_finite());
    let mut simulation = Simulation::new(3);
    for _ in 0..40 {
        simulation.step(&emitter, 0.25);
        for particle in simulation.particles(&emitter) {
            let out = particle.position.distance(center) + particle.extent.length() * 0.5;
            assert!(out <= radius, "{out} studs out of {radius}");
        }
    }
    emitter.drag = -1.0;
    assert_eq!(emitter.reach().1, f32::INFINITY);
}
