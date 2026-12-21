//! rbx-native addition: what the windows' frames cost the UI thread.
//!
//! A host that feeds a view pictures from another thread has no other way
//! to know what showing one costs: the layout, paint and present of the
//! frame it lands in all happen in here, after its own code has returned.
//! Totals since the process started, for whoever reads them to take the
//! difference over the stretch it cares about.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Duration;

static FRAMES: AtomicU64 = AtomicU64::new(0);
static DRAW: AtomicU64 = AtomicU64::new(0);
static PRESENT: AtomicU64 = AtomicU64::new(0);

/// The frames every window has drawn so far, and the time they took.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameTimes {
    /// Frames drawn because something had changed.
    pub frames: u64,
    /// Rendering the views, layout and paint: `Window::draw`.
    pub draw: Duration,
    /// Handing the painted scene to the platform's renderer, the wait for
    /// the display included where the platform waits.
    pub present: Duration,
}

/// The totals so far.
pub fn frame_times() -> FrameTimes {
    FrameTimes {
        frames: FRAMES.load(Relaxed),
        draw: Duration::from_nanos(DRAW.load(Relaxed)),
        present: Duration::from_nanos(PRESENT.load(Relaxed)),
    }
}

pub(crate) fn record(draw: Duration, present: Duration) {
    FRAMES.fetch_add(1, Relaxed);
    DRAW.fetch_add(nanos(draw), Relaxed);
    PRESENT.fetch_add(nanos(present), Relaxed);
}

fn nanos(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}
