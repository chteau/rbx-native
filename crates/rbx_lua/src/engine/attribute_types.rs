//! The attribute types a plugin argument (`Arg`) has no case for: `CFrame`,
//! `UDim`, `UDim2`, `NumberRange`, `NumberSequence`, `ColorSequence`, `Rect`,
//! `Font`, and an `Instance`, which an `Arg` would only carry one way. Studio
//! stores and hands back every one of them, so they go through the property
//! converters instead: an `Instance` attribute reads like an
//! `ObjectValue.Value`, nil once its target is destroyed.

use mlua::{Lua, Result, Value};
use rbx_dom::Variant;

use crate::ctx::Ctx;
use crate::datatypes::cframe::LuaCFrame;
use crate::datatypes::font::LuaFont;
use crate::datatypes::misc::LuaNumberRange;
use crate::datatypes::rect::LuaRect;
use crate::datatypes::sequence::{LuaColorSequence, LuaNumberSequence};
use crate::datatypes::udim::{LuaUDim, LuaUDim2};
use crate::instance::LuaInstance;
use crate::property::{from_lua, to_lua};

/// The value a script reads for `variant`, when it is one of these types.
pub(super) fn to_value(lua: &Lua, ctx: &Ctx, variant: &Variant) -> Result<Option<Value>> {
    match variant {
        Variant::CFrame(_)
        | Variant::UDim(_)
        | Variant::UDim2(_)
        | Variant::NumberRange(_)
        | Variant::NumberSequence(_)
        | Variant::ColorSequence(_)
        | Variant::Rect(_)
        | Variant::Font(_)
        | Variant::Ref(_) => to_lua::variant_to_lua(lua, ctx, "", "", variant).map(Some),
        _ => Ok(None),
    }
}

/// What `value` is stored as, when it is one of these types.
pub(super) fn from_value(ctx: &Ctx, name: &str, value: &Value) -> Result<Option<Variant>> {
    let Value::UserData(data) = value else {
        return Ok(None);
    };
    let value_type = if data.is::<LuaCFrame>() {
        "CFrame"
    } else if data.is::<LuaUDim>() {
        "UDim"
    } else if data.is::<LuaUDim2>() {
        "UDim2"
    } else if data.is::<LuaNumberRange>() {
        "NumberRange"
    } else if data.is::<LuaNumberSequence>() {
        "NumberSequence"
    } else if data.is::<LuaColorSequence>() {
        "ColorSequence"
    } else if data.is::<LuaRect>() {
        "Rect"
    } else if data.is::<LuaFont>() {
        "Font"
    } else if data.is::<LuaInstance>() || ctx.handle_referent(data).is_some() {
        "Instance"
    } else {
        return Ok(None);
    };
    from_lua::lua_to_variant(ctx, name, value_type, value).map(Some)
}
