//! Members the API dump lists that nothing here implements yet, typically
//! ones a Roblox release added after this build. A script that uses one
//! keeps running, as it would against a Roblox build that had it, instead
//! of failing with "is not a valid member":
//!
//! - a method returns at once: an empty table when the dump says it returns
//!   a table (`Array`, `Dictionary`, `Map`, `Objects`), `nil` otherwise;
//! - an event is a signal that can be connected to and that nothing fires;
//! - a callback takes its function, and nothing ever calls it.
//!
//! Each prints one warning per VM the first time it is used. Properties
//! never come here: the generic property bridge stores whatever the dump
//! lists. A name the dump doesn't have, or keeps from scripts, still errors.

use mlua::{Function, Lua, MultiValue, Result, Table, Value};
use rbx_reflection::{Member, ReflectionDatabase};

use crate::engine::signal::{LuaSignal, SignalKey};

const WARNED: &str = "rbxn.unsimulated";

/// `object[key]` for a member of `class` the dump lists: `None` when it
/// has no such member. `signal` names the key an event's connections live
/// under.
pub(crate) fn index(
    lua: &Lua,
    db: &ReflectionDatabase,
    class: &str,
    key: &str,
    signal: impl FnOnce() -> SignalKey,
) -> Result<Option<Value>> {
    let Some((declaring, member)) = db.resolve_member(class, key) else {
        return Ok(None);
    };
    if !member.scriptable() {
        return Ok(None);
    }
    let value = match member {
        Member::Function(function) => {
            let table = function.returns_table();
            let nothing = matches!(function.return_type.as_str(), "null" | "()" | "void");
            Value::Function(lua.create_function(move |lua, _: MultiValue| {
                Ok(match (table, nothing) {
                    (true, _) => MultiValue::from_vec(vec![Value::Table(lua.create_table()?)]),
                    (_, true) => MultiValue::new(),
                    _ => MultiValue::from_vec(vec![Value::Nil]),
                })
            })?)
        }
        Member::Event(_) => Value::UserData(lua.create_userdata(LuaSignal(signal()))?),
        Member::Callback(_) => {
            return Err(mlua::Error::runtime(format!(
                "{key} is a callback member of {class}; you can only set the callback value, get is not available"
            )))
        }
    };
    warn_once(lua, declaring, key)?;
    Ok(Some(value))
}

/// `object[key] = value` for a callback of `class` the dump lists: `true`
/// when it took it.
pub(crate) fn new_index(
    lua: &Lua,
    db: &ReflectionDatabase,
    class: &str,
    key: &str,
    value: &Value,
) -> Result<bool> {
    let Some((declaring, Member::Callback(callback))) = db.resolve_member(class, key) else {
        return Ok(false);
    };
    if !callback.scriptable {
        return Ok(false);
    }
    if !matches!(value, Value::Function(_) | Value::Nil) {
        return Err(mlua::Error::runtime(format!(
            "{key} must be a function, got {}",
            value.type_name()
        )));
    }
    warn_once(lua, declaring, key)?;
    Ok(true)
}

fn warn_once(lua: &Lua, class: &str, member: &str) -> Result<()> {
    let warned = match lua.named_registry_value::<Option<Table>>(WARNED)? {
        Some(warned) => warned,
        None => {
            let warned = lua.create_table()?;
            lua.set_named_registry_value(WARNED, warned.clone())?;
            warned
        }
    };
    let name = format!("{class}.{member}");
    if warned.get::<bool>(name.as_str())? {
        return Ok(());
    }
    warned.set(name.as_str(), true)?;
    match lua.globals().get::<Option<Function>>("warn")? {
        Some(warn) => warn.call(format!("{name} isn't implemented yet")),
        None => Ok(()),
    }
}
