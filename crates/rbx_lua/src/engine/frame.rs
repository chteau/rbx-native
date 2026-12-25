//! `RunService`'s frame events in Edit, for the command bar and plugins.
//! Studio runs its frame loop in Edit too, so all of them fire about 60
//! times a second there; the host keeps the pace and calls [`fire`].

use mlua::{Lua, Result, Table, Value};

use super::signal::{self, LuaSignal, Owner, SignalKey, Signals};
use super::Engine;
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

/// Not a member scripts see: what `BindToRenderStep` connects to.
const BOUND: &str = "BindToRenderStep";

fn key(event: &str) -> SignalKey {
    SignalKey::new(Owner::Service("RunService"), event)
}

/// Whether anything waits for the next frame: a connection, or a tween
/// that is playing.
pub(crate) fn listened(engine: &Engine) -> bool {
    let signals = engine.signals.borrow();
    engine.tweening.get() || heard(&signals)
}

fn heard(signals: &Signals) -> bool {
    EVENTS
        .iter()
        .chain([&BOUND])
        .any(|event| signals.has(&key(event)))
}

/// One frame, `dt` seconds after the last: every event in turn, each one's
/// outcome handed to `report`. The newer names fire beside the old ones they
/// stand for: PostSimulation is Heartbeat, PreSimulation is Stepped and
/// PreRender is RenderStepped. The bound functions run right before those.
pub(crate) fn fire(lua: &Lua, now: f64, dt: f64, mut report: impl FnMut(Result<()>)) {
    report(crate::server::edit::frame(lua, dt));
    let mut fire = |event: &str, args: &[Arg]| report(signal::fire(lua, &key(event), args));
    fire("Heartbeat", &[Arg::Number(dt)]);
    fire("PostSimulation", &[Arg::Number(dt)]);
    fire("Stepped", &[Arg::Number(now), Arg::Number(dt)]);
    for event in [
        "PreSimulation",
        "PreAnimation",
        BOUND,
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
/// connections of their own event, made again in priority order whenever one
/// is added.
fn render_step(lua: &Lua, unbind: bool) -> Result<Value> {
    const KEY: &str = "rbxn.render_step";
    let pair: Table = match lua.named_registry_value::<Option<Table>>(KEY)? {
        Some(pair) => pair,
        None => {
            let stepped = LuaSignal(key(BOUND));
            let pair: Table = lua
                .load(
                    r#"
                    local stepped = ...
                    local bound = {}
                    local function unbind(_, name)
                        for i, step in bound do
                            if step.name == name then
                                step.connection:Disconnect()
                                table.remove(bound, i)
                                return
                            end
                        end
                    end
                    local function bind(_, name, priority, fn)
                        unbind(nil, name)
                        local at = #bound + 1
                        while at > 1 and bound[at - 1].priority > priority do
                            at -= 1
                        end
                        table.insert(bound, at, { name = name, priority = priority, fn = fn })
                        -- The last one connected runs first.
                        for i = at, 1, -1 do
                            local step = bound[i]
                            if step.connection then step.connection:Disconnect() end
                            step.connection = stepped:Connect(step.fn)
                        end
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
