//! `MaterialService:GetBaseMaterialOverride` and `SetBaseMaterialOverride`,
//! for every caller (the Command Bar, plugins, MCP's `execute_luau`, game
//! scripts in a run). Both go through the service's `<Material>Name`
//! property, which scripts can't touch directly ("BrickName is not a valid
//! member") but which is what the place file saves and the renderer reads.
//!
//! Read off real Studio 0.751: a material with no such property is "not
//! supported", the name is stored as given (unchecked, `""` and numbers
//! included), and no `Changed` fires.

use mlua::{Lua, MultiValue, Result, Value};
use rbx_dom::{Ref, Variant};

use crate::ctx::Ctx;
use crate::instance::LuaInstance;
use crate::lua_enum::LuaEnumItem;

const CLASS: &str = "MaterialService";
const MATERIAL: &str = "Material";

/// The method `key` names on `class`, if it is one of the two.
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
        _ => return Ok(None),
    };
    if class != CLASS {
        return Ok(None);
    }
    let ctx = ctx.clone();
    let method = key.to_owned();
    let f = lua.create_function(move |lua, args: MultiValue| {
        let mut args = args.into_iter();
        let this = args.next().unwrap_or(Value::Nil);
        let called_on = this
            .as_userdata()
            .and_then(|u| u.borrow::<LuaInstance>().ok())
            .map(|i| i.referent());
        if called_on != Some(referent) {
            return Err(mlua::Error::runtime(format!(
                "Expected ':' not '.' calling member function {method}"
            )));
        }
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

/// The `<Material>Name` property a material argument stands for, refusing
/// what Studio refuses.
fn override_property(ctx: &Ctx, method: &str, material: Option<Value>) -> Result<String> {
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
    let property = format!("{name}Name");
    if database.resolve_property(CLASS, &property).is_none() {
        return Err(mlua::Error::runtime(format!(
            "{method} failed: Material '{name}' is not supported."
        )));
    }
    Ok(property)
}
