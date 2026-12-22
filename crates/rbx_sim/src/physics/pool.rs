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

use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::Duration;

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
pub(super) fn install<R: Send>(step: impl FnOnce() -> R + Send) -> R {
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

    use super::{install, nudged, threads, MAX_THREADS};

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
