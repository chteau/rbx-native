//! What a VM's scripts cost: `debug.profilebegin`/`profileend` scopes for
//! the MicroProfiler-style timeline, the memory categories of
//! `debug.setmemorycategory`, the time spent in Luau per frame, and the
//! sampling ScriptProfiler behind `ScriptProfilerService` (its JSON is the
//! Developer Console's export format, version 2).
//!
//! The sampler hangs off Luau's interrupt, which fires at every call and
//! loop back edge: mlua's own interrupt (the script timeout) is wrapped by
//! `sampler::sample_proc`, which reads the running coroutine's stack (mlua's
//! callback only sees the main thread) and then hands over to it.

mod sampler;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use mlua::{Lua, Value, Variadic};

pub(crate) use sampler::arm;
use sampler::Sampler;

/// One `debug.profilebegin` … `profileend` scope that closed.
#[derive(Clone, Debug, PartialEq)]
pub struct ProfileLabel {
    pub name: String,
    pub start: Instant,
    pub end: Instant,
    /// How many scopes were open around it.
    pub depth: u16,
}

/// The CPU time this thread has used: what a script costs, however long
/// the machine kept it off a core. Elsewhere than Unix and Windows, the
/// wall clock since the first call.
pub fn thread_cpu() -> Duration {
    #[cfg(unix)]
    {
        let mut ts = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: `ts` is a valid timespec to write into.
        if unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) } == 0 {
            return Duration::new(ts.tv_sec as u64, ts.tv_nsec as u32);
        }
    }
    #[cfg(windows)]
    if let Some(cpu) = windows_thread_cpu() {
        return cpu;
    }
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed()
}

/// This thread's cycles (`QueryThreadCycleTime`) over the cycle counter's
/// rate. `GetThreadTimes` only moves in 15.6 ms ticks, too coarse for a
/// frame, and the wall clock counts the time a busy CI runner keeps the
/// thread waiting (FrameOverrun's busy waits read 0.29 for 0.25 there).
#[cfg(windows)]
fn windows_thread_cpu() -> Option<Duration> {
    use windows_sys::Win32::System::Threading::GetCurrentThread;
    use windows_sys::Win32::System::WindowsProgramming::QueryThreadCycleTime;
    let cycles = || {
        let mut cycles = 0u64;
        // SAFETY: the current thread's pseudo handle and a valid u64.
        (unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut cycles) } != 0).then_some(cycles)
    };
    static HZ: std::sync::OnceLock<Option<f64>> = std::sync::OnceLock::new();
    let hz = (*HZ.get_or_init(|| {
        // The counter's rate, from a few short spins against the wall
        // clock: the thread losing the core only lowers a sample, so the
        // highest one is the rate.
        (0..5)
            .filter_map(|_| {
                let (wall, start) = (Instant::now(), cycles()?);
                while wall.elapsed() < Duration::from_millis(2) {}
                Some((cycles()? - start) as f64 / wall.elapsed().as_secs_f64())
            })
            .reduce(f64::max)
            .filter(|hz| *hz > 0.0)
    }))?;
    Some(Duration::from_secs_f64(cycles()? as f64 / hz))
}

/// Roblox's sampling rates: the Developer Console offers 1 KHz (default)
/// and 10 KHz.
pub const DEFAULT_FREQUENCY: u32 = 1000;

/// A VM's profiling state, kept in its app data.
#[derive(Default)]
pub struct Profiler {
    open: Vec<(String, Instant)>,
    labels: Vec<ProfileLabel>,
    category: Option<String>,
    memory_category: Option<String>,
    script_time: Duration,
    /// Script time and `os.clock` read the thread's CPU clock, not the
    /// wall clock (a script-paced run: [`thread_cpu`]).
    pub(crate) cpu_clock: bool,
    sampler: Option<Sampler>,
    /// The last finished session's JSON, for `RequestData` after a stop.
    last: Option<String>,
    /// A running game's VM (a server or client of a run), not edit mode.
    pub(crate) live: bool,
    /// The sampler wraps this VM's interrupt (see `sampler::arm`).
    wrapped: bool,
}

#[derive(Clone)]
struct Shared(Rc<RefCell<Profiler>>);

/// The profiler of `lua`, created on first use.
pub(crate) fn of(lua: &Lua) -> Rc<RefCell<Profiler>> {
    if let Some(shared) = lua.app_data_ref::<Shared>() {
        return shared.0.clone();
    }
    let shared = Rc::new(RefCell::new(Profiler::default()));
    lua.set_app_data(Shared(shared.clone()));
    shared
}

impl Profiler {
    /// The scopes closed since the last call, in the order they closed.
    pub fn take_labels(&mut self) -> Vec<ProfileLabel> {
        std::mem::take(&mut self.labels)
    }

    /// Time spent running Luau since the last call (wall time, or thread
    /// CPU time under the CPU clock).
    pub fn take_script_time(&mut self) -> Duration {
        std::mem::take(&mut self.script_time)
    }

    /// Time spent running Luau since the last [`Self::take_script_time`].
    pub fn script_time(&self) -> Duration {
        self.script_time
    }

    pub(crate) fn add_script_time(&mut self, spent: Duration) {
        self.script_time += spent;
    }

    /// What the threads about to run are, for the sampler's callgraph:
    /// `Heartbeat`, `Stepped`, `Wait`…
    pub(crate) fn set_category(&mut self, name: &str) {
        if self.category.as_deref() != Some(name) {
            self.category = Some(name.to_owned());
        }
    }

    /// The category `debug.setmemorycategory` last set, if any.
    pub fn memory_category(&self) -> Option<&str> {
        self.memory_category.as_deref()
    }

    pub fn profiling(&self) -> bool {
        self.sampler.is_some()
    }

    /// Starts a ScriptProfiler session sampling `frequency` times a
    /// second; a running one starts over.
    pub fn start(&mut self, frequency: u32) {
        self.sampler = Some(Sampler::new(frequency));
    }

    /// Ends the session, keeping its JSON for [`Profiler::data`].
    pub fn stop(&mut self) {
        if let Some(sampler) = self.sampler.take() {
            self.last = Some(sampler.json());
        }
    }

    /// The running session's data so far, else the last one's, else an
    /// empty session: the JSON `OnNewData` carries.
    pub fn data(&self) -> String {
        match (&self.sampler, &self.last) {
            (Some(sampler), _) => sampler.json(),
            (None, Some(last)) => last.clone(),
            (None, None) => Sampler::new(DEFAULT_FREQUENCY).json(),
        }
    }

    /// A fresh resumption starts now: time before it was idle, not script.
    pub(crate) fn resumed(&mut self) {
        if let Some(sampler) = &mut self.sampler {
            sampler.last = Instant::now();
        }
    }
}

/// `debug.traceback`, which names the scripts' frames and not those of the
/// engine's own Luau in between, as Roblox's has none to name.
fn traceback(lua: &Lua, debug: &mlua::Table) -> mlua::Result<()> {
    let native: mlua::Function = debug.get("traceback")?;
    let own = lua.create_function(move |lua, mut args: mlua::MultiValue| {
        let of_thread = matches!(args.front(), Some(Value::Thread(_)));
        let message = match args.get(usize::from(of_thread)) {
            Some(Value::String(message)) => message.to_string_lossy(),
            _ => String::new(),
        };
        if !of_thread {
            // One level more: this function stands between.
            let level = match args.get(1) {
                Some(Value::Integer(level)) => *level + 1,
                Some(Value::Number(level)) => *level as i64 + 1,
                _ => 2,
            };
            let first = args.pop_front().unwrap_or(Value::Nil);
            args = mlua::MultiValue::from_vec(vec![first, Value::Integer(level)]);
        }
        let trace: Value = native.call(args)?;
        let Value::String(text) = &trace else {
            return Ok(trace);
        };
        let text = text.to_string_lossy();
        // The message is the script's own, whatever it looks like.
        let (head, frames) = text.split_at(message.len().min(text.len()));
        let mut kept = crate::engine::scheduler::scripts_only(frames);
        if frames.ends_with('\n') && !kept.is_empty() {
            kept.push('\n');
        }
        lua.create_string(format!("{head}{kept}"))
            .map(Value::String)
    })?;
    debug.set("traceback", own)
}

/// `debug.profilebegin(label)` / `debug.profileend()` and
/// `debug.setmemorycategory(tag)` / `resetmemorycategory()`.
pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let debug: mlua::Table = lua.globals().get("debug")?;
    traceback(lua, &debug)?;
    debug.set(
        "profilebegin",
        lua.create_function(|lua, label: Variadic<Value>| {
            // Measured on a live server (ProfilerApi golden): no label at
            // all has words of its own; a number is taken as text.
            if matches!(label.first(), None | Some(Value::Nil)) {
                return Err(mlua::Error::runtime(
                    "debug.profilebegin(string) parameter must be string, got an unexpected \
                     type. Not opening profile block.",
                ));
            }
            let name = string_arg(&label, "profilebegin")?;
            of(lua).borrow_mut().open.push((name, Instant::now()));
            Ok(())
        })?,
    )?;
    debug.set(
        "profileend",
        lua.create_function(|lua, _: Variadic<Value>| {
            let profiler = of(lua);
            let mut profiler = profiler.borrow_mut();
            if let Some((name, start)) = profiler.open.pop() {
                let depth = profiler.open.len() as u16;
                profiler.labels.push(ProfileLabel {
                    name,
                    start,
                    end: Instant::now(),
                    depth,
                });
            }
            Ok(())
        })?,
    )?;
    debug.set(
        "setmemorycategory",
        lua.create_function(|lua, tag: Variadic<Value>| {
            if matches!(tag.first(), None | Some(Value::Nil)) {
                return Err(mlua::Error::runtime(
                    "missing argument #1 to 'setmemorycategory' (string expected)",
                ));
            }
            let name = string_arg(&tag, "setmemorycategory")?;
            let profiler = of(lua);
            let mut profiler = profiler.borrow_mut();
            crate::leaks::set_memory_category(lua, Some(&name));
            let previous = profiler.memory_category.replace(name);
            drop(profiler);
            Ok(previous.unwrap_or_else(|| script_category(lua)))
        })?,
    )?;
    debug.set(
        "getmemorycategory",
        lua.create_function(|lua, _: Variadic<Value>| {
            let set = of(lua).borrow().memory_category.clone();
            Ok(set.unwrap_or_else(|| script_category(lua)))
        })?,
    )?;
    debug.set(
        "resetmemorycategory",
        lua.create_function(|lua, _: Variadic<Value>| {
            of(lua).borrow_mut().memory_category = None;
            crate::leaks::set_memory_category(lua, None);
            Ok(())
        })?,
    )?;
    Ok(())
}

/// The category before any is set: the running script's name (ProfilerApi:
/// the root `Script`, not a module it required).
fn script_category(lua: &Lua) -> String {
    crate::engine::scheduler::script_frames(lua)
        .last()
        .and_then(|(script, _, _)| script.rsplit('.').next().map(str::to_owned))
        .unwrap_or_default()
}

fn string_arg(args: &[Value], function: &str) -> mlua::Result<String> {
    match args.first() {
        Some(Value::String(s)) => Ok(s.to_string_lossy().to_string()),
        Some(Value::Integer(n)) => Ok(n.to_string()),
        Some(Value::Number(n)) => Ok(n.to_string()),
        other => Err(mlua::Error::runtime(format!(
            "invalid argument #1 to '{function}' (string expected, got {})",
            other.map_or("no value", Value::type_name)
        ))),
    }
}

/// What this process holds, in MB: its resident set, as Studio's
/// `Stats:GetTotalMemoryUsageMb` is its own process's (0 where unknown).
pub fn resident_mb() -> f64 {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let Ok(pid) = sysinfo::get_current_pid() else {
        return 0.0;
    };
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        ProcessRefreshKind::new().with_memory(),
    );
    system
        .process(pid)
        .map_or(0.0, |p| p.memory() as f64 / (1024.0 * 1024.0))
}

/// The system's memory in MB: what a process could still get without
/// swapping (`MemAvailable` on Linux), and the total. Zeros where unknown.
pub fn system_memory_mb() -> (f64, f64) {
    let mut system = sysinfo::System::new();
    system.refresh_memory();
    let mb = |bytes: u64| bytes as f64 / (1024.0 * 1024.0);
    (mb(system.available_memory()), mb(system.total_memory()))
}
