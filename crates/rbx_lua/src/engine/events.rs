//! The members every instance has in both VMs: its signals, attributes,
//! `BindableEvent`/`BindableFunction`. What fires the instance signals is
//! `changes`.

use std::collections::BTreeMap;

use mlua::{Function, Lua, MultiValue, Result, Table, Value};
use rbx_dom::{Color3Data, Ref, Variant, Vector2Data, Vector3Data};
use rbx_reflection::ReflectionDatabase;

use super::attribute_types;
use super::signal::{self, LuaSignal, Owner, SignalKey};
use crate::ctx::Ctx;
use crate::plugin::api::Arg;
use crate::plugin::arg;

/// Where the place files keep the attribute blob.
pub(super) const ATTRIBUTES: &str = "AttributesSerialize";
/// The binary format's string type id, which the attribute blob travels as.
const STRING_TYPE_ID: u8 = 0x01;
pub(crate) const ON_INVOKE_KEY: &str = "__rbxn_on_invoke";

const INSTANCE_SIGNALS: &[&str] = &[
    "Changed",
    "ChildAdded",
    "ChildRemoved",
    "DescendantAdded",
    "DescendantRemoving",
    "AncestryChanged",
    "Destroying",
    "AttributeChanged",
];

pub(crate) fn instance_key(referent: Ref, event: impl Into<String>) -> SignalKey {
    SignalKey::new(Owner::Instance(referent), event)
}

/// Whether `key` names a signal every VM gives instances of `class`.
pub(crate) fn is_signal(db: &ReflectionDatabase, class: &str, key: &str) -> bool {
    let has = |list: &[&str], base: &str| list.contains(&key) && db.is_subclass_of(class, base);
    INSTANCE_SIGNALS.contains(&key)
        || has(&["Event"], "BindableEvent")
        || has(&["OnServerEvent", "OnClientEvent"], "BaseRemoteEvent")
        || has(&["MessageOut"], "LogService")
}

/// `instance[key]` for the members above: `None` lets the property and
/// child lookup answer.
///
/// - every instance: the `INSTANCE_SIGNALS`, `GetPropertyChangedSignal(
///   name)`, `GetAttributeChangedSignal(name)`, `GetAttribute`,
///   `SetAttribute`, `GetAttributes` (over the attribute blob, via
///   `rbx_dom::attributes`);
/// - `BindableEvent`: `Event`, `Fire(...)`; `BindableFunction`:
///   `Invoke(...)` (calls `OnInvoke`, which may yield);
/// - `RemoteEvent` / `RemoteFunction`: with no network to cross, a remote
///   is a bindable with a player argument (`nil` for the server's view);
/// - `LogService`: `MessageOut`, `GetLogHistory()`, `ClearOutput()` (see
///   `log_history`).
pub(crate) fn index(
    lua: &Lua,
    ctx: &Ctx,
    referent: Ref,
    class: &str,
    key: &str,
) -> Result<Option<Value>> {
    let db = ctx.database();
    if is_signal(db, class, key) {
        return lua
            .create_userdata(LuaSignal(instance_key(referent, key)))
            .map(|u| Some(Value::UserData(u)));
    }
    if let Some(value) = attribute_function(lua, ctx, referent, key)? {
        return Ok(Some(value));
    }
    if class == "LogService" {
        if let Some(value) = log_function(lua, key)? {
            return Ok(Some(value));
        }
    }
    bindable_function(lua, db, referent, class, key)
}

/// `LogService:GetLogHistory()` over the host's history (empty when it
/// keeps none) and `ClearOutput()`, which empties it.
fn log_function(lua: &Lua, key: &str) -> Result<Option<Value>> {
    let f = match key {
        "GetLogHistory" => lua.create_function(|lua, _: MultiValue| {
            let engine = super::engine(lua);
            match engine.host.log_history() {
                Some(history) => history.to_lua(lua, &engine.ctx),
                None => lua.create_table(),
            }
        })?,
        "ClearOutput" => lua.create_function(|lua, _: MultiValue| {
            if let Some(history) = super::engine(lua).host.log_history() {
                history.clear();
            }
            Ok(())
        })?,
        _ => return Ok(None),
    };
    Ok(Some(Value::Function(f)))
}

/// `instance[key] = value` for the callbacks Roblox keeps outside
/// properties (`OnInvoke`, `OnServerInvoke`, `OnClientInvoke`): `true`
/// when handled.
pub(crate) fn new_index(
    lua: &Lua,
    ctx: &Ctx,
    referent: Ref,
    class: &str,
    key: &str,
    value: &Value,
) -> Result<bool> {
    let db = ctx.database();
    let slot = match key {
        "OnInvoke" if db.is_subclass_of(class, "BindableFunction") => ref_key(referent),
        "OnServerInvoke" if db.is_subclass_of(class, "RemoteFunction") => {
            format!("server:{}", ref_key(referent))
        }
        "OnClientInvoke" if db.is_subclass_of(class, "RemoteFunction") => {
            format!("client:{}", ref_key(referent))
        }
        _ => return Ok(false),
    };
    let callback = match value {
        Value::Function(f) => Some(f.clone()),
        Value::Nil => None,
        other => {
            return Err(mlua::Error::runtime(format!(
                "{key} must be a function, got {}",
                other.type_name()
            )))
        }
    };
    registry_table(lua, ON_INVOKE_KEY)?.set(slot, callback)?;
    Ok(true)
}

/// `game`'s own signals, keyed under `Owner::Service("DataModel")`;
/// `DescendantAdded`/`DescendantRemoving` fire for the place's instances
/// (see `changes`), the others are there to connect to.
pub(crate) fn game_member(lua: &Lua, key: &str) -> Result<Option<Value>> {
    Ok(Some(match key {
        "Changed" | "ChildAdded" | "ChildRemoved" | "DescendantAdded" | "DescendantRemoving"
        | "ItemChanged" | "Close" | "AncestryChanged" => {
            Value::UserData(lua.create_userdata(game_signal(key))?)
        }
        "GetPropertyChangedSignal" => {
            Value::Function(lua.create_function(|_, (_this, name): (Value, String)| {
                Ok(game_signal(format!("Changed:{name}")))
            })?)
        }
        _ => return Ok(None),
    }))
}

pub(crate) fn game_signal(event: impl Into<String>) -> LuaSignal {
    LuaSignal(SignalKey::new(Owner::Service("DataModel"), event))
}

pub(crate) fn registry_table(lua: &Lua, name: &str) -> Result<Table> {
    if let Some(table) = lua.named_registry_value::<Option<Table>>(name)? {
        return Ok(table);
    }
    let table = lua.create_table()?;
    lua.set_named_registry_value(name, table.clone())?;
    Ok(table)
}

pub(crate) fn ref_key(referent: Ref) -> String {
    format!("{referent:?}")
}

pub(super) fn read_attributes(ctx: &Ctx, referent: Ref) -> BTreeMap<String, Variant> {
    let dom = ctx.dom();
    let blob = dom
        .get_or_destroyed(referent)
        .and_then(|i| i.properties().get(ATTRIBUTES));
    rbx_dom::attributes::decode(blob)
}

/// Every attribute as the value a script sees. An `EnumItem` needs its
/// enum's name, which only the blob keeps (see `attributes::enum_types`).
fn read_attribute_values(lua: &Lua, ctx: &Ctx, referent: Ref) -> Result<BTreeMap<String, Value>> {
    let enums = {
        let dom = ctx.dom();
        let blob = dom
            .get_or_destroyed(referent)
            .and_then(|i| i.properties().get(ATTRIBUTES));
        rbx_dom::attributes::enum_types(blob)
    };
    read_attributes(ctx, referent)
        .into_iter()
        .map(|(name, variant)| {
            let enum_type = enums.get(&name).map(String::as_str);
            let value = attribute_value(lua, ctx, &variant, enum_type)?;
            Ok((name, value))
        })
        .collect()
}

fn attribute_value(
    lua: &Lua,
    ctx: &Ctx,
    variant: &Variant,
    enum_type: Option<&str>,
) -> Result<Value> {
    match attribute_types::to_value(lua, ctx, variant)? {
        Some(value) => Ok(value),
        None => arg::to_lua(lua, ctx, &variant_to_arg(ctx, variant, enum_type)),
    }
}

fn variant_to_arg(ctx: &Ctx, variant: &Variant, enum_type: Option<&str>) -> Arg {
    match variant {
        Variant::Enum(value) => enum_type
            .and_then(|enum_name| {
                let item = ctx.database().enum_name(enum_name, *value)?;
                Some(Arg::Enum {
                    enum_name: enum_name.to_owned(),
                    item: item.to_owned(),
                })
            })
            .unwrap_or(Arg::Nil),
        Variant::String(s) => Arg::String(s.clone()),
        Variant::Bool(b) => Arg::Bool(*b),
        Variant::Int32(n) => Arg::Number(f64::from(*n)),
        Variant::Int64(n) => Arg::Number(*n as f64),
        Variant::Float32(n) => Arg::Number(f64::from(*n)),
        Variant::Float64(n) => Arg::Number(*n),
        Variant::Vector2(v) => Arg::Vector2([v.x, v.y]),
        Variant::Vector3(v) => Arg::Vector3([v.x, v.y, v.z]),
        Variant::Color3(c) => Arg::Color3([c.r, c.g, c.b]),
        Variant::BrickColor(n) => Arg::BrickColor(*n),
        _ => Arg::Nil,
    }
}

/// The attribute value `value` is written as, with the enum an `EnumItem`
/// belongs to (the blob stores that name beside the ordinal).
fn arg_to_variant(ctx: &Ctx, name: &str, value: Arg) -> Result<Option<(Variant, Option<String>)>> {
    if let Arg::Enum { enum_name, item } = value {
        let value = ctx
            .database()
            .enum_items(&enum_name)
            .and_then(|items| items.iter().find(|(n, _)| *n == item))
            .map(|(_, v)| *v)
            .ok_or_else(|| {
                mlua::Error::runtime(format!("{item} is not a valid member of Enum.{enum_name}"))
            })?;
        return Ok(Some((Variant::Enum(value), Some(enum_name))));
    }
    Ok(Some((
        match value {
            Arg::Nil => return Ok(None),
            Arg::String(s) => Variant::String(s),
            Arg::Bool(b) => Variant::Bool(b),
            Arg::Number(n) => Variant::Float64(n),
            Arg::Vector2([x, y]) => Variant::Vector2(Vector2Data { x, y }),
            Arg::Vector3([x, y, z]) => Variant::Vector3(Vector3Data { x, y, z }),
            Arg::Color3([r, g, b]) => Variant::Color3(Color3Data { r, g, b }),
            Arg::BrickColor(n) => Variant::BrickColor(n),
            _ => {
                return Err(mlua::Error::runtime(format!(
                    "attribute '{name}' cannot hold a value of this type"
                )))
            }
        },
        None,
    )))
}

fn set_attribute(
    ctx: &Ctx,
    authority: bool,
    referent: Ref,
    name: &str,
    value: Option<(Variant, Option<String>)>,
) -> Result<()> {
    ctx.check_write(referent)?;
    // Only this entry is re-encoded: the others keep their bytes, enum
    // names included.
    let old = ctx
        .dom()
        .get_or_destroyed(referent)
        .and_then(|i| i.properties().get(ATTRIBUTES).cloned());
    let blob = match old.clone() {
        Some(Variant::String(text)) => Variant::Unknown {
            type_id: STRING_TYPE_ID,
            raw: text.into_bytes().into(),
        },
        other => other.unwrap_or(Variant::Unknown {
            type_id: STRING_TYPE_ID,
            raw: Default::default(),
        }),
    };
    let (value, enum_type) = value.unzip();
    if authority {
        authority_name_limits(name, value.as_ref())?;
    }
    let blob = rbx_dom::attributes::set_attribute(
        Some(&blob),
        name,
        value.as_ref(),
        enum_type.flatten().as_deref(),
    )
    .ok_or_else(|| mlua::Error::runtime("these attributes cannot be written back"))?;
    // Clearing one that isn't there, or setting one to what it holds, is
    // no edit, though the re-encoded blob can differ byte for byte.
    let same = |blob: Option<&Variant>| {
        (
            rbx_dom::attributes::decode(blob),
            rbx_dom::attributes::enum_types(blob),
        )
    };
    if same(old.as_ref()) == same(Some(&blob)) {
        return Ok(());
    }
    if authority && value.is_some() {
        authority_size_limits(&blob)?;
    }
    ctx.dom_mut()
        .set_property(referent, ATTRIBUTES, blob)
        .map_err(|e| mlua::Error::runtime(e.to_string()))?;
    Ok(())
}

/// The longest attribute name.
const ATTRIBUTE_NAME: usize = 100;

/// What `SetAttribute` refuses a name for, in Roblox's words (Studio
/// 0.751): none, anything but letters, digits, `_` and `-`, the `RBX` prefix kept for
/// CoreScripts, more than 100 characters.
fn attribute_name(name: &str) -> Result<()> {
    let message = if name.is_empty() {
        "Attribute name cannot be empty (\"\")".to_owned()
    } else if let Some(bad) = name
        .chars()
        .find(|c| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-')))
    {
        format!("Attribute name contains illegal character '{bad}' (\"{name}\")")
    } else if name.starts_with("RBX") {
        format!("Attempt to assign attribute {name}. CoreScript permission required")
    } else if name.len() > ATTRIBUTE_NAME {
        format!("Attribute name exceeds {ATTRIBUTE_NAME} character limit (\"{name}\")")
    } else {
        return Ok(());
    };
    Err(mlua::Error::runtime(message))
}

/// Under Server Authority, the most attributes an instance holds, and the
/// most their payload weighs (the PredictedAttributes golden: each costs its
/// name, its value as the attribute format writes it, and 6 bytes).
const AUTHORITY_ATTRIBUTES: u32 = 64;
const AUTHORITY_PAYLOAD: usize = 1024;
/// The longest attribute name and string value under Server Authority.
const AUTHORITY_TEXT: usize = 50;

/// What SetAttribute refuses under Server Authority before it writes:
/// a long name, or a long string value (the golden's `name51`,
/// `string51`).
fn authority_name_limits(name: &str, value: Option<&Variant>) -> Result<()> {
    if name.len() > AUTHORITY_TEXT {
        return Err(mlua::Error::runtime(format!(
            "Attribute name exceeds {AUTHORITY_TEXT} character limit (\"{name}\")"
        )));
    }
    if matches!(value, Some(Variant::String(text)) if text.len() > AUTHORITY_TEXT) {
        return Err(mlua::Error::runtime(format!(
            "Attribute string value exceeds {AUTHORITY_TEXT} character limit (\"{name}\")"
        )));
    }
    Ok(())
}

/// What SetAttribute refuses under Server Authority once it knows what the
/// instance would hold: a 65th attribute, or a payload past 1024 bytes
/// (the golden's `fill.*`). `blob` is the attribute format: a count, then
/// per attribute 5 bytes of framing, its name and its value.
fn authority_size_limits(blob: &Variant) -> Result<()> {
    let raw = match blob {
        Variant::String(text) => text.as_bytes(),
        Variant::Unknown { raw, .. } => raw.as_slice(),
        _ => return Ok(()),
    };
    let Some(count) = raw
        .get(..4)
        .and_then(|b| b.try_into().ok())
        .map(u32::from_le_bytes)
    else {
        return Ok(());
    };
    if count > AUTHORITY_ATTRIBUTES {
        return Err(mlua::Error::runtime(format!(
            "Attribute count exceeds {AUTHORITY_ATTRIBUTES} attributes"
        )));
    }
    if raw.len() - 4 + count as usize > AUTHORITY_PAYLOAD {
        return Err(mlua::Error::runtime(format!(
            "Attribute total payload exceeds {AUTHORITY_PAYLOAD} bytes"
        )));
    }
    Ok(())
}

fn signal_getter(lua: &Lua, referent: Ref, prefix: &'static str) -> Result<Value> {
    lua.create_function(move |_, (_this, name): (Value, String)| {
        Ok(LuaSignal(instance_key(
            referent,
            format!("{prefix}:{name}"),
        )))
    })
    .map(Value::Function)
}

fn attribute_function(lua: &Lua, ctx: &Ctx, referent: Ref, key: &str) -> Result<Option<Value>> {
    let ctx = ctx.clone();
    let f = match key {
        // Studio refuses a property scripts can't see
        // (`MaterialService.BrickName`), which never fires anyway.
        "GetPropertyChangedSignal" => {
            lua.create_function(move |_, (_this, name): (Value, String)| {
                // `None`: the instance is gone; `Some(None)`: no such property.
                let old = name.starts_with(|c: char| c.is_ascii_lowercase());
                let found = {
                    let dom = ctx.dom();
                    dom.get(referent).map(|i| {
                        ctx.database()
                            .resolve_property(i.class(), &name)
                            .map(|d| d.tags.iter().any(|tag| tag == "NotScriptable"))
                    })
                };
                if old && matches!(name.as_str(), "size" | "position" | "name" | "parent") {
                    return Err(mlua::Error::runtime(format!(
                        "{name} is not a scriptable property."
                    )));
                }
                if found == Some(None) {
                    return Err(mlua::Error::runtime(format!(
                        "{name} is not a valid property name."
                    )));
                }
                if found == Some(Some(true)) {
                    return Err(mlua::Error::runtime(format!(
                        "{name} is not a scriptable property."
                    )));
                }
                Ok(LuaSignal(instance_key(referent, format!("Changed:{name}"))))
            })?
        }
        "GetAttributeChangedSignal" => {
            return signal_getter(lua, referent, "AttributeChanged").map(Some)
        }
        "GetAttribute" => lua.create_function(move |lua, (_this, name): (Value, String)| {
            let found = {
                let dom = ctx.dom();
                let blob = dom
                    .get_or_destroyed(referent)
                    .and_then(|i| i.properties().get(ATTRIBUTES));
                rbx_dom::attributes::decode_one(blob, &name)
            };
            match found {
                Some((variant, enum_type)) => {
                    attribute_value(lua, &ctx, &variant, enum_type.as_deref())
                }
                None => Ok(Value::Nil),
            }
        })?,
        "SetAttribute" => {
            lua.create_function(move |lua, (_this, name, value): (Value, String, Value)| {
                attribute_name(&name)?;
                if matches!(&value, Value::Table(t) if t.raw_len() > 0 || t.is_empty()) {
                    return Err(mlua::Error::runtime(
                        "Array is not a supported attribute type",
                    ));
                }
                let variant = match attribute_types::from_value(&ctx, &name, &value)? {
                    Some(variant) => Some((variant, None)),
                    None => match (arg::from_lua(&value), &value) {
                        (Arg::Nil, given) if !given.is_nil() => {
                            return Err(mlua::Error::runtime(format!(
                                "{} is not a supported attribute type",
                                match given {
                                    Value::Function(_) => "Function".to_owned(),
                                    _ => crate::datatypes::typeof_name(given),
                                }
                            )))
                        }
                        (arg, _) => arg_to_variant(&ctx, &name, arg)?,
                    },
                };
                let authority = super::simulation::attribute_limits(lua);
                set_attribute(&ctx, authority, referent, &name, variant)
            })?
        }
        "GetAttributes" => lua.create_function(move |lua, _this: Value| {
            let table = lua.create_table()?;
            for (name, value) in read_attribute_values(lua, &ctx, referent)? {
                table.set(name, value)?;
            }
            Ok(table)
        })?,
        _ => return Ok(None),
    };
    Ok(Some(Value::Function(f)))
}

/// What a `BindableEvent`'s handlers get for a fired value: a table is
/// copied, all the way down and without its metatable, so a handler never
/// holds the sender's own; anything else (functions too, unlike over a
/// remote) goes through as it is.
fn bindable_copy(lua: &Lua, value: Value, seen: &mut Vec<(Table, Table)>) -> Result<Value> {
    let Value::Table(table) = value else {
        return Ok(value);
    };
    if let Some((_, copy)) = seen.iter().find(|(from, _)| *from == table) {
        return Ok(Value::Table(copy.clone()));
    }
    let copy = lua.create_table()?;
    seen.push((table.clone(), copy.clone()));
    let array = !table.raw_get::<Value>(1)?.is_nil();
    let mut key = Value::Nil;
    // `next` by hand: the sender's `__pairs`/`__index` have no say.
    let next: Function = lua.globals().get("next")?;
    loop {
        let (k, v): (Value, Value) = next.call((&table, key))?;
        if k.is_nil() {
            break;
        }
        let v = bindable_copy(lua, v, seen)?;
        // An array (it has a `[1]`) loses its other keys, and a dictionary's
        // keys that aren't strings are spelled out, as over a remote.
        let copied = match &k {
            _ if array && !matches!(k, Value::Integer(_) | Value::Number(_)) => Value::Nil,
            Value::UserData(_) => Value::String(lua.create_string(k.to_string()?)?),
            _ => bindable_copy(lua, k.clone(), seen)?,
        };
        if !copied.is_nil() {
            copy.raw_set(copied, v)?;
        }
        key = k;
    }
    Ok(Value::Table(copy))
}

fn bindable_function(
    lua: &Lua,
    db: &ReflectionDatabase,
    referent: Ref,
    class: &str,
    key: &str,
) -> Result<Option<Value>> {
    let is = |base: &str| db.is_subclass_of(class, base);
    let f = match key {
        "Fire" if is("BindableEvent") => {
            lua.create_function(move |lua, (_this, args): (Value, MultiValue)| {
                let mut seen = Vec::new();
                let args = args
                    .into_iter()
                    .map(|value| bindable_copy(lua, value, &mut seen))
                    .collect::<Result<MultiValue>>()?;
                signal::fire_from_script(lua, &instance_key(referent, "Event"), args)
            })?
        }
        // With no `OnInvoke` yet a running game's call waits for one, and
        // returns what it answers (Studio 0.751); an edit session's, with
        // no frames to wait through, raises.
        "Invoke" if is("BindableFunction") => lua
            .load(
                "local get = ... \
                 local function call(f, ...) return f(...) end \
                 return function(_, ...) \
                     local f = get() \
                     while not f do task.wait() f = get() end \
                     return call(f, ...) \
                 end",
            )
            .set_name("=Invoke")
            .call(lua.create_function(move |lua, ()| {
                let callback: Option<Function> =
                    registry_table(lua, ON_INVOKE_KEY)?.get(ref_key(referent))?;
                if callback.is_none() && lua.app_data_ref::<crate::server::Playing>().is_none() {
                    return Err(mlua::Error::runtime(
                        "OnInvoke is not set on this BindableFunction",
                    ));
                }
                Ok(callback)
            })?)?,
        // `…Server` calls pass `nil` for the player the server would see;
        // `…Client` calls drop the player they name.
        "FireServer" if is("BaseRemoteEvent") => {
            lua.create_function(move |lua, (_this, mut args): (Value, MultiValue)| {
                args.push_front(Value::Nil);
                signal::fire_from_script(lua, &instance_key(referent, "OnServerEvent"), args)
            })?
        }
        "FireClient" | "FireAllClients" if is("BaseRemoteEvent") => {
            let skip = usize::from(key == "FireClient");
            lua.create_function(move |lua, (_this, args): (Value, MultiValue)| {
                if skip == 1 {
                    a_client(args.front())?;
                }
                let args: MultiValue = args.into_iter().skip(skip).collect();
                signal::fire_from_script(lua, &instance_key(referent, "OnClientEvent"), args)
            })?
        }
        "InvokeServer" | "InvokeClient" if is("RemoteFunction") => {
            let server = key == "InvokeServer";
            call_through(
                lua,
                lua.create_function(move |lua, args: MultiValue| {
                    if !server {
                        a_client(args.front())?;
                        if !is_player(lua, args.front()) {
                            return Err(mlua::Error::runtime(
                                "Argument 1 is invalid: expected 'Player' instance type",
                            ));
                        }
                    }
                    let side = if server { "server" } else { "client" };
                    let callback: Option<Function> = registry_table(lua, ON_INVOKE_KEY)?
                        .get(format!("{side}:{}", ref_key(referent)))?;
                    let callback = callback.ok_or_else(|| {
                        mlua::Error::runtime(format!(
                            "On{}Invoke is not set on this RemoteFunction",
                            if server { "Server" } else { "Client" }
                        ))
                    })?;
                    let mut args: MultiValue =
                        args.into_iter().skip(usize::from(!server)).collect();
                    if server {
                        args.push_front(Value::Nil);
                    }
                    args.push_front(Value::Function(callback));
                    Ok(args)
                })?,
            )?
        }
        _ => return Ok(None),
    };
    Ok(Some(Value::Function(f)))
}

fn is_player(lua: &Lua, value: Option<&Value>) -> bool {
    let Some(Value::UserData(u)) = value else {
        return false;
    };
    let Ok(player) = u.borrow::<crate::instance::LuaInstance>() else {
        return false;
    };
    let ctx = crate::engine::engine(lua).ctx.clone();
    let dom = ctx.dom();
    dom.get(player.referent())
        .is_some_and(|i| i.class() == "Player")
}

/// The player a remote is sent to has to be an instance.
fn a_client(player: Option<&Value>) -> Result<()> {
    match player {
        None | Some(Value::Nil) => Err(mlua::Error::runtime("Argument 1 missing or nil")),
        Some(Value::UserData(u)) if u.is::<crate::instance::LuaInstance>() => Ok(()),
        Some(_) => Err(mlua::Error::runtime("Unable to cast value to Object")),
    }
}

/// A method that calls the function `get(args…)` returns with the rest of
/// its results. The call happens in Luau, so an `OnInvoke` that yields
/// suspends the invoking thread, as in Roblox, instead of failing at a
/// Rust call boundary.
fn call_through(lua: &Lua, get: Function) -> Result<Function> {
    lua.load(
        "local get = ... \
         local function call(f, ...) return f(...) end \
         return function(_, ...) return call(get(...)) end",
    )
    .set_name("=Invoke")
    .call(get)
}
