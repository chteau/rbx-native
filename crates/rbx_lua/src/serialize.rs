//! `SerializationService:SerializeValue` and `DeserializeValue`, which all
//! three VMs have (the Command Bar, plugins and Local Run).
//!
//! Roblox doesn't document the format. Everything here was read off real
//! Studio 0.750 from the Command Bar, by feeding values in and reading the
//! bytes out (and the other way round): a one-byte type tag, then the value
//! little-endian. Only `SerializationFormat.Binary` works there; `Json` and
//! `Luau` say they aren't implemented yet, and so do they here.
//!
//! The service's instance half lives in `instances`.

mod decode;
mod encode;
mod instances;
#[cfg(test)]
mod tests;

use mlua::{Lua, MultiValue, Result, Value};

use crate::ctx::Ctx;
use crate::instance::LuaInstance;
use crate::lua_enum::LuaEnumItem;
use crate::unreleased::{lacking, Caller};

/// What a type tag stands for, as Studio writes and reads them.
mod tag {
    pub(super) const NIL: u8 = 0x01;
    pub(super) const STRING: u8 = 0x02;
    pub(super) const BOOL: u8 = 0x03;
    pub(super) const INT32: u8 = 0x04;
    pub(super) const FLOAT32: u8 = 0x05;
    pub(super) const FLOAT64: u8 = 0x06;
    pub(super) const ARRAY: u8 = 0x07;
    pub(super) const DICTIONARY: u8 = 0x08;
    pub(super) const UDIM: u8 = 0x09;
    pub(super) const UDIM2: u8 = 0x0a;
    pub(super) const RAY: u8 = 0x0b;
    pub(super) const FACES: u8 = 0x0c;
    pub(super) const AXES: u8 = 0x0d;
    pub(super) const BRICK_COLOR: u8 = 0x0e;
    pub(super) const COLOR3: u8 = 0x0f;
    pub(super) const VECTOR2: u8 = 0x10;
    pub(super) const VECTOR3: u8 = 0x11;
    pub(super) const VECTOR2_INT16: u8 = 0x12;
    pub(super) const VECTOR3_INT16: u8 = 0x13;
    pub(super) const CFRAME: u8 = 0x14;
    pub(super) const ENUM_ITEM: u8 = 0x15;
    pub(super) const INSTANCE: u8 = 0x16;
    pub(super) const NUMBER_SEQUENCE: u8 = 0x17;
    pub(super) const NUMBER_SEQUENCE_KEYPOINT: u8 = 0x18;
    pub(super) const COLOR_SEQUENCE: u8 = 0x19;
    pub(super) const COLOR_SEQUENCE_KEYPOINT: u8 = 0x1a;
    pub(super) const NUMBER_RANGE: u8 = 0x1b;
    pub(super) const RECT: u8 = 0x1c;
    pub(super) const PHYSICAL_PROPERTIES: u8 = 0x1d;
    /// Three bytes that read back as nil.
    pub(super) const THREE_BYTES: u8 = 0x1e;
    pub(super) const REGION3: u8 = 0x1f;
    pub(super) const REGION3_INT16: u8 = 0x20;
    pub(super) const FONT: u8 = 0x21;
    pub(super) const SECURITY_CAPABILITIES: u8 = 0x22;
    pub(super) const PATH2D_CONTROL_POINT: u8 = 0x23;
    pub(super) const TWEEN_INFO: u8 = 0x24;
    pub(super) const INSTANCE_REF: u8 = 0x25;
    pub(super) const INT64: u8 = 0x26;
    /// A length-prefixed blob that reads back as nil.
    pub(super) const BLOB: u8 = 0x27;
    pub(super) const BUFFER: u8 = 0x28;
    /// Never written; read like `TWEEN_INFO`.
    pub(super) const TWEEN_INFO_ALT: u8 = 0x2a;
}

/// Tables nest at most this deep, both ways.
const MAX_DEPTH: usize = 100;
/// Table entries in one value, both ways.
const MAX_ENTRIES: usize = 250_000;
/// Bytes of strings, buffers and dictionary keys `SerializeValue` takes.
const MAX_BYTES: usize = 4_194_304;

/// `SerializationService[key]` for its methods, `None` for any other member
/// or class. Game scripts can index the instance methods but not call them.
pub(crate) fn member(
    lua: &Lua,
    ctx: &Ctx,
    class: &str,
    key: &str,
    caller: Caller,
) -> Result<Option<Value>> {
    if class != "SerializationService" {
        return Ok(None);
    }
    let f = match key {
        "SerializeInstancesAsync" | "DeserializeInstancesAsync" if caller == Caller::Game => {
            let message = lacking("call", key, "PluginOrOpenCloud");
            lua.create_function(move |_, _: MultiValue| -> Result<()> {
                Err(mlua::Error::runtime(message.clone()))
            })?
        }
        "SerializeInstancesAsync" => instances::serialize_method(lua, ctx)?,
        "DeserializeInstancesAsync" => instances::deserialize_method(lua, ctx)?,
        "SerializeValue" => {
            let ctx = ctx.clone();
            lua.create_function(move |lua, args: MultiValue| {
                let (value, format) = method_args(args, "SerializeValue")?;
                if value.is_nil() {
                    return Err(mlua::Error::runtime("Argument 1 missing or nil"));
                }
                check_format(&format, "SerializeValue")?;
                let bytes = encode::encode(&ctx, &value)?;
                lua.create_buffer(bytes).map(Value::Buffer)
            })?
        }
        "DeserializeValue" => {
            let ctx = ctx.clone();
            lua.create_function(move |lua, args: MultiValue| {
                let (value, format) = method_args(args, "DeserializeValue")?;
                let bytes = match &value {
                    Value::Buffer(buffer) => buffer.to_vec(),
                    Value::Nil => return Err(mlua::Error::runtime("Argument 1 missing or nil")),
                    other => {
                        return Err(mlua::Error::runtime(format!(
                            "Unable to cast {} to buffer",
                            cast_name(other)
                        )))
                    }
                };
                check_format(&format, "DeserializeValue")?;
                decode::decode(lua, &ctx, &bytes)
            })?
        }
        _ => return Ok(None),
    };
    Ok(Some(Value::Function(f)))
}

/// `self` must be the service: a `.` call says so the way Roblox does.
fn method_args(args: MultiValue, name: &str) -> Result<(Value, Value)> {
    let mut args = args.into_iter();
    let this = args.next().unwrap_or(Value::Nil);
    let is_service = matches!(&this, Value::UserData(data) if data.is::<LuaInstance>());
    if !is_service {
        return Err(mlua::Error::runtime(format!(
            "Expected ':' not '.' calling member function {name}"
        )));
    }
    Ok((
        args.next().unwrap_or(Value::Nil),
        args.next().unwrap_or(Value::Nil),
    ))
}

/// What a value is called in Roblox's cast errors.
fn cast_name(value: &Value) -> &'static str {
    match value {
        Value::Integer(_) | Value::Number(_) => "double",
        Value::Boolean(_) => "bool",
        other => other.type_name(),
    }
}

/// `SerializationFormat` as Roblox casts it: nil is `Binary`, as are its
/// name and number; only `Binary` is implemented.
fn check_format(format: &Value, method: &str) -> Result<()> {
    let name = match format {
        Value::Nil => "Binary".to_owned(),
        Value::Integer(n) => format_name(*n as f64)?,
        Value::Number(n) => format_name(*n)?,
        Value::String(s) => s.to_str()?.to_string(),
        Value::UserData(data) if data.is::<LuaEnumItem>() => {
            let item = data.borrow::<LuaEnumItem>()?;
            if item.enum_name() != "SerializationFormat" {
                return Err(mlua::Error::runtime(format!(
                    "Unable to cast {} to SerializationFormat",
                    item.enum_name()
                )));
            }
            item.item_name().to_owned()
        }
        other => {
            return Err(mlua::Error::runtime(format!(
                "Unable to cast {} to SerializationFormat",
                cast_name(other)
            )))
        }
    };
    match name.as_str() {
        "Binary" => Ok(()),
        "Json" | "Luau" => Err(mlua::Error::runtime(format!(
            "SerializationService:{method}: SerializationFormat.{name} is not yet implemented"
        ))),
        _ => Err(mlua::Error::runtime(
            "Unable to cast value to SerializationFormat",
        )),
    }
}

fn format_name(n: f64) -> Result<String> {
    Ok(match n {
        0.0 => "Binary",
        1.0 => "Json",
        2.0 => "Luau",
        _ => "",
    }
    .to_owned())
}
