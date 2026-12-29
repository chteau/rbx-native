//! `Automatic` quality: the level chosen from the frame rate it produces.
//!
//! # This manager is an approximation
//!
//! Roblox calls its own the Frame Rate Manager (`RenderSettings.EnableFRM`, on
//! by default): the client moves the internal level between 1 and 21 while the
//! game runs to hold its frame-rate target, which is why a place looks blurrier
//! for a moment after a busy scene loads. No algorithm, no thresholds and no
//! step sizes are published anywhere, so everything below, the window length,
//! the two thresholds, the dwell times, the leap of four, is chosen to behave
//! plausibly, not to reproduce the engine.
//!
//! Time is measured in the frame times fed to [`FrameRateManager::record`]
//! rather than off a clock: a host only records frames it actually drew, so an
//! idle view neither ages the dwell timers nor lets a level drift while nothing
//! is being rendered. It also makes every rule here testable without sleeping.
//! A frame that took less than its budget counts for the whole of it: that is
//! how long it was on the screen of a host drawing at the target.

use std::collections::VecDeque;
use std::time::Duration;

use super::table::{render_scale, same_cost, LEAN, LOW_END};
use super::QualityLevel;

/// Frames measured before the first decision. The level starts at the top and
/// the warm-up is what estimates the machine from there: 20 frames is a third of
/// a second at 60 Hz, long enough for a driver's first-frame costs (pipeline
/// compilation, texture uploads) to fall out of the average.
const WARMUP: Skip = Skip {
    frames: 20,
    least: LEAST_SKIPPED,
    span: Duration::from_secs(1),
};
/// Frames ignored after a level change. Applying one rebinds and, across the
/// multisampling boundary, recompiles pipelines on the same thread that draws, so
/// the frames straight after a step are the step's own cost and say nothing about
/// the new level.
const SETTLE: Skip = Skip {
    frames: 5,
    least: LEAST_SKIPPED,
    span: Duration::from_millis(300),
};
/// However slow they are, this many frames of a [`Skip`] go by: the very
/// first one alone may stand a second still in the driver.
const LEAST_SKIPPED: u32 = 2;
/// How much history the average is taken over. Short enough to react to walking
/// into a dense part of a map, long enough that one stalled frame is not a verdict.
const WINDOW: Duration = Duration::from_secs(1);
/// Over its own budget: the frame rate is already below target, so the level has
/// to come down.
const OVER_BUDGET: f32 = 1.0;
/// The headroom a climb needs. A view at 70 % of budget has a level's worth of
/// cost in hand; one at 90 % would step up only to step straight back down.
const UNDER_BUDGET: f32 = 0.7;
/// Far enough under budget that one level at a time would waste a minute of
/// climbing on a machine that is nowhere near its limit.
const LEAP_BUDGET: f32 = 0.4;
const LEAP_LEVELS: i16 = 4;
/// What a frame drawn with the full shaders costs against the same one with
/// the lean ones, all its passes counted: the climb across needs the room.
const FULL_SHADERS_COST: f32 = 1.6;

/// The same leap on the way down, for frames twice their budget or worse: a
/// weak GPU opening at the top level would otherwise spend ten seconds or
/// more of slow frames walking to the level it can draw. Only over a run of
/// frames, never for one stall, which a single step answers.
const LEAP_DOWN_BUDGET: f32 = 2.0;
const LEAP_DOWN_FRAMES: usize = 8;
/// A run is shorter where every frame in it is that slow: [`WINDOW`] never
/// holds eight frames of a machine at 5 fps, which walked down the levels one
/// at a time, half a minute and more, where one at 15 leapt. Counted across
/// the steps in between: at a frame a second or worse the window holds one.
const LEAP_DOWN_ALL: usize = 3;
/// At five times the budget no four levels will do.
const FAR_BUDGET: f32 = 5.0;
const FAR_LEVELS: i16 = 8;
/// And at eight, 7 fps where 60 were asked for, only the bottom will: straight
/// to the level above [`LOW_END`], which draws half the pixels again and is worth
/// going to only once that one turned out too much.
const HOPELESS_BUDGET: f32 = 8.0;
/// Falling is deliberately faster than climbing: a level too high is frames the
/// user is already losing, a level too low is detail they may not notice.
const DOWN_AFTER: Duration = Duration::from_millis(500);
const UP_AFTER: Duration = Duration::from_secs(3);
/// Hysteresis: after a step down, no step up for this long, whatever the frames
/// say. Without it a machine sitting exactly on the boundary would trade a level
/// back and forth every few seconds, and a quality level that flickers reads as
/// a bug rather than as a compromise.
const HOLD_AFTER_DOWN: Duration = Duration::from_secs(5);
/// What every change of profile a descent crosses has to buy, as a share of
/// what frames cost where it began. A frame slow for a reason the level does
/// not touch (the game's own scripts, a burst of asset landings, the
/// renderer's CPU side) costs the same at every level, and lowering the
/// picture for it is detail lost for nothing.
const MIN_GAIN: f32 = 0.04;
/// Never asked for more than this, however many profiles a descent crosses. A
/// laptop slow at everything gains a third from the top to the bottom, its
/// CPU keeping the rest: at 10 fps that is worth all the detail.
const MOST_GAIN: f32 = 0.2;
/// How long a level a descent proved useless below stays the floor, doubled
/// every time the next try proves the same, up to `LONGEST_FLOOR`: a scene
/// can turn GPU-bound later, but probing every few seconds would flicker.
const FLOOR_HOLD: Duration = Duration::from_secs(30);
const LONGEST_FLOOR: Duration = Duration::from_secs(300);
/// Frames costing this many times what they did when a floor was found are of
/// another scene, which it says nothing about.
const ANOTHER_SCENE: f32 = 1.5;
/// How much dearer frames get, lower down, before it is the scene that grew.
const GROWN_SCENE: f32 = 1.05;
/// Same clamps as the frame budget elsewhere: keeps the arithmetic clear of zero
/// and of infinity when a caller passes a rate a display never had.
const TARGET_HZ: (f32, f32) = (1.0, 1000.0);

/// Frames left out of a decision: `frames` of them, or as few as `least`
/// where they are slow enough to fill `span` sooner.
#[derive(Clone, Copy)]
struct Skip {
    frames: u32,
    least: u32,
    span: Duration,
}

impl Skip {
    /// Whether `frame` is one to leave out.
    fn takes(&mut self, frame: Duration) -> bool {
        if self.frames == 0 || (self.least == 0 && self.span.is_zero()) {
            return false;
        }
        self.frames -= 1;
        self.least = self.least.saturating_sub(1);
        self.span = self.span.saturating_sub(frame);
        true
    }
}

/// Picks a quality level from the frame times it is fed, one step at a time.
///
/// One per rendering loop: the host records every frame it draws and applies
/// [`FrameRateManager::changed`] to its renderer. It never decides while the
/// view is idle, because an idle view records nothing.
pub struct FrameRateManager {
    /// What one frame is allowed to cost to hold the target.
    budget: Duration,
    level: u8,
    /// The frame times the average is taken over, oldest first.
    window: VecDeque<Duration>,
    windowed: Duration,
    /// How long those frames had the screen, see [`FrameRateManager::turn`].
    spanned: Duration,
    /// How many frames in a row have been far over budget, up to this one.
    slow: usize,
    /// Frames left to ignore before the next decision: the warm-up, then the
    /// settling after every step.
    skip: Skip,
    /// How long the average has stayed over budget, and under the climbing
    /// threshold. Only one of the two is ever non-zero.
    over: Duration,
    under: Duration,
    /// What is left of the post-step-down hysteresis.
    hold: Duration,
    /// A level not yet handed to [`FrameRateManager::changed`].
    pending: Option<u8>,
    /// Where the current run of steps down began, and what frames cost
    /// there: what every profile it crosses is judged against.
    descent: Option<(u8, Duration)>,
    /// The lowest level allowed while `floor_left` lasts, and how long the
    /// next floor will last.
    floor: u8,
    /// What frames cost where the floor was found.
    floor_cost: Duration,
    floor_left: Duration,
    floor_for: Duration,
}

impl FrameRateManager {
    pub fn new(target_hz: f32) -> Self {
        // The top level is the honest probe: the first frames have to be
        // drawn at some level, and starting low would mean a machine that
        // can manage everything spends its first seconds looking worse than
        // it has to.
        Self::starting(target_hz, QualityLevel::MAX)
    }

    /// Starts at `level`, one a manager settled on before on this machine.
    pub fn starting(target_hz: f32, level: u8) -> Self {
        let hz = if target_hz.is_finite() {
            target_hz.clamp(TARGET_HZ.0, TARGET_HZ.1)
        } else {
            TARGET_HZ.1
        };

        FrameRateManager {
            budget: Duration::from_secs_f32(1.0 / hz),
            level: level.clamp(QualityLevel::MIN, QualityLevel::MAX),
            window: VecDeque::new(),
            windowed: Duration::ZERO,
            spanned: Duration::ZERO,
            slow: 0,
            skip: WARMUP,
            over: Duration::ZERO,
            under: Duration::ZERO,
            hold: Duration::ZERO,
            pending: None,
            descent: None,
            floor: QualityLevel::MIN,
            floor_cost: Duration::ZERO,
            floor_left: Duration::ZERO,
            floor_for: FLOOR_HOLD,
        }
    }

    /// One rendered frame, as long as it took the host to produce, everything
    /// the level can change, and nothing the host spent waiting for a clock.
    pub fn record(&mut self, frame: Duration) {
        self.push(frame);
        self.slow = match frame > self.budget.mul_f32(LEAP_DOWN_BUDGET) {
            true => self.slow.saturating_add(1),
            false => 0,
        };
        let turn = self.turn(frame);
        self.hold = self.hold.saturating_sub(turn);
        self.floor_left = self.floor_left.saturating_sub(turn);
        if self.floor_left.is_zero() {
            self.floor = QualityLevel::MIN;
        }
        if self.skip.takes(frame) {
            return;
        }

        let average = self.average();
        if average > self.budget.mul_f32(OVER_BUDGET) {
            self.over += frame;
            self.under = Duration::ZERO;
        } else if self.room_for(average, 1) {
            self.under += turn;
            self.over = Duration::ZERO;
            self.descent = None;
        } else {
            self.over = Duration::ZERO;
            self.under = Duration::ZERO;
            self.descent = None;
        }

        if self.over >= DOWN_AFTER {
            if average > self.floor_cost.mul_f32(ANOTHER_SCENE) {
                self.floor = QualityLevel::MIN;
                self.floor_for = FLOOR_HOLD;
            }
            if !self.paid_off(average) {
                return;
            }
            if self.level <= self.floor {
                self.over = Duration::ZERO;
                return;
            }
            self.descent.get_or_insert((self.level, average));
            self.step(-self.fall(average));
        } else if self.under >= UP_AFTER && self.hold.is_zero() {
            let leap = if average <= self.budget.mul_f32(LEAP_BUDGET)
                && self.room_for(average, LEAP_LEVELS)
            {
                LEAP_LEVELS
            } else {
                1
            };
            self.step(leap);
        }
    }

    pub fn level(&self) -> u8 {
        self.level
    }

    /// Whether frames costing `average` leave room for `up` levels more. The
    /// lowest ones draw fewer pixels than the ones above them, with cheaper
    /// shaders, so a GPU only just fast enough down there would step up, fall
    /// straight back, and do it again every few seconds.
    fn room_for(&self, average: Duration, up: i16) -> bool {
        let above = u8::try_from(i16::from(self.level) + up).unwrap_or(QualityLevel::MAX);
        average
            <= self
                .budget
                .mul_f32(UNDER_BUDGET / growth(self.level, above))
    }

    /// How many levels frames costing `average`, over their budget, call for
    /// coming down at once.
    fn fall(&self, average: Duration) -> i16 {
        let slow = self.budget.mul_f32(LEAP_DOWN_BUDGET);
        let run = self.window.len() >= LEAP_DOWN_FRAMES
            || self.slow >= LEAP_DOWN_ALL.max(self.window.len());
        if !run || average <= slow {
            1
        } else if average > self.budget.mul_f32(HOPELESS_BUDGET) {
            (i16::from(self.level) - i16::from(LOW_END) - 1).max(1)
        } else if average > self.budget.mul_f32(FAR_BUDGET) {
            FAR_LEVELS
        } else {
            LEAP_LEVELS
        }
    }

    /// Whether the descent under way has bought what the profiles it crossed
    /// should have. When it has not, the level goes back to where it began,
    /// which becomes the floor for a while: answers `false` then.
    fn paid_off(&mut self, average: Duration) -> bool {
        let Some((from, cost)) = self.descent else {
            return true;
        };
        let crossed = (self.level..from)
            .filter(|level| !same_cost(*level, level + 1))
            .count();
        if crossed == 0 {
            return true;
        }
        // Dearer than before the step down: that is the scene growing, not the
        // step failing. A street still coming in was drawn at 20 fps for as
        // long as the floor held.
        if average > cost.mul_f32(GROWN_SCENE) {
            self.descent = Some((self.level, average));
            return true;
        }
        let wanted = (MIN_GAIN * crossed as f32).min(MOST_GAIN);
        if average <= cost.mul_f32(1.0 - wanted) {
            return true;
        }

        self.descent = None;
        self.floor = from;
        self.floor_cost = cost;
        self.floor_left = self.floor_for;
        self.floor_for = (self.floor_for * 2).min(LONGEST_FLOOR);
        self.step(i16::from(from) - i16::from(self.level));
        false
    }

    /// The new level, once, if the last frames moved it. Taken rather than
    /// peeked: the host switches its renderer on the answer, and doing that twice
    /// for one decision pays the switch twice over.
    pub fn changed(&mut self) -> Option<u8> {
        self.pending.take()
    }

    /// How long a frame that cost `frame` was on the screen: one drawn sooner
    /// still had its whole turn there. Counting its work alone, a machine
    /// doing well took half a minute to get back a level lost in its first
    /// seconds.
    fn turn(&self, frame: Duration) -> Duration {
        frame.max(self.budget)
    }

    fn push(&mut self, frame: Duration) {
        self.window.push_back(frame);
        self.windowed += frame;
        self.spanned += self.turn(frame);
        // One sample is always kept: an average of nothing has no meaning, and a
        // single frame longer than the whole window is exactly the stall the
        // level has to answer.
        while self.spanned > WINDOW && self.window.len() > 1 {
            let oldest = self.window.pop_front().unwrap_or_default();
            self.windowed -= oldest;
            self.spanned -= self.turn(oldest);
        }
    }

    fn average(&self) -> Duration {
        let frames = u32::try_from(self.window.len()).unwrap_or(u32::MAX);
        self.windowed.checked_div(frames).unwrap_or(Duration::ZERO)
    }

    /// Moves the level by `by`, clamped, and forgets the history: frames drawn
    /// at the level just left describe a renderer that no longer exists.
    fn step(&mut self, by: i16) {
        let lowest = if by < 0 {
            self.floor
        } else {
            QualityLevel::MIN
        };
        let next =
            (i16::from(self.level) + by).clamp(i16::from(lowest), i16::from(QualityLevel::MAX));
        let next = u8::try_from(next).unwrap_or(QualityLevel::MIN);

        self.window.clear();
        self.windowed = Duration::ZERO;
        self.spanned = Duration::ZERO;
        self.over = Duration::ZERO;
        self.under = Duration::ZERO;
        self.skip = SETTLE;
        if by < 0 {
            self.hold = HOLD_AFTER_DOWN;
        }

        if next != self.level {
            self.level = next;
            self.pending = Some(next);
        }
    }
}

/// How many times what a frame at `from` costs one at `to` will, where the
/// two draw a different number of pixels or with different shaders.
fn growth(from: u8, to: u8) -> f32 {
    let across = render_scale(to) / render_scale(from);
    let shaders = if from <= LEAN && to > LEAN {
        FULL_SHADERS_COST
    } else {
        1.0
    };
    across * across * shaders
}

#[cfg(test)]
#[path = "auto/tests.rs"]
mod tests;
