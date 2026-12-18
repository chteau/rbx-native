//! `MaterialService:GetBaseMaterialOverride`, `SetBaseMaterialOverride` and
//! `GetMaterialVariant`, for every caller (the Command Bar, plugins, MCP's `execute_luau`, game
//! scripts in a run). Both go through the service's `<Material>Name`
//! property, which scripts can't touch directly ("BrickName is not a valid
//! member") but which is what the place file saves and the renderer reads.
//!
//! Read off real Studio 0.751: a material with no such property is "not
//! supported", the name is stored as given (unchecked, `""` and numbers
//! included), and no `Changed` fires. `GetMaterialVariant` finds a variant
//! anywhere under the service (not elsewhere) by name and `BaseMaterial`.

use mlua::{IntoLua, Lua, MultiValue, Result, Value};
use rbx_dom::{Ref, Variant};

use crate::ctx::Ctx;
use crate::instance::LuaInstance;
use crate::lua_enum::LuaEnumItem;

const CLASS: &str = "MaterialService";
const MATERIAL: &str = "Material";

/// The method `key` names on `class`, if it is one of the three.
pub(crate) fn member(
    lua: &Lua,
    ctx: &Ctx,
    referent: Ref,
    class: &str,
    key: &str,
) -> Result<Option<Value>> {
    let set = match key {
        "GetBaseMaterialOverride" => false,
        "SetBaseMaterialOverride" => true,
        "GetMaterialVariant" if class == CLASS => {
            return variant_lookup(lua, ctx, referent).map(Some)
        }
        _ => return Ok(None),
    };
    if class != CLASS {
        return Ok(None);
    }
    let ctx = ctx.clone();
    let method = key.to_owned();
    let f = lua.create_function(move |lua, args: MultiValue| {
        let mut args = args.into_iter();
        check_self(args.next(), referent, &method)?;
        let property = override_property(&ctx, &method, args.next())?;
        if !set {
            let dom = ctx.dom();
            let instance = dom
                .get_or_destroyed(referent)
                .ok_or_else(crate::property::missing_instance)?;
            let stored = ctx.database().stored_or_default(instance, &property);
            let name = match stored.map(|(_, value)| value) {
                Some(Variant::String(name)) => name.clone(),
                _ => String::new(),
            };
            return lua.create_string(name).map(Value::String);
        }
        let name = match args.next() {
            None | Some(Value::Nil) => {
                return Err(mlua::Error::runtime("Argument 2 missing or nil"))
            }
            Some(value) => match lua.coerce_string(value.clone())? {
                Some(text) => text.to_str()?.to_string(),
                None => {
                    return Err(mlua::Error::runtime(format!(
                        "Unable to cast {} to string",
                        value.type_name()
                    )))
                }
            },
        };
        ctx.check_write(referent)?;
        ctx.dom_mut()
            .set_property(referent, &property, Variant::String(name))
            .map_err(|error| mlua::Error::runtime(error.to_string()))?;
        crate::hooks::wrote(lua)?;
        Ok(Value::Nil)
    })?;
    Ok(Some(Value::Function(f)))
}

fn check_self(this: Option<Value>, referent: Ref, method: &str) -> Result<()> {
    let called_on = this
        .as_ref()
        .and_then(Value::as_userdata)
        .and_then(|u| u.borrow::<LuaInstance>().ok())
        .map(|i| i.referent());
    if called_on != Some(referent) {
        return Err(mlua::Error::runtime(format!(
            "Expected ':' not '.' calling member function {method}"
        )));
    }
    Ok(())
}

/// `GetMaterialVariant(material, name)`: the first `MaterialVariant` under
/// the service with that name and base material, or `nil`.
fn variant_lookup(lua: &Lua, ctx: &Ctx, service: Ref) -> Result<Value> {
    let ctx = ctx.clone();
    let f = lua.create_function(move |lua, args: MultiValue| {
        let mut args = args.into_iter();
        check_self(args.next(), service, "GetMaterialVariant")?;
        let material = material_name(&ctx, args.next())?;
        let name = match args.next() {
            None | Some(Value::Nil) => {
                return Err(mlua::Error::runtime("Argument 2 missing or nil"))
            }
            Some(value) => match lua.coerce_string(value.clone())? {
                Some(text) => text.to_str()?.to_string(),
                None => {
                    return Err(mlua::Error::runtime(format!(
                        "Unable to cast {} to string",
                        value.type_name()
                    )))
                }
            },
        };
        let database = ctx.database();
        let base = database.enum_value(MATERIAL, &material);
        let found = {
            let dom = ctx.dom();
            crate::instance::tree::find_child_where(
                &dom,
                service,
                true,
                &|instance: &rbx_dom::Instance| {
                    instance.class() == "MaterialVariant"
                        && instance.name() == name
                        && matches!(
                            database.stored_or_default(instance, "BaseMaterial"),
                            Some((_, Variant::Enum(value))) if Some(*value) == base
                        )
                },
            )
        };
        match found {
            Some(referent) => {
                crate::instance::LuaInstance::new(referent, ctx.clone()).into_lua(lua)
            }
            None => Ok(Value::Nil),
        }
    })?;
    Ok(Value::Function(f))
}

/// The `<Material>Name` property a material argument stands for, refusing
/// what Studio refuses.
fn override_property(ctx: &Ctx, method: &str, material: Option<Value>) -> Result<String> {
    let name = material_name(ctx, material)?;
    let property = format!("{name}Name");
    if ctx.database().resolve_property(CLASS, &property).is_none() {
        return Err(mlua::Error::runtime(format!(
            "{method} failed: Material '{name}' is not supported."
        )));
    }
    Ok(property)
}

/// The `Enum.Material` item name a material argument stands for, refusing
/// what Studio refuses.
fn material_name(ctx: &Ctx, material: Option<Value>) -> Result<String> {
    let database = ctx.database();
    let refused = |what: &str| mlua::Error::runtime(format!("Unable to cast {what} to {MATERIAL}"));
    let numbered = |number: f64| {
        let value = (number.fract() == 0.0 && number >= 0.0).then_some(number as u32)?;
        database.enum_name(MATERIAL, value).map(str::to_owned)
    };
    let name = match &material {
        None | Some(Value::Nil) => return Err(mlua::Error::runtime("Argument 1 missing or nil")),
        Some(Value::UserData(data)) => match data.borrow::<LuaEnumItem>() {
            Ok(item) if item.enum_name() == MATERIAL => item.item_name().to_owned(),
            _ => return Err(refused("EnumItem")),
        },
        Some(Value::String(text)) => {
            let text = text.to_str()?.to_string();
            match database.enum_value(MATERIAL, &text) {
                Some(_) => text,
                None => return Err(refused("string")),
            }
        }
        Some(Value::Integer(n)) => numbered(*n as f64).ok_or_else(|| refused("double"))?,
        Some(Value::Number(n)) => numbered(*n).ok_or_else(|| refused("double"))?,
        Some(other) => return Err(refused(other.type_name())),
    };
    Ok(name)
}
