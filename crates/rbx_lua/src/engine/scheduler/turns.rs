//! A counter in front of the script timeout's interrupt. Luau interrupts on
//! every loop turn and every call, and mlua's own callback sets up error
//! storage and a Rust closure each time: in a tight loop that was most of
//! the time spent.

use std::cell::Cell;
use std::ffi::c_int;
use std::sync::OnceLock;

use mlua::{ffi, Lua};

/// Interrupts between two looks at the clock.
pub(super) const TURNS: u32 = 64;

type Interrupt = unsafe extern "C-unwind" fn(*mut ffi::lua_State, c_int);

/// mlua's interrupt, the same function for every VM.
static LOOK: OnceLock<Interrupt> = OnceLock::new();

thread_local! {
    /// Interrupts left before the next look. One count for all the VMs a
    /// thread runs: it only says how often to look, not at whose clock.
    pub(super) static LEFT: Cell<u32> = const { Cell::new(0) };
}

/// After `Lua::set_interrupt`: has the callback run once in [`TURNS`].
pub(super) fn thin_out(lua: &Lua) {
    LEFT.set(0);
    // SAFETY: only the shared callbacks table is read and written.
    let _ = unsafe {
        lua.exec_raw::<()>((), |state| {
            let callbacks = ffi::lua_callbacks(state);
            if let Some(look) = (*callbacks).interrupt {
                LOOK.get_or_init(|| look);
                (*callbacks).interrupt = Some(count);
            }
        })
    };
}

unsafe extern "C-unwind" fn count(state: *mut ffi::lua_State, gc: c_int) {
    // A GC step is no place to raise an error.
    if gc >= 0 {
        return;
    }
    let left = LEFT.get();
    if left > 0 {
        LEFT.set(left - 1);
        return;
    }
    LEFT.set(TURNS);
    if let Some(look) = LOOK.get() {
        look(state, gc);
    }
}
