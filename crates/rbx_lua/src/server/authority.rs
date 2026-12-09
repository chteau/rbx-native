//! A VM's side of Server Authority (`Workspace.AuthorityMode` `Server`):
//! the simulation phase's `BindToSimulation` functions, and a client's
//! `InputAction` states going to the server and coming back when it
//! catches up after a misprediction. The simulation decides when
//! (`rbx_sim::authority`).

use mlua::{Function, Table, Value};
use rbx_dom::{Change, Ref};

use super::{services, ServerVm};
use crate::instance::LuaInstance;
use crate::plugin::api::Arg;
use crate::plugin::arg;

impl ServerVm {
    /// The simulation phase of frame `frame`: the `BindToSimulation`
    /// functions due, `dt` the frame's length.
    pub fn simulate(&mut self, frame: u64, dt: f64) -> Vec<Change> {
        self.guarded(|lua| crate::engine::simulation::run(lua, frame, dt))
    }

    /// Server Authority runs (or stops): a server's attributes take its
    /// limits.
    pub fn set_server_authority(&mut self, on: bool) {
        crate::engine::simulation::set_server_authority(&self.lua, on, !self.client.get());
    }

    /// The instances bound functions made since the last call, with their
    /// stitch ids.
    pub fn take_made(&mut self) -> Vec<(Ref, u64)> {
        crate::engine::simulation::take_made(&self.lua)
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
    /// `quiet` (a frame replayed while catching up), with none.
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
}
