//! `game`: the DOM's root level seen as a pseudo-`DataModel`.
//!
//! A place file has no serialized `DataModel` instance, its services sit at the
//! root of the DOM, so `game` is its own userdata whose children are
//! `WeakDom::root_refs`.

use mlua::{IntoLua, MetaMethod, UserData, UserDataFields, UserDataMethods, Value};
use rbx_dom::{Ref, WeakDom};

use crate::ctx::Ctx;
use crate::instance::{instance_arg, instance_list, tree, LuaInstance};
use crate::lua_enum::LuaEnumItem;

const GAME: &str = "rbxn.game";

pub(crate) struct LuaGame {
    ctx: Ctx,
}

impl LuaGame {
    /// The one `game` this VM holds. Every route to it gives the same value,
    /// so `workspace.Parent == game` and a table keyed by `game` work.
    pub(crate) fn shared(lua: &mlua::Lua, ctx: &Ctx) -> mlua::Result<Value> {
        let held: Value = lua.named_registry_value(GAME)?;
        if held.is_userdata() {
            return Ok(held);
        }
        let game = LuaGame { ctx: ctx.clone() }.into_lua(lua)?;
        lua.set_named_registry_value(GAME, &game)?;
        Ok(game)
    }

    /// Whether `game:IsA(class)`.
    pub(crate) fn is_a(class: &str) -> bool {
        matches!(
            class,
            "DataModel" | "ServiceProvider" | "Instance" | "Object"
        )
    }

    /// The place's `class` service. A copy a script holds is a DOM root too,
    /// but not a service (`game:GetService("Part")` is nil).
    fn service(ctx: &Ctx, class: &str) -> Option<Ref> {
        if !ctx.database().is_service(class) {
            return None;
        }
        let dom = ctx.dom();
        dom.root_refs()
            .iter()
            .copied()
            .find(|referent| dom.get(*referent).is_some_and(|i| i.class() == class))
    }

    fn get_service(&self, lua: &mlua::Lua, class: &str) -> mlua::Result<Value> {
        if let Some(hooks) = crate::hooks::hooks(lua) {
            if hooks.hidden_service(lua, class) {
                return Ok(Value::Nil);
            }
            if let Some(service) = hooks.service(lua, &self.ctx, class)? {
                return Ok(service);
            }
        }
        if crate::unreleased::switched_off(class) {
            return Ok(Value::Nil);
        }
        let found = LuaGame::service(&self.ctx, class);
        let referent = match found {
            Some(referent) => referent,
            // As in Roblox, a service the place lacks is created under
            // `game` on first request.
            None if self.ctx.database().is_service(class) => {
                let referent =
                    self.ctx
                        .dom_mut()
                        .new_instance(class, crate::defaults::name(class), None);
                crate::defaults::apply(&self.ctx, class, referent);
                referent
            }
            // A class that exists but isn't a service gives nil; any
            // other name is an error (the ScriptLimits golden).
            None if self.ctx.database().class(class).is_some() => return Ok(Value::Nil),
            // So does one in the wrong case (`GetService("workspace")`).
            None if self
                .ctx
                .database()
                .class_names()
                .any(|name| name.eq_ignore_ascii_case(class)) =>
            {
                return Ok(Value::Nil)
            }
            None => return Err(not_a_service(class)),
        };
        LuaInstance::new(referent, self.ctx.clone()).into_lua(lua)
    }

    fn child(dom: &WeakDom, name: &str) -> Option<Ref> {
        dom.root_refs()
            .iter()
            .copied()
            .find(|referent| dom.get(*referent).is_some_and(|i| i.name() == name))
    }

    /// The first of `game`'s children that passes `test`, then anything below
    /// them when `recursive`. An instance with no parent is a DOM root as well
    /// but no child of `game`, so only services are looked at.
    fn find_child(
        &self,
        recursive: bool,
        test: impl Fn(&rbx_dom::Instance) -> bool,
    ) -> Option<Ref> {
        let dom = self.ctx.dom();
        let db = self.ctx.database();
        let services = || {
            dom.root_refs()
                .iter()
                .copied()
                .filter(|root| dom.get(*root).is_some_and(|i| db.is_service(i.class())))
        };
        let direct = services().find(|root| dom.get(*root).is_some_and(&test));
        if direct.is_some() || !recursive {
            return direct;
        }
        services().find_map(|root| tree::find_child_where(&dom, root, true, &test))
    }
}

/// Registers a `game` method that also works when a script calls it on
/// another instance (`local Children = game.GetChildren; Children(part)`):
/// the call is handed to that instance's own method of the same name.
fn either<M, A, R>(
    methods: &mut M,
    name: &'static str,
    f: impl Fn(&mlua::Lua, &LuaGame, A) -> mlua::Result<R> + 'static,
) where
    M: UserDataMethods<LuaGame>,
    A: mlua::FromLuaMulti,
    R: mlua::IntoLuaMulti,
{
    methods.add_function(
        name,
        move |lua, (this, args): (mlua::AnyUserData, mlua::MultiValue)| {
            if let Ok(game) = this.borrow::<LuaGame>() {
                let args = A::from_lua_multi(args, lua)?;
                return f(lua, &game, args)?.into_lua_multi(lua);
            }
            mlua::ObjectLike::call_method::<mlua::MultiValue>(&this, name, args)
        },
    );
}

/// `GetService`/`FindService` on a name that is no class at all.
fn not_a_service(class: &str) -> mlua::Error {
    mlua::Error::runtime(format!("'{class}' is not a valid Service name"))
}

impl UserData for LuaGame {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_meta_field(MetaMethod::Type, "Instance");
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("GetService", |lua, this, class: String| {
            crate::engine::simulation::check_index(
                lua,
                this.ctx.database(),
                "DataModel",
                "GetService",
            )?;
            this.get_service(lua, &class)
        });
        either(
            methods,
            "FindFirstChild",
            |_, this, (name, recursive): (String, Option<bool>)| {
                let dom = this.ctx.dom();
                let mut found = LuaGame::child(&dom, &name);
                if found.is_none() && recursive.unwrap_or(false) {
                    found = dom
                        .root_refs()
                        .iter()
                        .find_map(|root| tree::find_child(&dom, *root, &name, true));
                }
                Ok(found.map(|referent| LuaInstance::new(referent, this.ctx.clone())))
            },
        );
        either(
            methods,
            "FindFirstChildOfClass",
            |_, this, class: String| {
                let found = this.find_child(false, |i| i.class() == class);
                Ok(found.map(|referent| LuaInstance::new(referent, this.ctx.clone())))
            },
        );
        either(
            methods,
            "FindFirstChildWhichIsA",
            |_, this, (class, recursive): (String, Option<bool>)| {
                let db = this.ctx.database();
                let found = this.find_child(recursive.unwrap_or(false), |i| {
                    db.is_subclass_of(i.class(), &class)
                });
                Ok(found.map(|referent| LuaInstance::new(referent, this.ctx.clone())))
            },
        );
        either(methods, "GetChildren", |lua, this, ()| {
            let roots = this.ctx.dom().root_refs().to_vec();
            instance_list(lua, &this.ctx, roots)
        });
        either(methods, "GetDescendants", |lua, this, ()| {
            let dom = this.ctx.dom();
            let mut found = Vec::new();
            for &root in dom.root_refs() {
                found.push(root);
                found.extend(tree::descendants(&dom, root));
            }
            drop(dom);
            instance_list(lua, &this.ctx, found)
        });
        methods.add_meta_method(MetaMethod::Index, |lua, this, key: String| {
            crate::engine::simulation::check_index(lua, this.ctx.database(), "DataModel", &key)?;
            match key.as_str() {
                "Name" => return "game".into_lua(lua),
                "ClassName" => return "DataModel".into_lua(lua),
                "Parent" => return Ok(Value::Nil),
                "PlaceId" | "GameId" => {
                    if let Some(hooks) = crate::hooks::hooks(lua) {
                        if let Some(id) = hooks.game_member(lua, &key)? {
                            return Ok(id);
                        }
                    }
                    return 0.into_lua(lua);
                }
                "CreatorId" | "PlaceVersion" => return 0.into_lua(lua),
                // A room of `rbxserver` has both; a lone game has neither.
                "JobId" | "PrivateServerId" => {
                    if let Some(hooks) = crate::hooks::hooks(lua) {
                        if let Some(id) = hooks.game_member(lua, &key)? {
                            return Ok(id);
                        }
                    }
                    return "".into_lua(lua);
                }
                "PrivateServerOwnerId" => return 0.into_lua(lua),
                // A live server names the region it runs in, and Local Run is
                // one (NewApis golden); Studio's edit DataModel answers through
                // its hooks.
                "ServerRegion" => {
                    if let Some(hooks) = crate::hooks::hooks(lua) {
                        if let Some(region) = hooks.game_member(lua, &key)? {
                            return Ok(region);
                        }
                    }
                    return "Local".into_lua(lua);
                }
                "CreatorType" => {
                    let value = this
                        .ctx
                        .database()
                        .enum_items("CreatorType")
                        .and_then(|items| items.iter().find(|(name, _)| *name == "User"))
                        .map(|(_, value)| *value)
                        .unwrap_or(0);
                    return LuaEnumItem::new(
                        "CreatorType".to_string(),
                        "User".to_string(),
                        value,
                        this.ctx.clone(),
                    )
                    .interned(lua);
                }
                _ => {}
            }
            // A service the host provides itself (`game.Selection`) is the
            // same object `GetService` gives.
            if let Some(hooks) = crate::hooks::hooks(lua) {
                if let Some(service) = hooks.service(lua, &this.ctx, &key)? {
                    return Ok(service);
                }
            }
            // `game.Workspace` works whether the service was renamed or not, so the
            // name is tried first and the class name second.
            let named = LuaGame::child(&this.ctx.dom(), &key);
            let found = named.or_else(|| LuaGame::service(&this.ctx, &key));
            if found.is_none() {
                if let Some(hooks) = crate::hooks::hooks(lua) {
                    if let Some(member) = hooks.game_member(lua, &key)? {
                        return Ok(member);
                    }
                    let class = crate::defaults::service_named(&key).unwrap_or(&key);
                    if hooks.implicit_service(class) && this.ctx.database().is_service(class) {
                        return this.get_service(lua, class);
                    }
                }
                if let Some(method) = crate::compat::instance_method(lua, &key)? {
                    return Ok(method);
                }
            }
            if let Some(referent) = found {
                return LuaInstance::new(referent, this.ctx.clone()).into_lua(lua);
            }
            let signal = || crate::engine::events::game_signal(key.as_str()).0;
            match crate::unsimulated::index(lua, this.ctx.database(), "DataModel", &key, signal)? {
                Some(value) => Ok(value),
                None => Err(mlua::Error::runtime(format!(
                    "{key} is not a valid member of DataModel \"game\""
                ))),
            }
        });
        // The `DataModel` is left out of every path, so on its own it has only
        // its own name to give.
        either(methods, "GetFullName", |_, _, ()| Ok("game"));
        either(methods, "IsA", |_, _, class: String| {
            Ok(LuaGame::is_a(&class))
        });
        // Everything in the place is under `game`, and `game` is under
        // nothing.
        either(methods, "IsAncestorOf", |_, this, other: Value| {
            let Some(target) = instance_arg(&other)? else {
                return Ok(false);
            };
            Ok(tree::in_place(&this.ctx.dom(), this.ctx.database(), target))
        });
        either(methods, "IsDescendantOf", |_, _, _other: Value| Ok(false));
        // Every service is already there, so nothing is waited for.
        either(
            methods,
            "WaitForChild",
            |_, this, (name, _timeout): (String, Option<f64>)| {
                let found = LuaGame::child(&this.ctx.dom(), &name);
                Ok(found.map(|referent| LuaInstance::new(referent, this.ctx.clone())))
            },
        );
        methods.add_method("FindService", |lua, this, class: String| {
            crate::engine::simulation::check_index(
                lua,
                this.ctx.database(),
                "DataModel",
                "FindService",
            )?;
            if this.ctx.database().class(&class).is_none() {
                return Err(not_a_service(&class));
            }
            let found = LuaGame::service(&this.ctx, &class);
            Ok(found.map(|referent| LuaInstance::new(referent, this.ctx.clone())))
        });
        methods.add_function(
            "Clone",
            |lua, (this, args): (mlua::AnyUserData, mlua::MultiValue)| {
                if this.is::<LuaGame>() {
                    return Err(mlua::Error::runtime("game cannot be cloned"));
                }
                let _ = lua;
                mlua::ObjectLike::call_method::<mlua::MultiValue>(&this, "Clone", args)
            },
        );
        methods.add_meta_method(
            MetaMethod::NewIndex,
            |_, _, (key, value): (String, Value)| {
                let new = match &value {
                    Value::UserData(_) => value.to_string()?,
                    _ => "NULL".to_owned(),
                };
                Err::<(), _>(mlua::Error::runtime(match key.as_str() {
                    "Parent" => format!(
                        "The Parent property of game is locked, current parent: NULL, new parent {new}"
                    ),
                    _ => format!("Unable to assign property {key}. Property is read only"),
                }))
            },
        );
        methods.add_meta_method(MetaMethod::ToString, |_, _, ()| Ok("game"));
    }
}
