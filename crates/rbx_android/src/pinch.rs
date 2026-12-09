//! Two-finger pinch recognition over Android's `MotionEvent` stream. GPUI
//! (0.3.4) recognizes taps and one-finger pans from raw touches and ignores a
//! second finger, so the pinch is picked out here, before the touches reach
//! it: the first finger is cancelled when the second lands (its pan stops
//! turning the camera), and from then on the gesture goes to the host as
//! pinch steps until every finger is up.

/// `MotionEvent.getActionMasked()` values.
#[cfg(test)]
const ACTION_DOWN: u32 = 0;
pub(crate) const ACTION_UP: u32 = 1;
pub(crate) const ACTION_MOVE: u32 = 2;
pub(crate) const ACTION_CANCEL: u32 = 3;
pub(crate) const ACTION_POINTER_DOWN: u32 = 5;
pub(crate) const ACTION_POINTER_UP: u32 = 6;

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
    /// Not part of a pinch: on to GPUI as it is.
    Forward,
    /// A pinch starts at this midpoint; `cancel` is the finger GPUI was
    /// already tracking, to be cancelled there first.
    Begin {
        x: f32,
        y: f32,
        cancel: Option<Finger>,
    },
    /// The fingers moved `delta` (fractional) further apart.
    Zoom {
        x: f32,
        y: f32,
        delta: f32,
    },
    End,
    /// Part of a pinch, nothing to report.
    Drop,
}

#[derive(Debug)]
enum State {
    Idle,
    /// Two or more fingers down; the distance between the first two at the
    /// last step (`None` right after the fingers changed).
    Pinching(Option<f32>),
    /// The pinch ended with a finger still down: it is not a pan.
    Lingering,
}

#[derive(Debug)]
pub(crate) struct Pinch {
    state: State,
}

impl Pinch {
    pub(crate) const fn new() -> Self {
        Self { state: State::Idle }
    }

    pub(crate) fn step(&mut self, action: u32, index: usize, fingers: &[Finger]) -> Step {
        match (&self.state, action) {
            (State::Idle, ACTION_POINTER_DOWN) | (State::Lingering, ACTION_POINTER_DOWN)
                if fingers.len() == 2 =>
            {
                let cancel = matches!(self.state, State::Idle)
                    .then(|| fingers.get(1 - index.min(1)).copied())
                    .flatten();
                self.state = State::Pinching(Some(distance(fingers)));
                let (x, y) = midpoint(fingers);
                Step::Begin { x, y, cancel }
            }
            (State::Idle, _) => Step::Forward,
            (State::Pinching(last), ACTION_MOVE) => {
                let now = distance(fingers);
                let last = *last;
                self.state = State::Pinching(Some(now));
                match last {
                    Some(last) if last > f32::EPSILON && now > f32::EPSILON => {
                        let (x, y) = midpoint(fingers);
                        Step::Zoom {
                            x,
                            y,
                            delta: now / last - 1.,
                        }
                    }
                    _ => Step::Drop,
                }
            }
            (State::Pinching(_), ACTION_POINTER_DOWN) => {
                self.state = State::Pinching(None);
                Step::Drop
            }
            (State::Pinching(_), ACTION_POINTER_UP) => {
                if fingers.len() > 2 {
                    self.state = State::Pinching(None);
                    Step::Drop
                } else {
                    self.state = State::Lingering;
                    Step::End
                }
            }
            (State::Pinching(_), ACTION_UP | ACTION_CANCEL) => {
                self.state = State::Idle;
                Step::End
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

    #[test]
    fn one_finger_goes_to_gpui_untouched() {
        let mut pinch = Pinch::new();
        assert_eq!(pinch.step(ACTION_DOWN, 0, &[f(0, 10., 10.)]), Step::Forward);
        assert_eq!(pinch.step(ACTION_MOVE, 0, &[f(0, 40., 10.)]), Step::Forward);
        assert_eq!(pinch.step(ACTION_UP, 0, &[f(0, 40., 10.)]), Step::Forward);
    }

    #[test]
    fn spreading_two_fingers_zooms_in() {
        let mut pinch = Pinch::new();
        pinch.step(ACTION_DOWN, 0, &[f(0, 100., 100.)]);
        assert_eq!(
            pinch.step(
                ACTION_POINTER_DOWN,
                1,
                &[f(0, 100., 100.), f(1, 200., 100.)]
            ),
            Step::Begin {
                x: 150.,
                y: 100.,
                cancel: Some(f(0, 100., 100.)),
            }
        );
        assert_eq!(
            pinch.step(ACTION_MOVE, 0, &[f(0, 50., 100.), f(1, 250., 100.)]),
            Step::Zoom {
                x: 150.,
                y: 100.,
                delta: 1.,
            }
        );
        assert_eq!(
            pinch.step(ACTION_MOVE, 0, &[f(0, 100., 100.), f(1, 200., 100.)]),
            Step::Zoom {
                x: 150.,
                y: 100.,
                delta: -0.5,
            }
        );
    }

    #[test]
    fn the_last_finger_after_a_pinch_is_no_pan() {
        let mut pinch = Pinch::new();
        pinch.step(ACTION_DOWN, 0, &[f(0, 0., 0.)]);
        pinch.step(ACTION_POINTER_DOWN, 1, &[f(0, 0., 0.), f(1, 10., 0.)]);
        assert_eq!(
            pinch.step(ACTION_POINTER_UP, 1, &[f(0, 0., 0.), f(1, 10., 0.)]),
            Step::End
        );
        assert_eq!(pinch.step(ACTION_MOVE, 0, &[f(0, 30., 0.)]), Step::Drop);
        assert_eq!(pinch.step(ACTION_UP, 0, &[f(0, 30., 0.)]), Step::Drop);
        assert_eq!(pinch.step(ACTION_DOWN, 0, &[f(0, 5., 5.)]), Step::Forward);
    }

    #[test]
    fn a_third_finger_does_not_jump_the_zoom() {
        let mut pinch = Pinch::new();
        pinch.step(ACTION_DOWN, 0, &[f(0, 0., 0.)]);
        pinch.step(ACTION_POINTER_DOWN, 1, &[f(0, 0., 0.), f(1, 10., 0.)]);
        let three = [f(0, 0., 0.), f(2, 500., 0.), f(1, 10., 0.)];
        assert_eq!(pinch.step(ACTION_POINTER_DOWN, 1, &three), Step::Drop);
        assert_eq!(pinch.step(ACTION_MOVE, 0, &three), Step::Drop);
        assert_eq!(pinch.step(ACTION_POINTER_UP, 1, &three), Step::Drop);
    }

    #[test]
    fn a_cancelled_pinch_ends() {
        let mut pinch = Pinch::new();
        pinch.step(ACTION_DOWN, 0, &[f(0, 0., 0.)]);
        pinch.step(ACTION_POINTER_DOWN, 1, &[f(0, 0., 0.), f(1, 10., 0.)]);
        assert_eq!(
            pinch.step(ACTION_CANCEL, 0, &[f(0, 0., 0.), f(1, 10., 0.)]),
            Step::End
        );
        assert_eq!(pinch.step(ACTION_DOWN, 0, &[f(0, 0., 0.)]), Step::Forward);
    }
}
