//! Roblox datatypes exposed to Luau: userdata, but for `Vector3`, which is
//! Luau's native vector as in Roblox.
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

use mlua::{Lua, Result, Value};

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
        Value::Vector(_) => "Vector3".into(),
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
        typeof_name(value)
    )))
}

/// A datatype's `__newindex`: they are values, nothing in one can be set.
pub(crate) fn read_only<T: mlua::UserData, M: mlua::UserDataMethods<T>>(methods: &mut M) {
    methods.add_meta_function(
        mlua::MetaMethod::NewIndex,
        |_, (_, key, _): (Value, Value, Value)| {
            Err::<(), _>(mlua::Error::runtime(format!(
                "{} cannot be assigned to",
                key.to_string()?
            )))
        },
    );
}

/// The member a script asked a datatype for: names only (`cf[1]` raises).
pub(crate) fn member_name(lua: &Lua, key: &Value) -> Result<String> {
    match key {
        Value::String(name) => Ok(name.to_str()?.to_string()),
        other => Err(located(
            lua,
            &format!(
                "invalid argument #2 (string expected, got {})",
                typeof_name(other)
            ),
        )),
    }
}

pub(crate) fn register(lua: &Lua) -> Result<()> {
    let globals = lua.globals();
    vector3::install(lua)?;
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
    lowercase_constructors(lua)
}

/// `message` with `luaL_error`'s position of the calling line in front
/// (`Server:74: invalid argument #2 (Vector3 expected, got number)`).
pub(crate) fn located(lua: &Lua, message: &str) -> mlua::Error {
    let at = |level| {
        lua.inspect_stack(level, |debug| {
            let line = debug.current_line()?;
            Some(format!("{}:{line}: ", debug.source().short_src?))
        })
        .flatten()
    };
    // mlua reads a userdata's fields through a small chunk of its own, and
    // what yields goes through one of ours.
    let internal = |line: &str| {
        let chunk = line.split(':').next().unwrap_or_default();
        crate::engine::scheduler::internal_chunk(chunk)
    };
    let where_ = match at(1) {
        Some(line) if internal(&line) => at(2),
        line => line,
    }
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
