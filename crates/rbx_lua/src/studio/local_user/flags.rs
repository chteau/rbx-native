//! `DataModel:GetFastFlag`, `GetFastInt` and `GetFastString`: Studio
//! answers with the flags its own C++ defines, so here they're the flags
//! the linked Luau defines, as this process has them set (Roblox's own,
//! `rbx_lua::ROBLOX_FFLAGS`, plus the betas). Roblox's engine flags aren't
//! defined in this build, and get Studio's error for an unknown flag.

use std::ffi::{c_char, c_int, CString};

use mlua::{Lua, Result, Value};

use super::super::services::{arg, fail, func};
use super::args::{check, P};

extern "C" {
    // `vendor/luau0-src/luau/Custom/src/lflags.cpp`.
    fn luau_getfflag(name: *const c_char, value: *mut c_int) -> c_int;
    fn luau_getfint(name: *const c_char, value: *mut c_int) -> c_int;
}

fn read(
    name: &str,
    getter: unsafe extern "C" fn(*const c_char, *mut c_int) -> c_int,
) -> Option<i32> {
    let name = CString::new(name).ok()?;
    let mut value: c_int = 0;
    // SAFETY: a NUL-terminated name and a valid out pointer; the getter
    // only walks Luau's static flag list.
    let found = unsafe { getter(name.as_ptr(), &mut value) };
    (found != 0).then_some(value)
}

fn fast_flag(name: &str) -> Option<bool> {
    read(name, luau_getfflag).map(|v| v != 0)
}

fn fast_int(name: &str) -> Option<i32> {
    read(name, luau_getfint)
}

/// What kind of flag `name` is defined as, if it is.
fn kind(name: &str) -> Option<&'static str> {
    if fast_flag(name).is_some() {
        Some("flag")
    } else if fast_int(name).is_some() {
        Some("int")
    } else {
        None
    }
}

pub(super) fn member(lua: &Lua, key: &str) -> Result<Option<Value>> {
    let wanted = match key {
        "GetFastFlag" => "flag",
        "GetFastInt" => "int",
        "GetFastString" => "string",
        _ => return Ok(None),
    };
    func(lua, move |lua, args| {
        let ctx = crate::engine::engine(lua).ctx.clone();
        check(lua, &ctx, &args, &[P::Str], 1)?;
        let name = arg(&args, 0).to_string()?;
        let value = match wanted {
            "flag" => fast_flag(&name).map(Value::Boolean),
            "int" => fast_int(&name).map(|v| Value::Number(v.into())),
            _ => None,
        };
        if let Some(value) = value {
            return Ok(value);
        }
        Err(fail(&match kind(&name) {
            Some(defined) => format!(
                "Flag '{name}' referenced from Lua as '{wanted}', but it was defined as '{defined}'"
            ),
            None => format!("Flag {name} referenced from Lua isn't defined in C++ code"),
        }))
    })
}
