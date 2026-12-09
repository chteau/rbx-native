//! A VM's side of Server Authority (`Workspace.AuthorityMode` `Server`):
//! the simulation phase's `BindToSimulation` functions, a client's
//! `InputAction` states going to the server and coming back in a
//! resimulation, and the `Rollback` and `Misprediction` events. The
//! simulation decides when (`rbx_sim::authority`).

use mlua::{Function, Table, Value};
use rbx_dom::{Change, Ref, Variant};

use super::{services, ServerVm};
use crate::engine::signal::{self, Owner, SignalKey};
use crate::instance::LuaInstance;
use crate::plugin::api::Arg;
use crate::plugin::arg;

/// One instance a client mispredicted, for `RunService.Misprediction`:
/// each property with the client's value and the server's.
#[derive(Clone, Debug, PartialEq)]
pub struct Mispredicted {
    pub instance: Ref,
    pub properties: Vec<(&'static str, Variant, Variant)>,
}

fn run_service_key(event: &str) -> SignalKey {
    SignalKey::new(Owner::Service("RunService"), event)
}

/// `{ Predicted = a, Authoritative = b }` keyed by name.
fn pairs(
    lua: &mlua::Lua,
    ctx: &crate::ctx::Ctx,
    list: impl Iterator<Item = (String, Variant, Variant)>,
) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    for (name, predicted, authoritative) in list {
        let pair = lua.create_table()?;
        let value = |v: &Variant| crate::property::to_lua::variant_to_lua(lua, ctx, &name, "", v);
        pair.set("Predicted", value(&predicted)?)?;
        pair.set("Authoritative", value(&authoritative)?)?;
        table.set(name.as_str(), pair)?;
    }
    Ok(table)
}

impl ServerVm {
    /// The simulation phase of frame `frame`: the `BindToSimulation`
    /// functions due, `dt` the frame's length; `resimulating` while a
    /// client replays frames after a misprediction.
    pub fn simulate(&mut self, frame: u64, dt: f64, resimulating: bool) -> Vec<Change> {
        self.guarded(|lua| crate::engine::simulation::run(lua, frame, dt, resimulating))
    }

    /// The state of every `InputAction` under `player`.
    pub fn input_action_states(&mut self, player: Ref) -> Vec<(Ref, Arg)> {
        let services = self.services.clone();
        let ctx = crate::engine::engine(&self.lua).ctx.clone();
        if ctx.dom().get(player).is_none() {
            return Vec::new();
        }
        let read = || -> mlua::Result<Vec<(Ref, Arg)>> {
            let player = LuaInstance::new(player, ctx.clone());
            let list: Table = services::module(&self.lua, &services, "InputActions")?
                .get::<Function>("states")?
                .call(player)?;
            let mut out = Vec::new();
            for entry in list.sequence_values::<Table>() {
                let entry = entry?;
                let action: Value = entry.get(1)?;
                let Some(action) = action
                    .as_userdata()
                    .and_then(|u| u.borrow::<LuaInstance>().ok())
                    .map(|i| i.referent())
                else {
                    continue;
                };
                out.push((action, arg::from_lua(&entry.get::<Value>(2)?)));
            }
            Ok(out)
        };
        read().unwrap_or_default()
    }

    /// Sets `InputAction` states: as input does, its events firing, or
    /// `quiet` (a resimulated frame's), with none.
    pub fn set_input_action_states(&mut self, states: &[(Ref, Arg)], quiet: bool) -> Vec<Change> {
        let services = self.services.clone();
        let states = states.to_vec();
        self.guarded(move |lua| {
            let ctx = crate::engine::engine(lua).ctx.clone();
            let list = lua.create_table()?;
            for (action, value) in states {
                if ctx.dom().get(action).is_none() {
                    continue;
                }
                let entry = lua.create_table()?;
                entry.set(1, LuaInstance::new(action, ctx.clone()))?;
                entry.set(2, arg::to_lua(lua, &ctx, &value)?)?;
                list.push(entry)?;
            }
            services::module(lua, &services, "InputActions")?
                .get::<Function>("restore")?
                .call((list, quiet))
        })
    }

    /// `RunService.Rollback(time)`: the predicted state went back to the
    /// server's at `time`, before the frames after it are resimulated.
    pub fn fire_rollback(&mut self, time: f64) -> Vec<Change> {
        self.guarded(|lua| signal::fire(lua, &run_service_key("Rollback"), &[Arg::Number(time)]))
    }

    /// `RunService.Misprediction(time, instances, stats)`.
    pub fn fire_misprediction(
        &mut self,
        time: f64,
        instances: &[Mispredicted],
        resimulation_time: f64,
    ) -> Vec<Change> {
        let instances = instances.to_vec();
        self.guarded(move |lua| {
            let key = run_service_key("Misprediction");
            let engine = crate::engine::engine(lua);
            if !engine.signals.borrow().has(&key) {
                return Ok(());
            }
            let ctx = engine.ctx.clone();
            let list = lua.create_table()?;
            for entry in instances {
                let table = lua.create_table()?;
                table.set("Instance", LuaInstance::new(entry.instance, ctx.clone()))?;
                if !entry.properties.is_empty() {
                    let named = entry
                        .properties
                        .into_iter()
                        .map(|(name, a, b)| (name.to_owned(), a, b));
                    table.set("Properties", pairs(lua, &ctx, named)?)?;
                }
                list.push(table)?;
            }
            let stats = lua.create_table()?;
            stats.set("ResimulationTime", resimulation_time)?;
            let args = mlua::MultiValue::from_vec(vec![
                Value::Number(time),
                Value::Table(list),
                Value::Table(stats),
            ]);
            signal::fire_values(lua, &key, args)
        })
    }
}
