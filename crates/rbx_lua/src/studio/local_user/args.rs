//! Roblox's argument checks for a reflected method, as Studio's Command Bar
//! reports them: the parameters are read from the last one back, so a call
//! short of arguments names its last parameter ("Argument 4 missing or
//! nil"), an explicit `nil` passes for an instance but not for anything
//! else, and a value of the wrong type fails its cast ("Unable to cast
//! string to int64").

use mlua::{Function, Lua, MultiValue, Result, Value};

use crate::ctx::Ctx;
use crate::datatypes::cframe::LuaCFrame;
use crate::datatypes::misc::LuaVector2;
use crate::instance::LuaInstance;
use crate::lua_enum::LuaEnumItem;

use super::super::services::fail;

/// A parameter's type, by the API dump's name for it.
#[derive(Clone, Copy)]
pub(super) enum P {
    /// A number: `int64`, `int` or `float`.
    Num(&'static str),
    Str,
    Bool,
    Vector2,
    CFrame,
    /// An instance, or `nil`.
    Instance,
    Enum(&'static str),
    Array,
}

/// Checks `args` (`self` first) against `params`, of which the first
/// `required` have no default.
pub(super) fn check(
    lua: &Lua,
    ctx: &Ctx,
    args: &MultiValue,
    params: &[P],
    required: usize,
) -> Result<()> {
    let given = args.len().saturating_sub(1);
    for (i, param) in params.iter().enumerate().rev() {
        let missing = || fail(&format!("Argument {} missing or nil", i + 1));
        let value = match args.get(i + 1) {
            Some(value) if i < given => value,
            _ if i >= required => continue,
            _ => return Err(missing()),
        };
        if value.is_nil() {
            if matches!(param, P::Instance) || i >= required {
                continue;
            }
            return Err(missing());
        }
        if !fits(ctx, value, *param) {
            let target = match param {
                P::Num(name) | P::Enum(name) => name,
                P::Str => "string",
                P::Vector2 => "Vector2",
                P::CFrame => "CFrame",
                P::Array => "Array",
                P::Instance => return Err(fail("Unable to cast value to Object")),
                P::Bool => unreachable!("every value is a bool"),
            };
            return Err(fail(&format!(
                "Unable to cast {} to {target}",
                type_of(lua, value)?
            )));
        }
    }
    Ok(())
}

fn fits(ctx: &Ctx, value: &Value, param: P) -> bool {
    let number = |value: &Value| match value {
        Value::Number(_) | Value::Integer(_) => true,
        Value::String(s) => s.to_string_lossy().trim().parse::<f64>().is_ok(),
        _ => false,
    };
    let is = |value: &Value, check: fn(&mlua::AnyUserData) -> bool| {
        value.as_userdata().is_some_and(check)
    };
    match param {
        P::Num(_) => number(value),
        P::Str => matches!(
            value,
            Value::String(_) | Value::Number(_) | Value::Integer(_)
        ),
        P::Bool => true,
        P::Vector2 => is(value, |u| u.is::<LuaVector2>()),
        P::CFrame => is(value, |u| u.is::<LuaCFrame>()),
        P::Instance => is(value, |u| u.is::<LuaInstance>()),
        P::Array => matches!(value, Value::Table(_)),
        P::Enum(name) => match value {
            Value::UserData(u) => u
                .borrow::<LuaEnumItem>()
                .is_ok_and(|item| item.enum_name() == name),
            Value::String(s) => ctx
                .database()
                .enum_value(name, &s.to_string_lossy())
                .is_some(),
            Value::Number(_) | Value::Integer(_) => {
                let n = value.as_f64().unwrap_or(-1.0);
                ctx.database()
                    .enum_items(name)
                    .is_some_and(|items| items.iter().any(|(_, v)| f64::from(*v) == n))
            }
            _ => false,
        },
    }
}

fn type_of(lua: &Lua, value: &Value) -> Result<String> {
    lua.globals()
        .get::<Function>("typeof")?
        .call::<String>(value.clone())
}
