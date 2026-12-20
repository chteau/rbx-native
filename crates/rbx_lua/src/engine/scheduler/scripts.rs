//! Which script each thread and connection belongs to, so a disabled
//! script stops: in Roblox, setting `Enabled` false kills every thread the
//! script started and disconnects every connection it made, and enabling
//! it again runs it fresh.
//!
//! A thread belongs to the script whose thread started it, its main
//! thread first; a connection to the script whose thread made it, and the
//! threads its handler runs in to that script too.

use mlua::thread::ThreadStatus;
use mlua::{Lua, Result, Thread};
use rbx_dom::Ref;

use super::{cancel, engine};

/// The script the running thread belongs to.
pub(crate) fn running_script(lua: &Lua) -> Option<Ref> {
    let thread = lua.current_thread();
    let engine = engine(lua);
    let scheduler = engine.scheduler.borrow();
    scheduler
        .owners
        .iter()
        .chain(&scheduler.spawned)
        .find(|(t, _)| *t == thread)
        .map(|o| o.1)
}

/// Runs `f`, the threads it starts filed under `script`: a handler runs
/// as the script that connected it.
pub(crate) fn as_script<T>(lua: &Lua, script: Option<Ref>, f: impl FnOnce() -> T) -> T {
    let engine = engine(lua);
    let outer = std::mem::replace(&mut engine.scheduler.borrow_mut().adopting, script);
    let out = f();
    engine.scheduler.borrow_mut().adopting = outer;
    out
}

/// Files `thread`, about to start, under the script starting it.
pub(super) fn adopt(lua: &Lua, thread: &Thread) {
    let adopting = engine(lua).scheduler.borrow().adopting;
    let Some(script) = adopting.or_else(|| running_script(lua)) else {
        return;
    };
    let engine = engine(lua);
    let mut scheduler = engine.scheduler.borrow_mut();
    // Pruned as the list doubles, so the cost stays linear.
    if scheduler.spawned.len().is_power_of_two() {
        scheduler
            .spawned
            .retain(|(t, _)| t.status() == ThreadStatus::Resumable);
    }
    scheduler.spawned.push((thread.clone(), script));
}

/// Drops every connection `script` made. Done as the script is disabled,
/// before anything that write sets off fires; its threads stop once the
/// running one yields (see [`stop_script`]).
pub(crate) fn disconnect_script(lua: &Lua, script: Ref) {
    engine(lua)
        .signals
        .borrow_mut()
        .connections
        .retain(|_, list| {
            list.retain(|c| c.script != Some(script));
            !list.is_empty()
        });
}

/// Stops `script`: its threads never resume and its connections are
/// dropped.
pub(crate) fn stop_script(lua: &Lua, script: Ref) -> Result<()> {
    let engine = engine(lua);
    let threads: Vec<Thread> = {
        let mut scheduler = engine.scheduler.borrow_mut();
        let scheduler = &mut *scheduler;
        let mut threads = Vec::new();
        for list in [&mut scheduler.owners, &mut scheduler.spawned] {
            list.retain(|(thread, owner)| {
                let mine = *owner == script;
                if mine {
                    threads.push(thread.clone());
                }
                !mine
            });
        }
        threads
    };
    disconnect_script(lua, script);
    for thread in threads {
        cancel(lua, &thread)?;
    }
    Ok(())
}
