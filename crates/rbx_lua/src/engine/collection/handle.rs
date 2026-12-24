//! `CollectionService:CreateCollection(query, root)` and
//! `GetCollections(instance)`, as a live server answers them (the
//! CreateCollection golden).
//!
//! A collection is a `CollectionHandle` (`tostring` "Collection") with
//! `Query` (read-only), `Root` (Workspace when left out), `Enabled`,
//! `ForEach(fn)` and `Destroy()`. Its members are the instances strictly
//! under `Root` that the query matches, worked out when asked, so a rename,
//! a tag or a move shows at once. `ForEach` calls `fn` once for each member
//! there is now and never again; a disabled collection is left out of
//! `GetCollections`; after `Destroy` every member says "Collection does not
//! exist". Two handles for one query are two collections.

use std::cell::RefCell;
use std::collections::BTreeMap;

use mlua::{
    Function, IntoLua, Lua, MetaMethod, Result, UserData, UserDataFields, UserDataMethods, Value,
};
use rbx_dom::Ref;

use super::query::{compare, Combinator, Filter, Query, Selector, Value as Compared};
use super::{instance_ref, instances_table, tag_arg};
use crate::engine::{engine, Engine};
use crate::instance::LuaInstance;

struct Collection {
    text: String,
    query: Query,
    root: Ref,
    enabled: bool,
}

#[derive(Default)]
struct Collections {
    next: u64,
    live: BTreeMap<u64, Collection>,
}

/// One collection, by its id in the VM's `Collections`.
pub(crate) struct CollectionHandle(u64);

const GONE: &str = "Collection does not exist";

fn with<R>(lua: &Lua, f: impl FnOnce(&mut Collections) -> R) -> R {
    if lua.app_data_ref::<RefCell<Collections>>().is_none() {
        lua.set_app_data(RefCell::new(Collections::default()));
    }
    let cell = lua
        .app_data_ref::<RefCell<Collections>>()
        .expect("just set");
    let mut collections = cell.borrow_mut();
    f(&mut collections)
}

fn live<R>(lua: &Lua, id: u64, f: impl FnOnce(&mut Collection) -> R) -> Result<R> {
    with(lua, |c| c.live.get_mut(&id).map(f)).ok_or_else(|| mlua::Error::runtime(GONE))
}

pub(crate) fn create(lua: &Lua, query: &Value, root: &Value) -> Result<CollectionHandle> {
    let text = tag_arg(query, 1)?;
    let engine = engine(lua);
    let query = Query::parse(&text, engine.ctx.database()).map_err(mlua::Error::runtime)?;
    let root = match root {
        Value::Nil => {
            workspace(&engine).ok_or_else(|| mlua::Error::runtime("Workspace missing"))?
        }
        other => instance_ref(other)?,
    };
    Ok(CollectionHandle(with(lua, |c| {
        c.next += 1;
        c.live.insert(
            c.next,
            Collection {
                text,
                query,
                root,
                enabled: true,
            },
        );
        c.next
    })))
}

/// The enabled collections `instance` is in, oldest first.
pub(crate) fn containing(lua: &Lua, instance: &Value) -> Result<Vec<CollectionHandle>> {
    let Ok(referent) = instance_ref(instance) else {
        return Ok(Vec::new());
    };
    let engine = engine(lua);
    Ok(with(lua, |c| {
        c.live
            .iter()
            .filter(|(_, c)| c.enabled && matches(&engine, &c.query, c.root, referent))
            .map(|(id, _)| CollectionHandle(*id))
            .collect()
    }))
}

fn workspace(engine: &Engine) -> Option<Ref> {
    let dom = engine.ctx.dom();
    dom.root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "Workspace"))
}

/// The members of a collection now, in tree order.
fn members(engine: &Engine, collection: &Collection) -> Vec<Ref> {
    let mut found = Vec::new();
    let mut stack: Vec<Ref> = {
        let dom = engine.ctx.dom();
        let Some(root) = dom.get(collection.root) else {
            return found;
        };
        root.children().iter().rev().copied().collect()
    };
    while let Some(r) = stack.pop() {
        if matches(engine, &collection.query, collection.root, r) {
            found.push(r);
        }
        if let Some(instance) = engine.ctx.dom().get(r) {
            stack.extend(instance.children().iter().rev());
        }
    }
    found
}

fn matches(engine: &Engine, query: &Query, root: Ref, referent: Ref) -> bool {
    if referent == root || !super::in_game(engine, referent) {
        return false;
    }
    let dom = engine.ctx.dom();
    if !crate::instance::tree::is_ancestor_of(&dom, root, referent) {
        return false;
    }
    drop(dom);
    query
        .0
        .iter()
        .any(|s| selector_matches(engine, s, root, referent))
}

fn selector_matches(engine: &Engine, selector: &Selector, root: Ref, referent: Ref) -> bool {
    holds(engine, &selector.subject, referent)
        && steps_match(engine, &selector.ancestors, selector.anchor, root, referent)
}

/// `Instance:QueryDescendants`: what matches `selector` under `root`, in
/// `GetDescendants` order.
pub(crate) fn query_descendants(lua: &Lua, root: Ref, selector: &str) -> Result<Vec<Ref>> {
    let engine = crate::engine::engine(lua);
    let query = Query::parse(selector, engine.ctx.database()).map_err(mlua::Error::runtime)?;
    let mut found = crate::instance::tree::descendants(&engine.ctx.dom(), root);
    found
        .retain(|referent| (query.0.iter()).any(|s| selector_matches(&engine, s, root, *referent)));
    Ok(found)
}

/// Whether `from`'s ancestors strictly under `root` satisfy `steps`, the
/// nearest first; with no steps left, how the leftmost hangs off the root.
fn steps_match(
    engine: &Engine,
    steps: &[(Combinator, Vec<Filter>)],
    anchor: Option<Combinator>,
    root: Ref,
    from: Ref,
) -> bool {
    let parent = engine.ctx.dom().parent(from);
    let Some(((combinator, filters), rest)) = steps.split_first() else {
        return anchor != Some(Combinator::Child) || parent == Some(root);
    };
    let mut at = parent;
    while let Some(p) = at.filter(|p| *p != root) {
        if holds(engine, filters, p) && steps_match(engine, rest, anchor, root, p) {
            return true;
        }
        if *combinator == Combinator::Child {
            break;
        }
        at = engine.ctx.dom().parent(p);
    }
    false
}

fn holds(engine: &Engine, filters: &[Filter], referent: Ref) -> bool {
    let dom = engine.ctx.dom();
    let Some(instance) = dom.get(referent) else {
        return false;
    };
    let database = engine.ctx.database();
    filters.iter().all(|filter| match filter {
        Filter::Class(class) => database.is_subclass_of(instance.class(), class),
        Filter::Tag(tag) => {
            rbx_dom::attributes::tags(instance.properties().get("Tags")).contains(&tag.as_str())
        }
        Filter::Name(name) => instance.name() == name,
        Filter::Property {
            name,
            attribute,
            op,
            value,
        } => {
            let current = if *attribute {
                rbx_dom::attributes::decode(
                    instance.properties().get(crate::engine::events::ATTRIBUTES),
                )
                .get(name)
                .and_then(Compared::of_variant)
            } else {
                match name.as_str() {
                    "Name" => Some(Compared::Str(instance.name().to_owned())),
                    "ClassName" => Some(Compared::Str(instance.class().to_owned())),
                    _ => database
                        .stored_or_default(instance, name)
                        .and_then(|(_, v)| Compared::of_variant(v)),
                }
            };
            current.is_some_and(|current| compare(&current, *op, value))
        }
    })
}

impl UserData for CollectionHandle {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_meta_field(MetaMethod::Type, "CollectionHandle");
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::ToString, |_, _, ()| Ok("Collection"));
        methods.add_meta_method(MetaMethod::Index, |lua, this, key: String| {
            let id = this.0;
            if key == "Destroy" {
                return lua
                    .create_function(move |lua, _: Value| {
                        with(lua, |c| c.live.remove(&id))
                            .map(drop)
                            .ok_or_else(|| mlua::Error::runtime(GONE))
                    })
                    .map(Value::Function);
            }
            let (text, root, enabled) = live(lua, id, |c| (c.text.clone(), c.root, c.enabled))?;
            Ok(match key.as_str() {
                "Query" => Value::String(lua.create_string(text)?),
                "Root" => LuaInstance::new(root, engine(lua).ctx.clone()).into_lua(lua)?,
                "Enabled" => Value::Boolean(enabled),
                "ForEach" => Value::Function(lua.create_function(
                    move |lua, (_, callback): (Value, Value)| for_each(lua, id, callback),
                )?),
                _ => {
                    return Err(mlua::Error::runtime(format!(
                        "{key} is not a valid member of CollectionHandle"
                    )))
                }
            })
        });
        methods.add_meta_method(
            MetaMethod::NewIndex,
            |lua, this, (key, value): (String, Value)| {
                live(lua, this.0, |_| ())?;
                match key.as_str() {
                    "Enabled" => {
                        let Value::Boolean(on) = value else {
                            return Err(mlua::Error::runtime(format!(
                                "Unable to assign property Enabled. bool expected, got {}",
                                value.type_name()
                            )));
                        };
                        live(lua, this.0, |c| c.enabled = on)
                    }
                    "Query" | "Root" => Err(mlua::Error::runtime(format!(
                        "Collection.{key} is read-only and cannot be written to"
                    ))),
                    _ => Err(mlua::Error::runtime(format!(
                        "{key} is not a valid member of CollectionHandle"
                    ))),
                }
            },
        );
    }
}

fn for_each(lua: &Lua, id: u64, callback: Value) -> Result<()> {
    let Value::Function(callback): Value = callback else {
        return Err(mlua::Error::runtime(format!(
            "Expected function, got {}",
            match callback {
                Value::Integer(_) => "number",
                ref other => other.type_name(),
            }
        )));
    };
    let engine = engine(lua);
    let found = with(lua, |c| c.live.get(&id).map(|c| members(&engine, c)))
        .ok_or_else(|| mlua::Error::runtime(GONE))?;
    let callback: Function = callback;
    let table = instances_table(lua, &found)?;
    for instance in table.sequence_values::<Value>() {
        callback.call::<()>(instance?)?;
    }
    Ok(())
}
