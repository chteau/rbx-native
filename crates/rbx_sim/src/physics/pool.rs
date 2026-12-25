//! The threads rapier's parallel phases (narrow phase, broad phase, solver
//! graph) run on.
//!
//! Left to rayon's global pool they ran on one thread per core, and every
//! one of a step's many small parallel loops woke them all: between loops
//! each spins on `sched_yield` before it sleeps, which on a sixteen-thread
//! machine cost more CPU than the session thread itself, and made a step
//! slower, not faster (the busy-place bench's resting frame: 2.0 ms on 16
//! threads, 2.0 on 4, 2.5 on 2, 3.9 on 1; a real map's 0.6 ms step took
//! 1.7 on 16). Half the cores, at most four, keeps the speed of the busy
//! place and leaves the rest to the renderer, the editor and, on a small
//! machine, everything else running.
//!
//! Most steps are too small even for that, or the machine too busy: the
//! session's thread waits for others to be given a core, up to three times
//! as long as doing it all itself takes. So a world steps on its own thread,
//! and tries the pool now and then to see whether it is quicker
//! ([`Turns`]). Rapier's step comes out the same to the bit on any number of
//! threads (`threads_make_no_difference`), or this could not follow a clock.

use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::{Duration, Instant};

use rayon::{ThreadPool, ThreadPoolBuilder};

const MAX_THREADS: usize = 4;

/// How long a step runs before its pool is nudged, and between nudges.
/// Longer than most steps, so they pay nothing for it.
const NUDGE: Duration = Duration::from_millis(4);

thread_local! {
    /// One pool per thread that steps a world, not one for the process.
    /// Rapier hands part of a step to a spare worker (`rayon::spawn`) and
    /// later blocks that worker's caller in a plain channel `recv` until
    /// it's done: with several threads stepping worlds on one shared pool,
    /// every worker could end up blocked in such a `recv` with the tasks
    /// that would wake them queued behind them, which hung the tests now
    /// and then. A thread steps one world at a time, so its own pool never
    /// has more than one step in it.
    static POOL: Option<ThreadPool> = {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        ThreadPoolBuilder::new()
            .num_threads(threads(cores))
            .thread_name(|index| format!("physics-{index}"))
            .build()
            .ok()
    };
    /// This thread as a pool of itself alone: rapier's loops then run right
    /// here, one after the other. Rayon has no way back out of it, so its
    /// other loops on this thread would too; there are none. `None` when
    /// the caller already is some pool's worker.
    static HERE: Option<ThreadPool> = ThreadPoolBuilder::new()
        .num_threads(1)
        .use_current_thread()
        .build()
        .ok();
}

/// Where a world's solver step runs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Way {
    #[default]
    Here,
    Pool,
}

/// Solver steps in a turn, a frame's: what is timed and compared.
const TURN: u32 = 4;
/// Turns between two tries of the other way: a second's.
const BETWEEN: u32 = 60;
/// How far apart failed tries of the pool get, in turns.
const FURTHEST: u32 = 16 * BETWEEN;
/// A turn quicker than this has nothing for more threads to do, and never
/// starts them.
const SMALL: f64 = 0.001;
/// The pool has to be this much quicker: it keeps several cores busy for it.
const WORTH: f64 = 1.25;

/// Which way a world steps, by how long each took lately.
#[derive(Debug)]
pub(super) struct Turns {
    way: Way,
    /// Trying the way not taken, for this turn.
    trying: bool,
    steps: u32,
    spent: f64,
    /// How long the last turn the usual way took.
    usual: f64,
    /// Turns until the next try, and how many there were before it.
    left: u32,
    between: u32,
    /// Whether the last step ran in the pool.
    pooled: bool,
    /// This thread's CPU time in steps it ran itself, see
    /// [`Turns::take_cpu`].
    cpu: Duration,
    /// Always this way: what a test compares.
    #[cfg(test)]
    pub(super) only: Option<Way>,
}

impl Default for Turns {
    fn default() -> Self {
        Turns {
            way: Way::Here,
            trying: false,
            steps: 0,
            spent: 0.0,
            usual: 0.0,
            left: BETWEEN,
            between: BETWEEN,
            pooled: false,
            cpu: Duration::ZERO,
            #[cfg(test)]
            only: None,
        }
    }
}

impl Turns {
    /// Runs a solver step the way whose turn it is.
    pub(super) fn run<R: Send>(&mut self, step: impl FnOnce() -> R + Send) -> R {
        let way = self.next();
        #[cfg(test)]
        let way = self.only.unwrap_or(way);
        let started = Instant::now();
        let result = match way {
            Way::Pool => install(step),
            Way::Here => {
                // What a pooled step left for later is still in the pool,
                // and may need waking (see [`install`]): this step waits
                // for it.
                if std::mem::take(&mut self.pooled) {
                    POOL.with(|pool| pool.iter().for_each(|pool| pool.spawn(|| ())));
                }
                let cpu = rbx_lua::profiler::thread_cpu();
                let result = HERE.with(|here| match here {
                    Some(here) => here.install(step),
                    None => install(step),
                });
                self.cpu += rbx_lua::profiler::thread_cpu().saturating_sub(cpu);
                result
            }
        };
        self.pooled = way == Way::Pool;
        self.took(started.elapsed().as_secs_f64());
        result
    }

    /// This thread's CPU time in steps it ran itself since the last call.
    /// The radius a client predicts within follows what scripts cost it,
    /// and must not move with where the solver ran.
    pub(super) fn take_cpu(&mut self) -> Duration {
        std::mem::take(&mut self.cpu)
    }

    fn next(&self) -> Way {
        match (self.way, self.trying) {
            (Way::Here, false) | (Way::Pool, true) => Way::Here,
            (Way::Pool, false) | (Way::Here, true) => Way::Pool,
        }
    }

    /// A step took `seconds`, [`Turns::next`]'s way.
    fn took(&mut self, seconds: f64) {
        self.steps += 1;
        self.spent += seconds;
        // On a busy machine a turn in the pool can take ten times as long:
        // no need to see it to its end.
        let lost = self.trying && self.way == Way::Here && self.spent > self.usual;
        if self.steps < TURN && !lost {
            return;
        }
        let spent = std::mem::take(&mut self.spent);
        self.steps = 0;
        if !self.trying {
            self.usual = spent;
            self.left = self.left.saturating_sub(1);
            self.trying = self.left == 0 && (self.way == Way::Pool || spent > SMALL) && spare();
            return;
        }
        self.trying = false;
        let (here, pool) = match self.way {
            Way::Here => (self.usual, spent),
            Way::Pool => (spent, self.usual),
        };
        let way = if pool * WORTH < here {
            Way::Pool
        } else {
            Way::Here
        };
        self.between = if way == Way::Here && self.way == Way::Here {
            (self.between * 2).min(FURTHEST)
        } else {
            BETWEEN
        };
        self.way = way;
        self.left = self.between;
    }
}

/// Whether the pool has more than one thread to offer.
fn spare() -> bool {
    thread_local! {
        static SPARE: bool =
            threads(std::thread::available_parallelism().map_or(1, usize::from)) > 1;
    }
    SPARE.with(|spare| *spare)
}

fn threads(cores: usize) -> usize {
    (cores / 2).clamp(1, MAX_THREADS)
}

/// Runs `step` with rapier's parallel loops on this thread's physics pool,
/// or on rayon's global one if the pool could not be started.
///
/// The task rapier hands to a spare worker (see [`POOL`]) goes on the
/// caller's own queue, and rayon doesn't promise to wake a worker for that:
/// one that is just falling asleep can miss it, as the caller is expected to
/// get to the task itself. Rapier's caller blocks instead, and the step
/// would hang for good with every worker asleep. A task sent from outside
/// the pool always wakes one, which then finds the other task too, so a step
/// that takes long gets an empty one now and then.
fn install<R: Send>(step: impl FnOnce() -> R + Send) -> R {
    POOL.with(|pool| match pool {
        Some(pool) => nudged(pool, |pool| pool.spawn(|| ()), step),
        None => step(),
    })
}

/// Runs `step` on `pool`, calling `nudge` every [`NUDGE`] until it's over.
fn nudged<R: Send>(
    pool: &ThreadPool,
    nudge: impl Fn(&ThreadPool),
    step: impl FnOnce() -> R + Send,
) -> R {
    let mut result = None;
    pool.in_place_scope(|scope| {
        let (running, over) = channel::<()>();
        let result = &mut result;
        scope.spawn(move |_| {
            // Dropped at the end, also when the step panics.
            let _running = running;
            *result = Some(step());
        });
        while over.recv_timeout(NUDGE) == Err(RecvTimeoutError::Timeout) {
            nudge(pool);
        }
    });
    result.expect("the scope passes on a step's panic")
}

#[cfg(test)]
mod tests {
    use std::sync::{mpsc, Arc, Barrier};

    use super::*;

    /// What rapier does mid-step: a task on a spare worker, waited for
    /// with a plain blocking `recv` (or run inline on a one-worker pool).
    /// Every thread is inside its step at once; on a shared pool of
    /// `MAX_THREADS` workers they couldn't all be.
    #[test]
    fn steps_on_many_threads_at_once_never_wait_on_each_other() {
        let threads = MAX_THREADS * 2;
        let barrier = Arc::new(Barrier::new(threads));
        let handles: Vec<_> = (0..threads)
            .map(|_| {
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    install(|| {
                        barrier.wait();
                        let (done, wait) = mpsc::channel();
                        let task = move || done.send(()).unwrap();
                        if rayon::current_num_threads() > 1 {
                            rayon::spawn(task);
                        } else {
                            task();
                        }
                        wait.recv().unwrap();
                    })
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
    }

    /// A step blocked in the pool is nudged from outside until it's over:
    /// this one can't end before that.
    #[test]
    fn a_blocked_step_is_nudged() {
        let (nudge, wait) = mpsc::channel();
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .build()
            .unwrap();
        let freed = nudged(
            &pool,
            |pool| {
                let nudge = nudge.clone();
                pool.spawn(move || {
                    let _ = nudge.send(());
                });
            },
            move || {
                wait.recv_timeout(std::time::Duration::from_secs(30))
                    .is_ok()
            },
        );
        assert!(freed, "nothing reached the pool while its step was blocked");
    }

    /// Steps `turns` for `frames` turns, a turn here taking `here` seconds
    /// and one in the pool `pool`; how many ran in the pool.
    fn play(turns: &mut Turns, frames: u32, here: f64, pool: f64) -> u32 {
        let mut pooled = 0;
        for _ in 0..frames * TURN {
            let way = turns.next();
            pooled += u32::from(way == Way::Pool);
            let turn = if way == Way::Pool { pool } else { here };
            turns.took(turn / f64::from(TURN));
        }
        pooled
    }

    #[test]
    fn a_world_steps_the_way_that_is_quicker() {
        if !spare() {
            return;
        }
        // A small one never bothers the pool.
        let mut turns = Turns::default();
        assert_eq!(play(&mut turns, 10_000, SMALL / 2.0, 0.0), 0);

        // A big pile moves there after a second, and stays, but for a look
        // back each second.
        play(&mut turns, BETWEEN + 2, 0.020, 0.010);
        assert_eq!(turns.way, Way::Pool);
        let pooled = play(&mut turns, 610, 0.020, 0.010);
        assert!(pooled >= 600 * TURN - TURN, "{pooled}");

        // The machine gets busy: back within a second or so, and then the
        // pool is tried less and less, and given up on as soon as it lost.
        play(&mut turns, 2 * BETWEEN, 0.020, 0.200);
        assert_eq!(turns.way, Way::Here);
        let pooled = play(&mut turns, 60 * BETWEEN, 0.020, 0.200);
        assert!(pooled <= 8, "{pooled} steps waited for");

        // Barely quicker isn't worth the cores.
        let mut turns = Turns::default();
        play(&mut turns, 1_000, 0.020, 0.018);
        assert_eq!(turns.way, Way::Here);
    }

    /// Rapier leaves work in the pool for its next step, which may run here.
    #[test]
    fn a_step_here_gets_what_the_pool_was_left_with() {
        for _ in 0..200 {
            let mut turns = Turns::default();
            let (done, wait) = mpsc::channel();
            turns.only = Some(Way::Pool);
            turns.run(move || rayon::spawn(move || done.send(()).unwrap()));
            turns.only = Some(Way::Here);
            turns.run(move || {
                assert_eq!(rayon::current_num_threads(), 1);
                wait.recv_timeout(Duration::from_secs(30)).unwrap();
            });
        }
    }

    #[test]
    fn half_the_cores_at_most_four() {
        assert_eq!(threads(1), 1);
        assert_eq!(threads(2), 1);
        assert_eq!(threads(4), 2);
        assert_eq!(threads(8), 4);
        assert_eq!(threads(16), 4);
        assert_eq!(threads(64), 4);
    }
}
