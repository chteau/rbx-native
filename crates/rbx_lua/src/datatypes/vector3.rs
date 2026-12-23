//! `Vector3` datatype: Luau's native `vector`, as in Roblox.
//!
//! A Vector3 is a value, not an object: equal ones are one table key, they
//! cost no allocation, and the VM does their arithmetic itself. The members
//! (`Magnitude`, `Dot`, `Lerp`…) live on the vector type's metatable
//! (`vector3.luau`), which also names the type `Vector3` for `typeof` and
//! the VM's own errors (`attempt to perform arithmetic (add) on Vector3 and
//! number`).

use std::ffi::c_int;

use mlua::{ffi, FromLua, Function, IntoLua, Lua, Result, Table, Value};
use rbx_dom::Vector3Data;

use super::typeof_name;
use crate::lua_enum::LuaEnumItem;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LuaVector3(pub(crate) Vector3Data);

impl LuaVector3 {
    pub(crate) fn new(x: f32, y: f32, z: f32) -> Self {
        LuaVector3(Vector3Data { x, y, z })
    }

    /// `value` if it is a Vector3.
    pub(crate) fn of(value: &Value) -> Option<Self> {
        match value {
            Value::Vector(v) => Some(LuaVector3::new(v.x(), v.y(), v.z())),
            _ => None,
        }
    }

    /// `value` as a Vector3 argument, or the error naming what it is.
    pub(crate) fn arg(value: &Value) -> Result<Self> {
        LuaVector3::of(value).ok_or_else(|| {
            mlua::Error::runtime(format!("Vector3 expected, got {}", typeof_name(value)))
        })
    }
}

impl IntoLua for LuaVector3 {
    fn into_lua(self, _: &Lua) -> Result<Value> {
        Ok(Value::Vector(mlua::Vector::new(
            self.0.x, self.0.y, self.0.z,
        )))
    }
}

impl FromLua for LuaVector3 {
    fn from_lua(value: Value, _: &Lua) -> Result<Self> {
        LuaVector3::arg(&value)
    }
}

/// `v` as `tostring` writes it (`0.10000000149011612, 1, -0`): each
/// component as Luau prints a number, the float32 widened to a double.
/// mlua's own `Display` is `vector(…)`, which no script ever sees.
pub(crate) fn text(v: &mlua::Vector) -> String {
    [v.x(), v.y(), v.z()]
        .map(|n| luau_number(n.into()))
        .join(", ")
}

/// Luau's `tostring` of a number: the shortest digits that read back the
/// same, in fixed point while the decimal point lands within -5..=21 of
/// them, else `1.5e+22`.
fn luau_number(n: f64) -> String {
    if n.is_nan() {
        return "nan".into();
    }
    let sign = if n.is_sign_negative() { "-" } else { "" };
    if n.is_infinite() {
        return format!("{sign}inf");
    }
    if n == 0.0 {
        return format!("{sign}0");
    }
    let scientific = format!("{:e}", n.abs());
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let digits = mantissa.replace('.', "");
    let dot = exponent.parse::<i32>().unwrap_or(0) + 1;
    let len = digits.len() as i32;
    let body = match dot {
        ..=-6 | 22.. => {
            let (first, rest) = digits.split_at(1);
            let point = if rest.is_empty() { "" } else { "." };
            let exp = dot - 1;
            let exp_sign = if exp < 0 { '-' } else { '+' };
            format!("{first}{point}{rest}e{exp_sign}{:02}", exp.abs())
        }
        ..=0 => format!("0.{}{digits}", "0".repeat((-dot) as usize)),
        _ if dot >= len => format!("{digits}{}", "0".repeat((dot - len) as usize)),
        _ => format!("{}.{}", &digits[..dot as usize], &digits[dot as usize..]),
    };
    format!("{sign}{body}")
}

/// `Vector3`'s `__index`, over the methods (its first upvalue) and what
/// answers the rest (its second). The VM only reads the axes itself, and
/// `Magnitude` and `Unit` are what a game's inner loops are made of: asked
/// of a Lua function each read ran the interpreter anew, two thirds of the
/// time a crowd looking for its neighbours took.
unsafe extern "C-unwind" fn index(state: *mut ffi::lua_State) -> c_int {
    let v = ffi::lua_tovector(state, 1);
    if !v.is_null() && ffi::lua_type(state, 2) == ffi::LUA_TSTRING {
        let [x, y, z] = [*v, *v.add(1), *v.add(2)];
        let magnitude = || (x * x + y * y + z * z).sqrt();
        let mut length = 0;
        let key = ffi::lua_tolstring(state, 2, &mut length);
        match std::slice::from_raw_parts(key.cast::<u8>(), length) {
            b"Magnitude" | b"magnitude" => {
                ffi::lua_pushnumber(state, f64::from(magnitude()));
                return 1;
            }
            // A zero vector's unit is NaN on every axis, as in Roblox.
            b"Unit" | b"unit" => {
                let m = magnitude();
                ffi::lua_pushvector(state, x / m, y / m, z / m);
                return 1;
            }
            _ => {}
        }
        ffi::lua_pushvalue(state, 2);
        if ffi::lua_rawget(state, ffi::lua_upvalueindex(1)) != ffi::LUA_TNIL {
            return 1;
        }
    }
    ffi::lua_settop(state, 2);
    ffi::lua_pushvalue(state, ffi::lua_upvalueindex(2));
    ffi::lua_insert(state, 1);
    ffi::lua_call(state, 2, 1);
    1
}

/// Hangs the Vector3 members on the vector type.
pub(crate) fn install(lua: &Lua) -> Result<()> {
    let (meta, methods, member): (Table, Table, Function) = lua
        .load(include_str!("vector3.luau"))
        .set_name("=Vector3")
        .eval()?;
    // SAFETY: the two values are on the stack for the closure to take, and
    // `index` only reads its own arguments and upvalues, by their types.
    let index: Function = unsafe {
        lua.exec_raw((methods, member), |state| {
            ffi::lua_pushcclosured(state, index, c"__index".as_ptr(), 2);
        })?
    };
    meta.raw_set("__index", index)?;
    lua.set_type_metatable::<mlua::Vector>(Some(meta));
    Ok(())
}

pub(crate) fn constructors(lua: &Lua) -> Result<Table> {
    let table = lua.create_table()?;
    table.set(
        "new",
        lua.create_function(|_, (x, y, z): (Value, Value, Value)| {
            // Anything that isn't a number counts as 0 (`Vector3.new("a")`
            // is `0, 0, 0` in Roblox).
            let axis = |value: &Value| match value {
                Value::Integer(n) => *n as f32,
                Value::Number(n) => *n as f32,
                Value::String(text) => text
                    .to_str()
                    .ok()
                    .and_then(|text| text.trim().parse().ok())
                    .unwrap_or(0.0),
                _ => 0.0,
            };
            Ok(LuaVector3::new(axis(&x), axis(&y), axis(&z)))
        })?,
    )?;
    table.set("zero", LuaVector3::new(0.0, 0.0, 0.0))?;
    table.set("one", LuaVector3::new(1.0, 1.0, 1.0))?;
    table.set("xAxis", LuaVector3::new(1.0, 0.0, 0.0))?;
    table.set("yAxis", LuaVector3::new(0.0, 1.0, 0.0))?;
    table.set("zAxis", LuaVector3::new(0.0, 0.0, 1.0))?;
    table.set(
        "FromNormalId",
        lua.create_function(|_, item: Value| {
            // Right, Top, Back, Left, Bottom, Front, `Enum.NormalId`'s order.
            let [x, y, z] = match enum_value(&item, "NormalId")? {
                0 => [1.0, 0.0, 0.0],
                1 => [0.0, 1.0, 0.0],
                2 => [0.0, 0.0, 1.0],
                3 => [-1.0, 0.0, 0.0],
                4 => [0.0, -1.0, 0.0],
                _ => [0.0, 0.0, -1.0],
            };
            Ok(LuaVector3::new(x, y, z))
        })?,
    )?;
    table.set(
        "FromAxis",
        lua.create_function(|_, item: Value| {
            let [x, y, z] = match enum_value(&item, "Axis")? {
                0 => [1.0, 0.0, 0.0],
                1 => [0.0, 1.0, 0.0],
                _ => [0.0, 0.0, 1.0],
            };
            Ok(LuaVector3::new(x, y, z))
        })?,
    )?;
    Ok(table)
}

/// The value of an `Enum.<expected>` item, or the error Roblox gives for
/// anything else.
fn enum_value(item: &Value, expected: &str) -> Result<u32> {
    if let Value::UserData(data) = item {
        if let Ok(item) = data.borrow::<LuaEnumItem>() {
            if item.enum_name() == expected {
                return Ok(item.value());
            }
        }
    }
    // Roblox also takes an item's name or value where an enum is expected.
    let names: &[&str] = match expected {
        "NormalId" => &["Right", "Top", "Back", "Left", "Bottom", "Front"],
        _ => &["X", "Y", "Z"],
    };
    match item {
        Value::String(name) => {
            let name = name.to_str()?;
            if let Some(index) = names.iter().position(|n| *n == &*name) {
                return Ok(index as u32);
            }
        }
        Value::Integer(n) if (0..names.len() as i64).contains(n) => return Ok(*n as u32),
        Value::Number(n) if (0.0..names.len() as f64).contains(n) => return Ok(*n as u32),
        _ => {}
    }
    Err(mlua::Error::runtime(format!(
        "invalid argument #1 (Enum.{expected} expected, got {})",
        item.type_name()
    )))
}

#[cfg(test)]
mod tests;
