//! `RunService`'s frame events in Edit, for the command bar and plugins.
//! Studio runs its frame loop in Edit too, so all of them fire about 60
//! times a second there; the host keeps the pace and calls [`fire`].

use mlua::{Lua, Result, Table, Value};

use super::signal::{self, LuaSignal, Owner, SignalKey, Signals};
use crate::plugin::api::Arg;

const EVENTS: [&str; 7] = [
    "Heartbeat",
    "RenderStepped",
    "Stepped",
    "PreRender",
    "PreAnimation",
    "PreSimulation",
    "PostSimulation",
];

fn key(event: &str) -> SignalKey {
    SignalKey::new(Owner::Service("RunService"), event)
}

/// Whether anything in `signals` hears the next frame.
pub(crate) fn listened(signals: &Signals) -> bool {
    EVENTS.iter().any(|event| signals.has(&key(event)))
}

/// One frame, `dt` seconds after the last: every event in turn, each one's
/// outcome handed to `report`. The newer names fire beside the old ones they
/// stand for: PostSimulation is Heartbeat, PreSimulation is Stepped and
/// PreRender is RenderStepped.
pub(crate) fn fire(lua: &Lua, now: f64, dt: f64, mut report: impl FnMut(Result<()>)) {
    let mut fire = |event: &str, args: &[Arg]| report(signal::fire(lua, &key(event), args));
    fire("Heartbeat", &[Arg::Number(dt)]);
    fire("PostSimulation", &[Arg::Number(dt)]);
    fire("Stepped", &[Arg::Number(now), Arg::Number(dt)]);
    for event in [
        "PreSimulation",
        "PreAnimation",
        "RenderStepped",
        "PreRender",
    ] {
        fire(event, &[Arg::Number(dt)]);
    }
}

/// `RunService`'s frame events and `BindToRenderStep`, or `None` for any
/// other member.
pub(crate) fn member(lua: &Lua, name: &str) -> Result<Option<Value>> {
    Ok(Some(match name {
        "BindToRenderStep" => render_step(lua, false)?,
        "UnbindFromRenderStep" => render_step(lua, true)?,
        event if EVENTS.contains(&event) => {
            Value::UserData(lua.create_userdata(LuaSignal(key(event)))?)
        }
        _ => return Ok(None),
    }))
}

/// `BindToRenderStep(name, priority, fn)` / `UnbindFromRenderStep(name)`:
/// named `RenderStepped` connections (priority is not ordered).
fn render_step(lua: &Lua, unbind: bool) -> Result<Value> {
    const KEY: &str = "rbxn.render_step";
    let pair: Table = match lua.named_registry_value::<Option<Table>>(KEY)? {
        Some(pair) => pair,
        None => {
            let stepped = LuaSignal(key("RenderStepped"));
            let pair: Table = lua
                .load(
                    r#"
                    local stepped = ...
                    local bound = {}
                    local function bind(_, name, _, fn)
                        if bound[name] then bound[name]:Disconnect() end
                        bound[name] = stepped:Connect(fn)
                    end
                    local function unbind(_, name)
                        if bound[name] then bound[name]:Disconnect() end
                        bound[name] = nil
                    end
                    return { bind, unbind }
                    "#,
                )
                .set_name("=RunService")
                .call(stepped)?;
            lua.set_named_registry_value(KEY, pair.clone())?;
            pair
        }
    };
    pair.get(if unbind { 2 } else { 1 })
}
