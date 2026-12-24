//! Starting a chunk, resuming its threads from the host, cancelling them.

use std::time::Duration;

use mlua::{Function, MultiValue, Table, Value, VmState};
use rbx_dom::WeakDom;

use super::{RunState, Runtime, Step};
use crate::engine::changes::{fire_changes, first_number};
use crate::engine::scheduler::{self, Deadline, Scheduler};
use crate::engine::{engine, frame, signal, Host};
use crate::output::LineKind;

/// How many times one resume fires the changes that event handlers made
/// in turn, before leaving the rest unheard.
const ROUNDS: usize = 8;

/// The time between two of `RunService`'s frame events: Studio's 60 a
/// second.
const FRAME: f64 = 1.0 / 60.0;

/// A resume this close to the next frame takes it: the host sleeps whole
/// milliseconds, and one it missed by a hair would only fire a frame later.
const EARLY: f64 = 0.004;

const TIMEOUT: &str = "Script timeout: exhausted allowed execution time";

impl Runtime {
    /// Queues `source` as a new run: its chunk starts, in a thread of its
    /// own, at the next [`Runtime::resume`]. Threads earlier runs left
    /// waiting keep going, as in Studio's command bar. A chunk that does not
    /// compile fails that resume. Each run starts with no module loaded.
    pub fn start(&mut self, source: &str) {
        let chunk = self.command_env().and_then(|env| {
            self.lua
                .load(source)
                // Studio's name for the bar's chunk: `CommandBar:2: boom`.
                .set_name("=CommandBar")
                .set_environment(env)
                .into_function()
        });
        self.start_call(chunk, MultiValue::new());
    }

    /// Where the bar's chunks keep their globals: one table for every run,
    /// over the frozen built-ins, so `x = 5` in one run is still there in
    /// the next, as in Studio's command bar.
    fn command_env(&self) -> mlua::Result<Table> {
        const KEY: &str = "rbxn.command_env";
        if let Some(env) = self.lua.named_registry_value::<Option<Table>>(KEY)? {
            return Ok(env);
        }
        let env = self.lua.create_table()?;
        let meta = self.lua.create_table()?;
        meta.set("__index", self.lua.globals())?;
        env.set_metatable(Some(meta))?;
        self.lua.set_named_registry_value(KEY, env.clone())?;
        Ok(env)
    }

    /// [`Runtime::start`] for a function already built in this VM, called
    /// with `args` (the test runner's harness).
    pub(crate) fn start_call(&mut self, chunk: mlua::Result<Function>, args: MultiValue) {
        engine(&self.lua).modules.borrow_mut().clear();
        // Each run is a `ChangeHistoryService` recording until it yields.
        super::change_history::set_recording(&self.lua, true);
        let thread = chunk.and_then(|chunk| {
            // The chunk runs under a wrapper, so a chunk that returns
            // `false, x` is not taken for a failed callback (see
            // `scheduler::resume`).
            let main = self
                .lua
                .load("local f = ...; f(select(2, ...))")
                .set_name("=run");
            let thread = self.lua.create_thread(main.into_function()?)?;
            Ok((thread, chunk))
        });
        match thread {
            Ok((thread, chunk)) => {
                self.host.mains.borrow_mut().push(thread.clone());
                let mut call = args;
                call.push_front(Value::Function(chunk));
                engine(&self.lua)
                    .scheduler
                    .borrow_mut()
                    .deferred
                    .push_back((thread, call));
            }
            Err(error) => self.host.fail(error),
        }
    }

    /// Runs what is due on the runtime's clock, a run's chunk, threads
    /// whose wait is over, deferred threads, `RunService`'s frame events
    /// when a frame has passed, then fires the instance events
    /// the DOM changes they made call for, and says what comes next.
    ///
    /// The run gets a fresh time budget (10 seconds) each resume: time spent
    /// sleeping between resumes, or waiting on a download, does not count.
    /// The DOM's change log is read, never drained, so the host still sees
    /// every change a run made.
    pub fn resume(&mut self) -> Step {
        let deadline = Deadline::arm(&self.lua, self.budget);
        let spent = Deadline::spent(deadline);
        self.lua.set_interrupt(move |_| {
            if spent() {
                Err(mlua::Error::runtime(TIMEOUT))
            } else {
                Ok(VmState::Continue)
            }
        });
        let mut seen = self.dom.borrow().changes().len();
        let now = self.host.now();
        let mut ran = scheduler::tick(&self.lua, now).and_then(|()| self.frame(now));
        for _ in 0..ROUNDS {
            if ran.is_err() {
                break;
            }
            let (changes, first) = {
                let dom = self.dom.borrow();
                let fresh = dom.changes()[seen..].to_vec();
                seen += fresh.len();
                let first = first_number(&dom, fresh.len());
                (fresh, first)
            };
            if changes.is_empty() {
                break;
            }
            ran = fire_changes(&self.lua, &changes, Some(first));
        }
        let ran = ran.and_then(|()| crate::server::edit::tell(&self.lua));
        engine(&self.lua).signals.borrow_mut().settle();
        self.lua.remove_interrupt();
        super::change_history::set_recording(&self.lua, false);
        if let Err(error) = ran {
            self.host.output(LineKind::Error, error.to_string());
        }
        let output = std::mem::take(&mut *self.output.borrow_mut());
        let state = self.state();
        let failure = match &state {
            RunState::Failed(mlua::Error::RuntimeError(message)) => Some(message.clone()),
            RunState::Failed(error) => Some(error.to_string()),
            _ => None,
        };
        self.settle_reported(failure, &output);
        Step { output, state }
    }

    /// [`Runtime::resume`] on the host's `dom`, which is the runtime's for
    /// the length of the call only.
    pub fn resume_in(&mut self, dom: &mut WeakDom) -> Step {
        std::mem::swap(dom, &mut self.dom.borrow_mut());
        let step = self.resume();
        std::mem::swap(dom, &mut self.dom.borrow_mut());
        step
    }

    /// Drops every waiting thread, timer and deferred call, and every
    /// connection the runs made: nothing they left behind runs again.
    pub fn cancel(&mut self) {
        let engine = engine(&self.lua);
        *engine.scheduler.borrow_mut() = Scheduler::default();
        signal::disconnect_all(&self.lua);
        self.host.mains.borrow_mut().clear();
        self.last_frame = None;
    }

    /// Fires `RunService`'s frame events if something listens and a frame
    /// has passed since they last did, or since the first connection.
    fn frame(&mut self, now: f64) -> mlua::Result<()> {
        if !frame::listened(&engine(&self.lua)) {
            self.last_frame = None;
            return Ok(());
        }
        let dt = now - *self.last_frame.get_or_insert(now);
        if dt < FRAME - EARLY {
            return Ok(());
        }
        self.last_frame = Some(now);
        let mut ran = Ok(());
        frame::fire(&self.lua, now, dt, |fired| {
            if ran.is_ok() {
                ran = fired;
            }
        });
        ran.and_then(|()| scheduler::run_deferred(&self.lua))
    }

    /// When the next frame is due, while something listens. A connection
    /// made since [`Self::frame`] ran counts its first frame from now.
    fn next_frame(&mut self, now: f64) -> Option<f64> {
        let listened = frame::listened(&engine(&self.lua));
        listened.then(|| *self.last_frame.get_or_insert(now) + FRAME)
    }

    fn state(&mut self) -> RunState {
        let failure = self.host.failure.borrow_mut().take();
        if let Some(error) = failure {
            self.cancel();
            return RunState::Failed(error);
        }
        let now = self.host.now();
        let frame = self.next_frame(now);
        let (due, waiting) = {
            let engine = engine(&self.lua);
            let scheduler = engine.scheduler.borrow();
            (scheduler.next_due(now), scheduler.pending() > 0)
        };
        let wake = |due: f64| Duration::from_secs_f64((due - now).max(0.0));
        match (due, frame) {
            (Some(due), frame) => RunState::Pending {
                wake_in: wake(frame.map_or(due, |frame| frame.min(due))),
            },
            (None, Some(frame)) if waiting => RunState::Pending {
                wake_in: wake(frame),
            },
            (None, frame) => {
                self.host.mains.borrow_mut().clear();
                match frame {
                    Some(frame) => RunState::Listening {
                        wake_in: wake(frame),
                    },
                    None => RunState::Finished,
                }
            }
        }
    }
}
