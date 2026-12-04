//! Where [`super::WeakDom::version`] stamps come from: one counter for the
//! whole process, so two DOMs edited apart can never land on the same stamp.

use std::sync::atomic::{AtomicU64, Ordering};

// From 1: a DOM nobody has touched yet keeps the default 0, which every
// empty DOM rightly shares.
static NEXT: AtomicU64 = AtomicU64::new(1);

pub(super) fn next() -> u64 {
    NEXT.fetch_add(1, Ordering::Relaxed)
}
