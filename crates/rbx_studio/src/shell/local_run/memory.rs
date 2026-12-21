//! A warning while a run goes on and the system is about to run out of
//! memory: the kernel kills the editor without a word when it does, so the
//! Output and the session log say it was coming.

use std::time::{Duration, Instant};

/// How often the system's memory is read.
const EVERY: Duration = Duration::from_secs(5);
/// The least time between two warnings.
const QUIET: Duration = Duration::from_secs(60);
/// Low is under this share of the system's memory available, or under
/// [`LOW_MB`], whichever is more.
const LOW_SHARE: f64 = 0.08;
const LOW_MB: f64 = 1024.0;

#[derive(Default)]
pub(super) struct Watch {
    read: Option<Instant>,
    warned: Option<Instant>,
}

pub(super) fn is_low(available_mb: f64, total_mb: f64) -> bool {
    total_mb > 0.0 && available_mb < (total_mb * LOW_SHARE).max(LOW_MB)
}

impl Watch {
    /// The system's (available, total) MB from `read` when memory is low
    /// and no warning went out in the last minute.
    pub(super) fn check(
        &mut self,
        now: Instant,
        read: impl FnOnce() -> (f64, f64),
    ) -> Option<(f64, f64)> {
        if self.read.is_some_and(|at| now < at + EVERY) {
            return None;
        }
        self.read = Some(now);
        let (available, total) = read();
        if !is_low(available, total) || self.warned.is_some_and(|at| now < at + QUIET) {
            return None;
        }
        self.warned = Some(now);
        Some((available, total))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_is_under_eight_percent_or_a_gigabyte() {
        assert!(!is_low(4000.0, 30000.0));
        assert!(is_low(2300.0, 30000.0));
        assert!(is_low(900.0, 8000.0));
        assert!(!is_low(1100.0, 8000.0));
        // Unknown (a platform that reports nothing) is never low.
        assert!(!is_low(0.0, 0.0));
    }

    /// Low memory warns once, then at most once a minute, and the system
    /// is read every few seconds only.
    #[test]
    fn a_low_reading_warns_once_a_minute() {
        let mut watch = Watch::default();
        let start = Instant::now();
        let low = || (500.0, 16000.0);
        assert_eq!(watch.check(start, || (9000.0, 16000.0)), None);
        assert_eq!(
            watch.check(start + Duration::from_secs(1), || panic!("read too soon")),
            None
        );
        assert_eq!(
            watch.check(start + Duration::from_secs(6), low),
            Some((500.0, 16000.0))
        );
        assert_eq!(watch.check(start + Duration::from_secs(12), low), None);
        assert_eq!(watch.check(start + Duration::from_secs(40), low), None);
        assert!(watch.check(start + Duration::from_secs(70), low).is_some());
    }
}
