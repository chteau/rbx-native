use futures::executor::block_on;
use futures::StreamExt as _;

use super::super::worker::{Slot, Worker};
use super::*;

const STEP: Duration = Duration::from_nanos(16_666_667);

fn close(a: Duration, b: Duration) -> bool {
    a.abs_diff(b) < Duration::from_micros(5)
}

/// Wakes the clock at uneven intervals from `now` on, as a thread between
/// jobs is, for a session on `frame`: where both ended up, and when each
/// step asked for was due.
fn run(
    clock: &mut Clock,
    (mut now, mut frame): (Instant, u64),
    wakes_ms: &[u64],
    rounds: usize,
) -> ((Instant, u64), Vec<Instant>) {
    let mut dues = Vec::new();
    for wake in wakes_ms.iter().cycle().take(rounds) {
        now += Duration::from_millis(*wake);
        // Like the thread: every step due is made before it sleeps again.
        while let Some(due) = clock.due(now, frame) {
            assert_eq!((due.target, due.most, due.restart), (frame + 1, 1, false));
            assert_eq!(due.span, STEP);
            dues.push(due.at);
            frame += 1;
        }
        assert!(clock.wait(now, frame).is_some_and(|wait| wait <= STEP));
    }
    ((now, frame), dues)
}

#[test]
fn steps_come_a_sixtieth_of_a_second_apart_however_the_thread_wakes() {
    let start = Instant::now();
    let mut clock = Clock::new(0, start);
    // 28 ms a round of five wakes: 1.68 s in all.
    let (at, dues) = run(&mut clock, (start, 0), &[3, 7, 1, 12, 5], 300);
    assert_eq!(at.1, 100, "frames in 1.68 s");
    for pair in dues.windows(2) {
        assert!(close(pair[1] - pair[0], STEP), "{:?}", pair[1] - pair[0]);
    }
    // A thread kept 40 ms owes two steps: both come, each due when it
    // would have been.
    let ((_, frames), late) = run(&mut clock, at, &[40], 5);
    assert_eq!(frames, 112, "frames in 1.88 s");
    assert!(close(late[0] - dues[dues.len() - 1], STEP));
    for pair in late.windows(2) {
        assert!(close(pair[1] - pair[0], STEP));
    }
}

#[test]
fn a_session_far_behind_forgets_the_debt() {
    let start = Instant::now();
    let mut clock = Clock::new(0, start);
    let ((_, frames), _) = run(&mut clock, (start, 0), &[1000], 1);
    assert_eq!(frames, MAX_FRAMES_PER_TICK);
}

#[test]
fn a_replay_at_double_speed_steps_twice_as_often() {
    let start = Instant::now();
    let mut clock = Clock::new(0, start);
    clock.speed = 2.0;
    let due = clock
        .due(start + Duration::from_millis(10), 0)
        .expect("a step is due after half a step's time");
    assert_eq!(due.span, STEP / 2);
}

#[test]
fn paused_only_a_step_once_or_a_scrub_moves_the_session() {
    let start = Instant::now();
    let later = start + Duration::from_secs(1);
    let mut clock = Clock::new(10, start);
    clock.paused = true;
    assert_eq!(clock.due(later, 10), None);
    assert_eq!(clock.wait(later, 10), None);

    clock.once = true;
    assert_eq!(clock.wait(later, 10), Some(Duration::ZERO));
    let due = clock.due(later, 10).expect("one frame");
    assert_eq!((due.target, due.most), (11, 1));
    clock.stepped(&Frame::default(), 11);
    assert_eq!(clock.due(later, 11), None);

    // A scrub forward goes there in long strides, and says when it is there.
    clock.seek(1, 300);
    let due = clock.due(later, 11).expect("the scrub steps");
    assert_eq!(
        (due.target, due.most, due.restart),
        (300, SEEK_FRAMES_PER_TICK, false)
    );
    clock.stepped(&Frame::default(), 131);
    assert_eq!(clock.sought, 0);
    clock.stepped(&Frame::default(), 300);
    assert_eq!(clock.sought, 1);
    assert_eq!(clock.due(later, 300), None);
    // A scrub back starts the replay over.
    clock.seek(2, 5);
    assert!(clock.due(later, 300).is_some_and(|due| due.restart));

    // A replay that ran out pauses itself; an ended session never steps.
    let ended = Frame {
        ended: true,
        ..Frame::default()
    };
    clock.paused = false;
    clock.stepped(&ended, 5);
    assert!(clock.paused);
    clock.paused = false;
    clock.halt();
    assert_eq!(clock.due(later + Duration::from_secs(1), 5), None);
}

fn threaded() -> Worker {
    let (worker, started) = Worker::spawn(move || {
        let mut session = rbx_sim::Session::new(rbx_sim::conformance::bare_place())?;
        session.start();
        session.server.watch_view_changes();
        Ok((Side::new(session), ()))
    });
    block_on(started)
        .expect("the thread runs")
        .expect("the place runs");
    worker
}

fn order() -> Order {
    let view = super::super::frame::ViewAsk {
        slot: Slot::Main,
        peer: rbx_sim::Peer::Server,
        reset: false,
        input: false,
        perf: false,
        clear_authority: false,
        authority: false,
        leaks: false,
    };
    Order {
        step: Step {
            views: vec![view],
            ..Step::default()
        },
        speed: 1.0,
        input: None,
    }
}

/// The session steps on its own once ordered, a frame at a time and in
/// order, with nobody asking for each; and when nobody takes them it keeps
/// its clock, folding the steps past [`MOST_WAITING`] frames into one the
/// editor gets once it catches up.
#[test]
fn the_session_steps_itself_and_keeps_its_clock_for_an_editor_that_is_behind() {
    let worker = threaded();
    let (send, mut frames) = futures::channel::mpsc::unbounded();
    let waiting = Arc::new(AtomicUsize::new(0));
    let taken = waiting.clone();
    worker.post(move |side| {
        side.frames = Some(Frames { send, waiting });
        side.order(order());
    });
    let mut last = 0;
    for _ in 0..20 {
        let frame = block_on(frames.next()).expect("the session steps");
        taken.fetch_sub(1, Ordering::Relaxed);
        assert_eq!(frame.status.frame, last + 1, "one frame a step, in order");
        assert_eq!(frame.views.len(), 1);
        last = frame.status.frame;
    }
    // Nobody takes frames from here on: the session goes on stepping.
    let on = |worker: &Worker| {
        block_on(worker.ask(|side| side.session.server.frame())).expect("the thread runs")
    };
    let past = last + MOST_WAITING as u64 + 10;
    for _ in 0..500 {
        if on(&worker) >= past {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(on(&worker) >= past, "the session kept stepping");
    // Only MOST_WAITING frames went out; taking them hands over the rest,
    // folded into one with a single view for the slot.
    for _ in 0..MOST_WAITING {
        let frame = block_on(frames.next()).expect("a waiting frame");
        last = frame.status.frame;
    }
    taken.fetch_sub(MOST_WAITING, Ordering::Relaxed);
    let folded = block_on(frames.next()).expect("the folded frame");
    assert!(folded.status.frame > last + 1, "several steps in one frame");
    assert_eq!(folded.views.len(), 1);
}
