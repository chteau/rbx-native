//! How often somebody may do something.

use std::borrow::Borrow;
use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::time::{Duration, Instant};

/// Whoever is remembered at once. Past it strangers wait, so a crowd made up
/// to fill the memory only keeps itself out.
const MOST_KNOWN: usize = 20_000;

/// At most `most` times in any stretch of `per`, for each key.
pub struct Rate<K> {
    most: usize,
    per: Duration,
    times: HashMap<K, VecDeque<Instant>>,
}

impl<K: Eq + Hash> Rate<K> {
    pub fn new(most: usize, per: Duration) -> Rate<K> {
        Rate {
            most,
            per,
            times: HashMap::new(),
        }
    }

    /// Whether `who` may do it once more now, which then counts.
    pub fn allow(&mut self, who: K, now: Instant) -> bool {
        let old = |at: &Instant| now.saturating_duration_since(*at) >= self.per;
        if !self.times.contains_key(&who) && self.times.len() >= MOST_KNOWN {
            self.times.retain(|_, times| !times.back().is_none_or(old));
            if self.times.len() >= MOST_KNOWN {
                return false;
            }
        }
        let times = self.times.entry(who).or_default();
        while times.front().is_some_and(old) {
            times.pop_front();
        }
        let may = times.len() < self.most;
        if may {
            times.push_back(now);
        }
        may
    }

    pub fn forget<Q: Eq + Hash + ?Sized>(&mut self, who: &Q)
    where
        K: Borrow<Q>,
    {
        self.times.remove(who);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everybody_has_their_own_count_and_it_comes_back() {
        let mut rate = Rate::new(2, Duration::from_secs(10));
        let start = Instant::now();
        assert!(rate.allow(1, start) && rate.allow(1, start));
        assert!(!rate.allow(1, start + Duration::from_secs(9)));
        assert!(rate.allow(2, start));
        assert!(rate.allow(1, start + Duration::from_secs(10)));
        rate.forget(&1);
        assert!(rate.allow(1, start + Duration::from_secs(10)));
    }

    #[test]
    fn a_made_up_crowd_doesnt_fill_the_memory() {
        let mut rate = Rate::new(1, Duration::from_secs(10));
        let start = Instant::now();
        for who in 0..MOST_KNOWN {
            assert!(rate.allow(who, start));
        }
        assert!(!rate.allow(MOST_KNOWN, start));
        assert!(rate.allow(MOST_KNOWN, start + Duration::from_secs(10)));
        assert_eq!(rate.times.len(), 1);
    }
}
