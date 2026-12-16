//! `ChangeHistoryService` in the plugin host.
//!
//! The editor owns the undo history: waypoints, undo and redo reach it as
//! [`Request`]s once the dispatch is over. What a plugin reads back in the
//! meantime comes from `Context::undo`/`redo`, the stacks' step names as the
//! dispatch began, which every call here keeps in step the way Studio's
//! would be: in Studio 0.751 `Undo()` and `SetWaypoint()` take effect before
//! they return. A waypoint only names a step when something was edited
//! since the last one (`Shared::pending_step`), as there.
//!
//! The signals are deferred, as in Studio: queued in
//! `Shared::history_signals` and fired for every plugin once the input is
//! handled. `OnUndo`/`OnRedo` come from the editor (`Input::History`), for
//! Ctrl+Z as much as for `:Undo()`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use mlua::{Lua, MultiValue, Result, Value, Variadic};

use super::api::{Arg, HistorySignal, Request};
use super::arg;
use super::env::env;
use crate::engine::signal::{LuaSignal, Owner, SignalKey};
use crate::lua_enum::LuaEnumItem;

/// This VM's recordings in progress: identifier → (name, display name).
#[derive(Default)]
struct Recordings(HashMap<String, (String, Option<String>)>);

fn recordings(lua: &Lua) -> Rc<RefCell<Recordings>> {
    if let Some(existing) = lua.app_data_ref::<Rc<RefCell<Recordings>>>() {
        return existing.clone();
    }
    let fresh = Rc::new(RefCell::new(Recordings::default()));
    lua.set_app_data(fresh.clone());
    fresh
}

fn func<A: mlua::FromLuaMulti, R: mlua::IntoLuaMulti>(
    lua: &Lua,
    f: impl Fn(&Lua, A) -> Result<R> + 'static,
) -> Result<Value> {
    Ok(Value::Function(lua.create_function(f)?))
}

pub(super) fn member(lua: &Lua, key: &str) -> Result<Value> {
    match key {
        "SetWaypoint" => func(lua, |lua, (_, name): (Value, String)| {
            waypoint(lua, name);
            Ok(())
        }),
        "TryBeginRecording" => func(
            lua,
            |lua, (_, name, display_name): (Value, String, Option<String>)| {
                let recordings = recordings(lua);
                // One at a time per plugin: Studio answers `nil` to a second.
                if !recordings.borrow().0.is_empty() {
                    return Ok(None);
                }
                let id = format!("recording_{}", env(lua).shared.borrow_mut().next_id());
                recordings
                    .borrow_mut()
                    .0
                    .insert(id.clone(), (name.clone(), display_name.clone()));
                queue(lua, HistorySignal::RecordingStarted { name, display_name });
                Ok(Some(id))
            },
        ),
        "FinishRecording" => func(
            lua,
            |lua, (_, id, operation, options): (Value, String, Value, Value)| {
                finish(lua, id, &operation, &options)
            },
        ),
        "Undo" => func(lua, |lua, _: Value| {
            step(lua, true);
            Ok(())
        }),
        "Redo" => func(lua, |lua, _: Value| {
            step(lua, false);
            Ok(())
        }),
        "GetCanUndo" => func(lua, |lua, _: Value| can(lua, true)),
        "GetCanRedo" => func(lua, |lua, _: Value| can(lua, false)),
        "IsRecordingInProgress" => func(lua, |lua, (_, id): (Value, Option<String>)| {
            let recordings = recordings(lua);
            let recordings = &recordings.borrow().0;
            Ok(match id {
                Some(id) => recordings.contains_key(&id),
                None => !recordings.is_empty(),
            })
        }),
        "ResetWaypoints" | "SetEnabled" => func(lua, |_, _: Variadic<Value>| Ok(())),
        "OnUndo" | "OnRedo" | "OnRecordingStarted" | "OnRecordingFinished" => {
            Ok(Value::UserData(lua.create_userdata(LuaSignal(
                SignalKey::new(Owner::Service("ChangeHistoryService"), key),
            ))?))
        }
        _ => Err(mlua::Error::runtime(format!(
            "{key} is not a valid member of ChangeHistoryService"
        ))),
    }
}

fn queue(lua: &Lua, signal: HistorySignal) {
    env(lua).shared.borrow_mut().history_signals.push(signal);
}

/// `GetCanUndo()`/`GetCanRedo()`: `true` and the step's name, or a lone
/// `false`.
fn can(lua: &Lua, undo: bool) -> Result<MultiValue> {
    let env = env(lua);
    let shared = env.shared.borrow();
    let stack = if undo {
        &shared.context.undo
    } else {
        &shared.context.redo
    };
    let mut values = MultiValue::new();
    match stack.last() {
        Some(name) => {
            values.push_back(Value::Boolean(true));
            values.push_back(Value::String(lua.create_string(name)?));
        }
        None => values.push_back(Value::Boolean(false)),
    }
    Ok(values)
}

/// The edits since the last waypoint become a step named `name`, if there
/// are any.
fn waypoint(lua: &Lua, name: String) {
    let env = env(lua);
    let mut shared = env.shared.borrow_mut();
    if std::mem::take(&mut shared.pending_step) {
        shared.context.undo.push(name.clone());
        shared.context.redo.clear();
    }
    shared.requests.push(Request::Waypoint(name));
}

/// `Undo()` (`undo`) or `Redo()`: the editor steps its history; the names
/// move across now. Pending edits become a step first, as the editor
/// commits them before an undo, so there is nothing to redo after it.
fn step(lua: &Lua, undo: bool) {
    let env = env(lua);
    let mut shared = env.shared.borrow_mut();
    let shared = &mut *shared;
    if shared.pending_step {
        shared.pending_step = false;
        shared.context.redo.clear();
    }
    let (from, to) = if undo {
        (&mut shared.context.undo, &mut shared.context.redo)
    } else {
        (&mut shared.context.redo, &mut shared.context.undo)
    };
    if let Some(name) = from.pop() {
        to.push(name);
    }
    shared
        .requests
        .push(if undo { Request::Undo } else { Request::Redo });
}

/// `FinishRecording(identifier, operation, finalOptions)`. `Cancel` ends
/// the plugin's recording whatever the identifier and puts its edits back;
/// `Commit` and `Append` make them a step named after the recording (in
/// Studio 0.751 an `Append` still made a step of its own, under its own
/// name).
fn finish(lua: &Lua, id: String, operation: &Value, options: &Value) -> Result<()> {
    let operation = match operation {
        Value::UserData(ud) => ud
            .borrow::<LuaEnumItem>()
            .ok()
            .filter(|item| item.enum_name() == "FinishRecordingOperation")
            .map(|item| item.name().to_string()),
        _ => None,
    }
    .ok_or_else(|| {
        mlua::Error::runtime("FinishRecording expects an Enum.FinishRecordingOperation")
    })?;
    let recordings = recordings(lua);
    let found = if operation == "Cancel" {
        let any = recordings.borrow().0.keys().next().cloned();
        any.and_then(|key| recordings.borrow_mut().0.remove_entry(&key))
    } else {
        recordings.borrow_mut().0.remove_entry(&id)
    };
    let Some((id, (name, display_name))) = found else {
        return Err(mlua::Error::runtime(format!(
            "FinishRecording: no recording in progress with identifier {id}"
        )));
    };
    if operation == "Cancel" {
        let env = env(lua);
        let mut shared = env.shared.borrow_mut();
        shared.pending_step = false;
        shared.requests.push(Request::CancelRecording);
    } else {
        waypoint(lua, name.clone());
    }
    let options = match options {
        Value::Nil => Arg::Nil,
        value => arg::from_lua(value),
    };
    queue(
        lua,
        HistorySignal::RecordingFinished {
            name,
            display_name,
            id,
            operation,
            options,
        },
    );
    Ok(())
}
