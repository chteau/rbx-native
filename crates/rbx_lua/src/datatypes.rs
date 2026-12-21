//! Roblox datatypes exposed to Luau as userdata.
//!
//! Each one maps onto the matching `rbx_dom::Variant` payload, so a value read
//! from the DOM, passed through a script and written back keeps its exact
//! representation.

pub(crate) mod cframe;
pub(crate) mod color3;
pub(crate) mod content;
pub(crate) mod extra;
pub(crate) mod font;
pub(crate) mod int16;
pub(crate) mod misc;
pub(crate) mod params;
pub(crate) mod physical_properties;
pub(crate) mod rect;
pub(crate) mod secret;
pub(crate) mod sequence;
pub(crate) mod udim;
pub(crate) mod vector3;

use mlua::{IntoLua, Lua, Result, Value};

/// Accepts both Luau number representations, since integers and floats are
/// distinct `Value` variants but interchangeable as datatype components.
pub(crate) fn number_arg(value: &Value) -> Option<f32> {
    match value {
        Value::Number(n) => Some(*n as f32),
        Value::Integer(i) => Some(*i as f32),
        _ => None,
    }
}

/// `typeof(value)`: a datatype's `__type`, `number` for any number.
pub(crate) fn typeof_name(value: &Value) -> String {
    match value {
        Value::Integer(_) | Value::Number(_) => "number".into(),
        Value::UserData(data) => data
            .metatable()
            .ok()
            .and_then(|meta| meta.get::<Option<String>>("__type").ok().flatten())
            .unwrap_or_else(|| "userdata".into()),
        other => other.type_name().into(),
    }
}

/// `value` the way Roblox writes the numbers of a `NumberRange`, a
/// sequence, a `Color3` or a `TweenInfo` in `tostring`: C's `%g`, six
/// significant digits, no trailing zeros, an exponent past them
/// (`0.333333`, `1e-07`, `1.23457e+08`).
pub(crate) fn g6(value: f32) -> String {
    let value = f64::from(value);
    match value.is_finite() {
        true => g(value, 6),
        false => value.to_string().to_lowercase(),
    }
}

/// `value` the way Roblox writes the float32 components of most datatypes
/// (`UDim`, `UDim2`, `Vector2`, `CFrame`, `Rect`, `Ray`, `Region3`) in
/// `tostring`: `%.9g`, enough digits to tell any two floats apart
/// (`0.1` reads `0.100000001`), and `INF`/`-INF`/`NAN` in capitals
/// (Studio 0.751).
pub(crate) fn g9(value: f32) -> String {
    match value {
        v if v.is_nan() => "NAN".into(),
        v if v.is_infinite() => if v > 0.0 { "INF" } else { "-INF" }.into(),
        v => g(f64::from(v), 9),
    }
}

/// C's `%.<digits>g` for a finite `value`.
fn g(value: f64, digits: i32) -> String {
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.into();
    }
    // Rounded to `digits` digits first: that decides the exponent, as in C.
    let sci = format!("{value:.*e}", (digits - 1) as usize);
    let (mantissa, exponent) = sci.split_once('e').expect("`e` formatting has an exponent");
    let exponent: i32 = exponent
        .parse()
        .expect("`e` formatting has an integer exponent");
    let trim = |text: String| -> String {
        match text.contains('.') {
            true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
            false => text,
        }
    };
    if (-4..digits).contains(&exponent) {
        trim(format!("{value:.*}", (digits - 1 - exponent) as usize))
    } else {
        let sign = if exponent < 0 { '-' } else { '+' };
        format!(
            "{}e{sign}{:02}",
            trim(mantissa.to_owned()),
            exponent.unsigned_abs()
        )
    }
}

pub(crate) fn from_userdata<T: Copy + 'static>(value: &Value, expected: &str) -> Result<T> {
    if let Value::UserData(data) = value {
        if let Ok(inner) = data.borrow::<T>() {
            return Ok(*inner);
        }
    }
    Err(mlua::Error::runtime(format!(
        "{expected} expected, got {}",
        value.type_name()
    )))
}

pub(crate) fn register(lua: &Lua) -> Result<()> {
    let globals = lua.globals();
    globals.set("Vector3", vector3::constructors(lua)?)?;
    globals.set("CFrame", cframe::constructors(lua)?)?;
    globals.set("Color3", color3::constructors(lua)?)?;
    globals.set("Vector2", misc::vector2(lua)?)?;
    globals.set("UDim", misc::udim(lua)?)?;
    globals.set("UDim2", misc::udim2(lua)?)?;
    globals.set("NumberRange", misc::number_range(lua)?)?;
    globals.set("BrickColor", misc::brick_color(lua)?)?;
    globals.set("Rect", rect::constructors(lua)?)?;
    globals.set(
        "PhysicalProperties",
        physical_properties::constructors(lua)?,
    )?;
    globals.set("Font", font::constructors(lua)?)?;
    globals.set("Content", content::constructors(lua)?)?;
    globals.set("NumberSequence", sequence::number_sequence(lua)?)?;
    globals.set(
        "NumberSequenceKeypoint",
        sequence::number_sequence_keypoint(lua)?,
    )?;
    globals.set("ColorSequence", sequence::color_sequence(lua)?)?;
    globals.set(
        "ColorSequenceKeypoint",
        sequence::color_sequence_keypoint(lua)?,
    )?;
    extra::register(lua)?;
    params::register(lua)?;
    udim::register(lua)?;
    int16::register(lua)?;
    buffer_vectors(lua)?;
    lowercase_constructors(lua)
}

/// The buffer vector functions `buffer_vectors` wraps: every VM's compiler
/// turns their fastcalls off, which in a safe environment would call
/// Luau's originals and skip the wrappers.
pub(crate) const BUFFER_VECTOR_BUILTINS: [&str; 4] = [
    "buffer.readvectorf32x2",
    "buffer.readvectorf32x3",
    "buffer.writevectorf32x2",
    "buffer.writevectorf32x3",
];

/// `buffer.readvectorf32x2/x3` and `writevectorf32x2/x3` on our `Vector3`:
/// Roblox's `Vector3` is Luau's native vector, ours is userdata, so reads
/// hand back a `Vector3` (z 0 for x2) and writes take one too, besides a
/// native vector. The originals still do the checks, so bad arguments and
/// out-of-bounds offsets get Luau's own messages, positioned the same.
fn buffer_vectors(lua: &Lua) -> Result<()> {
    let buffer: mlua::Table = lua.globals().get("buffer")?;
    for name in ["readvectorf32x2", "readvectorf32x3"] {
        let raw: mlua::Function = buffer.get(name)?;
        let read = lua.create_function(move |lua, args: mlua::MultiValue| {
            match raw.call::<Value>(args).map_err(|e| raised(lua, e))? {
                Value::Vector(v) => vector3::LuaVector3::new(v.x(), v.y(), v.z()).into_lua(lua),
                other => Ok(other),
            }
        })?;
        buffer.set(name, read)?;
    }
    for name in ["writevectorf32x2", "writevectorf32x3"] {
        let raw: mlua::Function = buffer.get(name)?;
        let write = lua.create_function(move |lua, mut args: mlua::MultiValue| {
            if let Some(value) = args.get_mut(2) {
                if let Ok(v) = from_userdata::<vector3::LuaVector3>(value, "Vector3") {
                    *value = Value::Vector(mlua::Vector::new(v.0.x, v.0.y, v.0.z));
                }
            }
            raw.call::<()>(args).map_err(|e| raised(lua, e))
        })?;
        buffer.set(name, write)?;
    }
    Ok(())
}

/// An error the original raised, as if the script had called it directly:
/// no mlua traceback, and `luaL_error`'s position of the calling line.
fn raised(lua: &Lua, error: mlua::Error) -> mlua::Error {
    match crate::instance::untraced(error) {
        mlua::Error::RuntimeError(message) => located(lua, &message),
        other => other,
    }
}

/// `message` with `luaL_error`'s position of the calling line in front
/// (`Server:74: invalid argument #2 (Vector3 expected, got number)`).
pub(crate) fn located(lua: &Lua, message: &str) -> mlua::Error {
    let where_ = lua
        .inspect_stack(1, |debug| {
            let line = debug.current_line()?;
            Some(format!("{}:{line}: ", debug.source().short_src?))
        })
        .flatten()
        .unwrap_or_default();
    mlua::Error::RuntimeError(where_ + message)
}

/// `Vector3.fromNormalId`, `CFrame.fromAxisAngle`…: Roblox answers to the
/// constructors' lowercase-first spellings too.
fn lowercase_constructors(lua: &Lua) -> Result<()> {
    for global in ["Vector3", "Vector2", "CFrame", "Color3", "UDim2"] {
        let table: mlua::Table = lua.globals().get(global)?;
        let mut aliases = Vec::new();
        for pair in table.pairs::<String, Value>() {
            let (key, value) = pair?;
            let mut chars = key.chars();
            if let Some(first) = chars.next().filter(char::is_ascii_uppercase) {
                let alias: String = first.to_ascii_lowercase().to_string() + chars.as_str();
                aliases.push((alias, value));
            }
        }
        for (alias, value) in aliases {
            if table.get::<Value>(alias.as_str())?.is_nil() {
                table.set(alias, value)?;
            }
        }
    }
    Ok(())
}
