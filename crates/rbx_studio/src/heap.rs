//! How much freed memory glibc's allocator keeps for later.
//!
//! glibc gives every thread that allocates while another holds the lock an
//! arena of its own, up to eight per core, and only ever hands an arena's
//! memory back from its top. The editor allocates on a dozen threads (UI,
//! render, pump, Local Run's session, physics, asset fetches), so on a
//! 16-thread machine a big map's Play held about 880 MB with 360 MB of it
//! live, and closing the place gave back 200 MB while 600 MB of what was
//! left was free. Only glibc has these knobs: elsewhere this does nothing.

#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod imp {
    use std::time::Duration;

    /// Arenas the threads share. Two kept a big map's Play at 735 MB against
    /// 880 with the default, for the same frame times.
    const ARENAS: i32 = 2;

    /// How long after a place closes or a run stops before trimming: the
    /// threads that held the place (the viewport's pump, the session) let
    /// it go on their own time.
    const SETTLE: Duration = Duration::from_secs(2);

    pub(crate) fn limit_arenas() {
        // SAFETY: called before any other thread exists; `mallopt` only sets
        // a tunable.
        unsafe {
            libc::mallopt(libc::M_ARENA_MAX, ARENAS);
        }
    }

    pub(crate) fn trim() {
        // SAFETY: `malloc_trim` only releases free memory; it touches nothing
        // still allocated.
        unsafe {
            libc::malloc_trim(0);
        }
    }

    pub(crate) fn trim_soon() {
        let _ = std::thread::Builder::new()
            .name("heap trim".into())
            .spawn(|| {
                std::thread::sleep(SETTLE);
                trim();
            });
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
mod imp {
    pub(crate) fn limit_arenas() {}
    pub(crate) fn trim() {}
    pub(crate) fn trim_soon() {}
}

/// Caps glibc's arenas; first thing in `main`, before any thread starts.
pub(crate) use imp::limit_arenas;
/// Gives freed memory back to the system now, on this thread.
pub(crate) use imp::trim;
/// [`trim`] a moment from now, once what was just let go of is gone: after a
/// place closes, a run stops, a place finishes opening.
pub(crate) use imp::trim_soon;
