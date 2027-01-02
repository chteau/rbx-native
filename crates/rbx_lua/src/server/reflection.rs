//! `ReflectionService`: the API dump as Studio 0.751 hands it to scripts,
//! in frozen tables. The dump also lists the classes Studio keeps to
//! itself (`CoreGui`), which the real service leaves out.

use mlua::{Function, IntoLua, Lua, Result, Table, Value};
use rbx_reflection::{ParameterDescriptor, ReflectionDatabase};

use crate::ctx::Ctx;
use crate::datatypes::misc::LuaSecurityCapabilities;

/// The dump's classes Studio 0.751's own `GetClasses()` leaves out. Nothing
/// in the dump tells them apart, so they are listed.
const HIDDEN: &str = include_str!("reflection_hidden.txt");

fn listed(name: &str) -> bool {
    !HIDDEN.split_whitespace().any(|hidden| hidden == name)
}

/// The classes' tables, by the method and class that asked.
const CACHE: &str = "rbxn.reflection";

pub(super) fn member(lua: &Lua, ctx: &Ctx, key: &str) -> Result<Option<Value>> {
    let list = match key {
        "GetClasses" => {
            let ctx = ctx.clone();
            let all = lua.create_function(move |lua, _: mlua::MultiValue| {
                cached(lua, "*".to_owned(), |lua| classes(lua, &ctx))
            })?;
            return Ok(Some(Value::Function(all)));
        }
        "GetClass" => class,
        "GetPropertiesOfClass" => properties,
        "GetMethodsOfClass" => methods,
        "GetEventsOfClass" => events,
        _ => return Ok(None),
    };
    let ctx = ctx.clone();
    let key = key.to_owned();
    let f: Function = lua.create_function(move |lua, args: (Value, Value, Value)| {
        let (_, name, filter) = args;
        let name = match name {
            Value::String(name) => name.to_str()?.to_owned(),
            // Counted from the service itself, as Studio counts it.
            Value::Nil => return Err(mlua::Error::runtime("Argument 2 missing or nil")),
            other => {
                let kind = crate::datatypes::typeof_name(&other);
                return Err(mlua::Error::runtime(format!(
                    "Unable to cast {kind} to string"
                )));
            }
        };
        if ctx.database().class(&name).is_none() || !listed(&name) {
            return Ok(Value::Nil);
        }
        let own = match &filter {
            Value::Table(t) => t.get::<Option<bool>>("ExcludeInherited")? == Some(true),
            _ => false,
        };
        let slot = format!("{key}.{name}.{own}");
        cached(lua, slot, |lua| {
            list(lua, ctx.database(), &name, own)?.into_lua(lua)
        })
    })?;
    Ok(Some(Value::Function(f)))
}

fn cached(lua: &Lua, slot: String, make: impl Fn(&Lua) -> Result<Value>) -> Result<Value> {
    let cache = match lua.named_registry_value::<Option<Table>>(CACHE)? {
        Some(cache) => cache,
        None => {
            let cache = lua.create_table()?;
            lua.set_named_registry_value(CACHE, cache.clone())?;
            cache
        }
    };
    let found: Value = cache.get(slot.as_str())?;
    if !found.is_nil() {
        return Ok(found);
    }
    let made = make(lua)?;
    cache.set(slot, made.clone())?;
    Ok(made)
}

/// `class` and the classes above it, itself first; alone when `own`.
fn chain<'a>(db: &'a ReflectionDatabase, class: &'a str, own: bool) -> Vec<&'a str> {
    let mut chain = vec![class];
    while let Some(above) = chain.last().filter(|_| !own).and_then(|c| db.class(c)) {
        match &above.superclass {
            Some(next) => chain.push(next),
            None => break,
        }
    }
    chain
}

fn classes(lua: &Lua, ctx: &Ctx) -> Result<Value> {
    let db = ctx.database();
    let hidden: std::collections::HashSet<&str> = HIDDEN.split_whitespace().collect();
    let mut names: Vec<&str> = (db.class_names())
        .filter(|name| !hidden.contains(name))
        .collect();
    names.sort_unstable();
    let list = lua.create_table()?;
    for name in names {
        list.push(class(lua, db, name, false)?)?;
    }
    frozen(list).map(Value::Table)
}

fn class(lua: &Lua, db: &ReflectionDatabase, name: &str, _: bool) -> Result<Table> {
    let found = db.class(name).expect("asked for by a name it has");
    let table = lua.create_table()?;
    table.set("Name", name)?;
    if let Some(above) = &found.superclass {
        table.set("Superclass", above.as_str())?;
    }
    let mut below: Vec<&str> = db
        .class_names()
        .filter(|c| (db.class(c)).is_some_and(|c| c.superclass.as_deref() == Some(name)))
        .filter(|c| listed(c))
        .collect();
    if !below.is_empty() {
        below.sort_unstable();
        table.set("Subclasses", frozen(lua.create_sequence_from(below)?)?)?;
    }
    if name != "Object" {
        table.set("Serialized", true)?;
    }
    let made_by = match () {
        _ if db.is_service(name) => Some("GetService"),
        _ if db.is_creatable(name) => Some("New"),
        _ => None,
    };
    table.set("Permits", permits(lua, db, made_by.as_slice(), &[])?)?;
    let display = lua.create_table()?;
    display.set("Category", "General")?;
    table.set("Display", frozen(display)?)?;
    frozen(table)
}

fn properties(lua: &Lua, db: &ReflectionDatabase, name: &str, own: bool) -> Result<Table> {
    let list = lua.create_table()?;
    for owner in chain(db, name, own) {
        let Some(class) = db.class(owner) else {
            continue;
        };
        for property in &class.properties {
            let table = lua.create_table()?;
            table.set("Name", property.name.as_str())?;
            table.set("Owner", owner)?;
            table.set("Serialized", property.can_save)?;
            table.set(
                "Type",
                type_of(lua, &property.value_type, &property.type_category, true)?,
            )?;
            let mut allowed = Vec::new();
            if !property.tags.iter().any(|t| t == "NotScriptable") && !property.roblox_read {
                allowed.push("Read");
                let fixed = property.tags.iter().any(|t| t == "ReadOnly");
                if !fixed
                    && property.script_writable
                    && !property.roblox_write
                    && !property.engine_write
                {
                    allowed.push("Write");
                }
            }
            table.set("Permits", permits(lua, db, &allowed, &[])?)?;
            let display = lua.create_table()?;
            display.set("Category", property.category.as_str())?;
            table.set("Display", frozen(display)?)?;
            list.push(frozen(table)?)?;
        }
    }
    frozen(list)
}

fn methods(lua: &Lua, db: &ReflectionDatabase, name: &str, own: bool) -> Result<Table> {
    let list = lua.create_table()?;
    for owner in chain(db, name, own) {
        for method in db.class(owner).iter().flat_map(|c| &c.functions) {
            let table = lua.create_table()?;
            table.set("Name", method.name.as_str())?;
            table.set("Owner", owner)?;
            table.set("ReleaseState", "Stable")?;
            table.set("Parameters", parameters(lua, db, &method.parameters)?)?;
            table.set(
                "ReturnType",
                type_of(lua, &method.return_type, &method.return_category, false)?,
            )?;
            let allowed: &[&str] = match (method.scriptable, method.parallel) {
                (false, _) => &[],
                (true, false) => &["Call"],
                (true, true) => &["Call", "CallParallel"],
            };
            table.set("Permits", permits(lua, db, allowed, &method.capabilities)?)?;
            table.set("Display", frozen(lua.create_table()?)?)?;
            list.push(frozen(table)?)?;
        }
    }
    frozen(list)
}

fn events(lua: &Lua, db: &ReflectionDatabase, name: &str, own: bool) -> Result<Table> {
    let list = lua.create_table()?;
    for owner in chain(db, name, own) {
        for event in db.class(owner).iter().flat_map(|c| &c.events) {
            let table = lua.create_table()?;
            table.set("Name", event.name.as_str())?;
            table.set("Owner", owner)?;
            table.set("Parameters", parameters(lua, db, &event.parameters)?)?;
            let allowed: &[&str] = if event.scriptable { &["Listen"] } else { &[] };
            table.set("Permits", permits(lua, db, allowed, &[])?)?;
            table.set("Display", frozen(lua.create_table()?)?)?;
            list.push(frozen(table)?)?;
        }
    }
    frozen(list)
}

fn parameters(
    lua: &Lua,
    db: &ReflectionDatabase,
    parameters: &[ParameterDescriptor],
) -> Result<Table> {
    let list = lua.create_table()?;
    for parameter in parameters {
        let table = lua.create_table()?;
        table.set("Name", parameter.name.as_str())?;
        let kind = &parameter.value_type;
        table.set("Type", type_of(lua, kind, &parameter.category, false)?)?;
        if let Some(default) = &parameter.default {
            table.set("DefaultValue", default_value(lua, db, parameter, default)?)?;
        }
        list.push(frozen(table)?)?;
    }
    frozen(list)
}

/// A parameter's default from the dump's spelling; nil for what a script
/// has to make itself (`RaycastParams{…}`).
fn default_value(
    lua: &Lua,
    db: &ReflectionDatabase,
    parameter: &ParameterDescriptor,
    text: &str,
) -> Result<Value> {
    if parameter.category == "Enum" {
        return match db.enum_value(&parameter.value_type, text) {
            Some(_) => lua
                .globals()
                .get::<mlua::AnyUserData>("Enum")
                .and_then(|e| mlua::ObjectLike::get::<Value>(&e, parameter.value_type.as_str()))
                .and_then(|items| match items {
                    Value::UserData(items) => mlua::ObjectLike::get(&items, text),
                    _ => Ok(Value::Nil),
                }),
            None => Ok(Value::Nil),
        };
    }
    Ok(match script_type(&parameter.value_type) {
        Some("boolean") => Value::Boolean(text == "true"),
        Some("number") => text.parse().map_or(Value::Nil, Value::Number),
        Some("string") => Value::String(lua.create_string(text)?),
        _ => Value::Nil,
    })
}

/// `{EngineType, ScriptType, EnumType | InstanceType}` for a dump type.
fn type_of(lua: &Lua, name: &str, category: &str, property: bool) -> Result<Table> {
    let table = lua.create_table()?;
    let bare = name.trim_end_matches('?');
    match category {
        "Enum" => {
            table.set("EngineType", "Enum")?;
            table.set("EnumType", bare)?;
            table.set("ScriptType", "EnumItem")?;
        }
        "Class" => {
            let engine = if property { "RefType" } else { "Instance" };
            table.set("EngineType", engine)?;
            table.set("InstanceType", bare)?;
            table.set("ScriptType", "Instance")?;
        }
        _ => {
            table.set(
                "EngineType",
                match bare {
                    "void" | "null" | "()" => "Void",
                    "Array" => "ValueArray",
                    "Dictionary" | "Map" => "ValueTable",
                    "CFrame" => "CoordinateFrame",
                    "Objects" => "Instances",
                    other => other,
                },
            )?;
            if let Some(kind) = script_type(name) {
                table.set("ScriptType", kind)?;
            }
        }
    }
    frozen(table)
}

/// What `typeof` says of a dump type's values, when they have the one.
fn script_type(name: &str) -> Option<&str> {
    Some(match name {
        "void" | "null" | "()" | "Variant" | "User" | "Color3uint8" | "SystemAddress" => {
            return None
        }
        "bool" => "boolean",
        "int" | "int64" | "float" | "double" => "number",
        "Array" | "Dictionary" | "Map" => "table",
        "Tuple" => "...",
        "Objects" => "Instances",
        "CoordinateFrame" => "CFrame",
        other => other,
    })
}

/// `{Read = capabilities, …}` for what a script may do.
fn permits(
    lua: &Lua,
    db: &ReflectionDatabase,
    allowed: &[&str],
    capabilities: &[String],
) -> Result<Table> {
    let bits = capabilities
        .iter()
        .filter_map(|name| db.enum_value("SecurityCapability", name))
        .filter_map(|bit| 1u64.checked_shl(bit))
        .fold(0, |all, bit| all | bit);
    let table = lua.create_table()?;
    for what in allowed {
        table.set(*what, LuaSecurityCapabilities(bits))?;
    }
    frozen(table)
}

fn frozen(table: Table) -> Result<Table> {
    table.set_readonly(true);
    Ok(table)
}
