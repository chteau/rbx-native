//! `SerializationService:SerializeInstancesAsync` and
//! `DeserializeInstancesAsync`: instances to a binary `.rbxm` buffer and
//! back. What they keep, drop and refuse, and every message, was read off
//! Studio 0.751 from a local plugin and the Command Bar. Studio's own
//! buffers load here and ours load there; the bytes are not identical
//! (Studio also writes a `META` chunk and every property's default).

use std::collections::{HashMap, HashSet};

use mlua::{IntoLua, Lua, MultiValue, Result, Table, Value};
use rbx_dom::{Instance, Ref, Variant, WeakDom};

use super::method_args;
use crate::ctx::Ctx;
use crate::engine::scheduler;
use crate::instance::LuaInstance;

#[cfg(test)]
mod tests;

/// What Studio's `Archivable` is stored as.
const ARCHIVABLE: &str = "archivable";

/// `SerializeInstancesAsync`: yields once, then hands back the buffer.
pub(super) fn serialize_method(lua: &Lua, ctx: &Ctx) -> Result<mlua::Function> {
    let ctx = ctx.clone();
    let start = lua.create_function(move |lua, args: MultiValue| {
        let (list, _) = method_args(args, "SerializeInstancesAsync")?;
        let bytes = serialize(&ctx, &instances(&list)?)?;
        let buffer = Value::Buffer(lua.create_buffer(bytes)?);
        let id = scheduler::new_await(lua);
        let finish = lua.create_function(move |lua, ()| {
            scheduler::resolve(lua, id, Ok(MultiValue::from_vec(vec![buffer.clone()])))
        })?;
        scheduler::defer(lua, finish, MultiValue::new())?;
        Ok(id)
    })?;
    scheduler::yielding(lua, start)
}

/// `DeserializeInstancesAsync`: Studio answers without yielding.
pub(super) fn deserialize_method(lua: &Lua, ctx: &Ctx) -> Result<mlua::Function> {
    let ctx = ctx.clone();
    lua.create_function(move |lua, args: MultiValue| {
        let (value, _) = method_args(args, "DeserializeInstancesAsync")?;
        let bytes = match &value {
            Value::Buffer(buffer) => buffer.to_vec(),
            Value::Nil => return Err(mlua::Error::runtime("Argument 1 missing or nil")),
            // Only `{}`'s "Array" was read; a dictionary is taken to read
            // "Dictionary", as in Roblox's other casts.
            Value::Table(table) => {
                let name = if table.raw_len() == 0
                    && table.clone().pairs::<Value, Value>().next().is_some()
                {
                    "Dictionary"
                } else {
                    "Array"
                };
                return Err(mlua::Error::runtime(format!(
                    "Unable to cast {name} to buffer"
                )));
            }
            other => {
                return Err(mlua::Error::runtime(format!(
                    "Unable to cast {} to buffer",
                    super::cast_name(other)
                )))
            }
        };
        let roots = deserialize(&ctx, &bytes)?;
        let list = lua.create_table()?;
        for root in roots {
            list.raw_push(LuaInstance::new(root, ctx.clone()).into_lua(lua)?)?;
        }
        Ok(list)
    })
}

/// The instances in a `{Instance}` argument, as Studio casts it: read up to
/// the first nil, a table with only non-array keys is no list at all.
fn instances(list: &Value) -> Result<Vec<Ref>> {
    let table: &Table = match list {
        Value::Table(table) => table,
        Value::Nil => return Err(mlua::Error::runtime("Argument 1 missing or nil")),
        _ => return Err(mlua::Error::runtime("Unable to cast value to Objects")),
    };
    let mut refs = Vec::new();
    for value in table.clone().sequence_values::<Value>() {
        match value? {
            Value::UserData(data) if data.is::<LuaInstance>() => {
                refs.push(data.borrow::<LuaInstance>()?.referent());
            }
            _ => return Err(mlua::Error::runtime("Unable to cast value to Object")),
        }
    }
    if refs.is_empty() {
        let empty = table.clone().pairs::<Value, Value>().next().is_none();
        return Err(mlua::Error::runtime(if empty {
            "No instances provided for serialization"
        } else {
            "Unable to cast value to Objects"
        }));
    }
    Ok(refs)
}

/// Studio writes each listed instance once, and not again under a listed
/// ancestor. A list of nothing but services is refused; a service next to
/// anything else is written whole. An instance that isn't `Archivable` is
/// left out with its subtree, and a reference to anything not written
/// becomes nil.
fn serialize(ctx: &Ctx, listed: &[Ref]) -> Result<Vec<u8>> {
    let database = ctx.database();
    let dom = ctx.dom();
    let mut seen = HashSet::new();
    let listed: Vec<Ref> = listed.iter().copied().filter(|r| seen.insert(*r)).collect();
    let class_of = |r: Ref| dom.get_or_destroyed(r).map(Instance::class);
    if listed
        .iter()
        .all(|&r| class_of(r).is_some_and(|class| database.is_service(class)))
    {
        return Err(mlua::Error::runtime(
            "Provided instances can't be serialized",
        ));
    }
    let roots: Vec<Ref> = listed
        .iter()
        .copied()
        .filter(|&r| {
            let mut at = dom.parent(r);
            while let Some(parent) = at {
                if seen.contains(&parent) {
                    return false;
                }
                at = dom.parent(parent);
            }
            dom.get_or_destroyed(r).is_some_and(archivable)
        })
        .collect();
    let mut out = WeakDom::new();
    copy_trees(&dom, &roots, &mut out, archivable);
    rbx_binary::serialize_with_defaults(&out, |class, key| {
        database.stored_default(class, key).cloned()
    })
    .map_err(|e| mlua::Error::runtime(e.to_string()))
}

fn archivable(instance: &Instance) -> bool {
    !matches!(
        instance.properties().get(ARCHIVABLE),
        Some(Variant::Bool(false))
    )
}

/// The buffer's top-level instances, made parentless in the place. Studio
/// reads `.rbxmx` text too, skips services and classes it doesn't know
/// (with their subtrees), and refuses a `Player`.
fn deserialize(ctx: &Ctx, bytes: &[u8]) -> Result<Vec<Ref>> {
    let model = parse(bytes).map_err(mlua::Error::runtime)?;
    let database = ctx.database();
    let mut stack: Vec<Ref> = model.root_refs().to_vec();
    while let Some(r) = stack.pop() {
        let Some(instance) = model.get(r) else {
            continue;
        };
        if instance.class() == "Player" {
            return Err(mlua::Error::runtime(
                "The current thread cannot create 'Player' (lacking capability WritePlayer)",
            ));
        }
        stack.extend(instance.children());
    }
    let roots: Vec<Ref> = model
        .root_refs()
        .iter()
        .copied()
        .filter(|&r| {
            model
                .get(r)
                .is_some_and(|i| !database.is_service(i.class()))
        })
        .collect();
    let mut dom = ctx.dom_mut();
    let copies = copy_trees(&model, &roots, &mut dom, |i| {
        database.class(i.class()).is_some()
    });
    for &copy in &copies {
        dom.unparent(copy);
    }
    Ok(copies)
}

fn parse(bytes: &[u8]) -> std::result::Result<WeakDom, String> {
    if bytes.is_empty() {
        return Err("Serializer::checkHeaderForXML can't read header".to_owned());
    }
    if !bytes.starts_with(b"<roblox!") {
        return std::str::from_utf8(bytes)
            .ok()
            .and_then(|text| rbx_xml::deserialize(text).ok())
            .ok_or_else(|| "Invalid XML".to_owned());
    }
    if let Some(error) = short_read(bytes) {
        return Err(error);
    }
    rbx_binary::deserialize(bytes).map_err(|e| e.to_string())
}

/// Studio's message for a binary buffer cut short: the bytes it got
/// (`gcount`) of the ones it asked for (`readsize`), the 32-byte file header
/// or a chunk's 16-byte header. Studio also prints the free disk space
/// (`freeKB`) before `<<`, which says nothing about the buffer and is left
/// out. A chunk body cut short is assumed to read the same.
fn short_read(bytes: &[u8]) -> Option<String> {
    let error = |gcount: usize, readsize: usize, what: String| {
        Some(format!(
            "readData error: OK 0 bad 0 fail 1 gcount {gcount} readsize {readsize} offset -1 flength -1 << header << {what}"
        ))
    };
    if bytes.len() < 32 {
        return error(bytes.len(), 32, "file header".to_owned());
    }
    let mut at = 32;
    for chunk in 0.. {
        let rest = &bytes[at..];
        if rest.len() < 16 {
            return error(rest.len(), 16, format!("chunk#{chunk} data"));
        }
        let word = |i: usize| {
            u32::from_le_bytes([rest[i], rest[i + 1], rest[i + 2], rest[i + 3]]) as usize
        };
        let body = match word(4) {
            0 => word(8),
            compressed => compressed,
        };
        if rest.len() - 16 < body {
            return error(rest.len() - 16, body, format!("chunk#{chunk} data"));
        }
        if rest.starts_with(b"END\0") {
            return None;
        }
        at += 16 + body;
    }
    None
}

/// Copies the subtrees at `roots` from `src` into `dst` as new top-level
/// instances, leaving out every instance `keep` refuses along with what is
/// under it. A reference between copied instances, across subtrees too,
/// points at the copy; any other reference is dropped (read back as nil).
fn copy_trees(
    src: &WeakDom,
    roots: &[Ref],
    dst: &mut WeakDom,
    keep: impl Fn(&Instance) -> bool,
) -> Vec<Ref> {
    let mut copies = HashMap::new();
    let mut order = Vec::new();
    let mut tops = Vec::new();
    let mut stack: Vec<(Ref, Option<Ref>)> = roots.iter().rev().map(|&r| (r, None)).collect();
    while let Some((old, parent)) = stack.pop() {
        let Some(instance) = src.get_or_destroyed(old) else {
            continue;
        };
        if !keep(instance) {
            continue;
        }
        let new = dst.new_instance(instance.class(), instance.name(), parent);
        if parent.is_none() {
            tops.push(new);
        }
        copies.insert(old, new);
        order.push((old, new));
        stack.extend(instance.children().iter().rev().map(|&c| (c, Some(new))));
    }
    for (old, new) in order {
        let Some(instance) = src.get_or_destroyed(old) else {
            continue;
        };
        let properties = instance
            .properties()
            .iter()
            .filter_map(|(key, value)| match value {
                Variant::Ref(target) => copies
                    .get(target)
                    .map(|&copy| (key.clone(), Variant::Ref(copy))),
                other => Some((key.clone(), other.clone())),
            })
            .collect();
        if let Some(copy) = dst.get_mut(new) {
            *copy.properties_mut() = properties;
        }
    }
    tops
}
