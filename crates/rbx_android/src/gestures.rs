//! Multi-finger gestures over Android's `MotionEvent` stream. GPUI (0.3.4)
//! recognizes taps and one-finger pans from raw touches and ignores a second
//! finger, so everything with two or more is picked out here, before the
//! touches reach it: the first finger is cancelled when the second lands
//! (its pan stops turning the camera), and from then on the gesture goes to
//! the host as pinch and pan steps until every finger is up. What it adds up
//! to, a quick tap by two or three fingers or three fingers held still, is
//! reported too.
//!
//! Fingers never lift at quite the same time: Android reports a
//! `POINTER_UP` per finger and the last one as `UP`. So a gesture that is
//! still a tap when it is down to its last finger waits for that finger
//! before deciding.

/// `MotionEvent.getActionMasked()` values.
#[cfg(test)]
const ACTION_DOWN: u32 = 0;
pub(crate) const ACTION_UP: u32 = 1;
pub(crate) const ACTION_MOVE: u32 = 2;
pub(crate) const ACTION_CANCEL: u32 = 3;
pub(crate) const ACTION_POINTER_DOWN: u32 = 5;
pub(crate) const ACTION_POINTER_UP: u32 = 6;

/// A multi-finger tap lifts within this long of its second finger landing.
const TAP_MS: u64 = 350;
/// Three fingers held this long without travelling are a long press.
const LONG_PRESS_MS: u64 = 600;
/// How far the fingers may travel in a tap or a long press, in dp.
const SLOP_DP: f32 = 16.;

/// A finger: its pointer id and position in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Finger {
    pub id: i32,
    pub x: f32,
    pub y: f32,
}

/// What to do with one `MotionEvent`.
#[derive(Debug, PartialEq)]
pub(crate) enum Step {
    /// Not part of a multi-finger gesture: on to GPUI as it is.
    Forward,
    /// A gesture starts at this midpoint; `cancel` is the finger GPUI was
    /// already tracking, to be cancelled there first.
    Begin {
        x: f32,
        y: f32,
        cancel: Option<Finger>,
    },
    /// The fingers moved `zoom` (fractional) further apart and their
    /// midpoint `dx`/`dy` pixels.
    Move {
        x: f32,
        y: f32,
        zoom: f32,
        dx: f32,
        dy: f32,
    },
    /// The gesture is over; `taps` is how many fingers tapped when it was
    /// a quick tap that went nowhere.
    End { taps: Option<u8> },
    /// Three fingers held still: said once, while they are still down.
    LongPress { fingers: u8 },
    /// Part of a gesture, nothing to report.
    Drop,
}

#[derive(Debug)]
struct Active {
    started_ms: u64,
    /// The most fingers down at once.
    most: usize,
    /// How far the midpoint and the spread have travelled, in pixels.
    travel: f32,
    /// The midpoint and distance between the first two at the last step;
    /// `None` right after the fingers changed.
    last: Option<((f32, f32), f32)>,
    long_pressed: bool,
}

impl Active {
    fn is_tap(&self, now_ms: u64, slop: f32) -> bool {
        now_ms.saturating_sub(self.started_ms) <= TAP_MS
            && !self.long_pressed
            && self.travel <= slop
    }
}

#[derive(Debug)]
enum State {
    Idle,
    Active(Active),
    /// Down to the last finger of what is still a tap.
    Lifting(Active),
    /// The gesture ended with a finger still down: it is not a pan.
    Lingering,
}

#[derive(Debug)]
pub(crate) struct Gestures {
    state: State,
}

impl Gestures {
    pub(crate) const fn new() -> Self {
        Self { state: State::Idle }
    }

    /// One event; `density` turns the slop into pixels, `now_ms` is a
    /// monotonic clock.
    pub(crate) fn step(
        &mut self,
        action: u32,
        index: usize,
        fingers: &[Finger],
        density: f32,
        now_ms: u64,
    ) -> Step {
        let slop = SLOP_DP * density.max(1.);
        match (&mut self.state, action) {
            (State::Idle | State::Lingering, ACTION_POINTER_DOWN) if fingers.len() == 2 => {
                let fresh = matches!(self.state, State::Idle);
                let cancel = fresh
                    .then(|| fingers.get(1 - index.min(1)).copied())
                    .flatten();
                self.state = State::Active(Active {
                    started_ms: now_ms,
                    most: 2,
                    // A finger that lingered after a gesture starts one with
                    // no tap in it.
                    travel: if fresh { 0. } else { f32::INFINITY },
                    last: Some((midpoint(fingers), distance(fingers))),
                    long_pressed: false,
                });
                let (x, y) = midpoint(fingers);
                Step::Begin { x, y, cancel }
            }
            (State::Idle, _) => Step::Forward,
            (State::Active(active), ACTION_MOVE) => {
                let now = (midpoint(fingers), distance(fingers));
                let step = match active.last.replace(now) {
                    Some(((lx, ly), last_spread)) => {
                        let ((x, y), spread) = now;
                        let (dx, dy) = (x - lx, y - ly);
                        active.travel += dx.hypot(dy) + (spread - last_spread).abs();
                        let zoom = if last_spread > f32::EPSILON && spread > f32::EPSILON {
                            spread / last_spread - 1.
                        } else {
                            0.
                        };
                        Step::Move { x, y, zoom, dx, dy }
                    }
                    None => Step::Drop,
                };
                if active.most == 3
                    && fingers.len() == 3
                    && !active.long_pressed
                    && active.travel <= slop
                    && now_ms.saturating_sub(active.started_ms) >= LONG_PRESS_MS
                {
                    active.long_pressed = true;
                    return Step::LongPress { fingers: 3 };
                }
                step
            }
            (State::Active(active), ACTION_POINTER_DOWN) => {
                active.most = active.most.max(fingers.len());
                active.last = None;
                Step::Drop
            }
            (State::Active(active), ACTION_POINTER_UP) => {
                if fingers.len() > 2 {
                    active.last = None;
                    return Step::Drop;
                }
                if active.is_tap(now_ms, slop) {
                    let State::Active(active) = std::mem::replace(&mut self.state, State::Idle)
                    else {
                        unreachable!()
                    };
                    self.state = State::Lifting(active);
                    Step::Drop
                } else {
                    self.state = State::Lingering;
                    Step::End { taps: None }
                }
            }
            (State::Active(active) | State::Lifting(active), ACTION_UP) => {
                let taps = active
                    .is_tap(now_ms, slop)
                    .then(|| u8::try_from(active.most).unwrap_or(u8::MAX));
                self.state = State::Idle;
                Step::End { taps }
            }
            (State::Lifting(_), ACTION_POINTER_DOWN) => {
                // A finger back down: whatever this is, it is not a tap.
                let State::Lifting(mut active) = std::mem::replace(&mut self.state, State::Idle)
                else {
                    unreachable!()
                };
                active.travel = f32::INFINITY;
                active.last = None;
                self.state = State::Active(active);
                Step::Drop
            }
            (State::Active(_) | State::Lifting(_), ACTION_CANCEL) => {
                self.state = State::Idle;
                Step::End { taps: None }
            }
            (State::Lingering, ACTION_UP | ACTION_CANCEL) => {
                self.state = State::Idle;
                Step::Drop
            }
            _ => Step::Drop,
        }
    }
}

fn distance(fingers: &[Finger]) -> f32 {
    match fingers {
        [a, b, ..] => (a.x - b.x).hypot(a.y - b.y),
        _ => 0.,
    }
}

fn midpoint(fingers: &[Finger]) -> (f32, f32) {
    match fingers {
        [a, b, ..] => ((a.x + b.x) / 2., (a.y + b.y) / 2.),
        [a] => (a.x, a.y),
        [] => (0., 0.),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(id: i32, x: f32, y: f32) -> Finger {
        Finger { id, x, y }
    }

    fn step(g: &mut Gestures, action: u32, index: usize, fingers: &[Finger], ms: u64) -> Step {
        g.step(action, index, fingers, 1., ms)
    }

    #[test]
    fn one_finger_goes_to_gpui_untouched() {
        let mut g = Gestures::new();
        assert_eq!(
            step(&mut g, ACTION_DOWN, 0, &[f(0, 10., 10.)], 0),
            Step::Forward
        );
        assert_eq!(
            step(&mut g, ACTION_MOVE, 0, &[f(0, 40., 10.)], 10),
            Step::Forward
        );
        assert_eq!(
            step(&mut g, ACTION_UP, 0, &[f(0, 40., 10.)], 20),
            Step::Forward
        );
    }

    #[test]
    fn spreading_two_fingers_zooms_and_moving_them_pans() {
        let mut g = Gestures::new();
        step(&mut g, ACTION_DOWN, 0, &[f(0, 100., 100.)], 0);
        assert_eq!(
            step(
                &mut g,
                ACTION_POINTER_DOWN,
                1,
                &[f(0, 100., 100.), f(1, 200., 100.)],
                5
            ),
            Step::Begin {
                x: 150.,
                y: 100.,
                cancel: Some(f(0, 100., 100.)),
            }
        );
        assert_eq!(
            step(
                &mut g,
                ACTION_MOVE,
                0,
                &[f(0, 50., 100.), f(1, 250., 100.)],
                20
            ),
            Step::Move {
                x: 150.,
                y: 100.,
                zoom: 1.,
                dx: 0.,
                dy: 0.,
            }
        );
        assert_eq!(
            step(
                &mut g,
                ACTION_MOVE,
                0,
                &[f(0, 60., 130.), f(1, 260., 130.)],
                40
            ),
            Step::Move {
                x: 160.,
                y: 130.,
                zoom: 0.,
                dx: 10.,
                dy: 30.,
            }
        );
        // Travelled: the first lift ends it, with no tap.
        assert_eq!(
            step(
                &mut g,
                ACTION_POINTER_UP,
                1,
                &[f(0, 60., 130.), f(1, 260., 130.)],
                60
            ),
            Step::End { taps: None }
        );
        assert_eq!(
            step(&mut g, ACTION_UP, 0, &[f(0, 60., 130.)], 70),
            Step::Drop
        );
    }

    #[test]
    fn a_quick_two_finger_tap_is_a_tap_by_two() {
        let mut g = Gestures::new();
        let two = [f(0, 100., 100.), f(1, 160., 100.)];
        step(&mut g, ACTION_DOWN, 0, &two[..1], 0);
        step(&mut g, ACTION_POINTER_DOWN, 1, &two, 10);
        step(
            &mut g,
            ACTION_MOVE,
            0,
            &[f(0, 102., 101.), f(1, 161., 100.)],
            60,
        );
        assert_eq!(step(&mut g, ACTION_POINTER_UP, 1, &two, 110), Step::Drop);
        assert_eq!(
            step(&mut g, ACTION_UP, 0, &two[..1], 120),
            Step::End { taps: Some(2) }
        );
    }

    #[test]
    fn a_slow_lift_is_no_tap() {
        let mut g = Gestures::new();
        let two = [f(0, 100., 100.), f(1, 160., 100.)];
        step(&mut g, ACTION_DOWN, 0, &two[..1], 0);
        step(&mut g, ACTION_POINTER_DOWN, 1, &two, 10);
        assert_eq!(step(&mut g, ACTION_POINTER_UP, 1, &two, 100), Step::Drop);
        assert_eq!(
            step(&mut g, ACTION_UP, 0, &two[..1], 900),
            Step::End { taps: None }
        );
    }

    #[test]
    fn three_fingers_tap_or_hold() {
        let three = [f(0, 0., 0.), f(1, 50., 0.), f(2, 100., 0.)];
        let mut tap = Gestures::new();
        step(&mut tap, ACTION_DOWN, 0, &three[..1], 0);
        step(&mut tap, ACTION_POINTER_DOWN, 1, &three[..2], 5);
        step(&mut tap, ACTION_POINTER_DOWN, 2, &three, 10);
        assert_eq!(
            step(&mut tap, ACTION_POINTER_UP, 2, &three, 150),
            Step::Drop
        );
        assert_eq!(
            step(&mut tap, ACTION_POINTER_UP, 1, &three[..2], 160),
            Step::Drop
        );
        assert_eq!(
            step(&mut tap, ACTION_UP, 0, &three[..1], 170),
            Step::End { taps: Some(3) }
        );

        let mut hold = Gestures::new();
        step(&mut hold, ACTION_DOWN, 0, &three[..1], 0);
        step(&mut hold, ACTION_POINTER_DOWN, 1, &three[..2], 5);
        step(&mut hold, ACTION_POINTER_DOWN, 2, &three, 10);
        assert_eq!(step(&mut hold, ACTION_MOVE, 0, &three, 300), Step::Drop);
        assert_eq!(
            step(&mut hold, ACTION_MOVE, 0, &three, 700),
            Step::LongPress { fingers: 3 }
        );
        assert_eq!(
            step(&mut hold, ACTION_MOVE, 0, &three, 800),
            Step::Move {
                x: 25.,
                y: 0.,
                zoom: 0.,
                dx: 0.,
                dy: 0.,
            }
        );
        step(&mut hold, ACTION_POINTER_UP, 2, &three, 900);
        assert_eq!(
            step(&mut hold, ACTION_POINTER_UP, 1, &three[..2], 910),
            Step::End { taps: None }
        );
    }

    #[test]
    fn the_last_finger_after_a_pinch_is_no_pan() {
        let mut g = Gestures::new();
        step(&mut g, ACTION_DOWN, 0, &[f(0, 0., 0.)], 0);
        step(
            &mut g,
            ACTION_POINTER_DOWN,
            1,
            &[f(0, 0., 0.), f(1, 10., 0.)],
            5,
        );
        assert_eq!(
            step(
                &mut g,
                ACTION_POINTER_UP,
                1,
                &[f(0, 0., 0.), f(1, 10., 0.)],
                500
            ),
            Step::End { taps: None }
        );
        assert_eq!(
            step(&mut g, ACTION_MOVE, 0, &[f(0, 30., 0.)], 510),
            Step::Drop
        );
        assert_eq!(
            step(&mut g, ACTION_UP, 0, &[f(0, 30., 0.)], 520),
            Step::Drop
        );
        assert_eq!(
            step(&mut g, ACTION_DOWN, 0, &[f(0, 5., 5.)], 600),
            Step::Forward
        );
    }

    #[test]
    fn a_finger_back_down_while_lifting_is_no_tap() {
        let mut g = Gestures::new();
        step(&mut g, ACTION_DOWN, 0, &[f(0, 0., 0.)], 0);
        step(
            &mut g,
            ACTION_POINTER_DOWN,
            1,
            &[f(0, 0., 0.), f(1, 10., 0.)],
            5,
        );
        step(
            &mut g,
            ACTION_POINTER_UP,
            1,
            &[f(0, 0., 0.), f(1, 10., 0.)],
            50,
        );
        let again = [f(0, 0., 0.), f(2, 10., 0.)];
        assert_eq!(step(&mut g, ACTION_POINTER_DOWN, 1, &again, 60), Step::Drop);
        assert_eq!(
            step(&mut g, ACTION_UP, 0, &again, 90),
            Step::End { taps: None }
        );
    }

    #[test]
    fn a_third_finger_does_not_jump_the_zoom() {
        let mut g = Gestures::new();
        step(&mut g, ACTION_DOWN, 0, &[f(0, 0., 0.)], 0);
        step(
            &mut g,
            ACTION_POINTER_DOWN,
            1,
            &[f(0, 0., 0.), f(1, 10., 0.)],
            5,
        );
        let three = [f(0, 0., 0.), f(2, 500., 0.), f(1, 10., 0.)];
        assert_eq!(step(&mut g, ACTION_POINTER_DOWN, 1, &three, 10), Step::Drop);
        assert_eq!(step(&mut g, ACTION_MOVE, 0, &three, 20), Step::Drop);
        assert_eq!(step(&mut g, ACTION_POINTER_UP, 1, &three, 30), Step::Drop);
    }

    #[test]
    fn a_cancelled_gesture_ends() {
        let mut g = Gestures::new();
        step(&mut g, ACTION_DOWN, 0, &[f(0, 0., 0.)], 0);
        step(
            &mut g,
            ACTION_POINTER_DOWN,
            1,
            &[f(0, 0., 0.), f(1, 10., 0.)],
            5,
        );
        assert_eq!(
            step(&mut g, ACTION_CANCEL, 0, &[f(0, 0., 0.), f(1, 10., 0.)], 10),
            Step::End { taps: None }
        );
        assert_eq!(
            step(&mut g, ACTION_DOWN, 0, &[f(0, 0., 0.)], 20),
            Step::Forward
        );
    }
}
