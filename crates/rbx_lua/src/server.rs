//! A game server's scripts, for `rbx_sim`'s local Run: `Script`s run in
//! their own environments on the shared engine (scheduler, signals,
//! `require`), on a clock the simulation drives frame by frame.
//!
//! The VM knows nothing about physics. It fires what the simulation tells
//! it to (`RunService` steps, `Touched`), hands the DOM changes scripts
//! made back to the simulation, and asks a [`Physics`] for what only the
//! simulation knows (masses) or can do (impulses).

mod authority;
mod chat;
mod csg;
mod curves;
mod faults;
pub use faults::install as install_test_api;
mod hooks;
pub(crate) use hooks::wait_for_child;
mod input;
mod pathfinding;
pub use pathfinding::{PathRequest, Waypoint};
mod query;
mod remote;
mod report;
mod services;
mod styles;
pub(crate) mod terrain;
#[cfg(test)]
mod tests;
mod tween;

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::{Duration, Instant};

use mlua::chunk::Compiler;
use mlua::{Function, IntoLua, Lua, MultiValue, Table, VmState};
use rbx_dom::{CFrameData, Change, Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use crate::ctx::Ctx;
use crate::engine::changes::{fire_changes, first_number};
use crate::engine::events::{self, instance_key};
use crate::engine::signal::{self, Owner, SignalKey};
use crate::engine::{self, engine, scheduler, Engine, Host};
use crate::hooks::HookSlot;
use crate::instance::tree::full_name;
use crate::instance::LuaInstance;
use crate::log_history::{LogHistory, MessageType};
use crate::output::{LineKind, Output};
pub use crate::plugin::api::Arg;
use crate::runtime::{install_globals, install_require, install_shared};
use crate::LuaError;

pub use chat::ChatLine;
pub use hooks::CollisionGroups;
pub use input::VirtualInput;
pub use query::{QueryFilter, QueryHit, QueryShape};
pub use remote::{decode_all, encode_args, Caller, Outgoing, Packet, To, Wire};
pub(crate) use services::product_info;
pub use services::snapshot::{Stores, StoresRestored};
pub use services::{
    measure_text, set_text_measure, web_cache_file, Arrival, AssetOwners, AssetSource, Creators,
    Device, LiveData, Notice, PurchasePrompt, Services, SignedWeb, StreamRequest, TeleportRequest,
    TextMeasure, UserSettings, WebSession,
};
pub use terrain::{voxels as terrain_voxels, TerrainOp, TerrainReply};

/// Roblox's message for a script that ran too long without yielding.
const TIMEOUT: &str = "Script timeout: exhausted allowed execution time";

const LEGACY_WAIT: &str = r#"
local wait, delay = ...
local function legacyDelay(seconds, f)
    local started = time()
    delay(math.max(tonumber(seconds) or 0, 0.03), function()
        f(time() - started, elapsedTime())
    end)
end
return function(seconds)
    return wait(math.max(tonumber(seconds) or 0, 0.03))
end, legacyDelay, function(f)
    legacyDelay(0, f)
end
"#;

/// How many times one call fires the changes event handlers made in turn.
const ROUNDS: usize = 8;

/// The registry list of `game:BindToClose` functions (and, once closing,
/// its `pending` count).
pub(crate) const BIND_TO_CLOSE: &str = "rbxn.bind_to_close";

/// Starts each BindToClose function on its own thread; an error is
/// reported once it has counted as returned.
const CLOSE: &str = r#"
return function(functions)
	functions.pending = #functions
	for _, f in ipairs(functions) do
		task.spawn(function()
			local ok, message = pcall(f)
			functions.pending -= 1
			if not ok then
				error(message, 0)
			end
		end)
	end
end
"#;

/// What the VM asks the physics simulation.
pub trait Physics {
    /// `BasePart:GetMass()` / `BasePart.Mass`.
    fn mass(&self, part: Ref) -> Option<f64>;
    /// `BasePart.AssemblyMass`.
    fn assembly_mass(&self, part: Ref) -> Option<f64>;
    /// `ApplyImpulse` (`angular: false`) / `ApplyAngularImpulse`, applied
    /// at the next physics step.
    fn apply_impulse(&self, part: Ref, impulse: [f64; 3], angular: bool);

    /// `Workspace:GetNumAwakeParts()`: the unanchored parts not asleep.
    fn awake_parts(&self) -> usize {
        0
    }

    /// A `MeshPart` made at runtime: its geometry, `vertices` centred on
    /// the part's origin, for collision.
    fn register_mesh(&self, _part: Ref, _vertices: Vec<[f32; 3]>, _triangles: Vec<[u32; 3]>) {}

    /// A `Terrain` voxel edit or read.
    fn terrain(&self, _op: TerrainOp) -> Result<TerrainReply, String> {
        Err("Terrain is not simulated here".to_owned())
    }

    /// `WorldRoot:Raycast`: the nearest hit along `direction` (its whole
    /// length) from `origin`.
    fn raycast(
        &self,
        _origin: [f64; 3],
        _direction: [f64; 3],
        _filter: &QueryFilter,
    ) -> Option<QueryHit> {
        None
    }

    /// `Blockcast`, `Spherecast`, `Shapecast`: `shape` moved from `from`
    /// along `direction`.
    fn shapecast(
        &self,
        _shape: &QueryShape,
        _from: &CFrameData,
        _direction: [f64; 3],
        _filter: &QueryFilter,
    ) -> Option<QueryHit> {
        None
    }

    /// `GetPartBoundsIn*` (`exact: false`) and `GetPartsInPart`
    /// (`exact: true`).
    fn overlap(
        &self,
        _shape: &QueryShape,
        _at: &CFrameData,
        _exact: bool,
        _filter: &QueryFilter,
    ) -> Vec<Ref> {
        Vec::new()
    }

    /// Whether the simulation answers `class:key(...)` (a Humanoid's
    /// `MoveTo`, a player's `LoadCharacter`, ...) through [`Physics::call`].
    fn engine_method(&self, _class: &str, _key: &str) -> bool {
        false
    }

    /// Whether `class.key` is a signal the simulation fires
    /// ([`Event::Signal`] or [`CallReply::fire`]).
    fn engine_signal(&self, _class: &str, _key: &str) -> bool {
        false
    }

    /// `referent:method(args)` for a method [`Physics::engine_method`]
    /// claimed (`args` without the instance itself).
    fn call(
        &self,
        _referent: Ref,
        _class: &str,
        method: &str,
        _args: Vec<Arg>,
    ) -> Result<CallReply, String> {
        Err(format!("{method} is not a valid member"))
    }

    /// An engine property read the simulation answers live (a player's
    /// `Character`, `Players.LocalPlayer`), `None` for the DOM's value.
    /// A method whose first argument names a signal it returns, as
    /// `<method>:<argument>` (`AnimationTrack:GetMarkerReachedSignal`).
    fn signal_method(&self, _class: &str, _key: &str) -> bool {
        false
    }

    fn engine_property(&self, _referent: Ref, _class: &str, _key: &str) -> Option<Arg> {
        None
    }

    /// A script's write of `class.key` the simulation changes on the way in
    /// (a Humanoid's `Health` above `MaxHealth`): the value to store
    /// instead, `None` to store it as given.
    fn engine_write(&self, _referent: Ref, _class: &str, _key: &str, _value: &Arg) -> Option<Arg> {
        None
    }

    /// `BasePart:GetNetworkOwner()`: the owning player, `None` for the
    /// server; `Err` with Roblox's message for an anchored assembly.
    fn network_owner(&self, _part: Ref) -> Result<Option<Ref>, String> {
        Ok(None)
    }

    /// `SetNetworkOwner(player)` (`None`: the server) and
    /// `SetNetworkOwnershipAuto()` (`auto`).
    fn set_network_owner(
        &self,
        _part: Ref,
        _owner: Option<Ref>,
        _auto: bool,
    ) -> Result<(), String> {
        Ok(())
    }

    /// `GetNetworkOwnershipAuto()`.
    fn network_ownership_auto(&self, _part: Ref) -> Result<bool, String> {
        Ok(true)
    }

    /// `RunService:GetPredictionStatus(instance)`, an `Enum.PredictionStatus`
    /// value: `None` (2) outside Server Authority.
    fn prediction_status(&self, _instance: Ref) -> u32 {
        2
    }

    /// `RunService:SetPredictionMode(instance, mode)`, `mode` an
    /// `Enum.PredictionMode` value.
    fn set_prediction_mode(&self, _instance: Ref, _mode: u32) -> Result<(), String> {
        Ok(())
    }

    /// `child` moved from `old` to `new`, as its events fire: the signals
    /// the engine adds, fired just before its `AncestryChanged`
    /// (`after: false`; a tool's `Unequipped`) or after its
    /// `Changed:Parent` (`after: true`; a tool's `Equipped`).
    fn reparented(
        &self,
        _child: Ref,
        _old: Option<Ref>,
        _new: Option<Ref>,
        _after: bool,
    ) -> Vec<(Ref, String, Vec<Arg>)> {
        Vec::new()
    }

    /// A script wrote `class.key`: the signals that fire for it before the
    /// next line (a team's `PlayerAdded` for a player's `TeamColor`).
    fn property_written(
        &self,
        _referent: Ref,
        _class: &str,
        _key: &str,
    ) -> Vec<(Ref, String, Vec<Arg>)> {
        Vec::new()
    }
}

/// What a [`Physics::call`] returns, and the signals it fires before it
/// returns, in order (`LoadCharacter`'s `CharacterRemoving`,
/// `CharacterAdded`, ... run before the call's next line).
#[derive(Debug, Default)]
pub struct CallReply {
    pub values: Vec<Arg>,
    pub fire: Vec<(Ref, String, Vec<Arg>)>,
    /// A method to call next, once `fire`'s handlers have run, with the
    /// same arguments: a call that must let scripts see a state between two
    /// steps (`LoadCharacter`'s `CharacterRemoving` before the old
    /// character goes).
    pub and_then: Option<String>,
}

impl CallReply {
    pub fn value(value: Arg) -> Self {
        CallReply {
            values: vec![value],
            ..CallReply::default()
        }
    }
}

/// Something the simulation tells the scripts happened.
#[derive(Debug, Clone)]
pub enum Event {
    /// A `RunService` signal with its number arguments.
    RunService(&'static str, Vec<f64>),
    /// `part.Touched(other)`.
    Touched { part: Ref, other: Ref },
    /// `part.TouchEnded(other)`.
    TouchEnded { part: Ref, other: Ref },
    /// `owner[name]` fired with `args` (a Humanoid's `StateChanged`, ...).
    Signal {
        owner: Ref,
        name: String,
        args: Vec<Arg>,
    },
}

/// Marks a VM that runs a place, frame after frame, as its app data.
pub(crate) struct Playing;

struct ServerHost {
    output: Rc<RefCell<Output>>,
    now: Cell<f64>,
    next_id: Cell<u32>,
    physics: Rc<dyn Physics>,
    /// This VM's DataModel's `GetLogHistory`: every line its scripts and
    /// the engine output, which `LogService.MessageOut` fires for too.
    history: LogHistory,
    /// How many of the history's lines `MessageOut` has gone through.
    fired: Cell<u64>,
}

impl ServerHost {
    /// Fires `LogService.MessageOut` (message, `Enum.MessageType`, context)
    /// for each line output since the last call; nothing when no script
    /// asked for `LogService`. What the handlers print is not fired again.
    fn fire_logs(&self, lua: &Lua) -> mlua::Result<()> {
        let lines = self.history.since(self.fired.get());
        if lines.is_empty() {
            return Ok(());
        }
        let log = {
            let ctx = engine(lua).ctx.clone();
            let dom = ctx.dom();
            dom.root_refs()
                .iter()
                .copied()
                .find(|r| dom.get(*r).is_some_and(|i| i.class() == "LogService"))
        };
        let mut fired = Ok(());
        if let Some(log) = log {
            let key = instance_key(log, "MessageOut");
            // A script error's stack comes as lines of its own, each a
            // `MessageInfo`, after the message alone (Studio 0.751). An
            // engine error keeps its stack in the message (the
            // ScriptLimits golden's `defer_logs`).
            let split = lines.into_iter().flat_map(|line| {
                if line.kind != MessageType::Error || line.message.contains("\n    Stack Begin") {
                    return vec![(line.message, line.kind)];
                }
                let (message, frames) = engine::thread_error::split(&line.message);
                if frames.is_empty() {
                    return vec![(line.message, line.kind)];
                }
                let info = |text: String| (text, MessageType::Info);
                let mut out = vec![(message.to_owned(), line.kind), info("Stack Begin".into())];
                out.extend(frames.iter().map(|(script, at, name)| {
                    info(match name {
                        Some(name) => format!("Script '{script}', Line {at} - function {name}"),
                        None => format!("Script '{script}', Line {at}"),
                    })
                }));
                out.push(info("Stack End".into()));
                out
            });
            for (message, kind) in split {
                // Studio passes a third argument, the line's structured-log
                // context: an empty table for a plain line.
                let args = [Arg::String(message), kind.arg(), Arg::Table(Vec::new())];
                fired = signal::fire(lua, &key, &args);
                if fired.is_err() {
                    break;
                }
            }
        }
        self.fired.set(self.history.pushed());
        fired
    }
}

impl Host for ServerHost {
    fn now(&self) -> f64 {
        self.now.get()
    }

    fn set_now(&self, now: f64) {
        self.now.set(now);
    }

    fn frame_clock(&self) -> bool {
        true
    }

    /// The SignalBehavior golden: A, B connected, then a `Wait` W, then C,
    /// fire as `C W B A`.
    fn newest_first(&self) -> bool {
        true
    }

    fn next_id(&self) -> u32 {
        self.next_id.set(self.next_id.get() + 1);
        self.next_id.get()
    }

    fn output(&self, kind: LineKind, text: String) {
        self.history.push(kind.into(), text.clone());
        self.output.borrow_mut().push_text(kind, text);
    }

    fn log_history(&self) -> Option<LogHistory> {
        Some(self.history.clone())
    }

    fn reparented(
        &self,
        child: Ref,
        old: Option<Ref>,
        new: Option<Ref>,
        after: bool,
    ) -> Vec<(Ref, String, Vec<Arg>)> {
        self.physics.reparented(child, old, new, after)
    }
}

/// The server's Luau VM over a DOM shared with the simulation.
pub struct ServerVm {
    lua: Lua,
    dom: Rc<RefCell<WeakDom>>,
    output: Rc<RefCell<Output>>,
    host: Rc<ServerHost>,
    groups: Rc<RefCell<CollisionGroups>>,
    /// Scripts already started, so a script is never run twice.
    started: RefCell<BTreeSet<Ref>>,
    /// How much of the DOM's change log has had its events fired.
    fired: Rc<Cell<usize>>,
    client: Rc<Cell<bool>>,
    remotes: remote::Shared,
    chat: chat::Chat,
    loaded: Rc<Cell<bool>>,
    services: Rc<services::Runtime>,
    styles: styles::Shared,
    budget: Duration,
}

impl ServerVm {
    pub fn new(
        dom: Rc<RefCell<WeakDom>>,
        database: ReflectionDatabase,
        physics: Rc<dyn Physics>,
    ) -> Result<Self, LuaError> {
        let output = Rc::new(RefCell::new(Output::default()));
        let ctx = Ctx::new(dom.clone(), Rc::new(database), output.clone());
        let host = Rc::new(ServerHost {
            output: output.clone(),
            now: Cell::new(0.0),
            next_id: Cell::new(0),
            physics: physics.clone(),
            history: LogHistory::default(),
            fired: Cell::new(0),
        });
        ctx.record_log(host.history.clone());
        let groups = Rc::new(RefCell::new(CollisionGroups::default()));
        let lua = crate::luau::new_vm();
        // See `Runtime::build`: DOM-backed globals and `pcall`/`xpcall` must
        // not be import-cached. Local names are kept (debug level 2) so the
        // leak finder can read a waiting thread's locals; nothing a script
        // can see changes with them.
        lua.set_compiler(
            Compiler::new()
                .set_debug_level(2)
                .set_mutable_globals([
                    "game",
                    "workspace",
                    "Workspace",
                    "script",
                    "pcall",
                    "xpcall",
                ])
                .set_disabled_builtins(crate::datatypes::BUFFER_VECTOR_BUILTINS),
        );
        let fired = Rc::new(Cell::new(0));
        let client = Rc::new(Cell::new(false));
        let remotes = remote::Shared::default();
        let chat = chat::Chat {
            remotes: remotes.clone(),
            client: client.clone(),
            log: Rc::default(),
        };
        let loaded = Rc::new(Cell::new(true));
        let services = services::Runtime::new(client.clone(), physics.clone(), remotes.clone());
        let styles = styles::Shared::default();
        lua.set_app_data(HookSlot(Rc::new(hooks::ServerHooks {
            physics,
            groups: groups.clone(),
            fired: fired.clone(),
            mark: Cell::new(usize::MAX),
            client: client.clone(),
            remotes: remotes.clone(),
            chat: chat.clone(),
            loaded: loaded.clone(),
            services: services.clone(),
            styles: styles.clone(),
        })));
        install_globals(&lua, &ctx)?;
        lua.set_app_data(Playing);
        // `loadstring` is off for a place's scripts unless its
        // `ServerScriptService.LoadStringEnabled` is on, and always on a
        // client; a Command Bar line keeps it.
        {
            let plain: Function = lua.globals().get("loadstring")?;
            let (client, ctx) = (client.clone(), ctx.clone());
            let guarded = lua.create_function(move |lua, args: MultiValue| {
                let enabled = || {
                    let dom = ctx.dom();
                    dom.root_refs()
                        .iter()
                        .filter_map(|r| dom.get(*r))
                        .find(|i| i.class() == "ServerScriptService")
                        .is_some_and(|i| {
                            matches!(
                                i.properties().get("LoadStringEnabled"),
                                Some(Variant::Bool(true))
                            )
                        })
                };
                if hooks::running(lua, false) == hooks::Running::Game
                    && (client.get() || !enabled())
                {
                    return Err(mlua::Error::runtime("loadstring() is not available"));
                }
                plain.call::<MultiValue>(args)
            })?;
            lua.globals().raw_set("loadstring", guarded)?;
            // `settings()` is Studio's, for plugins.
            let settings = lua.create_function(|_, _: MultiValue| -> mlua::Result<()> {
                Err(mlua::Error::runtime(crate::unreleased::lacking(
                    "call", "settings", "Plugin",
                )))
            })?;
            lua.globals().raw_set("settings", settings)?;
        }
        lua.globals().set(
            "printidentity",
            crate::runtime::printidentity(&lua, &ctx, 2)?,
        )?;
        engine::install(&lua, Engine::new(ctx, host.clone()))?;
        install_require(&lua)?;
        // The legacy `wait` never takes less than two 60 Hz frames on a
        // real server (the TaskTiming golden: `wait()` = 2 heartbeats,
        // 0.033 s); `task.wait` has no such floor.
        // The legacy `delay` and `spawn` share that floor and call their
        // function with the time waited and the game's time (ScriptLimits:
        // `spawn` runs 2 heartbeats later with 2 numbers, `delay(0)` too).
        let task: Table = lua.globals().get("task")?;
        let (wait, delay, spawn): (mlua::Function, mlua::Function, mlua::Function) =
            lua.load(LEGACY_WAIT).set_name("=wait").call((
                task.get::<mlua::Function>("wait")?,
                task.get::<mlua::Function>("delay")?,
            ))?;
        lua.globals().set("wait", wait)?;
        lua.globals().set("delay", delay)?;
        lua.globals().set("spawn", spawn)?;
        let runtime = services.clone();
        lua.globals().set(
            "UserSettings",
            lua.create_function(move |lua, ()| services::user_settings(lua, &runtime))?,
        )?;
        lua.sandbox(true)?;
        install_shared(&lua)?;
        crate::profiler::of(&lua).borrow_mut().live = true;
        Ok(ServerVm {
            lua,
            dom,
            output,
            host,
            groups,
            started: RefCell::default(),
            fired,
            client,
            remotes,
            chat,
            loaded,
            services,
            styles,
            budget: Duration::from_secs(10),
        })
    }

    /// How long one resumption of a script may run before it dies (10 s,
    /// Studio's default). Tests raise it: it is the one wall clock a run
    /// reads, and a loaded machine can take that long on a heavy test.
    pub fn set_script_timeout(&mut self, timeout: Duration) {
        self.budget = timeout;
    }

    /// Measures script time, and the `os.clock` scripts read, on this
    /// thread's CPU clock instead of the wall clock, so being descheduled
    /// mid-script costs nothing (a script-paced run).
    pub fn set_cpu_clock(&self, on: bool) -> Result<(), LuaError> {
        crate::profiler::of(&self.lua).borrow_mut().cpu_clock = on;
        if !on || self.lua.named_registry_value::<bool>("rbxn.cpu_clock")? {
            return Ok(());
        }
        let os: Table = self.lua.globals().get("os")?;
        let wall: Function = os.get("clock")?;
        os.set_readonly(false);
        os.set(
            "clock",
            self.lua.create_function(move |lua, ()| {
                if crate::profiler::of(lua).borrow().cpu_clock {
                    Ok(crate::tape::clock(lua, || {
                        crate::profiler::thread_cpu().as_secs_f64()
                    }))
                } else {
                    wall.call::<f64>(())
                }
            })?,
        )?;
        os.set_readonly(true);
        self.lua.set_named_registry_value("rbxn.cpu_clock", true)?;
        Ok(())
    }

    /// Reads the clock, randomness and the web's answers through `tape`
    /// (Local Run's record and replay), from before the first script.
    pub fn set_tape(&self, tape: crate::tape::Tape) -> Result<(), LuaError> {
        crate::tape::install(&self.lua, tape)
    }

    /// The VM itself, for a host that runs its own code in it (Local Run's
    /// integration specs).
    pub fn lua(&self) -> &Lua {
        &self.lua
    }

    /// Queues `function(args)` on a thread of its own, to run at the next
    /// [`ServerVm::resume`] as a script's body would.
    pub fn spawn(&self, function: Function, args: MultiValue) -> Result<(), LuaError> {
        let thread = self.lua.create_thread(function)?;
        engine(&self.lua)
            .scheduler
            .borrow_mut()
            .deferred
            .push_back((thread, args));
        Ok(())
    }

    /// What scripts printed that [`ServerVm::take_output`] has not taken.
    pub fn pending_output(&self) -> Rc<RefCell<Output>> {
        self.output.clone()
    }

    /// This VM's profiling: `debug.profilebegin` scopes, time in Luau, the
    /// ScriptProfiler session.
    pub fn profiler(&self) -> Rc<RefCell<crate::profiler::Profiler>> {
        crate::profiler::of(&self.lua)
    }

    /// The Lua heap in bytes.
    pub fn heap_bytes(&self) -> usize {
        self.lua.used_memory()
    }

    /// Keeps the leak finder's tracking on for another second (see
    /// [`crate::leaks`]).
    pub fn leak_keep_alive(&self) {
        crate::leaks::keep_alive(&self.lua);
    }

    /// After a step: the leak finder's sample, when tracking and one is due.
    pub fn leak_tick(&self) {
        crate::leaks::tick(&self.lua, self.host.now.get());
    }

    /// A leak finder sample taken now.
    pub fn leak_sample(&self) -> crate::leaks::Sample {
        crate::leaks::sample(&self.lua, self.host.now.get())
    }

    /// The leak finder's tracker, once it was ever kept alive.
    pub fn leak_tracker(&self) -> Option<Rc<RefCell<crate::leaks::Tracker>>> {
        crate::leaks::tracker(&self.lua)
    }

    /// The web service requests scripts made so far, by kind: a DataStore
    /// call by its request type's budget (`GetAsync`, `SetIncrementAsync`,
    /// ...), every MemoryStoreService call as `MemoryStore`.
    pub fn web_requests(&self) -> std::collections::BTreeMap<String, u64> {
        self.services.requests.borrow().clone()
    }

    /// A path as `PathfindingService:ComputeAsync` would find it over this
    /// VM's world, `None` when there's no way.
    pub fn find_path(&self, request: &PathRequest) -> Option<Vec<Waypoint>> {
        let ctx = engine(&self.lua).ctx.clone();
        pathfinding::compute(self.services.physics.as_ref(), &ctx, request)
    }

    /// Sends `packet` to the server as this client's scripts would.
    pub fn send_to_server(&self, packet: Packet) {
        let at = engine(&self.lua).ctx.dom().mutations();
        self.remotes.borrow_mut().outbox.push(Outgoing {
            to: To::Server,
            packet,
            at,
            caller: None,
        });
    }

    /// Makes this VM a client's: `RunService:IsClient()` is true and
    /// `IsServer()` false, `RunService:BindToRenderStep`,
    /// `UserInputService` and `ContextActionService` work, and remotes go
    /// to the server.
    pub fn set_client(&self, on: bool) {
        self.client.set(on);
    }

    /// `game:IsLoaded()`. Turning it on fires `game.Loaded`.
    pub fn set_loaded(&mut self, on: bool) -> Vec<Change> {
        let was = self.loaded.replace(on);
        if !on || was {
            return Vec::new();
        }
        self.guarded(|lua| {
            signal::fire(
                lua,
                &SignalKey::new(Owner::Service("DataModel"), "Loaded"),
                &[],
            )
        })
    }

    /// Fires the instance events for DOM changes made from outside (a
    /// replicated change) and returns what their handlers changed.
    pub fn flush_changes(&mut self) -> Vec<Change> {
        self.guarded_from(0, |_| Ok(()))
    }

    /// The class and name a destroyed instance had.
    pub fn tombstone(&self, referent: Ref) -> Option<(String, String)> {
        engine(&self.lua).ctx.tombstone(referent)
    }

    /// The remote packets scripts sent since the last call, in order.
    pub fn take_outgoing(&self) -> Vec<Outgoing> {
        std::mem::take(&mut self.remotes.borrow_mut().outbox)
    }

    /// Notes the script line of every remote call and keeps the
    /// `UnreliableRemoteEvent` calls dropped for their size (see
    /// [`ServerVm::take_oversized`]), for the Remote inspector. Off, the
    /// remotes cost nothing more.
    pub fn trace_remotes(&self, on: bool) {
        let mut remotes = self.remotes.borrow_mut();
        remotes.trace = on;
        if !on {
            remotes.oversized.clear();
        }
    }

    /// The `UnreliableRemoteEvent` calls dropped for a payload over the
    /// 1000 byte limit since the last call, while traced.
    pub fn take_oversized(&self) -> Vec<Outgoing> {
        std::mem::take(&mut self.remotes.borrow_mut().oversized)
    }

    /// A packet from the other side: `from` is the player whose client
    /// sent it (`None` from the server). Listeners and callbacks run now;
    /// events for a remote nobody listens to yet wait for a listener.
    pub fn receive(&mut self, from: Option<Ref>, packet: Packet) -> Vec<Change> {
        if matches!(packet, Packet::Chat { .. }) {
            let chat = self.chat.clone();
            return self.guarded(move |lua| chat::receive(lua, &chat, from, packet));
        }
        if matches!(packet, Packet::Drag { .. }) {
            let services = self.services.clone();
            return self.guarded(move |lua| services::receive_drag(lua, &services, from, packet));
        }
        let remotes = self.remotes.clone();
        let client = self.client.get();
        self.guarded(move |lua| remote::receive(lua, &remotes, client, from, packet))
    }

    /// The start of a frame's input: `GetMouseDelta` counts from zero.
    pub fn input_frame(&mut self) -> Vec<Change> {
        self.guarded(input::frame)
    }

    /// Hands one input the engine wrote into `input` (an `InputObject`) to
    /// the game as a client does: the bound actions first (none when the
    /// GUI already `processed` it), then `uis`'s `signal` (`InputBegan`,
    /// `InputChanged` or `InputEnded`) with whether either took it.
    pub fn input(
        &mut self,
        input: Ref,
        uis: Ref,
        signal_name: &str,
        processed: bool,
    ) -> Vec<Change> {
        self.input_with(input, uis, signal_name, None, processed)
    }

    /// [`ServerVm::input`], then `also` (a touch's `TouchStarted`, a
    /// sensor's `DeviceGravityChanged`) with that signal's own arguments.
    /// `LastInputTypeChanged` goes first when the input changed the type.
    pub fn input_with(
        &mut self,
        input: Ref,
        uis: Ref,
        signal_name: &str,
        also: Option<&str>,
        processed: bool,
    ) -> Vec<Change> {
        let services = self.services.clone();
        self.guarded(|lua| {
            let (processed, changed) = input::dispatch(lua, input, processed)?;
            let ctx = engine(lua).ctx.clone();
            if changed {
                let kind = ctx
                    .dom()
                    .get(input)
                    .and_then(|i| i.properties().get("UserInputType").cloned());
                if let Some(rbx_dom::Variant::Enum(kind)) = kind {
                    let item = ctx
                        .database()
                        .enum_name("UserInputType", kind)
                        .unwrap_or_default()
                        .to_owned();
                    signal::fire(
                        lua,
                        &instance_key(uis, "LastInputTypeChanged"),
                        &[Arg::Enum {
                            enum_name: "UserInputType".into(),
                            item,
                        }],
                    )?;
                }
            }
            let object = LuaInstance::new(input, ctx).into_lua(lua)?;
            services::client_input(lua, &services, object, processed)?;
            signal::fire(
                lua,
                &instance_key(uis, signal_name),
                &[Arg::Instance(input), Arg::Bool(processed)],
            )?;
            if let Some(also) = also {
                let args = input::also(lua, also, input, processed)?;
                signal::fire_values(lua, &instance_key(uis, also), args)?;
            }
            Ok(())
        })
    }

    /// A gamepad (`pad` 1 to 8) plugged in or out: `uis`'s
    /// `GamepadConnected`/`GamepadDisconnected` when that changed it.
    pub fn gamepad(&mut self, uis: Ref, pad: u8, connected: bool) -> Vec<Change> {
        self.guarded(|lua| {
            if !input::gamepad(lua, pad, connected)? {
                return Ok(());
            }
            let name = if connected {
                "GamepadConnected"
            } else {
                "GamepadDisconnected"
            };
            signal::fire(
                lua,
                &instance_key(uis, name),
                &[Arg::Enum {
                    enum_name: "UserInputType".into(),
                    item: format!("Gamepad{pad}"),
                }],
            )
        })
    }

    /// What scripts' `VirtualInput`s sent since the last call.
    pub fn take_virtual_input(&mut self) -> Vec<VirtualInput> {
        let mut sent = Vec::new();
        self.guarded(|lua| {
            sent = input::take_virtual(lua)?;
            Ok(())
        });
        sent
    }

    /// A client's render step: the `BindToRenderStep` callbacks in priority
    /// order, then `RenderStepped` and `PreRender` (Studio 0.751 runs them
    /// in that order).
    pub fn render_step(&mut self, dt: f64) -> Vec<Change> {
        self.guarded(|lua| {
            input::render(lua, dt)?;
            for name in ["RenderStepped", "PreRender"] {
                signal::fire(
                    lua,
                    &SignalKey::new(Owner::Service("RunService"), name),
                    &[Arg::Number(dt)],
                )?;
            }
            Ok(())
        })
    }

    /// The editor's chat bar: this client's player says `text` in the
    /// general channel, as `TextChannel:SendAsync` would.
    pub fn chat_say(&mut self, text: &str) -> Vec<Change> {
        let chat = self.chat.clone();
        let text = text.to_owned();
        self.guarded(move |lua| chat::say(lua, &chat, &text))
    }

    /// The emotes menu's pick: `humanoid` plays its description's emote
    /// `name` (see `services/avatar.luau`).
    pub fn play_emote(&mut self, humanoid: Ref, name: &str) -> Vec<Change> {
        let services = self.services.clone();
        let name = name.to_owned();
        self.guarded(move |lua| services::play_emote(lua, &services, humanoid, &name))
    }

    /// The chat messages this client showed since the last call.
    pub fn take_chat(&self) -> Vec<ChatLine> {
        std::mem::take(&mut self.chat.log.borrow_mut())
    }

    /// Steps every playing tween `dt` seconds (their writes and
    /// `Completed`).
    pub fn tween_step(&mut self, dt: f64) -> Vec<Change> {
        self.guarded(|lua| tween::step(lua, dt))
    }

    /// Where this server's DataStores live, whether Studio's API access is
    /// on, which servers it shares them and messages with.
    pub fn set_services(&self, config: Services) {
        self.services.configure(config);
    }

    /// The player's own settings (`UserSettings()`, the Escape menu's).
    /// They land on `UserSettings().GameSettings`, `GuiService`'s
    /// preferences and the local player's `LocaleId` (each firing its
    /// `Changed`), and scale `GetMouseDelta`.
    pub fn set_user_settings(&mut self, settings: UserSettings) -> Vec<Change> {
        *self.services.user.borrow_mut() = settings.clone();
        self.guarded(move |lua| {
            input::set_mouse_scale(lua, settings.mouse_sensitivity / 0.2)?;
            input::set_ui_navigation(lua, settings.ui_navigation)?;
            let ctx = engine(lua).ctx.clone();
            let mut dom = ctx.dom_mut();
            let find = |dom: &WeakDom, class: &str| {
                let mut stack = dom.root_refs().to_vec();
                while let Some(r) = stack.pop() {
                    let instance = dom.get(r)?;
                    if instance.class() == class {
                        return Some(r);
                    }
                    stack.extend_from_slice(instance.children());
                }
                None
            };
            let set = |dom: &mut WeakDom, target: Ref, name: &str, value: Variant| {
                if dom.get(target).and_then(|i| i.properties().get(name)) != Some(&value) {
                    let _ = dom.set_property(target, name, value);
                }
            };
            if let Some(game) = find(&dom, "UserGameSettings") {
                for (name, value) in settings.game_settings() {
                    set(&mut dom, game, name, value);
                }
            }
            // Every client has a GuiService; a place that never asked for
            // one gets it now, so the settings are there when it does.
            let gui = match find(&dom, "GuiService") {
                Some(gui) => gui,
                None => {
                    let gui = dom.new_instance("GuiService", "GuiService", None);
                    drop(dom);
                    crate::defaults::apply(&ctx, "GuiService", gui);
                    dom = ctx.dom_mut();
                    gui
                }
            };
            for (name, value) in settings.gui_service() {
                set(&mut dom, gui, name, value);
            }
            let player = find(&dom, "Players").and_then(|p| {
                match dom.get(p)?.properties().get("LocalPlayer") {
                    Some(Variant::Ref(r)) => Some(*r),
                    _ => None,
                }
            });
            if let Some(player) = player {
                let locale = if settings.locale.is_empty() {
                    "en-us".to_owned()
                } else {
                    settings.locale.clone()
                };
                set(&mut dom, player, "LocaleId", Variant::String(locale));
            }
            Ok(())
        })
    }

    /// The player's own settings, as last set.
    pub fn user_settings(&self) -> UserSettings {
        self.services.user.borrow().clone()
    }

    /// The round trip between this peer and the server, in seconds, that
    /// `Player:GetNetworkPing()` returns.
    pub fn set_network_ping(&self, seconds: f64) {
        self.services.ping.set(seconds);
    }

    /// What `Player:GetNetworkPing()` returns, in seconds.
    pub fn network_ping(&self) -> f64 {
        self.services.ping.get()
    }

    /// The purchase prompts scripts asked for since the last call.
    pub fn take_prompts(&self) -> Vec<PurchasePrompt> {
        self.services.take_prompts()
    }

    /// The teleports into reloadable places scripts asked for since the
    /// last call.
    pub fn take_teleports(&self) -> Vec<TeleportRequest> {
        self.services.take_teleports()
    }

    /// The `RequestStreamAroundAsync` calls scripts made since the last
    /// call.
    pub fn take_stream_requests(&self) -> Vec<StreamRequest> {
        self.services.take_stream_requests()
    }

    /// Stream request `id`'s area has reached its client: the call returns.
    pub fn stream_request_done(&self, id: u64) {
        self.services.stream_request_done(id)
    }

    /// The parts `player:AddReplicationFocus` added.
    pub fn replication_foci(&self, player: Ref) -> Vec<Ref> {
        self.services.replication_foci(player)
    }

    /// The players `PersistentPerPlayer` model `model` is persistent for.
    pub fn persistent_players(&self, model: Ref) -> Vec<Ref> {
        self.services.persistent_players(model)
    }

    /// The toasts scripts asked the core GUI for since the last call.
    pub fn take_notices(&self) -> Vec<Notice> {
        self.services.take_notices()
    }

    /// The test purchase dialog for `prompt` closed (`bought` when the
    /// player confirmed): the Prompt*Finished events, ownership, and on a
    /// server ProcessReceipt for a developer product.
    pub fn purchase_finished(&mut self, prompt: &PurchasePrompt, bought: bool) -> Vec<Change> {
        let runtime = self.services.clone();
        let prompt = prompt.clone();
        self.guarded(move |lua| services::finished(lua, &runtime, &prompt, bought))
    }

    /// The collision groups `PhysicsService` registered.
    pub fn collision_groups(&self) -> Rc<RefCell<CollisionGroups>> {
        self.groups.clone()
    }

    /// The game time `time()`, timers and `Stepped` read.
    pub fn set_time(&self, seconds: f64) {
        self.host.now.set(seconds);
    }

    pub fn time(&self) -> f64 {
        self.host.now.get()
    }

    /// Queues `script`'s body to run at the next [`ServerVm::resume`], in
    /// an environment of its own whose `script` is it. A script is started
    /// once; a second call does nothing.
    /// A Command Bar line run in this DataModel, as Studio's does during
    /// Play: a thread of its own named `CommandBar`, with no `script`,
    /// started with the deferred threads on the next frame; what it prints
    /// and its errors are this peer's output.
    pub fn run_command(&self, source: &str) {
        let scope = (|| -> mlua::Result<Table> {
            let scope = self.lua.create_table()?;
            let meta = self.lua.create_table()?;
            meta.set("__index", self.lua.globals())?;
            scope.set_metatable(Some(meta))?;
            Ok(scope)
        })();
        let chunk = scope.and_then(|scope| {
            crate::luau::load_scoped(&self.lua, source, "=CommandBar".to_owned(), scope)
        });
        match chunk.and_then(|chunk| self.lua.create_thread(chunk)) {
            Ok(main) => engine(&self.lua)
                .scheduler
                .borrow_mut()
                .deferred
                .push_back((main, MultiValue::new())),
            Err(error) => self.host.output(LineKind::Error, error.to_string()),
        }
    }

    /// A disabled script: its threads stop, its connections are dropped,
    /// and enabling it again starts it afresh.
    pub fn stop_script(&self, script: Ref) -> Result<(), LuaError> {
        if !self.started.borrow_mut().remove(&script) {
            return Ok(());
        }
        scheduler::stop_script(&self.lua, script)
    }

    pub fn start_script(&self, script: Ref) -> Result<(), LuaError> {
        if !self.started.borrow_mut().insert(script) {
            return Ok(());
        }
        let ctx = engine(&self.lua).ctx.clone();
        let (source, name) = {
            let dom = ctx.dom();
            let Some(instance) = dom.get(script) else {
                return Ok(());
            };
            let source = match instance.properties().get("Source") {
                Some(Variant::String(text)) => text.clone(),
                _ => String::new(),
            };
            let name = full_name(&dom, script).unwrap_or_else(|| instance.name().to_string());
            (source, name)
        };
        let this = LuaInstance::new(script, ctx).into_lua(&self.lua)?;
        let scope: Table = self.lua.create_table()?;
        scope.set("script", this.clone())?;
        scope.set(
            "require",
            crate::engine::require::require_for(&self.lua, this)?,
        )?;
        let meta = self.lua.create_table()?;
        meta.set("__index", self.lua.globals())?;
        scope.set_metatable(Some(meta))?;
        let chunk = crate::luau::load_scoped(&self.lua, source, format!("={name}"), scope);
        match chunk {
            Ok(chunk) => {
                let main = self.lua.create_thread(chunk.clone())?;
                crate::leaks::thread_started(&self.lua, &main, &chunk);
                let engine = engine(&self.lua);
                let mut scheduler = engine.scheduler.borrow_mut();
                scheduler.owners.push((main.clone(), script));
                scheduler.deferred.push_back((main, MultiValue::new()));
            }
            // Roblox reports a script that does not compile and moves on.
            Err(error) => self.host.output(LineKind::Error, error.to_string()),
        }
        Ok(())
    }

    /// Runs the threads whose wait is over at the current time and the
    /// deferred queue, then the instance events their changes call for.
    /// Returns every DOM change scripts made, drained from the log.
    pub fn resume(&mut self) -> Vec<Change> {
        let now = self.host.now.get();
        let remotes = self.remotes.clone();
        let client = self.client.get();
        let runtime = self.services.clone();
        let styles = self.styles.clone();
        let host = self.host.clone();
        self.profiler().borrow_mut().set_category("Resume");
        self.guarded(move |lua| {
            remote::flush(lua, &remotes, client)?;
            services::poll(lua, &runtime)?;
            styles::poll(lua, &styles)?;
            scheduler::tick(lua, now)?;
            host.fire_logs(lua)
        })
    }

    /// Fires `event` to the scripts (handlers run now), then the instance
    /// events their changes call for; returns the DOM changes made.
    pub fn fire(&mut self, event: Event) -> Vec<Change> {
        let category = match &event {
            Event::RunService(name, _) => name,
            Event::Touched { .. } => "Touched",
            Event::TouchEnded { .. } => "TouchEnded",
            Event::Signal { name, .. } => name.as_str(),
        };
        self.profiler().borrow_mut().set_category(category);
        self.guarded(|lua| match &event {
            Event::RunService(name, args) => {
                let args: Vec<Arg> = args.iter().copied().map(Arg::Number).collect();
                signal::fire(
                    lua,
                    &SignalKey::new(Owner::Service("RunService"), *name),
                    &args,
                )
            }
            Event::Touched { part, other } => signal::fire(
                lua,
                &instance_key(*part, "Touched"),
                &[Arg::Instance(*other)],
            ),
            Event::TouchEnded { part, other } => signal::fire(
                lua,
                &instance_key(*part, "TouchEnded"),
                &[Arg::Instance(*other)],
            ),
            Event::Signal { owner, name, args } => {
                signal::fire(lua, &instance_key(*owner, name.as_str()), args)
            }
        })
    }

    /// The parts something listens to the `Touched` or `TouchEnded` of.
    pub fn touch_listeners(&self) -> std::collections::HashSet<Ref> {
        let engine = engine(&self.lua);
        let signals = engine.signals.borrow();
        signals
            .connections
            .iter()
            .filter(|(key, list)| {
                !list.is_empty() && matches!(key.event.as_str(), "Touched" | "TouchEnded")
            })
            .filter_map(|(key, _)| match key.owner {
                signal::Owner::Instance(part) => Some(part),
                _ => None,
            })
            .collect()
    }

    /// When the next timer is due, `None` when nothing waits on time.
    pub fn next_due(&self) -> Option<f64> {
        engine(&self.lua)
            .scheduler
            .borrow()
            .next_due(self.host.now.get())
    }

    /// What scripts printed since the last call.
    pub fn take_output(&self) -> Output {
        std::mem::take(&mut *self.output.borrow_mut())
    }

    /// Destroys `root` the way `Instance:Destroy` does (`Destroying`
    /// fires, scripts holding it still read its last name and class),
    /// for the engine's own removals such as `FallenPartsDestroyHeight`.
    /// The server shuts down: each `game:BindToClose` function starts on a
    /// thread of its own. [`ServerVm::closed`] says when all have returned.
    pub fn close(&mut self) -> Vec<Change> {
        self.guarded(|lua| {
            let functions = events::registry_table(lua, BIND_TO_CLOSE)?;
            let run: Function = lua.load(CLOSE).set_name("=BindToClose").eval()?;
            run.call::<()>(functions)
        })
    }

    /// Whether every `BindToClose` function started by
    /// [`ServerVm::close`] has returned.
    pub fn closed(&self) -> bool {
        events::registry_table(&self.lua, BIND_TO_CLOSE)
            .and_then(|t| t.get::<i64>("pending"))
            .map_or(true, |n| n <= 0)
    }

    /// Takes `root` out of the tree (parented to nil, not destroyed), its
    /// `AncestryChanged` fired as a script's `Parent = nil` would.
    pub fn unparent(&mut self, root: Ref) -> Vec<Change> {
        self.guarded(|lua| {
            engine(lua).ctx.dom_mut().set_parent(root, None);
            Ok(())
        })
    }

    pub fn destroy(&mut self, root: Ref) -> Vec<Change> {
        self.guarded(|lua| {
            let ctx = engine(lua).ctx.clone();
            crate::engine::changes::destroy(lua, &ctx, root)
        })
    }

    /// Runs `f` under the script timeout, then fires the changes made,
    /// round after round, and drains them from the log.
    fn guarded(&mut self, f: impl FnOnce(&Lua) -> mlua::Result<()>) -> Vec<Change> {
        let from = self.dom.borrow().changes().len();
        self.guarded_from(from, f)
    }

    /// [`ServerVm::guarded`], firing the instance events of the logged
    /// changes past `from` too.
    fn guarded_from(
        &mut self,
        from: usize,
        f: impl FnOnce(&Lua) -> mlua::Result<()>,
    ) -> Vec<Change> {
        let deadline = crate::engine::scheduler::Deadline::arm(&self.lua, self.budget);
        self.lua.set_interrupt(move |_| {
            if Instant::now() >= deadline.get() {
                Err(mlua::Error::runtime(TIMEOUT))
            } else {
                Ok(VmState::Continue)
            }
        });
        crate::profiler::arm(&self.lua);
        let profiler = crate::profiler::of(&self.lua);
        let started = Instant::now();
        let cpu_started = profiler
            .borrow()
            .cpu_clock
            .then(crate::profiler::thread_cpu);
        scheduler::reset_rounds(&self.lua);
        self.fired.set(from);
        let mut ran = f(&self.lua);
        for _ in 0..ROUNDS {
            match ran {
                Ok(()) => {}
                Err(_) => break,
            }
            // `task.defer` and deferred signals: what was queued runs at the
            // end of this resumption point, ahead of the instance events of
            // its writes.
            if let Err(error) = scheduler::run_deferred(&self.lua) {
                ran = Err(error);
                break;
            }
            match fire_fresh(&self.lua, &self.fired) {
                Ok(true) => {}
                Ok(false) => break,
                Err(error) => ran = Err(error),
            }
        }
        engine(&self.lua).signals.borrow_mut().settle();
        self.lua.remove_interrupt();
        let spent = match cpu_started {
            Some(cpu) => crate::profiler::thread_cpu().saturating_sub(cpu),
            None => started.elapsed(),
        };
        profiler.borrow_mut().add_script_time(spent);
        if let Err(error) = ran {
            self.host.output(LineKind::Error, error.to_string());
        }
        self.fired.set(0);
        self.dom.borrow_mut().take_changes()
    }
}

/// Fires the instance events for the changes logged past `fired`, and
/// moves `fired` past them first, so a handler's own writes fire after.
/// `false` when there was nothing new.
fn fire_fresh(lua: &Lua, fired: &Cell<usize>) -> mlua::Result<bool> {
    scheduler::next_round(lua);
    let ctx = engine(lua).ctx.clone();
    let (fresh, first) = {
        let dom = ctx.dom();
        let all = dom.changes();
        let fresh = all[fired.get().min(all.len())..].to_vec();
        fired.set(all.len());
        let first = first_number(&dom, fresh.len());
        (fresh, first)
    };
    if fresh.is_empty() {
        return Ok(false);
    }
    fire_changes(lua, &fresh, Some(first))?;
    Ok(true)
}
