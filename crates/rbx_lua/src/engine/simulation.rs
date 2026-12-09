//! `RunService:BindToSimulation` and the rules a bound function runs under
//! (creator-docs `projects/server-authority`, `RunService`): each binding
//! runs every `frequency`'s worth of 60 Hz frames, lowest `priority` first,
//! in the frame's simulation phase, and on a Server Authority client once
//! more for every frame it resimulates. While one runs, what it may do is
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
    resimulating: Cell<bool>,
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
pub(crate) fn run(lua: &Lua, frame: u64, dt: f64, resimulating: bool) -> Result<()> {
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
            .filter(|b| frame % b.every == 0)
            .filter_map(|b| Some((live(b)?, b.every)))
            .collect()
    };
    if due.is_empty() {
        return Ok(());
    }
    let state = lua.app_data_ref::<Simulating>().map(|s| {
        s.resimulating.set(resimulating);
        s.depth.set(s.depth.get() + 1);
    });
    let result = due.into_iter().try_for_each(|(func, every)| {
        let args = MultiValue::from_vec(vec![mlua::Value::Number(dt * every as f64)]);
        scheduler::spawn(lua, func, args)
    });
    if state.is_some() {
        if let Some(s) = lua.app_data_ref::<Simulating>() {
            s.depth.set(s.depth.get().saturating_sub(1));
            s.resimulating.set(false);
        }
    }
    result
}

/// A bound function is running.
pub(crate) fn active(lua: &Lua) -> bool {
    lua.app_data_ref::<Simulating>()
        .is_some_and(|s| s.depth.get() > 0)
}

/// `RunService:IsResimulating()`.
pub(crate) fn resimulating(lua: &Lua) -> bool {
    lua.app_data_ref::<Simulating>()
        .is_some_and(|s| s.depth.get() > 0 && s.resimulating.get())
}

/// Indexing `key` of a `class` instance from a bound function: reading
/// is free, but `ServiceProvider`'s methods (`game:GetService`) without
/// Simulation Access are refused.
pub(crate) fn check_index(lua: &Lua, db: &ReflectionDatabase, class: &str, key: &str) -> Result<()> {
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
