//! `RunService:BindToSimulation` and the rules a bound function runs under
//! (creator-docs `projects/server-authority`, `RunService`): each binding
//! runs every `frequency`'s worth of 60 Hz frames, lowest `priority` first,
//! in the frame's simulation phase. While one runs, what it may do is
//! the ServerAuthority golden's `in_sim.*`: read anything, write only
//! properties with Simulation Access (on instances in the DataModel),
//! call anything but `ServiceProvider`'s methods without it.

use std::cell::{Cell, RefCell};

use mlua::{Function, Lua, MultiValue, Result};
use rbx_dom::Ref;
use rbx_reflection::ReflectionDatabase;

use crate::ctx::Ctx;

use super::signal::{LuaConnection, Owner, SignalKey};
use super::{engine, scheduler};

/// The event a binding's connection is made on: never fired, it only
/// holds the function and says whether the binding is still connected.
const BINDING_EVENT: &str = "SimulationBinding";

/// `Enum.StepFrequency` by item value, as 60 Hz frames between runs.
const EVERY: [u64; 6] = [1, 2, 4, 6, 12, 60];

struct Binding {
    connection: LuaConnection,
    every: u64,
    priority: i64,
}

#[derive(Default)]
struct Simulating {
    bindings: RefCell<Vec<Binding>>,
    /// Bound functions running now (a binding's `task.spawn` runs inside).
    depth: Cell<u32>,
    /// `Workspace.AuthorityMode` is `Server`.
    authority: Cell<bool>,
    limits: Cell<bool>,
    /// Instances made in a binding this frame, by script: what tells two
    /// made the same frame apart.
    counters: RefCell<std::collections::HashMap<String, u32>>,
    /// Instances made in bindings, with their stitch id, not yet taken.
    made: RefCell<Vec<(Ref, u64)>>,
}

/// One `Instance.new`, `Clone` or `Instance.fromExisting` call in a bound
/// function under Server Authority: what each instance it makes gets its
/// stitch id from (creator-docs `projects/server-authority/techniques`,
/// Technical behavior), with the class and source of each.
pub(crate) struct Making {
    script: String,
    call: u32,
}

impl Making {
    /// The id of a `class` instance made from `source`: the script for
    /// `Instance.new`, the instance copied for `Clone` (each copy its own
    /// original) and `Instance.fromExisting`. The same on the server and a
    /// client that make it in the same order within a frame; the frames
    /// are matched apart (see `rbx_sim`'s `settle_made`).
    pub(crate) fn id(&self, class: &str, source: Option<Ref>) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        let mut eat = |bytes: &[u8]| {
            for b in bytes.iter().chain([0xff].iter()) {
                hash = (hash ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
            }
        };
        eat(class.as_bytes());
        match source {
            Some(r) => eat(&r.value().to_le_bytes()),
            None => eat(self.script.as_bytes()),
        }
        eat(&self.call.to_le_bytes());
        hash
    }
}

/// A call making instances starts: its [`Making`] when a bound function
/// makes them under Server Authority.
pub(crate) fn making(lua: &Lua) -> Option<Making> {
    let state = lua.app_data_ref::<Simulating>()?;
    if state.depth.get() == 0 || !state.authority.get() {
        return None;
    }
    let script = scheduler::script_frames(lua)
        .into_iter()
        .next()
        .map(|(script, _, _)| script)
        .unwrap_or_default();
    let mut counters = state.counters.borrow_mut();
    let call = counters.entry(script.clone()).or_default();
    *call += 1;
    Some(Making {
        script,
        call: *call,
    })
}

/// `referent` was made in a bound function with stitch id `id`.
pub(crate) fn made(lua: &Lua, referent: Ref, id: u64) {
    if let Some(state) = lua.app_data_ref::<Simulating>() {
        state.made.borrow_mut().push((referent, id));
    }
}

/// The instances made in bound functions since the last call, with their
/// stitch ids.
pub(crate) fn take_made(lua: &Lua) -> Vec<(Ref, u64)> {
    lua.app_data_ref::<Simulating>()
        .map(|s| std::mem::take(&mut *s.made.borrow_mut()))
        .unwrap_or_default()
}

pub(crate) fn install(lua: &Lua) {
    lua.set_app_data(Simulating::default());
}

/// `BindToSimulation(func, frequency, priority)`: `frequency` the
/// `StepFrequency` item value (`None`: Hz30).
pub(crate) fn bind(
    lua: &Lua,
    func: Function,
    frequency: Option<u32>,
    priority: i64,
) -> Result<LuaConnection> {
    let every = match frequency {
        None => EVERY[1],
        Some(value) => *EVERY
            .get(value as usize)
            .ok_or_else(|| mlua::Error::runtime("Unable to cast value to Enum.StepFrequency"))?,
    };
    let key = SignalKey::new(Owner::Service("RunService"), BINDING_EVENT);
    let id = super::signal::connect_now(lua, &key, func, false);
    let connection = LuaConnection { key, id };
    if let Some(state) = lua.app_data_ref::<Simulating>() {
        let mut bindings = state.bindings.borrow_mut();
        // Equal priorities keep the order they were bound in.
        let at = bindings.partition_point(|b| b.priority <= priority);
        bindings.insert(
            at,
            Binding {
                connection: connection.clone(),
                every,
                priority,
            },
        );
    }
    Ok(connection)
}

/// Runs the bindings due on simulation frame `frame`, `dt` after the last
/// frame: each gets the time since its own last run.
pub(crate) fn run(lua: &Lua, frame: u64, dt: f64) -> Result<()> {
    let due: Vec<(Function, u64)> = {
        let Some(state) = lua.app_data_ref::<Simulating>() else {
            return Ok(());
        };
        let engine = engine(lua);
        let signals = engine.signals.borrow();
        let mut bindings = state.bindings.borrow_mut();
        let live = |b: &Binding| {
            signals
                .connections
                .get(&b.connection.key)
                .and_then(|list| list.iter().find(|c| c.id == b.connection.id))
                .map(|c| c.func.clone())
        };
        bindings.retain(|b| live(b).is_some());
        bindings
            .iter()
            .filter(|b| frame.is_multiple_of(b.every))
            .filter_map(|b| Some((live(b)?, b.every)))
            .collect()
    };
    if let Some(state) = lua.app_data_ref::<Simulating>() {
        state.counters.borrow_mut().clear();
    }
    if due.is_empty() {
        return Ok(());
    }
    let state = lua
        .app_data_ref::<Simulating>()
        .map(|s| s.depth.set(s.depth.get() + 1));
    let result = due.into_iter().try_for_each(|(func, every)| {
        let args = MultiValue::from_vec(vec![mlua::Value::Number(dt * every as f64)]);
        scheduler::spawn(lua, func, args)
    });
    if state.is_some() {
        if let Some(s) = lua.app_data_ref::<Simulating>() {
            s.depth.set(s.depth.get().saturating_sub(1));
        }
    }
    result
}

/// Server Authority runs in this VM; `limits` on a server's, whose
/// attributes then have its limits (the PredictedAttributes golden: a
/// client's binding wrote a 65th attribute without an error).
pub(crate) fn set_server_authority(lua: &Lua, on: bool, limits: bool) {
    if let Some(state) = lua.app_data_ref::<Simulating>() {
        state.authority.set(on);
        state.limits.set(on && limits);
    }
}

pub(crate) fn server_authority(lua: &Lua) -> bool {
    lua.app_data_ref::<Simulating>()
        .is_some_and(|s| s.authority.get())
}

/// Whether SetAttribute keeps to Server Authority's limits here.
pub(crate) fn attribute_limits(lua: &Lua) -> bool {
    lua.app_data_ref::<Simulating>()
        .is_some_and(|s| s.limits.get())
}

/// A bound function is running.
pub(crate) fn active(lua: &Lua) -> bool {
    lua.app_data_ref::<Simulating>()
        .is_some_and(|s| s.depth.get() > 0)
}

/// Indexing `key` of a `class` instance from a bound function: reading
/// is free, but `ServiceProvider`'s methods (`game:GetService`) without
/// Simulation Access are refused.
pub(crate) fn check_index(
    lua: &Lua,
    db: &ReflectionDatabase,
    class: &str,
    key: &str,
) -> Result<()> {
    if !active(lua) {
        return Ok(());
    }
    match db.resolve_member(class, key) {
        Some(("ServiceProvider", rbx_reflection::Member::Function(f))) if !f.simulation => {
            Err(mlua::Error::runtime(format!(
                "Function ServiceProvider.{key} is not allowed for simulation callbacks"
            )))
        }
        _ => Ok(()),
    }
}

/// Writing property `key` of `referent` from a bound function: refused
/// without Simulation Access while the instance is in the DataModel.
pub(crate) fn check_write(lua: &Lua, ctx: &Ctx, referent: Ref, key: &str) -> Result<()> {
    if !active(lua) {
        return Ok(());
    }
    let class = {
        let dom = ctx.dom();
        let Some(instance) = dom.get(referent) else {
            return Ok(());
        };
        let mut root = referent;
        while let Some(parent) = dom.parent(root) {
            root = parent;
        }
        let in_game = dom
            .get(root)
            .is_some_and(|r| ctx.database().is_service(r.class()));
        if !in_game {
            return Ok(());
        }
        instance.class().to_owned()
    };
    match ctx.database().property_owner(&class, key) {
        Some((owner, false)) => Err(mlua::Error::runtime(format!(
            "Writing to {owner}.{key} is not allowed for simulation callbacks on Instances in the DataModel"
        ))),
        _ => Ok(()),
    }
}
