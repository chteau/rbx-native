//! How far particles, beams and trails move between two frames: the wall
//! clock, as a game on screen wants, or steps the host hands out, so a
//! picture of an effect at 1.2 s is the same one every time.

use std::cell::Cell;

use web_time::Instant;

/// The longest step taken after a stall: past it an effect would jump.
const LONGEST: f32 = 0.25;

thread_local! {
    /// The step the next frames on this thread take. Per thread as
    /// `particles::BURSTS` is: a renderer never leaves the one it draws on.
    static HELD: Cell<Option<f32>> = const { Cell::new(None) };
}

/// Has every frame drawn on this thread move its effects by `seconds`
/// (0 leaves them where they are), or by the wall clock again with `None`.
pub fn hold_effects(seconds: Option<f32>) {
    HELD.set(seconds);
}

/// Seconds since the frame before; `last` is when the caller last asked.
pub(super) fn tick(last: &mut Option<Instant>) -> f32 {
    if let Some(step) = HELD.get() {
        *last = None;
        return step;
    }
    let now = Instant::now();
    last.replace(now)
        .map_or(0.0, |previous| (now - previous).as_secs_f32().min(LONGEST))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_clock_hands_out_its_step_and_the_wall_clock_starts_over_after_it() {
        let mut last = None;
        assert_eq!(tick(&mut last), 0.0, "nothing to measure from yet");
        hold_effects(Some(0.5));
        assert_eq!(tick(&mut last), 0.5);
        assert_eq!(tick(&mut last), 0.5);
        hold_effects(None);
        assert_eq!(tick(&mut last), 0.0, "the held time is not caught up on");
    }
}
