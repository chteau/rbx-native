//! Which script each thread and connection belongs to, so a script stops
//! as in Roblox, disabled or out of the game: every thread it started that
//! is suspended never resumes and every connection it made is cut, and
//! enabling it or putting it back runs it fresh.
//!
//! A thread belongs to the script whose thread started it, its main
//! thread first; a connection to the script whose thread made it, and the
//! threads its handler runs in to that script too. What a module's own body
//! makes belongs to the module, whoever required it first.

use std::collections::HashMap;

use mlua::thread::ThreadStatus;
use mlua::{Lua, Result, Thread};
use rbx_dom::Ref;

use super::{cancel, engine, AwaitId};

/// Fewer threads than this are never looked through for finished ones.
const FEW: usize = 64;

struct Filed {
    thread: Thread,
    /// `None` for a handler no script connected (the command bar's), which
    /// a script fired: it doesn't become that script's.
    script: Option<Ref>,
    main: bool,
    /// Filing order, so stopping a script goes the same way every run.
    order: u64,
}

/// The thread the scheduler resumed, and the script it belongs to.
#[derive(Clone, Copy)]
pub(super) struct Running {
    thread: usize,
    script: Option<Ref>,
}

#[derive(Default)]
pub(crate) struct Threads {
    /// By address: each entry keeps its thread alive, so none is reused.
    filed: HashMap<usize, Filed>,
    order: u64,
    /// How many may be filed before the finished ones are taken out.
    prune_at: usize,
    /// Coroutines scripts made themselves, while the scheduler has them
    /// waiting, with the script that ran them. They aren't filed for good:
    /// a signal library's idle runner serves every script.
    parked: HashMap<AwaitId, Option<Ref>>,
    /// The threads running a module's body, innermost last.
    loading: Vec<(Thread, Ref)>,
    running: Option<Running>,
    /// Who the next thread started belongs to, while a handler starts.
    adopting: Option<Option<Ref>>,
    /// The scripts the `Destroy` under way stopped.
    stopped: Vec<Ref>,
}

fn address(thread: &Thread) -> usize {
    thread.to_pointer() as usize
}

impl Threads {
    pub(crate) fn file(&mut self, thread: &Thread, script: Option<Ref>, main: bool) {
        if self.filed.len() >= self.prune_at.max(FEW) {
            self.filed.retain(|_, f| {
                !matches!(
                    f.thread.status(),
                    ThreadStatus::Finished | ThreadStatus::Error
                )
            });
            // Doubled, so the cost stays linear.
            self.prune_at = self.filed.len() * 2;
        }
        self.order += 1;
        let filed = Filed {
            thread: thread.clone(),
            script,
            main,
            order: self.order,
        };
        self.filed.insert(address(thread), filed);
    }

    /// Each script's main thread, for those not over yet.
    pub(crate) fn mains(&self) -> Vec<(Thread, Ref)> {
        let mut mains: Vec<&Filed> = self.filed.values().filter(|f| f.main).collect();
        mains.sort_by_key(|f| f.order);
        mains
            .into_iter()
            .filter_map(|f| Some((f.thread.clone(), f.script?)))
            .collect()
    }

    /// Who `thread` was filed under, if it was.
    pub(super) fn owner(&self, thread: &Thread) -> Option<Option<Ref>> {
        self.filed.get(&address(thread)).map(|f| f.script)
    }

    pub(super) fn forget(&mut self, thread: &Thread) {
        self.filed.remove(&address(thread));
        if !self.loading.is_empty() {
            self.loading.retain(|(t, _)| t != thread);
        }
    }

    /// `thread`, the one running, is about to wait on `id`.
    pub(super) fn park(&mut self, id: AwaitId, thread: &Thread) {
        if !self.filed.contains_key(&address(thread)) {
            self.parked.insert(id, self.script_of(address(thread)));
        }
    }

    /// Who the coroutine waiting on `id` runs as; `None` for a filed thread.
    pub(super) fn unpark(&mut self, id: AwaitId) -> Option<Option<Ref>> {
        self.parked.remove(&id)
    }

    /// The script (or module, while its body runs) `thread`, the one
    /// running, belongs to. A coroutine resumed by a script's own code
    /// runs as what resumed it.
    fn script_of(&self, thread: usize) -> Option<Ref> {
        let module = |thread: usize| {
            let mut loading = self.loading.iter().rev();
            loading.find(|(t, _)| address(t) == thread).map(|l| l.1)
        };
        if let Some(module) = module(thread) {
            return Some(module);
        }
        match self.filed.get(&thread) {
            Some(filed) => filed.script,
            None => {
                let running = self.running?;
                module(running.thread).or(running.script)
            }
        }
    }
}

/// The script the running thread belongs to.
pub(crate) fn running_script(lua: &Lua) -> Option<Ref> {
    let thread = address(&lua.current_thread());
    engine(lua).scheduler.borrow().threads.script_of(thread)
}

/// The scheduler is about to resume `thread`; `parked` is what
/// [`Threads::unpark`] gave for it. Gives what [`leave`] puts back.
pub(super) fn enter(lua: &Lua, thread: &Thread, parked: Option<Option<Ref>>) -> Option<Running> {
    let outer = running_script(lua);
    let engine = engine(lua);
    let threads = &mut engine.scheduler.borrow_mut().threads;
    let script = threads.owner(thread).or(parked).unwrap_or(outer);
    let thread = address(thread);
    threads.running.replace(Running { thread, script })
}

pub(super) fn leave(lua: &Lua, thread: &Thread, outer: Option<Running>) {
    let engine = engine(lua);
    let threads = &mut engine.scheduler.borrow_mut().threads;
    threads.running = outer;
    if thread.status() != ThreadStatus::Resumable {
        threads.forget(thread);
    }
}

/// The running thread starts `module`'s body.
pub(in crate::engine) fn module_entered(lua: &Lua, module: Ref) {
    let thread = lua.current_thread();
    let engine = engine(lua);
    let threads = &mut engine.scheduler.borrow_mut().threads;
    threads.loading.push((thread, module));
}

/// The body the running thread started last is over.
pub(in crate::engine) fn module_left(lua: &Lua) {
    let thread = lua.current_thread();
    let engine = engine(lua);
    let loading = &mut engine.scheduler.borrow_mut().threads.loading;
    if let Some(last) = loading.iter().rposition(|(t, _)| *t == thread) {
        loading.remove(last);
    }
}

/// Runs `f`, the thread it starts filed under `script`: a handler runs
/// as the script that connected it.
pub(crate) fn as_script<T>(lua: &Lua, script: Option<Ref>, f: impl FnOnce() -> T) -> T {
    let engine = engine(lua);
    let adopting = Some(script);
    let outer = std::mem::replace(
        &mut engine.scheduler.borrow_mut().threads.adopting,
        adopting,
    );
    let out = f();
    engine.scheduler.borrow_mut().threads.adopting = outer;
    out
}

/// Files `thread`, about to start, under the script starting it.
pub(super) fn adopt(lua: &Lua, thread: &Thread) {
    let engine = engine(lua);
    let adopting = engine.scheduler.borrow_mut().threads.adopting.take();
    let running = running_script(lua);
    let script = adopting.unwrap_or(running);
    if script.or(running).is_some() {
        let threads = &mut engine.scheduler.borrow_mut().threads;
        threads.file(thread, script, false);
    }
}

/// Drops the connections `scripts` made, but for those to the `Destroying`
/// of an instance in `spared`.
fn disconnect(lua: &Lua, scripts: &[Ref], spared: &[Ref]) {
    use crate::engine::signal::Owner;
    let engine = engine(lua);
    engine.signals.borrow_mut().connections.retain(|key, list| {
        let stays = key.event == "Destroying"
            && matches!(&key.owner, Owner::Instance(r) if spared.contains(r));
        if !stays {
            list.retain(|c| !c.script.is_some_and(|s| scripts.contains(&s)));
        }
        !list.is_empty()
    });
}

/// Stops those of `scripts` that run (see [`stop_scripts`]).
pub(crate) fn stop(lua: &Lua, scripts: &[Ref]) -> Result<()> {
    let running: Vec<Ref> = {
        let engine = engine(lua);
        let started = &engine.scheduler.borrow().started;
        let running = scripts.iter().filter(|s| started.contains(s));
        running.copied().collect()
    };
    if running.is_empty() {
        return Ok(());
    }
    stop_scripts(lua, &running, &[])
}

/// Stops `scripts`: their connections are cut and their suspended threads
/// never resume. A thread that is running, the one that destroyed its own
/// script, carries on, and so does what it starts from then on.
///
/// With a `Destroy` under way, `spared` is what it destroys: `Destroying`
/// handlers still run there, and [`set_stopped`] tells which scripts are
/// left to stop again after them.
pub(crate) fn stop_scripts(lua: &Lua, scripts: &[Ref], spared: &[Ref]) -> Result<()> {
    let engine = engine(lua);
    let threads: Vec<Thread> = {
        let mut scheduler = engine.scheduler.borrow_mut();
        let scheduler = &mut *scheduler;
        for script in scripts {
            scheduler.started.remove(script);
        }
        let threads = &mut scheduler.threads;
        if !spared.is_empty() {
            threads.stopped.extend(scripts);
        }
        let mut filed: Vec<&Filed> = threads
            .filed
            .values()
            .filter(|f| f.script.is_some_and(|s| scripts.contains(&s)))
            .collect();
        filed.sort_by_key(|f| f.order);
        let mut parked: Vec<AwaitId> = threads
            .parked
            .iter()
            .filter(|(_, script)| script.is_some_and(|s| scripts.contains(&s)))
            .map(|(id, _)| *id)
            .collect();
        parked.sort_unstable();
        let parked = parked.iter().filter_map(|id| scheduler.waiting.get(id));
        filed
            .into_iter()
            .map(|f| &f.thread)
            .chain(parked)
            .filter(|t| t.status() == ThreadStatus::Resumable)
            .cloned()
            .collect()
    };
    disconnect(lua, scripts, spared);
    for thread in threads {
        cancel(lua, &thread)?;
    }
    Ok(())
}

/// Swaps the list of scripts the `Destroy` under way stopped. Nothing in a
/// VM without an engine.
pub(crate) fn set_stopped(lua: &Lua, stopped: Vec<Ref>) -> Vec<Ref> {
    let engine = lua.app_data_ref::<std::rc::Rc<crate::engine::Engine>>();
    let Some(engine) = engine else {
        return stopped;
    };
    let threads = &mut engine.scheduler.borrow_mut().threads;
    std::mem::replace(&mut threads.stopped, stopped)
}
