use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

const SPAN: Duration = Duration::from_millis(16);

fn at(x: f32) -> CFrameData {
    CFrameData {
        position: Vector3Data { x, y: 0., z: 0. },
        rotation: [1., 0., 0., 0., 1., 0., 0., 0., 1.],
    }
}

/// A mirror with one part at the origin, a feed onto it and how often the
/// feed woke the render thread.
fn fed() -> (WeakDom, Ref, Arc<PlayFeed>, Motion, Arc<AtomicUsize>) {
    let mut mirror = WeakDom::new();
    let workspace = mirror.new_instance("Workspace", "Workspace", None);
    let part = mirror.new_instance("Part", "Part", Some(workspace));
    let _ = mirror.set_property(part, "CFrame", Variant::CFrame(at(0.)));
    mirror.take_changes();
    let woken = Arc::new(AtomicUsize::new(0));
    let count = woken.clone();
    let feed = PlayFeed::new(move || {
        count.fetch_add(1, Ordering::Relaxed);
    });
    let motion = Motion::new(feed.clone());
    (mirror, part, feed, motion, woken)
}

fn step(due: Instant, moved: Vec<(Ref, CFrameData)>) -> Pose {
    Pose {
        due,
        span: SPAN,
        late: Duration::ZERO,
        camera: None,
        moved,
        reset: false,
    }
}

fn x_of(mirror: &WeakDom, part: Ref) -> f32 {
    cframe_of(mirror, part)
        .expect("the part is there")
        .position
        .x
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

#[test]
fn alpha_runs_from_one_step_to_the_next() {
    let start = Instant::now();
    let end = start + SPAN;
    assert_eq!(alpha(start, start, end), 0.);
    assert!(near(alpha(start + SPAN / 4, start, end), 0.25));
    assert_eq!(alpha(end + SPAN, start, end), 1.);
    // Before the step began, and a step with no length.
    assert_eq!(alpha(start, start + SPAN, end + SPAN), 0.);
    assert_eq!(alpha(start, start, start), 1.);
}

#[test]
fn a_part_is_drawn_between_the_two_snapshots() {
    let quarter = blend(&at(0.), &at(10.), 0.25);
    assert!(near(quarter.position.x, 2.5));
    assert_eq!(blend(&at(0.), &at(10.), 0.), at(0.));
    assert_eq!(blend(&at(0.), &at(10.), 1.), at(10.));
    // A quarter turn about Y, half way, is an eighth of a turn.
    let turned = CFrameData {
        rotation: [0., 0., 1., 0., 1., 0., -1., 0., 0.],
        ..at(0.)
    };
    let half = blend(&at(0.), &turned, 0.5);
    let s = std::f32::consts::FRAC_1_SQRT_2;
    for (got, want) in half.rotation.iter().zip([s, 0., s, 0., 1., 0., -s, 0., s]) {
        assert!(near(*got, want), "{:?}", half.rotation);
    }
}

#[test]
fn a_teleport_snaps_instead_of_sliding() {
    assert_eq!(start_of(at(0.), &at(1.)), at(0.));
    assert_eq!(start_of(at(0.), &at(SNAP_STUDS + 1.)), at(SNAP_STUDS + 1.));
}

#[test]
fn the_picture_trails_a_step_and_moves_between_steps() {
    let (mut mirror, part, feed, mut motion, _) = fed();
    let base = Instant::now() + Duration::from_secs(1);
    feed.publish(step(base, vec![(part, at(10.))]));
    // Half a step before the picture reaches the first step: half way there.
    let moved = motion.advance(base + SPAN / 2, &mut mirror);
    assert_eq!((moved.steps, moved.posed.len()), (1, 1));
    assert!(near(x_of(&mirror, part), 5.));
    assert!(motion.moving());

    feed.publish(step(base + SPAN, vec![(part, at(20.))]));
    // The second step has landed, but the first is not played out yet.
    motion.advance(base + SPAN * 3 / 4, &mut mirror);
    assert!(near(x_of(&mirror, part), 7.5));
    motion.advance(base + SPAN * 3 / 2, &mut mirror);
    assert!(near(x_of(&mirror, part), 15.));
    motion.advance(base + SPAN * 2, &mut mirror);
    assert_eq!(x_of(&mirror, part), 20.);
    assert!(!motion.moving());
    // Nothing new: nothing to patch.
    assert!(motion
        .advance(base + SPAN * 3, &mut mirror)
        .posed
        .is_empty());

    // A respawn across the map shows there at once.
    feed.publish(step(base + SPAN * 4, vec![(part, at(500.))]));
    motion.advance(base + SPAN * 4 + SPAN / 2, &mut mirror);
    assert_eq!(x_of(&mirror, part), 500.);
}

#[test]
fn a_step_published_late_slows_the_picture_and_never_runs_it_back() {
    let (mut mirror, part, feed, mut motion, _) = fed();
    let base = Instant::now() + Duration::from_secs(1);
    feed.publish(step(base, vec![(part, at(10.))]));
    feed.publish(step(base + SPAN, vec![(part, at(20.))]));
    let start = base + SPAN * 5 / 4;
    motion.advance(start, &mut mirror);
    let mut last = x_of(&mirror, part);
    assert!(near(last, 12.5));
    // The session took half a step longer over this one.
    feed.publish(Pose {
        late: SPAN / 2,
        ..step(base + SPAN * 2, vec![(part, at(30.))])
    });
    for eighth in 1..=40 {
        motion.advance(start + SPAN * eighth / 8, &mut mirror);
        let x = x_of(&mirror, part);
        assert!(x >= last, "{x} after {last}");
        last = x;
    }
    assert_eq!(last, 30.);
}

#[test]
fn the_camera_is_drawn_between_steps_too() {
    let (mut mirror, _, feed, mut motion, woken) = fed();
    let base = Instant::now() + Duration::from_secs(1);
    let camera = |x: f32, due: Instant| Pose {
        camera: Some((at(x), 70.)),
        ..step(due, Vec::new())
    };
    feed.publish(camera(0., base));
    let first = motion.advance(base + SPAN, &mut mirror).camera;
    assert_eq!(first.map(|(eye, _, fov)| (eye, fov)), Some(([0.; 3], 70.)));
    feed.publish(camera(4., base + SPAN));
    let (eye, target, _) = motion
        .advance(base + SPAN * 3 / 2, &mut mirror)
        .camera
        .expect("the camera moved");
    assert!(near(eye[0], 2.));
    // It looks down -Z, as a CFrame does.
    assert!(near(target[2], -1.));
    // A step with the same camera and nothing moved wakes nobody.
    feed.publish(camera(4., base + SPAN * 2));
    assert_eq!(woken.load(Ordering::Relaxed), 2);
    // The view leaves the player for the server: the camera is let go.
    feed.publish(Pose {
        reset: true,
        ..step(base + SPAN * 3, Vec::new())
    });
    let left = motion.advance(base + SPAN * 5, &mut mirror);
    assert!(left.camera_ended && left.camera.is_none());
}

#[test]
fn the_ui_threads_batches_neither_move_a_fed_part_nor_are_lost() {
    let (mut mirror, part, feed, mut motion, _) = fed();
    let base = Instant::now() + Duration::from_secs(1);
    feed.publish(step(base, vec![(part, at(10.))]));
    motion.advance(base + SPAN, &mut mirror);
    assert_eq!(x_of(&mirror, part), 10.);

    // A batch from the UI thread, a few steps behind, brings the part as
    // it was at an older step.
    let _ = mirror.set_property(part, "CFrame", Variant::CFrame(at(3.)));
    let mut changes = mirror.take_changes();
    motion.reassert(&mut mirror, &[part], &mut changes);
    assert_eq!(x_of(&mirror, part), 10.);
    assert!(changes.is_empty(), "the scene already has it there");

    // The run stops: the mirror is back on what the UI thread has.
    let mut back = Vec::new();
    motion.release(&mut mirror, &mut back);
    assert_eq!(x_of(&mirror, part), 3.);
    assert_eq!(back.len(), 1);
}

#[test]
fn a_reader_that_is_away_is_not_left_a_pile_of_steps() {
    let (mut mirror, part, feed, mut motion, _) = fed();
    let base = Instant::now() + Duration::from_secs(1);
    for n in 0..1000u32 {
        feed.publish(step(base + SPAN * n, vec![(part, at(n as f32 * 0.1))]));
    }
    let moved = motion.advance(base + SPAN * 1001, &mut mirror);
    assert_eq!(moved.steps as usize, MOST_QUEUED);
    assert!(near(x_of(&mirror, part), 99.9));
}

#[test]
fn a_session_slower_than_its_span_still_moves_the_picture_every_frame() {
    let (mut mirror, part, feed, mut motion, _) = fed();
    let base = Instant::now() + Duration::from_secs(1);
    // A step every three spans, each published two spans after it was due.
    let gap = SPAN * 3;
    let mut published = 0u32;
    let mut last = x_of(&mirror, part);
    let mut stood = 0;
    for frame in 0..(60 * 12) {
        let now = base + SPAN * frame / 4;
        while base + gap * published + SPAN * 2 <= now {
            feed.publish(Pose {
                late: SPAN * 2,
                ..step(
                    base + gap * published,
                    vec![(part, at(published as f32 * 3.))],
                )
            });
            published += 1;
        }
        motion.advance(now, &mut mirror);
        let x = x_of(&mirror, part);
        assert!(x >= last, "{x} after {last}");
        // Past the first second the picture has settled a step behind.
        if now > base + Duration::from_secs(1) && x == last {
            stood += 1;
        }
        last = x;
    }
    assert_eq!(stood, 0, "frames that showed nothing new");
}

#[test]
fn many_parts_the_scene_reads_back_are_shown_a_step_at_a_time() {
    let (mut mirror, _, feed, mut motion, _) = fed();
    let workspace = mirror.root_refs()[0];
    let parts: Vec<Ref> = (0..=MOST_SLOW_BLENDED)
        .map(|_| mirror.new_instance("MeshPart", "MeshPart", Some(workspace)))
        .collect();
    for &part in &parts {
        let _ = mirror.set_property(part, "CFrame", Variant::CFrame(at(0.)));
    }
    let base = Instant::now() + Duration::from_secs(1);
    let moved = |x: f32| parts.iter().map(|&part| (part, at(x))).collect();
    feed.publish(step(base, moved(1.)));
    motion.advance(base + SPAN, &mut mirror);
    motion.slowed(&parts);
    feed.publish(step(base + SPAN, moved(2.)));
    motion.advance(base + SPAN * 3 / 2, &mut mirror);
    assert_eq!(x_of(&mirror, parts[0]), 2.);
}
