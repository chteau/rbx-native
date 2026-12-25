//! The session's own clock, on its thread.
//!
//! Were the editor to ask for each step and wait for it, a step's result
//! would sit until the UI thread got round to it before the next could even
//! be asked for: on a busy window the game would run in bursts of two to
//! four steps and show 30 to 50 poses a second out of 60. So the session
//! thread steps itself, one frame at a time at a fixed 60 Hz, between the
//! jobs the editor posts. The editor leaves a standing [`Order`] (which views it
//! shows, what its docks read), gets every step's [`Frame`] on a channel to
//! show at whatever rate it manages, and the viewport gets each step's
//! poses directly (`workspace_view::pump::feed`).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::channel::mpsc::UnboundedSender;

use super::frame::{Frame, Step};
use super::replay::SEEK_FRAMES_PER_TICK;
use super::worker::Side;
use super::{FRAME_HZ, MAX_FRAMES_PER_TICK};
use crate::workspace_view::PlayPose;

/// Frames the editor may have waiting to be shown before the session
/// folds the next ones into one (see `Frame::absorb`) until it catches
/// up: the game keeps its clock whatever the editor does, as Roblox's does
/// whatever its window does, and frames don't pile up in memory.
pub(super) const MOST_WAITING: usize = 8;
/// How often the session looks again whether an editor that was that far
/// behind took its frames.
const HELD: Duration = Duration::from_millis(2);

/// What the editor wants of every step until it says otherwise.
pub(super) struct Order {
    /// The views and readings each step hands back; which frame it steps
    /// to is the clock's business.
    pub(super) step: Step,
    /// A replay's speed, 1 for a live run.
    pub(super) speed: f64,
    /// The client the main view's keyboard and mouse drive.
    pub(super) input: Option<usize>,
}

/// Where the session's frames go: the editor's loop, and how many it has
/// yet to take.
pub(super) struct Frames {
    pub(super) send: UnboundedSender<Frame>,
    pub(super) waiting: Arc<AtomicUsize>,
}

/// One step the clock asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Due {
    pub(super) target: u64,
    pub(super) most: u64,
    pub(super) restart: bool,
    /// When the step was due, and how long one lasts on the wall.
    pub(super) at: Instant,
    pub(super) span: Duration,
}

/// The run's time: wall time while unpaused, at the replay's speed.
pub(super) struct Clock {
    /// The frame the session should be on by `last`, and how far into the
    /// next: counted in frames so a whole number of them stays exact.
    frames: f64,
    last: Instant,
    pub(super) speed: f64,
    pub(super) paused: bool,
    /// Step while paused: one frame, whatever the clock says.
    pub(super) once: bool,
    /// A replay's scrub on its way: its number and the frame it goes to.
    seek: Option<(u64, u64)>,
    /// The last scrub that got where it was going, or gave up.
    sought: u64,
    /// The session ended (a stop, a teleport): nothing steps it again.
    halted: bool,
}

impl Clock {
    pub(super) fn new(frame: u64, now: Instant) -> Clock {
        Clock {
            frames: frame as f64,
            last: now,
            speed: 1.0,
            paused: false,
            once: false,
            seek: None,
            sought: 0,
            halted: false,
        }
    }

    /// Wall seconds a frame lasts.
    fn span(&self) -> f64 {
        1.0 / FRAME_HZ / self.speed.max(0.01)
    }

    pub(super) fn seek(&mut self, id: u64, target: u64) {
        self.seek = Some((id, target));
    }

    pub(super) fn halt(&mut self) {
        self.halted = true;
    }

    /// The step due at `now` for a session on `frame`, if one is. Frames
    /// come one at a time, each due a sixtieth of a run second after the
    /// last; a session more than a few behind forgets the rest, so a slow
    /// frame never spirals.
    pub(super) fn due(&mut self, now: Instant, frame: u64) -> Option<Due> {
        let elapsed = now.saturating_duration_since(self.last).as_secs_f64();
        self.last = now;
        if self.halted {
            return None;
        }
        let span = Duration::from_secs_f64(self.span());
        let asked = |target, most, restart| Due {
            target,
            most,
            restart,
            at: now,
            span,
        };
        if let Some((_, target)) = self.seek {
            self.frames = target as f64;
            return Some(asked(target, SEEK_FRAMES_PER_TICK, target < frame));
        }
        if self.once {
            self.frames = (frame + 1) as f64;
            return Some(asked(frame + 1, 1, false));
        }
        if self.paused {
            return None;
        }
        self.frames += elapsed / self.span();
        let most = MAX_FRAMES_PER_TICK * self.speed.max(1.0).ceil() as u64;
        self.frames = self.frames.min((frame + most) as f64);
        if self.frames < (frame + 1) as f64 {
            return None;
        }
        let since = (self.frames - (frame + 1) as f64) * self.span();
        Some(Due {
            at: now
                .checked_sub(Duration::from_secs_f64(since))
                .unwrap_or(now),
            ..asked(frame + 1, 1, false)
        })
    }

    /// How long from `now` until a step is next due for a session on
    /// `frame`; `None` while only the editor can say (paused, ended).
    pub(super) fn wait(&self, now: Instant, frame: u64) -> Option<Duration> {
        if self.halted {
            return None;
        }
        if self.seek.is_some() || self.once {
            return Some(Duration::ZERO);
        }
        if self.paused {
            return None;
        }
        let left = ((frame + 1) as f64 - self.frames).max(0.) * self.span();
        Some(Duration::from_secs_f64(left).saturating_sub(now.saturating_duration_since(self.last)))
    }

    /// What `frame`, the step just made, means for the clock: the session
    /// is on `now_on`.
    fn stepped(&mut self, frame: &Frame, now_on: u64) {
        let stopped = frame.ended || frame.divergence.is_some();
        if let Some((id, target)) = self.seek {
            let failed = matches!(frame.restarted, Some(Err(_)));
            if stopped || failed || now_on >= target {
                self.seek = None;
                self.sought = id;
            }
        }
        self.once = false;
        if stopped {
            self.paused = true;
        }
        if frame.teleport.is_some() {
            self.halted = true;
        }
    }
}

impl Side {
    /// The editor's order, from here on. What the last one asked once (a
    /// view started over, a Clear) still holds if no step has done it yet.
    pub(super) fn order(&mut self, mut order: Order) {
        if let Some(old) = &self.order {
            for ask in &mut order.step.views {
                if let Some(was) = old.step.views.iter().find(|was| was.slot == ask.slot) {
                    ask.reset |= was.reset;
                    ask.clear_authority |= was.clear_authority;
                }
            }
        }
        if let Some(index) = order.input {
            for input in std::mem::take(&mut self.early) {
                self.session.input(index, input);
            }
        }
        // The clock starts with the first order: building the world took
        // time no frame was owed for.
        if self.order.is_none() {
            self.clock = Clock::new(self.session.server.frame(), Instant::now());
        }
        self.clock.speed = order.speed;
        self.order = Some(order);
    }

    /// The main view's keyboard or mouse, the moment it happened: the next
    /// step has it. Kept until a player is there to take it.
    pub(super) fn input(&mut self, input: rbx_sim::Input) {
        match self.order.as_ref().and_then(|order| order.input) {
            Some(index) => self.session.input(index, input),
            None => self.early.push(input),
        }
    }

    fn held(&self) -> bool {
        (self.frames.as_ref())
            .is_none_or(|frames| frames.waiting.load(Ordering::Relaxed) >= MOST_WAITING)
    }

    /// How long the thread may sleep before a step is due; `None` until a
    /// job says otherwise.
    pub(super) fn wait(&self, now: Instant) -> Option<Duration> {
        self.order.as_ref()?;
        self.frames.as_ref()?;
        let wait = self.clock.wait(now, self.session.server.frame());
        if self.behind.is_some() {
            return Some(wait.map_or(HELD, |wait| wait.min(HELD)));
        }
        wait
    }

    /// Steps the frame due, if one is: the editor gets its [`Frame`], the
    /// viewport its poses.
    pub(super) fn tick(&mut self, now: Instant) {
        let held = self.held();
        let Some(order) = self.order.as_mut() else {
            return;
        };
        let Some(due) = self.clock.due(now, self.session.server.frame()) else {
            if !held {
                self.flush();
            }
            return;
        };
        let step = Step {
            target: due.target,
            most: due.most,
            restart: due.restart,
            paused: self.clock.paused,
            ..order.step.clone()
        };
        for ask in &mut order.step.views {
            ask.reset = false;
            ask.clear_authority = false;
        }
        let began = Instant::now();
        rbx_sim::laps::start();
        let mut frame = self.step(step);
        crate::workspace_view::game_stepped(self.session.time(), began.elapsed());
        let now_on = self.session.server.frame();
        self.clock.stepped(&frame, now_on);
        frame.sought = self.clock.sought;
        if let (Some(feed), Some(pose)) = (&self.feed, frame.pose.take()) {
            feed.publish(PlayPose {
                due: due.at,
                span: due.span,
                late: Instant::now().saturating_duration_since(due.at),
                camera: pose.camera,
                moved: pose.moved,
                reset: pose.reset,
            });
        }
        self.behind = Some(match self.behind.take() {
            Some(mut behind) => {
                behind.absorb(frame);
                behind
            }
            None => frame,
        });
        if !held {
            self.flush();
        }
    }

    /// Hands the editor the frame waiting for it, if one is.
    fn flush(&mut self) {
        let (Some(frames), Some(frame)) = (self.frames.as_ref(), self.behind.take()) else {
            return;
        };
        frames.waiting.fetch_add(1, Ordering::Relaxed);
        if frames.send.unbounded_send(frame).is_err() {
            self.frames = None;
        }
    }
}

#[cfg(test)]
#[path = "pace_tests.rs"]
mod tests;
