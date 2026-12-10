//! rbx-native addition: what the windows' frames cost, for an app's own
//! frame-time readout. GPUI's `debug_overlay` paints draw times only in a
//! `profiler` build; this counts every build, and splits a frame into its
//! layout and paint (`Window::draw`) and its present (`Window::present`,
//! the platform renderer: building the GPU commands, acquiring the next
//! swapchain image, which is where a vsync wait lands, and presenting).

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

static DRAWS: AtomicU64 = AtomicU64::new(0);
static DRAW_NANOS: AtomicU64 = AtomicU64::new(0);
static PRESENTS: AtomicU64 = AtomicU64::new(0);
static PRESENT_NANOS: AtomicU64 = AtomicU64::new(0);
/// The same four since the process started, never reset: for a reader that
/// must not take the overlay's numbers away from it.
static TOTALS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// Totals since the last [`take_frame_timing`], every window together.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameTiming {
    /// How many times a window laid out and painted.
    pub draws: u64,
    /// Their layout and paint, summed.
    pub draw: Duration,
    /// How many frames reached the platform renderer.
    pub presents: u64,
    /// Their present, summed.
    pub present: Duration,
}

/// The totals so far, and a fresh start.
pub fn take_frame_timing() -> FrameTiming {
    FrameTiming {
        draws: DRAWS.swap(0, Ordering::Relaxed),
        draw: Duration::from_nanos(DRAW_NANOS.swap(0, Ordering::Relaxed)),
        presents: PRESENTS.swap(0, Ordering::Relaxed),
        present: Duration::from_nanos(PRESENT_NANOS.swap(0, Ordering::Relaxed)),
    }
}

/// The totals since the process started, for a reader that diffs two
/// readings rather than taking them ([`take_frame_timing`] resets).
pub fn frame_timing_totals() -> FrameTiming {
    FrameTiming {
        draws: TOTALS[0].load(Ordering::Relaxed),
        draw: Duration::from_nanos(TOTALS[1].load(Ordering::Relaxed)),
        presents: TOTALS[2].load(Ordering::Relaxed),
        present: Duration::from_nanos(TOTALS[3].load(Ordering::Relaxed)),
    }
}

pub(crate) fn drew(took: Duration) {
    TOTALS[0].fetch_add(1, Ordering::Relaxed);
    TOTALS[1].fetch_add(nanos(took), Ordering::Relaxed);
    DRAWS.fetch_add(1, Ordering::Relaxed);
    DRAW_NANOS.fetch_add(nanos(took), Ordering::Relaxed);
}

pub(crate) fn presented(took: Duration) {
    TOTALS[2].fetch_add(1, Ordering::Relaxed);
    TOTALS[3].fetch_add(nanos(took), Ordering::Relaxed);
    PRESENTS.fetch_add(1, Ordering::Relaxed);
    PRESENT_NANOS.fetch_add(nanos(took), Ordering::Relaxed);
}

fn nanos(took: Duration) -> u64 {
    u64::try_from(took.as_nanos()).unwrap_or(u64::MAX)
}
