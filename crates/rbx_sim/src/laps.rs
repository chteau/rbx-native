//! What a step's time went to, phase by phase: a game that hitches for a
//! tenth of a second says which part of the engine (or whose scripts) held
//! it up, instead of only how long it took.

use std::cell::RefCell;
use std::time::{Duration, Instant};

/// Whether a client had it, the phase's name, and the time it took since
/// [`start`].
type Lap = (bool, &'static str, Duration);

struct Laps {
    at: Option<Instant>,
    client: bool,
    laps: Vec<Lap>,
}

thread_local! {
    static LAPS: RefCell<Laps> = const {
        RefCell::new(Laps { at: None, client: false, laps: Vec::new() })
    };
}

/// The next lap counts from now; what was timed so far is let go.
pub fn start() {
    LAPS.with_borrow_mut(|all| {
        all.at = Some(Instant::now());
        all.client = false;
        all.laps.clear();
    });
}

/// Whose step the laps from here on are: a client's or the server's.
pub(crate) fn of_client(client: bool) {
    LAPS.with_borrow_mut(|all| all.client = client);
}

/// Everything since the last lap (or [`start`]) was `phase`. A phase that
/// comes round again in the same step adds up. Costs a clock read; nothing
/// is kept on a thread that never called [`start`].
pub(crate) fn lap(phase: &'static str) {
    LAPS.with_borrow_mut(|Laps { at, client, laps }| {
        let Some(at) = at else { return };
        let now = Instant::now();
        let took = now - std::mem::replace(at, now);
        match (laps.iter_mut()).find(|(whose, name, _)| whose == client && *name == phase) {
            Some((.., total)) => *total += took,
            None => laps.push((*client, phase, took)),
        }
    });
}

/// The phases timed since [`start`], the longest first.
pub fn take() -> Vec<Lap> {
    let mut laps = LAPS.with_borrow_mut(|all| std::mem::take(&mut all.laps));
    laps.sort_by_key(|(.., took)| std::cmp::Reverse(*took));
    laps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phase_that_comes_round_again_adds_up_and_the_longest_is_first() {
        lap("before anything started");
        start();
        lap("short");
        std::thread::sleep(Duration::from_millis(2));
        lap("long");
        std::thread::sleep(Duration::from_millis(2));
        lap("long");
        of_client(true);
        lap("long");
        let laps = take();
        assert_eq!(laps.len(), 3, "a client's is its own");
        assert_eq!((laps[0].0, laps[0].1), (false, "long"));
        assert!(laps[0].2 >= Duration::from_millis(4));
        assert!(take().is_empty());
    }
}
