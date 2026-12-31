use std::time::Duration;

use super::*;

const TARGET_HZ: f32 = 60.0;

fn budget() -> Duration {
    Duration::from_secs_f32(1.0 / TARGET_HZ)
}

/// A frame costing `share` of the budget: 1.0 is exactly on target, 1.5 is a
/// machine delivering 40 fps where 60 was asked for.
fn frame(share: f32) -> Duration {
    budget().mul_f32(share)
}

/// Feeds frames of a fixed cost until they have been on a 60 Hz screen for
/// `span`, and reports every level the manager moved to along the way.
fn feed(manager: &mut FrameRateManager, span: Duration, share: f32) -> Vec<u8> {
    let mut trail = Vec::new();
    let mut spent = Duration::ZERO;
    while spent < span {
        manager.record(frame(share));
        spent += frame(share).max(budget());
        if let Some(level) = manager.changed() {
            trail.push(level);
        }
    }

    trail
}

/// Feeds frames whose cost depends on the level they were drawn at, a machine
/// that gets faster as the level comes down, which is the point of the manager.
fn drive(manager: &mut FrameRateManager, span: Duration, cost: impl Fn(u8) -> f32) -> Vec<u8> {
    let mut trail = Vec::new();
    let mut spent = Duration::ZERO;
    while spent < span {
        let took = frame(cost(manager.level()));
        manager.record(took);
        spent += took.max(budget());
        if let Some(level) = manager.changed() {
            trail.push(level);
        }
    }

    trail
}

#[test]
fn a_machine_well_inside_its_budget_stays_at_the_top_level() {
    let mut manager = FrameRateManager::new(TARGET_HZ);
    assert_eq!(manager.level(), QualityLevel::MAX);

    let trail = feed(&mut manager, Duration::from_secs(30), 0.2);
    assert!(trail.is_empty(), "{trail:?}");
    assert_eq!(manager.level(), QualityLevel::MAX);
}

// A level kept from another session is a start, not a verdict: the machine may
// have been busy then, or have another GPU now.
#[test]
fn a_manager_starting_low_climbs_back_when_there_is_room() {
    let mut manager = FrameRateManager::starting(TARGET_HZ, 3);
    assert_eq!(manager.level(), 3);
    feed(&mut manager, Duration::from_secs(60), 0.2);
    assert_eq!(manager.level(), QualityLevel::MAX);
    assert_eq!(FrameRateManager::starting(TARGET_HZ, 0).level(), 1);
}

// The first frames are the estimate the start level rests on: nothing may move
// before there are enough of them to average.
#[test]
fn nothing_moves_before_the_warm_up_is_over() {
    let mut manager = FrameRateManager::new(TARGET_HZ);
    for _ in 0..WARMUP.frames {
        manager.record(frame(2.5));
        assert_eq!(manager.changed(), None);
    }
    assert_eq!(manager.level(), QualityLevel::MAX);

    let trail = feed(&mut manager, Duration::from_secs(1), 2.5);
    assert_eq!(trail.first(), Some(&17));
}

/// A GPU-bound machine: each level costs its share of the top one's
/// `top` frames, so every step down buys something.
fn bound(top: f32) -> impl Fn(u8) -> f32 {
    move |level| top * f32::from(level) / f32::from(QualityLevel::MAX)
}

/// Above 12 the frames are 20 % to 44 % over budget, rising with the level;
/// 12 and below leaves 15 % of the budget spare, not enough to climb back.
fn over_above_twelve(level: u8) -> f32 {
    if level > 12 {
        1.2 + 0.03 * f32::from(level - 13)
    } else {
        0.85
    }
}

#[test]
fn a_machine_over_budget_walks_down_one_level_at_a_time() {
    let mut manager = FrameRateManager::new(TARGET_HZ);
    let trail = drive(&mut manager, Duration::from_secs(4), bound(1.5));

    assert_eq!(trail.first(), Some(&20));
    for pair in trail.windows(2) {
        assert_eq!(pair[1] + 1, pair[0], "{trail:?}");
    }
}

// A weak GPU: down four levels at a time, in a few seconds rather than ten
// or more, and eight at a time where four are not going to do.
#[test]
fn a_machine_far_over_budget_falls_four_levels_at_a_time_or_eight() {
    let mut manager = FrameRateManager::new(TARGET_HZ);
    let trail = drive(&mut manager, Duration::from_secs(10), bound(4.0));
    assert_eq!(trail[..3], [17, 13, 9], "{trail:?}");

    let mut manager = FrameRateManager::new(TARGET_HZ);
    let trail = drive(&mut manager, Duration::from_secs(10), bound(6.0));
    assert_eq!(trail[..3], [13, 9, 5], "{trail:?}");
}

// A window never holds eight frames of a machine at 5 fps, which had it walk
// down one level at a time for half a minute.
#[test]
fn a_slideshow_is_over_within_four_seconds() {
    let mut manager = FrameRateManager::new(TARGET_HZ);
    let trail = drive(&mut manager, Duration::from_secs(4), |level| match level {
        1 => 0.9,
        2 => 3.0,
        level => 8.0 + f32::from(level) / 5.0,
    });
    assert_eq!(trail, [2, 1]);
}

// At two seconds a frame there is never a second one in the window: it went
// down one level every four frames, for minutes.
#[test]
fn a_picture_every_two_seconds_is_enough_to_leap() {
    let mut manager = FrameRateManager::new(60.0);
    for _ in 0..4 {
        manager.record(Duration::from_secs(2));
    }
    assert_eq!(manager.level(), LOW_END + 1);
}

// The CPU keeps two thirds of the frame at any level: the third the GPU gives
// back is still ten frames a second becoming fifteen.
#[test]
fn a_third_off_a_very_slow_frame_is_worth_the_detail() {
    let mut manager = FrameRateManager::new(TARGET_HZ);
    drive(&mut manager, Duration::from_secs(20), |level| match level {
        14.. => 6.0,
        9..=13 => 5.2,
        5..=8 => 4.6,
        _ => 4.0,
    });
    assert_eq!(manager.level(), 1);
}

// Nothing ever asks the renderer for a level it has no profile for.
#[test]
fn a_machine_that_never_catches_up_stops_at_the_bottom_level() {
    let mut manager = FrameRateManager::new(TARGET_HZ);
    let trail = drive(&mut manager, Duration::from_secs(60), |level| {
        1.2 + bound(3.0)(level)
    });

    assert_eq!(trail.last(), Some(&QualityLevel::MIN));
    assert_eq!(manager.level(), QualityLevel::MIN);
    assert!(trail.iter().all(|level| *level >= QualityLevel::MIN));
}

#[test]
fn a_machine_settles_at_the_level_it_can_hold_and_stays_there() {
    let cost = over_above_twelve;

    let mut manager = FrameRateManager::new(TARGET_HZ);
    let walked = drive(&mut manager, Duration::from_secs(20), cost);
    assert_eq!(walked, (12..=20).rev().collect::<Vec<u8>>());

    let settled = drive(&mut manager, Duration::from_secs(120), cost);
    assert!(settled.is_empty(), "{settled:?}");
    assert_eq!(manager.level(), 12);
}

// A machine whose frames alternate between comfortable and late averages out on
// budget, and a level that flickers reads as a bug rather than as a compromise.
#[test]
fn an_alternating_machine_does_not_flap() {
    let mut manager = FrameRateManager::new(TARGET_HZ);
    let mut late = false;
    for _ in 0..4_000 {
        late = !late;
        manager.record(frame(if late { 1.4 } else { 0.5 }));
        assert_eq!(manager.changed(), None);
    }

    assert_eq!(manager.level(), QualityLevel::MAX);
}

#[test]
fn a_machine_far_under_budget_climbs_four_levels_at_a_time() {
    let mut manager = FrameRateManager::new(TARGET_HZ);
    drive(&mut manager, Duration::from_secs(20), over_above_twelve);
    assert_eq!(manager.level(), 12);

    let climbed = feed(&mut manager, Duration::from_secs(60), 0.1);
    assert_eq!(climbed, vec![16, 20, QualityLevel::MAX]);
}

// A climb that starts the moment the frames come good would undo the step that
// made them good, which is how a level ends up oscillating for ever.
#[test]
fn a_step_down_holds_a_climb_back_for_five_seconds() {
    let mut manager = FrameRateManager::new(TARGET_HZ);
    assert_eq!(
        feed(&mut manager, Duration::from_secs(3), 1.5).first(),
        Some(&20)
    );
    let dropped = manager.level();

    let held = feed(&mut manager, Duration::from_millis(4_500), 0.1);
    assert!(held.is_empty(), "{held:?}");
    assert_eq!(manager.level(), dropped);

    let released = feed(&mut manager, Duration::from_millis(1_500), 0.1);
    assert!(!released.is_empty(), "the hysteresis never expired");
}

// Loading had it at the bottom, then the scene was light: what it takes to be
// back is time on the screen, not the few milliseconds each frame worked.
#[test]
fn a_light_scene_is_back_up_in_seconds_however_little_its_frames_cost() {
    let mut manager = FrameRateManager::starting(TARGET_HZ, 12);
    drive(&mut manager, Duration::from_secs(6), |level| {
        if level > 2 {
            9.0
        } else {
            0.8
        }
    });
    assert!(manager.level() <= 2, "{}", manager.level());

    feed(&mut manager, Duration::from_secs(15), 0.1);
    assert!(manager.level() >= 6, "{}", manager.level());
}

// A single frame reported as taking longer than the whole window is a stall, not
// a sample to be averaged away by the frames around it.
#[test]
fn one_enormous_frame_is_answered_rather_than_smoothed_out() {
    let mut manager = FrameRateManager::new(TARGET_HZ);
    feed(&mut manager, Duration::from_secs(1), 0.2);

    manager.record(Duration::from_secs(2));
    assert_eq!(manager.changed(), Some(20));
}

#[test]
fn the_level_is_only_ever_handed_over_once() {
    let mut manager = FrameRateManager::new(TARGET_HZ);
    let trail = feed(&mut manager, Duration::from_secs(2), 2.0);

    assert_eq!(trail.first(), Some(&20));
    assert_eq!(manager.level(), *trail.last().expect("a step down"));
    // Already collected by `feed`: a decision handed over twice is a second
    // switch for nothing.
    assert_eq!(manager.changed(), None);
}

// A caller with no display to ask reports whatever it has; a budget of zero or
// of infinity would divide the arithmetic by one or the other.
#[test]
fn an_impossible_target_still_yields_a_usable_budget() {
    for target in [0.0, -60.0, f32::INFINITY, f32::NAN] {
        let mut manager = FrameRateManager::new(target);
        feed(&mut manager, Duration::from_secs(5), 1.0);
        let level = manager.level();
        assert!(
            (QualityLevel::MIN..=QualityLevel::MAX).contains(&level),
            "{target} gave level {level}"
        );
    }
}

// The level above the low-end one shades over twice the pixels: frames with
// room for one level's worth of detail are not room for that.
#[test]
fn the_low_end_level_is_left_only_with_room_for_the_pixels_above() {
    let cost = |level: u8| {
        if level > 1 {
            1.6 + 0.1 * f32::from(level)
        } else {
            0.6
        }
    };
    let mut manager = FrameRateManager::new(TARGET_HZ);
    drive(&mut manager, Duration::from_secs(10), cost);
    assert_eq!(manager.level(), 1);

    let trail = drive(&mut manager, Duration::from_secs(30), cost);
    assert!(trail.is_empty(), "{trail:?}");

    let trail = feed(&mut manager, Duration::from_secs(10), 0.1);
    assert_eq!(trail.first(), Some(&5), "{trail:?}");
}

// Level 4 runs the full shaders: a GPU holding level 3 with a little to spare
// stays there instead of trying it every few seconds, and one with plenty
// goes on up.
#[test]
fn the_full_shaders_wait_for_the_room_they_take() {
    let mut manager = FrameRateManager::starting(TARGET_HZ, 3);
    assert!(feed(&mut manager, Duration::from_secs(30), 0.5).is_empty());

    let trail = feed(&mut manager, Duration::from_secs(10), 0.42);
    assert_eq!(trail.first(), Some(&4), "{trail:?}");
}

// Frames slow for a reason no level touches, the game's scripts or asset
// landings, cost the same at every level: stepping the picture down for them
// is detail lost for nothing, so the level goes back up and stays there.
#[test]
fn frames_the_level_does_not_speed_up_never_keep_the_picture_down() {
    let mut manager = FrameRateManager::new(TARGET_HZ);
    let trail = feed(&mut manager, Duration::from_secs(20), 1.5);

    assert_eq!(trail.last(), Some(&QualityLevel::MAX), "{trail:?}");
    assert!(trail.iter().all(|level| *level >= 13), "{trail:?}");

    let held = feed(&mut manager, Duration::from_secs(10), 1.5);
    assert!(held.is_empty(), "{held:?}");
    assert_eq!(manager.level(), QualityLevel::MAX);
}

// The same for frames far over budget: no leap to the bottom level.
#[test]
fn a_stall_the_level_does_not_touch_does_not_leap_to_the_bottom() {
    let mut manager = FrameRateManager::new(TARGET_HZ);
    let trail = feed(&mut manager, Duration::from_secs(10), 4.0);

    assert_eq!(manager.level(), QualityLevel::MAX, "{trail:?}");
    assert!(!trail.contains(&QualityLevel::MIN), "{trail:?}");
}

// Walking out of a building in the middle of a descent: the levels below look
// useless for as long as the street is drawn, unless its cost is seen to be
// another one.
#[test]
fn a_floor_found_in_one_scene_is_none_in_a_heavier_one() {
    let mut manager = FrameRateManager::starting(TARGET_HZ, 6);
    // Slow for its own reasons: lowering buys nothing.
    drive(&mut manager, Duration::from_secs(8), |_| 1.6);
    assert_eq!(manager.level(), 6);

    drive(&mut manager, Duration::from_secs(6), |level| {
        if level > 2 {
            4.0
        } else {
            0.8
        }
    });
    assert!(manager.level() <= 2, "{}", manager.level());
}

// A map streaming in gets heavier while the level comes down: the steps look
// as if they bought nothing, but the bottom is still far cheaper.
#[test]
fn a_scene_growing_heavier_does_not_stop_a_descent_half_way() {
    let mut manager = FrameRateManager::starting(TARGET_HZ, 7);
    let frames = std::cell::Cell::new(0);
    drive(&mut manager, Duration::from_secs(6), |level| {
        frames.set(frames.get() + 1);
        let grown = 1.0 + (frames.get() as f32 / 60.0).min(1.5);
        grown * if level > 2 { 2.2 } else { 0.35 }
    });
    assert!(manager.level() <= 2, "{}", manager.level());
}

// A floor only lasts a while: a scene that turns GPU-bound later still gets
// its level lowered.
#[test]
fn a_floor_gives_way_once_its_hold_is_over() {
    let mut manager = FrameRateManager::new(TARGET_HZ);
    feed(&mut manager, Duration::from_secs(10), 1.5);
    assert_eq!(manager.level(), QualityLevel::MAX);

    let trail = drive(
        &mut manager,
        FLOOR_HOLD + Duration::from_secs(10),
        bound(1.5),
    );
    assert!(manager.level() < 15, "{trail:?}");
}
