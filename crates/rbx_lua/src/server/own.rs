//! The `rbxnative` global of a running game, and the interface over it that
//! is ours: a CoreGui written in Luau, run with the engine's own rights.
//! The Luau is the simulation's; here is only what lets it in: starting it,
//! handing it what the game is up to, and taking what the player asks for.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use mlua::{Function, IntoLua, Lua, MultiValue, Table, Value};
use rbx_dom::{Change, Ref};

use crate::engine::json::{encode, from_json};
use crate::engine::{engine, Host};
use crate::instance::LuaInstance;
use crate::output::LineKind;

/// Something the interface asks of whoever runs the game.
#[derive(Clone, Debug, PartialEq)]
pub struct CoreRequest {
    /// `Leave`, `Reset`, `Menu`, `Equip`…
    pub name: String,
    pub value: serde_json::Value,
}

/// What stands over a head: a name, a health bar or both.
#[derive(Clone, Debug, PartialEq)]
pub struct CoreName {
    /// The part it is over.
    pub head: Ref,
    /// Empty for the bar alone.
    pub text: String,
    /// The share of its health that is left, for one with the bar.
    pub health: Option<f32>,
}

/// Luau of the engine's own, by the name `import` finds it under.
pub type Sources = &'static [(&'static str, &'static str)];

/// Where the interface's `update(state)` is kept.
const UPDATE: &str = "rbxn.core_update";
/// Where its `names(list)` is kept.
const NAMES: &str = "rbxn.core_names";

/// The chat rule of a game played with others: absent, there is none (chat
/// as on Roblox, unfiltered); `false`, no text is let through; a function,
/// what `f(text, player)` gives is.
const RULE: &str = "rbxn.chat_rule";
/// User ids the player doesn't want to hear from.
const MUTED: &str = "rbxn.muted";

/// See [`RULE`].
pub(super) fn chat_rule(lua: &Lua) -> mlua::Result<Value> {
    lua.named_registry_value(RULE)
}

pub(super) fn muted(lua: &Lua, user: i64) -> mlua::Result<bool> {
    let muted: Option<Table> = lua.named_registry_value(MUTED)?;
    muted.map_or(Ok(false), |muted| muted.raw_get::<bool>(user))
}

#[derive(Default)]
pub(super) struct Requests(RefCell<VecDeque<CoreRequest>>);

/// Runs the `entry` source and gives what it returns: a table, the
/// `rbxnative` global from then on. `host.request(name, value)` asks,
/// `host.setup` is `setup`, `host.onState(f)` hears what
/// [`super::ServerVm::core_state`] says and `host.onNames(f)` what
/// [`super::ServerVm::core_names`] does, `host.chatRule(rule)` and
/// `host.mute(user, on)` are [`RULE`] and [`MUTED`].
pub(super) fn start(
    lua: &Lua,
    sources: Sources,
    entry: &str,
    setup: &serde_json::Value,
    requests: Rc<Requests>,
) -> mlua::Result<()> {
    let host = lua.create_table()?;
    host.set("setup", from_json(lua, setup)?)?;
    host.set(
        "request",
        lua.create_function(move |_, (name, value): (String, Value)| {
            let value = match value {
                Value::Nil => serde_json::Value::Null,
                value => serde_json::from_str(&encode(&value)?).unwrap_or_default(),
            };
            requests
                .0
                .borrow_mut()
                .push_back(CoreRequest { name, value });
            Ok(())
        })?,
    )?;
    host.set(
        "onState",
        lua.create_function(|lua, update: Function| lua.set_named_registry_value(UPDATE, update))?,
    )?;
    host.set(
        "onNames",
        lua.create_function(|lua, names: Function| lua.set_named_registry_value(NAMES, names))?,
    )?;

    host.set(
        "chatRule",
        lua.create_function(|lua, rule: Value| lua.set_named_registry_value(RULE, rule))?,
    )?;
    host.set(
        "mute",
        lua.create_function(|lua, (user, on): (i64, bool)| {
            let muted: Option<Table> = lua.named_registry_value(MUTED)?;
            let muted = match muted {
                Some(muted) => muted,
                None => lua.create_table()?,
            };
            muted.raw_set(user, on)?;
            lua.set_named_registry_value(MUTED, muted)
        })?,
    )?;

    let loaded = lua.create_table()?;
    let import = lua.create_function(move |lua, name: String| {
        let kept: Value = loaded.raw_get(name.as_str())?;
        if !kept.is_nil() {
            return Ok(kept);
        }
        let source = sources.iter().find(|(known, _)| *known == name);
        let (_, source) =
            source.ok_or_else(|| mlua::Error::runtime(format!("no source called {name}")))?;
        let scope = lua.create_table()?;
        let meta = lua.create_table()?;
        meta.set("__index", lua.globals())?;
        scope.set_metatable(Some(meta))?;
        scope.set("host", &host)?;
        scope.set(
            "import",
            lua.named_registry_value::<Function>("rbxn.core_import")?,
        )?;
        let chunk = crate::luau::load_scoped(lua, source, format!("=rbxnative.{name}"), scope)?;
        let made: Value = chunk.call(())?;
        loaded.raw_set(name, &made)?;
        Ok(made)
    })?;
    lua.set_named_registry_value("rbxn.core_import", &import)?;

    let api: Table = import.call(entry)?;
    let globals = lua.globals();
    globals.set_readonly(false);
    globals.raw_set("rbxnative", api)?;
    globals.set_readonly(true);
    Ok(())
}

/// Calls the function the interface left under `key`, if it did, with what
/// `news` makes, once the scripts running now are through.
fn tell(lua: &Lua, key: &str, news: impl FnOnce(&Lua) -> mlua::Result<Value>) -> mlua::Result<()> {
    let hears: Value = lua.named_registry_value(key)?;
    let Value::Function(hears) = hears else {
        return Ok(());
    };
    let thread = lua.create_thread(hears)?;
    let news = MultiValue::from_vec(vec![news(lua)?]);
    let engine = engine(lua);
    let mut scheduler = engine.scheduler.borrow_mut();
    scheduler.deferred.push_back((thread, news));
    Ok(())
}

impl super::ServerVm {
    /// Gives the game's scripts `rbxnative`, made by running `entry` of
    /// `sources`. Call before any of them start.
    pub fn start_own(
        &mut self,
        sources: Sources,
        entry: &str,
        setup: &serde_json::Value,
    ) -> Vec<Change> {
        let requests = self.own.clone();
        let host = self.host.clone();
        self.guarded(move |lua| {
            if let Err(error) = start(lua, sources, entry, setup, requests) {
                host.output(LineKind::Error, error.to_string());
            }
            Ok(())
        })
    }

    /// Tells the interface what the game is up to.
    pub fn core_state(&mut self, state: &serde_json::Value) -> Vec<Change> {
        self.guarded(|lua| tell(lua, UPDATE, |lua| from_json(lua, state)))
    }

    /// Tells the interface everything that stands over heads now.
    pub fn core_names(&mut self, names: &[CoreName]) -> Vec<Change> {
        self.guarded(|lua| {
            tell(lua, NAMES, |lua| {
                let ctx = engine(lua).ctx.clone();
                let list = lua.create_table()?;
                for name in names {
                    let row = lua.create_table()?;
                    row.set(
                        "head",
                        LuaInstance::new(name.head, ctx.clone()).into_lua(lua)?,
                    )?;
                    row.set("text", name.text.as_str())?;
                    row.set("health", name.health)?;
                    list.push(row)?;
                }
                Ok(Value::Table(list))
            })
        })
    }

    /// What the interface asked for since the last call.
    pub fn take_core_requests(&self) -> Vec<CoreRequest> {
        self.own.0.borrow_mut().drain(..).collect()
    }
}
