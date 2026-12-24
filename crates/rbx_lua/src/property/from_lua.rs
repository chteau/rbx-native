//! Luau -> `Variant` conversion, type-checked against the reflected property type.

use mlua::{Result, Value};
use rbx_dom::{Content, PhysicalProperties, Variant};

use crate::ctx::Ctx;
use crate::datatypes::cframe::LuaCFrame;
use crate::datatypes::color3::LuaColor3;
use crate::datatypes::content::{LuaContent, Source};
use crate::datatypes::extra::LuaRay;
use crate::datatypes::font::LuaFont;
use crate::datatypes::misc::{LuaBrickColor, LuaNumberRange, LuaUDim, LuaUDim2, LuaVector2};
use crate::datatypes::params::region::{LuaAxes, LuaFaces};
use crate::datatypes::physical_properties::LuaPhysicalProperties;
use crate::datatypes::rect::LuaRect;
use crate::datatypes::sequence::{LuaColorSequence, LuaNumberSequence};
use crate::datatypes::vector3::LuaVector3;
use crate::instance::LuaInstance;
use crate::lua_enum::LuaEnumItem;

fn type_error(name: &str, expected: &str, value: &Value) -> mlua::Error {
    mlua::Error::runtime(format!(
        "Unable to assign property {name}. {expected} expected, got {}",
        crate::datatypes::typeof_name(value)
    ))
}

/// A number, or a string that reads as one (`Transparency = "0.5"`, a
/// TextBox's text assigned as it is), as Roblox coerces.
fn number(name: &str, value: &Value) -> Result<f64> {
    match value {
        Value::Number(n) => Ok(*n),
        Value::Integer(i) => Ok(*i as f64),
        Value::String(text) => text
            .to_str()
            .ok()
            .and_then(|text| text.trim().parse().ok())
            // One that doesn't raises nothing in Studio 0.751 either.
            .map_or(Ok(0.0), Ok),
        other => Err(type_error(name, "number", other)),
    }
}

fn datatype<T: Copy + 'static>(name: &str, expected: &str, value: &Value) -> Result<T> {
    if let Value::UserData(data) = value {
        if let Ok(inner) = data.borrow::<T>() {
            return Ok(*inner);
        }
    }
    Err(type_error(name, expected, value))
}

/// Like `datatype`, for the `Vec`-backed sequence wrappers that cannot be `Copy`.
fn datatype_clone<T: Clone + 'static>(name: &str, expected: &str, value: &Value) -> Result<T> {
    if let Value::UserData(data) = value {
        if let Ok(inner) = data.borrow::<T>() {
            return Ok(inner.clone());
        }
    }
    Err(type_error(name, expected, value))
}

/// `Font` is ambiguous in the reflection database: it names both the newer
/// datatype (`FontFace`) and Roblox's legacy `Enum.Font` (`TextLabel.Font`).
/// The runtime value decides which one a write is targeting.
fn font_or_enum(ctx: &Ctx, name: &str, value: &Value) -> Result<Variant> {
    if let Value::UserData(data) = value {
        if let Ok(font) = data.borrow::<LuaFont>() {
            return Ok(Variant::Font(font.0.clone()));
        }
    }
    enum_variant(ctx, name, "Font", value)
}

pub(crate) fn lua_to_variant(
    ctx: &Ctx,
    name: &str,
    value_type: &str,
    value: &Value,
) -> Result<Variant> {
    match value_type {
        // `nil` reads as `false` (plugins such as F3X write `Visible = nil`).
        "bool" => match value {
            Value::Boolean(flag) => Ok(Variant::Bool(*flag)),
            Value::Nil => Ok(Variant::Bool(false)),
            // A string or a number is taken too (`Anchored = "yes"` and
            // `Anchored = 1` raise nothing in Studio 0.751); what they read
            // back was not measured, and ours goes by Luau's truthiness.
            Value::String(_) | Value::Integer(_) | Value::Number(_) => Ok(Variant::Bool(true)),
            other => Err(type_error(name, "boolean", other)),
        },
        // A ContentId (`Decal.Texture`) is the asset URI as a plain string,
        // which is how a place file stores one too.
        "string" | "ProtectedString" | "BinaryString" | "ContentId" => match value {
            Value::String(text) => Ok(Variant::String(text.to_str()?.to_string())),
            // Roblox coerces a number the way `tostring` would (`Text = 5`).
            Value::Integer(_) | Value::Number(_) => Ok(Variant::String(value.to_string()?)),
            other => Err(type_error(name, "string", other)),
        },
        "float" => Ok(Variant::Float32(number(name, value)? as f32)),
        "double" => Ok(Variant::Float64(number(name, value)?)),
        // A fraction is cut off (`ZIndex = 2.7` reads 2, `-2.7` reads -2),
        // but an `IntValue`, the one `int64` a script writes, rounds half
        // away from zero (2.7 reads 3).
        "int" => Ok(Variant::Int32(number(name, value)? as i32)),
        "int64" => Ok(Variant::Int64(number(name, value)?.round() as i64)),
        "Vector3" => match LuaVector3::of(value) {
            Some(v) => Ok(Variant::Vector3(v.0)),
            None => Err(type_error(name, "Vector3", value)),
        },
        "Vector2" => Ok(Variant::Vector2(
            datatype::<LuaVector2>(name, "Vector2", value)?.0,
        )),
        "CFrame" => Ok(Variant::CFrame(
            datatype::<LuaCFrame>(name, "CoordinateFrame", value)?.0,
        )),
        "Color3" => Ok(Variant::Color3(
            datatype::<LuaColor3>(name, "Color3", value)?.0,
        )),
        "UDim" => Ok(Variant::UDim(datatype::<LuaUDim>(name, "UDim", value)?.0)),
        "UDim2" => Ok(Variant::UDim2(
            datatype::<LuaUDim2>(name, "UDim2", value)?.0,
        )),
        "NumberRange" => Ok(Variant::NumberRange(
            datatype::<LuaNumberRange>(name, "NumberRange", value)?.0,
        )),
        "BrickColor" => Ok(Variant::BrickColor(
            datatype::<LuaBrickColor>(name, "BrickColor", value)?.number(),
        )),
        "NumberSequence" => Ok(Variant::NumberSequence(
            datatype_clone::<LuaNumberSequence>(name, "NumberSequence", value)?.0,
        )),
        "ColorSequence" => Ok(Variant::ColorSequence(
            datatype_clone::<LuaColorSequence>(name, "ColorSequence", value)?.0,
        )),
        "Ray" => {
            let ray = datatype::<LuaRay>(name, "Ray", value)?;
            Ok(Variant::Ray {
                origin: ray.origin,
                direction: ray.direction,
            })
        }
        "Faces" => Ok(Variant::Faces(
            datatype::<LuaFaces>(name, "Faces", value)?.saved(),
        )),
        "Axes" => Ok(Variant::Axes(
            datatype::<LuaAxes>(name, "Axes", value)?.saved(),
        )),
        "Rect" => Ok(Variant::Rect(datatype::<LuaRect>(name, "Rect", value)?.0)),
        "PhysicalProperties" => match value {
            Value::Nil => Ok(Variant::PhysicalProperties(PhysicalProperties::Default)),
            other => Ok(Variant::PhysicalProperties(
                datatype::<LuaPhysicalProperties>(name, "PhysicalProperties", other)?.0,
            )),
        },
        "Font" => font_or_enum(ctx, name, value),
        "Content" => match value {
            Value::String(text) => Ok(Variant::Content(Content::Uri(text.to_str()?.to_string()))),
            Value::Nil => Ok(Variant::Content(Content::None)),
            Value::UserData(data) if data.is::<LuaContent>() => {
                Ok(Variant::Content(match &data.borrow::<LuaContent>()?.0 {
                    Source::None => Content::None,
                    Source::Uri(uri) => Content::Uri(uri.clone()),
                    Source::Opaque(referent) => Content::Object(*referent),
                    Source::Object(Value::UserData(object)) => {
                        match crate::editable::editable_ref(object) {
                            Some(referent) => Content::Object(referent),
                            None => return Err(type_error(name, "Content", value)),
                        }
                    }
                    Source::Object(_) => return Err(type_error(name, "Content", value)),
                }))
            }
            other => Err(type_error(name, "Content", other)),
        },
        other => {
            if ctx.database().enum_items(other).is_some() {
                return enum_variant(ctx, name, other, value);
            }
            if ctx.database().class(other).is_some() {
                return reference(ctx, name, other, value);
            }
            Err(mlua::Error::runtime(format!(
                "Unable to assign property {name}: type {other} is not supported yet"
            )))
        }
    }
}

fn enum_variant(ctx: &Ctx, name: &str, enum_name: &str, value: &Value) -> Result<Variant> {
    match value {
        Value::UserData(data) => {
            let item = data
                .borrow::<LuaEnumItem>()
                .map_err(|_| type_error(name, "EnumItem, number, or string", value))?;
            if item.enum_name() != enum_name {
                return Err(mlua::Error::runtime(format!(
                    "Unable to assign property {name}. EnumItem of type {enum_name} expected, \
                     got an EnumItem of type {}",
                    item.enum_name()
                )));
            }
            Ok(Variant::Enum(item.value()))
        }
        // Roblox accepts the ordinal and the item name as well as the EnumItem,
        // but only an ordinal the enum has. A fraction is cut to a whole
        // number first, and one that isn't a number is 0.
        Value::Integer(_) | Value::Number(_) => {
            let ordinal = match value {
                Value::Integer(n) => *n as f64,
                Value::Number(n) => *n,
                _ => f64::NAN,
            };
            let ordinal = ordinal as i32;
            u32::try_from(ordinal)
                .ok()
                .filter(|n| ctx.database().enum_name(enum_name, *n).is_some())
                .map(Variant::Enum)
                .ok_or_else(|| {
                    mlua::Error::runtime(format!(
                        "Unable to assign property {name}. Invalid value {ordinal} for enum {enum_name}"
                    ))
                })
        }
        Value::String(text) => {
            let item = text.to_str()?.to_string();
            ctx.database()
                .enum_items(enum_name)
                .and_then(|items| items.iter().find(|(candidate, _)| *candidate == item))
                .map(|(_, ordinal)| Variant::Enum(*ordinal))
                .ok_or_else(|| {
                    mlua::Error::runtime(format!(
                        "Unable to assign property {name}. Invalid value \"{item}\" for enum {enum_name}"
                    ))
                })
        }
        other => Err(type_error(name, "EnumItem, number, or string", other)),
    }
}

fn reference(ctx: &Ctx, name: &str, class: &str, value: &Value) -> Result<Variant> {
    if let Value::UserData(data) = value {
        if let Ok(instance) = data.borrow::<LuaInstance>() {
            return Ok(Variant::Ref(instance.referent()));
        }
        if let Some(referent) = ctx.handle_referent(data) {
            return Ok(Variant::Ref(referent));
        }
    }
    // `nil` never gets here: `property::set` clears the entry instead, since
    // `Variant` has no null reference.
    Err(type_error(name, class, value))
}
