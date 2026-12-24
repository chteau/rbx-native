//! The members Edit answers in a way of its own (`own.luau`), and what
//! they ask of the VM.

use mlua::{Lua, MultiValue, Result, Value};

use crate::ctx::Ctx;
use crate::hooks::Hooks;

/// What `LogService:GetLogger` gives: an object that is no instance.
struct Logger {
    name: String,
    methods: mlua::Table,
}

impl mlua::UserData for Logger {
    fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
        fields.add_meta_field(mlua::MetaMethod::Type, "Object");
        fields.add_field_method_get("ClassName", |_, _| Ok("Logger"));
        fields.add_field_method_get("Name", |_, this| Ok(this.name.clone()));
    }

    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(mlua::MetaMethod::ToString, |_, _, ()| Ok("Logger"));
        methods.add_method("IsA", |_, _, class: String| {
            Ok(matches!(class.as_str(), "Logger" | "Object"))
        });
        methods.add_meta_method(mlua::MetaMethod::Index, |_, this, key: String| {
            match this.methods.get::<Value>(key.as_str())? {
                Value::Nil => Err(mlua::Error::runtime(format!(
                    "{key} is not a valid member of Logger"
                ))),
                method => Ok(method),
            }
        });
    }
}

/// The members Edit answers in a way of its own (`own.luau`).
pub(super) fn module(lua: &Lua, ctx: &Ctx) -> Result<mlua::Table> {
    const KEY: &str = "rbxn.server.edit";
    if let Some(module) = lua.named_registry_value::<Option<mlua::Table>>(KEY)? {
        return Ok(module);
    }
    let host = lua.create_table()?;
    host.set(
        "studio",
        lua.load(include_str!("studio.luau"))
            .set_name("=Edit")
            .into_function()?,
    )?;
    let held = ctx.clone();
    host.set(
        "contents",
        lua.create_function(move |lua, this: mlua::AnyUserData| {
            let referent = this.borrow::<crate::instance::LuaInstance>()?.referent();
            lua.create_string(contents(&held.dom(), referent))
        })?,
    )?;
    let out = ctx.clone();
    let ctx = ctx.clone();
    host.set(
        "fire",
        lua.create_function(
            |lua, (this, name, args): (mlua::AnyUserData, String, MultiValue)| {
                let referent = this.borrow::<crate::instance::LuaInstance>()?.referent();
                let key = crate::engine::events::instance_key(referent, name);
                crate::engine::signal::fire_values(lua, &key, args)
            },
        )?,
    )?;
    host.set(
        "run",
        lua.create_function(
            move |lua, (this, class, key): (mlua::AnyUserData, String, String)| {
                let referent = this.borrow::<crate::instance::LuaInstance>()?.referent();
                super::shared(lua, &ctx).index(lua, &ctx, referent, &class, &key)
            },
        )?,
    )?;
    host.set(
        "info",
        lua.create_function(move |_, text: String| {
            out.info(text);
            Ok(())
        })?,
    )?;
    host.set(
        "logger",
        lua.create_function(|_, (name, methods): (String, mlua::Table)| {
            Ok(Logger { name, methods })
        })?,
    )?;
    let module: mlua::Table = lua
        .load(include_str!("own.luau"))
        .set_name("=Edit")
        .call(host)?;
    lua.set_named_registry_value(KEY, module.clone())?;
    Ok(module)
}

/// What `root` and everything under it hold, as text: two copies of one
/// animation read alike, whatever their referents.
fn contents(dom: &rbx_dom::WeakDom, root: rbx_dom::Ref) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let mut stack = vec![(root, 0)];
    while let Some((at, depth)) = stack.pop() {
        let Some(instance) = dom.get(at) else {
            continue;
        };
        let _ = write!(out, "{depth} {} {:?} ", instance.class(), instance.name());
        for (key, value) in instance.properties().iter() {
            // An id of this very instance says nothing about the clip.
            if key != "UniqueId" && key != "HistoryId" {
                let _ = write!(out, "{key}={value:?} ");
            }
        }
        stack.extend(instance.children().iter().map(|child| (*child, depth + 1)));
    }
    out
}
