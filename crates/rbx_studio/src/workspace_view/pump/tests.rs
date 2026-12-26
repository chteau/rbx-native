use std::time::Duration;

use std::time::Instant;

use super::{coalesce, deadline, due_pose, phase, step, Command};

const INTERVAL: Duration = Duration::from_millis(13);

#[test]
fn a_frame_advances_the_camera_by_its_own_length() {
    assert_eq!(step(Duration::from_millis(13), INTERVAL), INTERVAL);
    assert_eq!(
        step(Duration::from_millis(7), INTERVAL),
        Duration::from_millis(7)
    );
}

// Waking from a minute of idling must not move the camera by a minute of
// flight, which at 50 studs a second lands it outside the map.
#[test]
fn a_long_gap_is_capped_rather_than_flown_through() {
    assert_eq!(step(Duration::from_secs(60), INTERVAL), INTERVAL * 3);
    assert_eq!(step(Duration::from_millis(40), INTERVAL), INTERVAL * 3);
}

#[test]
fn each_frame_is_due_one_budget_after_the_last() {
    let first = Instant::now();
    let second = deadline(first, INTERVAL, first);
    assert_eq!(second, first + INTERVAL);
    // Two milliseconds late: the next frame is still due on the original
    // beat, which is what makes the overshoot up.
    assert_eq!(
        deadline(second, INTERVAL, second + Duration::from_millis(2)),
        second + INTERVAL
    );
}

// Catching up on a whole second of missed frames would run the loop flat out
// with no sleep at all until it had.
#[test]
fn a_frame_that_ran_long_gives_up_on_the_beat_it_missed() {
    let started = Instant::now();
    let late = started + Duration::from_secs(1);
    assert_eq!(deadline(started, INTERVAL, late), late);
}

// Handed over late in the UI thread's beat, the next picture is drawn a
// little earlier, and the beat settles where pictures land just after a
// paint, one between every two paints.
#[test]
fn the_beat_settles_just_after_the_ui_threads_paints() {
    let due = Instant::now() + Duration::from_secs(1);
    assert_eq!(phase(due, INTERVAL, due, None), due);
    let painted = due - INTERVAL * 2;
    let mut handed = painted + INTERVAL * 2 / 3;
    for _ in 0..60 {
        let next = phase(due, INTERVAL, handed, Some(painted));
        handed = match next >= due {
            true => handed + (next - due),
            false => handed - (due - next),
        };
    }
    let at = handed.duration_since(painted).as_secs_f64() % INTERVAL.as_secs_f64();
    assert!((at / INTERVAL.as_secs_f64() - 0.1).abs() < 0.01, "{at}");
    // A paint long ago says nothing about the beat now.
    assert_eq!(phase(due, INTERVAL, due, Some(due - INTERVAL * 20)), due);
}

// Still orbiting: `Headless::pose` reports `None`, so there is nothing to sync.
#[test]
fn no_pose_yet_reports_nothing() {
    assert_eq!(due_pose(None::<u8>, None, true), None);
}

// The throttle gate: due, but the camera has not actually moved since the
// last report, so re-sending it would only spam the DOM write with a no-op.
#[test]
fn an_unchanged_pose_is_not_resent_even_when_due() {
    assert_eq!(due_pose(Some(1), Some(1), true), None);
}

// A moved pose still waits for `POSE_SYNC_INTERVAL`: this is what keeps the
// DOM write to a few times a second instead of once a rendered frame.
#[test]
fn a_moved_pose_is_held_back_until_the_interval_is_due() {
    assert_eq!(due_pose(Some(2), Some(1), false), None);
}

#[test]
fn a_moved_pose_reports_once_due() {
    assert_eq!(due_pose(Some(2), Some(1), true), Some(2));
}

// The very first pose, before anything has ever been sent, is due immediately
// see `run`'s `pose_due` initialization: a place opened at its own saved
// `Camera` still reports that pose once, with zero input.
#[test]
fn the_first_pose_is_reported_with_nothing_sent_before_it() {
    assert_eq!(due_pose(Some(1), None, true), Some(1));
}

fn batch(referent: u32) -> Command {
    Command::Changes(
        Vec::new(),
        vec![rbx_dom::Change::Property {
            referent: rbx_dom::Ref::new(referent),
            name: String::from("CFrame"),
        }],
    )
}

// The bug this exists for: a drag over a large place queued one change batch
// per mouse-move event, each paying the full per-batch cost, and the render
// thread fell behind the mouse for the length of the gesture.
#[test]
fn consecutive_change_batches_fold_into_one_in_order() {
    let folded = coalesce(vec![batch(1), batch(2), batch(3)]);

    assert_eq!(folded.len(), 1);
    let Command::Changes(_, changes) = &folded[0] else {
        panic!("expected one change batch");
    };
    let referents: Vec<u32> = changes
        .iter()
        .map(|change| match change {
            rbx_dom::Change::Property { referent, .. } => referent.value(),
            other => panic!("unexpected {other:?}"),
        })
        .collect();
    assert_eq!(referents, [1, 2, 3]);
}

#[test]
fn another_command_between_two_batches_keeps_them_apart_and_in_place() {
    let folded = coalesce(vec![batch(1), Command::Visible(false), batch(2), batch(3)]);

    assert_eq!(folded.len(), 3);
    assert!(matches!(&folded[0], Command::Changes(_, changes) if changes.len() == 1));
    assert!(matches!(folded[1], Command::Visible(false)));
    assert!(matches!(&folded[2], Command::Changes(_, changes) if changes.len() == 2));
}

// A running game wakes the thread once a step: a hundred steps behind, the
// batches between the wakes were patched, and its screens planned, one by one.
#[test]
fn wakes_between_batches_do_not_keep_them_apart() {
    let folded = coalesce(vec![Command::Wake, batch(1), Command::Wake, batch(2)]);

    assert_eq!(folded.len(), 1);
    assert!(matches!(&folded[0], Command::Changes(_, changes) if changes.len() == 2));
}

fn lines(layer: usize, count: usize) -> Command {
    let segment = rbx_viewer::Segment {
        from: glam::Vec3::ZERO,
        to: glam::Vec3::X,
        color: [1.0; 4],
        on_top: false,
        width: 1.0,
    };
    Command::Lines(layer, vec![segment; count])
}

// A drag's guides send a list between every two change batches; the
// batches must still fold, and each layer keep only its latest list.
#[test]
fn line_lists_between_batches_fold_away_to_the_last_one() {
    let folded = coalesce(vec![batch(1), lines(1, 1), batch(2), lines(1, 2)]);

    assert_eq!(folded.len(), 2);
    assert!(matches!(&folded[0], Command::Changes(_, changes) if changes.len() == 2));
    assert!(matches!(&folded[1], Command::Lines(1, segments) if segments.len() == 2));
}

#[test]
fn each_line_layer_keeps_its_own_latest_list() {
    let folded = coalesce(vec![lines(0, 5), batch(1), lines(1, 1), lines(1, 3)]);

    assert_eq!(folded.len(), 3);
    assert!(matches!(&folded[0], Command::Lines(0, segments) if segments.len() == 5));
    assert!(matches!(&folded[1], Command::Changes(..)));
    assert!(matches!(&folded[2], Command::Lines(1, segments) if segments.len() == 3));
}

#[test]
fn nothing_queued_folds_to_nothing() {
    assert!(coalesce(Vec::new()).is_empty());
}

/// A pump on wgpu's no-op device, for an empty place.
fn undrawn_pump() -> super::Pump {
    let path = std::env::temp_dir().join(format!(
        "rbxstudio-pump-{}-{:?}.rbxlx",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::write(
        &path,
        "<roblox version=\"4\"><Item class=\"Workspace\" referent=\"RBX0\">\
         <Properties><string name=\"Name\">Workspace</string></Properties></Item></roblox>",
    )
    .unwrap();
    let viewer = rbx_viewer::Headless::load_undrawn(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    let mut dom = rbx_dom::WeakDom::new();
    let data_model = dom.new_instance("DataModel", "DataModel", None);
    dom.new_instance("Workspace", "Workspace", Some(data_model));
    super::Pump::spawn(viewer, dom, INTERVAL, rbx_viewer::QualityLevel::default())
}

/// A panic mid-frame used to end the render thread, after which every
/// capture answered "the viewport is closed" until the editor restarted.
#[test]
fn a_frame_that_panics_rebuilds_the_scene_and_captures_still_answer() {
    let pump = undrawn_pump();
    pump.resize((8, 8));
    pump.commands.send(Command::Panic).unwrap();
    // One queued in the same batch as the panic goes with it.
    let _ = pump.capture(None).recv_timeout(Duration::from_secs(120));
    let answer = pump.capture(None).recv_timeout(Duration::from_secs(120));

    let closed = t!("misc12-capture-closed").to_string();
    assert!(
        answer
            .as_ref()
            .is_ok_and(|captured| captured.as_ref().err() != Some(&closed)),
        "{answer:?}"
    );
    assert!(pump.alive());
}

/// What `WorkspaceView::reopen` goes by.
#[test]
fn a_stopped_thread_is_no_longer_alive() {
    let pump = undrawn_pump();
    assert!(pump.alive());
    pump.commands.send(Command::Stop).unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    while pump.alive() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!pump.alive());
}
