//! `Instance` userdata: one DOM node seen from Luau.

mod bounds;
mod content_text;
pub(crate) mod tags;
pub(crate) mod tree;

use mlua::{
    AnyUserData, FromLuaMulti, IntoLua, IntoLuaMulti, Lua, MetaMethod, MultiValue, ObjectLike,
    Result, Table, UserData, UserDataFields, UserDataMethods, Value,
};
use rbx_dom::Ref;

use crate::compat::OldMember;
use crate::ctx::Ctx;
use crate::datatypes::cframe::LuaCFrame;
use crate::datatypes::{from_userdata, typeof_name};
use crate::defaults;
use crate::game::LuaGame;
use crate::not_creatable;
use crate::property;

pub(crate) struct LuaInstance {
    referent: Ref,
    ctx: Ctx,
    /// This is the interned userdata (see [`InstanceRef`]), whose collection
    /// means no script holds the instance.
    held: bool,
}

/// What [`LuaInstance::new`] hands back. Converting it into Lua yields
/// the one userdata this VM holds for that instance, Roblox instances are
/// unique objects, so scripts key tables by them and `table.find` /
/// `rawequal` must see the same value however the instance was reached. The
/// cache is weak-valued: an instance no script holds is let go.
pub(crate) struct InstanceRef(LuaInstance);

const INSTANCES: &str = "rbxn.instances";

impl IntoLua for InstanceRef {
    fn into_lua(self, lua: &Lua) -> Result<Value> {
        let cache = match lua.named_registry_value::<Option<Table>>(INSTANCES)? {
            Some(cache) => cache,
            None => {
                let cache = lua.create_table()?;
                let weak = lua.create_table()?;
                weak.set("__mode", "v")?;
                cache.set_metatable(Some(weak))?;
                lua.set_named_registry_value(INSTANCES, cache.clone())?;
                cache
            }
        };
        // By number, not its text: every instance a script reads or a signal
        // hands it comes through here.
        let key = f64::from(self.0.referent.value());
        let found: Value = cache.raw_get(key)?;
        if let Value::UserData(_) = found {
            return Ok(found);
        }
        let mut instance = self.0;
        instance.ctx.hold(instance.referent);
        instance.held = true;
        let value = Value::UserData(lua.create_userdata(instance)?);
        cache.raw_set(key, value.clone())?;
        Ok(value)
    }
}

/// A copy is not the interned userdata, so dropping it lets nothing go.
impl Clone for LuaInstance {
    fn clone(&self) -> Self {
        LuaInstance {
            referent: self.referent,
            ctx: self.ctx.clone(),
            held: false,
        }
    }
}

impl Drop for LuaInstance {
    fn drop(&mut self) {
        if self.held {
            self.ctx.let_go(self.referent);
        }
    }
}

impl LuaInstance {
    // Hands back the interning handle, not the userdata itself: every
    // route into Lua has to go through the one cache (see `InstanceRef`).
    #[allow(clippy::new_ret_no_self)]
    pub(crate) fn new(referent: Ref, ctx: Ctx) -> InstanceRef {
        InstanceRef(LuaInstance {
            referent,
            ctx,
            held: false,
        })
    }

    fn find_child(
        &self,
        recursive: bool,
        test: impl Fn(&rbx_dom::Instance) -> bool,
    ) -> Option<InstanceRef> {
        tree::find_child_where(&self.ctx.dom(), self.referent, recursive, &test)
            .map(|referent| LuaInstance::new(referent, self.ctx.clone()))
    }

    /// The nearest ancestor `test` accepts. `game` is no DOM node but tops
    /// everything in the place: `game_fits` says whether it would do.
    fn find_ancestor(
        &self,
        lua: &Lua,
        game_fits: bool,
        test: impl Fn(&rbx_dom::Instance) -> bool,
    ) -> Result<Value> {
        let found = tree::find_ancestor_where(&self.ctx.dom(), self.referent, &test);
        match found {
            Some(referent) => LuaInstance::new(referent, self.ctx.clone()).into_lua(lua),
            None if game_fits && self.in_place() => LuaGame::shared(lua, &self.ctx),
            None => Ok(Value::Nil),
        }
    }

    fn in_place(&self) -> bool {
        tree::in_place(&self.ctx.dom(), self.ctx.database(), self.referent)
    }

    pub(crate) fn referent(&self) -> Ref {
        self.referent
    }

    fn class(&self) -> Result<String> {
        let found = self
            .ctx
            .dom()
            .get_or_destroyed(self.referent)
            .map(|i| i.class().to_string());
        found
            .or_else(|| self.ctx.tombstone(self.referent).map(|(class, _)| class))
            .ok_or_else(property::missing_instance)
    }

    fn model_bounds(&self, member: &str) -> Result<(rbx_dom::CFrameData, rbx_dom::Vector3Data)> {
        let class = self.class()?;
        if !self.ctx.database().is_subclass_of(&class, "Model") {
            return Err(self.not_a_member(member));
        }
        // A model with no parts (empty, or destroyed) has an identity
        // CFrame and no size.
        Ok(
            bounds::bounding_box(&self.ctx.dom(), self.ctx.database(), self.referent).unwrap_or((
                crate::pivot::IDENTITY,
                rbx_dom::Vector3Data {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                },
            )),
        )
    }

    /// Whether this is one of the DataModel's services, whose Parent is
    /// locked: a script can neither destroy nor move one.
    fn is_service(&self) -> bool {
        let dom = self.ctx.dom();
        dom.root_refs().contains(&self.referent)
            && dom
                .get(self.referent)
                .is_some_and(|i| self.ctx.database().is_service(i.class()))
    }

    fn require_class(&self, class: &str, member: &str) -> Result<()> {
        if self.ctx.database().is_subclass_of(&self.class()?, class) {
            Ok(())
        } else {
            Err(self.not_a_member(member))
        }
    }

    fn require_part(&self, member: &str) -> Result<()> {
        let class = self.class()?;
        if self.ctx.database().is_subclass_of(&class, "BasePart") {
            Ok(())
        } else {
            Err(self.not_a_member(member))
        }
    }

    /// Roblox's error for a member this instance lacks, naming it by its
    /// full name: `Nope is not a valid member of Part "Workspace.Part"`.
    fn not_a_member(&self, member: &str) -> mlua::Error {
        let class = match self.class() {
            Ok(class) => class,
            Err(error) => return error,
        };
        let full = tree::full_name(&self.ctx.dom(), self.referent)
            .or_else(|| self.ctx.tombstone(self.referent).map(|(_, name)| name))
            .unwrap_or_default();
        mlua::Error::runtime(format!(
            "{member} is not a valid member of {class} \"{full}\""
        ))
    }

    /// Its name for a text about it, "" once nothing knows it.
    pub(crate) fn display_name(&self) -> String {
        self.instance_name().unwrap_or_default()
    }

    fn instance_name(&self) -> Result<String> {
        let found = self
            .ctx
            .dom()
            .get_or_destroyed(self.referent)
            .map(|i| i.name().to_string());
        found
            .or_else(|| self.ctx.tombstone(self.referent).map(|(_, name)| name))
            .ok_or_else(property::missing_instance)
    }
}

fn not_a_parent(lua: &Lua, value: &Value) -> mlua::Error {
    let message = format!(
        "invalid argument #3 (Instance expected, got {})",
        typeof_name(value)
    );
    crate::datatypes::located(lua, &message)
}

/// Resolves the right-hand side of a `Parent` assignment.
///
/// `nil` and `game` both land on the root level: the DOM has no storage for an
/// instance that belongs to no tree, so a cleared parent is a root instance.
fn parent_target(lua: &Lua, value: &Value) -> Result<Option<Ref>> {
    match value {
        Value::Nil => Ok(None),
        Value::UserData(data) => {
            if let Ok(instance) = data.borrow::<LuaInstance>() {
                return Ok(Some(instance.referent));
            }
            if data.borrow::<LuaGame>().is_ok() {
                return Ok(None);
            }
            // A plugin's own toolbar, button or `plugin` object: instances
            // in Roblox, handles here. What is parented to one stays the
            // plugin's own, out of the place.
            let handle = data
                .metatable()
                .ok()
                .and_then(|meta| meta.get::<Option<String>>("__type").ok().flatten());
            if handle.as_deref() == Some("Instance") {
                return Ok(None);
            }
            Err(not_a_parent(lua, value))
        }
        other => Err(not_a_parent(lua, other)),
    }
}

/// A method called without its argument `n`.
fn missing(n: usize) -> mlua::Error {
    mlua::Error::runtime(format!("Argument {n} missing or nil"))
}

/// An `Instance` argument as a referent; `nil` and non-instances give `None`.
pub(crate) fn instance_arg(value: &Value) -> Result<Option<Ref>> {
    match value {
        Value::UserData(data) if data.is::<LuaInstance>() => {
            Ok(Some(data.borrow::<LuaInstance>()?.referent))
        }
        _ => Ok(None),
    }
}

pub(crate) fn instance_list(lua: &Lua, ctx: &Ctx, refs: Vec<Ref>) -> Result<Table> {
    let table = lua.create_table()?;
    for (index, referent) in refs.into_iter().enumerate() {
        table.set(index + 1, LuaInstance::new(referent, ctx.clone()))?;
    }
    Ok(table)
}

/// Methods only some classes have, and the classes (with their
/// subclasses) that have them. They're kept under [`hidden`] names so a
/// child named like one (a part called `Clear`) isn't shadowed elsewhere.
const OWNED: &[(&str, &[&str])] = &[
    ("AddLine", &["WireframeHandleAdornment"]),
    ("AddLines", &["WireframeHandleAdornment"]),
    ("AddPath", &["WireframeHandleAdornment"]),
    ("AddText", &["WireframeHandleAdornment"]),
    (
        "Clear",
        &[
            "WireframeHandleAdornment",
            "Terrain",
            "ParticleEmitter",
            "ParticleEmitter2D",
            "Trail",
        ],
    ),
    ("Emit", &["ParticleEmitter", "ParticleEmitter2D"]),
    ("GetBoundingBox", &["Model"]),
    ("GetExtentsSize", &["Model"]),
    ("GetScale", &["Model"]),
    ("ScaleTo", &["Model"]),
    ("GetPivot", &["PVInstance"]),
    ("PivotTo", &["PVInstance"]),
    ("GetTouchingParts", &["BasePart"]),
    ("GetConnectedParts", &["BasePart"]),
];

fn owners(name: &str) -> Option<&'static [&'static str]> {
    OWNED
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, owners)| *owners)
}

/// The key a class-specific method is registered under: scripts reach it
/// through `__index` only on a class that has it.
fn hidden(name: &str) -> String {
    format!("\u{1}{name}")
}

/// The longest `Name` a script can give: Studio cuts what is past it.
const NAME: usize = 100;

fn short_name(text: &str) -> &str {
    let mut end = text.len().min(NAME);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// A tag method's one argument, a wrong one worded as the other instance
/// methods word theirs.
fn tag_text(args: MultiValue, lua: &Lua) -> Result<String> {
    String::from_lua_args(args, 2, Some("LuaInstance.Tag"), lua)
}

/// The member a script asked for: names only, so `part[true]` is an error.
fn member_key(lua: &Lua, key: Value) -> Result<String> {
    match &key {
        Value::String(text) => Ok(text.to_str()?.to_string()),
        Value::Integer(_) | Value::Number(_) => key.to_string(),
        other => Err(crate::datatypes::located(
            lua,
            &format!(
                "invalid argument #2 (string expected, got {})",
                typeof_name(other)
            ),
        )),
    }
}

impl UserData for LuaInstance {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_meta_field(MetaMethod::Type, "Instance");
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("IsA", |_, this, class: String| {
            Ok(this.ctx.database().is_subclass_of(&this.class()?, &class))
        });
        methods.add_method(
            "FindFirstChild",
            |_, this, (name, recursive): (String, Option<bool>)| {
                let found = tree::find_child(
                    &this.ctx.dom(),
                    this.referent,
                    &name,
                    recursive.unwrap_or(false),
                );
                Ok(found.map(|referent| LuaInstance::new(referent, this.ctx.clone())))
            },
        );
        // The class- and ancestor-flavoured finds every plugin leans on.
        // `OfClass` matches the exact class, `WhichIsA` any subclass.
        methods.add_method("FindFirstChildOfClass", |_, this, class: String| {
            Ok(this.find_child(false, |i| i.class() == class))
        });
        methods.add_method(
            "FindFirstChildWhichIsA",
            |_, this, (class, recursive): (String, Option<bool>)| {
                let db = this.ctx.database();
                Ok(this.find_child(recursive.unwrap_or(false), |i| {
                    db.is_subclass_of(i.class(), &class)
                }))
            },
        );
        methods.add_method("FindFirstDescendant", |_, _, _: MultiValue| {
            Err::<(), _>(mlua::Error::runtime("FindFirstDescendant is not enabled"))
        });
        methods.add_method("QueryDescendants", |lua, this, selector: String| {
            let found =
                crate::engine::collection::query_descendants(lua, this.referent, &selector)?;
            instance_list(lua, &this.ctx, found)
        });
        methods.add_method("FindFirstAncestor", |lua, this, name: String| {
            this.find_ancestor(lua, name == "game", |i| i.name() == name)
        });
        methods.add_method("FindFirstAncestorOfClass", |lua, this, class: String| {
            this.find_ancestor(lua, class == "DataModel", |i| i.class() == class)
        });
        methods.add_method("FindFirstAncestorWhichIsA", |lua, this, class: String| {
            let db = this.ctx.database();
            this.find_ancestor(lua, LuaGame::is_a(&class), |i| {
                db.is_subclass_of(i.class(), &class)
            })
        });
        methods.add_method("IsDescendantOf", |_, this, args: MultiValue| {
            let other = args.into_iter().next().ok_or_else(|| missing(1))?;
            let Some(ancestor) = instance_arg(&other)? else {
                // Everything ends at nil, and Studio says so.
                if other.is_nil() {
                    return Ok(true);
                }
                // `game` is not a DOM node, yet everything in the place is
                // under it.
                let is_game = matches!(&other, Value::UserData(u) if u.is::<LuaGame>());
                return Ok(is_game && this.in_place());
            };
            Ok(ancestor != this.referent
                && tree::is_ancestor_of(&this.ctx.dom(), ancestor, this.referent))
        });
        // `Studio` answers whether a script changed the value from its class's
        // default since the place opened; nothing here keeps track, and no is
        // what it says of nearly everything.
        methods.add_method("IsPropertyModified", |_, this, name: String| {
            let class = this.class()?;
            match this.ctx.database().resolve_property(&class, &name) {
                Some(_) => Ok(false),
                None => Err(mlua::Error::runtime(format!(
                    "{name} is not a valid property name."
                ))),
            }
        });
        methods.add_method("IsAncestorOf", |_, this, other: Value| {
            let Some(target) = instance_arg(&other)? else {
                return Ok(false);
            };
            Ok(target != this.referent
                && tree::is_ancestor_of(&this.ctx.dom(), this.referent, target))
        });
        methods.add_method("GetDebugId", |_, this, _scope: Option<Value>| {
            Ok(format!("{:?}", this.referent))
        });
        methods.add_method(hidden("GetBoundingBox"), |_, this, ()| {
            let (frame, size) = this.model_bounds("GetBoundingBox")?;
            Ok((
                LuaCFrame(frame),
                crate::datatypes::vector3::LuaVector3::new(size.x, size.y, size.z),
            ))
        });
        methods.add_method(hidden("GetExtentsSize"), |_, this, ()| {
            let (_, size) = this.model_bounds("GetExtentsSize")?;
            Ok(crate::datatypes::vector3::LuaVector3::new(
                size.x, size.y, size.z,
            ))
        });
        // A wireframe's lines are not instance data and the viewport draws no
        // wireframe adornments, so drawing calls are accepted and dropped.
        for name in ["AddLine", "AddLines", "AddPath", "AddText", "Clear", "Emit"] {
            methods.add_method(hidden(name), move |lua, this, mut args: MultiValue| {
                // `ParticleEmitter:Emit`/`Clear` and `Terrain:Clear`, the
                // run's, go on to the hooks (methods answer before
                // `__index`, as for `Remove`).
                let class = this.class()?;
                let hooked = match name {
                    "Clear" => matches!(class.as_str(), "ParticleEmitter" | "Terrain"),
                    "Emit" => class == "ParticleEmitter",
                    _ => false,
                };
                if hooked {
                    if let Some(hooks) = crate::hooks::hooks(lua) {
                        let member = hooks.index(lua, &this.ctx, this.referent, &class, name)?;
                        if let Some(Value::Function(f)) = member {
                            args.push_front(Value::Nil);
                            return f.call::<MultiValue>(args).map_err(untraced);
                        }
                    }
                }
                if matches!(name, "Clear" | "Emit") && crate::particles::emits(&class) {
                    let burst = if name == "Emit" {
                        let count: Option<f64> =
                            lua.unpack(args.pop_front().unwrap_or(Value::Nil))?;
                        Some(count.map_or(crate::particles::DEFAULT_COUNT, |n| n.max(0.0) as u32))
                    } else {
                        None
                    };
                    crate::particles::push(&class, this.referent, burst);
                    return Ok(MultiValue::new());
                }
                if name == "Emit" {
                    this.require_class("ParticleEmitter", name)?;
                }
                this.require_class("WireframeHandleAdornment", name)?;
                Ok(MultiValue::new())
            });
        }
        // A run's physics answers these (the hooks); the editor has no
        // contacts or assemblies to report.
        for name in ["GetTouchingParts", "GetConnectedParts"] {
            methods.add_method(hidden(name), move |lua, this, mut args: MultiValue| {
                this.require_part(name)?;
                if let Some(hooks) = crate::hooks::hooks(lua) {
                    let class = this.class()?;
                    let member = hooks.index(lua, &this.ctx, this.referent, &class, name)?;
                    if let Some(Value::Function(f)) = member {
                        args.push_front(Value::Nil);
                        return f.call::<MultiValue>(args).map_err(untraced);
                    }
                }
                lua.create_table()?.into_lua_multi(lua)
            });
        }
        methods.add_method("ResetPropertyToDefault", |_, this, name: String| {
            if crate::property::reset(&this.ctx, this.referent, &name)? {
                Ok(())
            } else {
                Err(mlua::Error::runtime(format!(
                    "{name} is not a valid property name"
                )))
            }
        });
        methods.add_method("ClearAllChildren", |lua, this, ()| {
            crate::engine::parallel::check_method(lua, "ClearAllChildren")?;
            this.ctx.check_write(this.referent)?;
            let children = this
                .ctx
                .dom()
                .get_or_destroyed(this.referent)
                .map(|instance| instance.children().to_vec())
                .ok_or_else(property::missing_instance)?;
            let scripts = crate::engine::changes::scripts_under(lua, &this.ctx, &children);
            let mut dom = this.ctx.dom_mut();
            for child in children {
                let left = crate::description::link(&dom, child);
                this.ctx.remove(&mut dom, child);
                if let Some(left) = left {
                    crate::description::child_changed(&mut dom, left);
                }
            }
            drop(dom);
            if !scripts.is_empty() {
                crate::hooks::wrote(lua)?;
                crate::engine::scheduler::stop(lua, &scripts)?;
            }
            Ok(())
        });
        methods.add_method("GetChildren", |lua, this, ()| {
            let children = this
                .ctx
                .dom()
                .get_or_destroyed(this.referent)
                .map(|instance| instance.children().to_vec())
                .ok_or_else(property::missing_instance)?;
            instance_list(lua, &this.ctx, children)
        });
        methods.add_method("GetFullName", |_, this, ()| {
            tree::full_name(&this.ctx.dom(), this.referent).ok_or_else(property::missing_instance)
        });
        methods.add_method("GetDescendants", |lua, this, ()| {
            let found = tree::descendants(&this.ctx.dom(), this.referent);
            instance_list(lua, &this.ctx, found)
        });
        // `PVInstance:GetPivot`/`PivotTo`, through the same pivot the
        // editor's `Origin` row reads (see `crate::pivot`). Anything that is
        // not a part or model has no pivot, and Roblox has no such member on
        // it: the same error the index metamethod gives for one.
        methods.add_method(hidden("GetPivot"), |_, this, ()| {
            let found = crate::pivot::pivot(&this.ctx.dom(), this.ctx.database(), this.referent);
            match found {
                Some(frame) => Ok(LuaCFrame(frame)),
                None => Err(this.not_a_member("GetPivot")),
            }
        });
        methods.add_method(hidden("PivotTo"), |lua, this, target: Value| {
            crate::engine::parallel::check_method(lua, "PivotTo")?;
            let target: LuaCFrame = from_userdata(&target, "CFrame")?;
            this.ctx.check_write(this.referent)?;
            let moved = this.ctx.script_write(this.referent, "PivotTo", || {
                crate::pivot::pivot_to(
                    &mut this.ctx.dom_mut(),
                    this.ctx.database(),
                    this.referent,
                    &target.0,
                )
            });
            match moved {
                Some(result) => result.map_err(mlua::Error::runtime),
                None => Err(this.not_a_member("PivotTo")),
            }
        });
        // A run's world service scales the way a live server does (emitters,
        // fire, ropes, springs and meshes included), so it answers first,
        // as methods answer before `__index`.
        for name in ["GetScale", "ScaleTo"] {
            methods.add_function(
                hidden(name),
                move |lua, (ud, mut args): (AnyUserData, MultiValue)| {
                    let this = ud.borrow::<Self>()?;
                    if let Some(hooks) = crate::hooks::hooks(lua) {
                        let class = this.class()?;
                        let member = hooks.index(lua, &this.ctx, this.referent, &class, name)?;
                        if let Some(Value::Function(f)) = member {
                            drop(this);
                            args.push_front(Value::UserData(ud));
                            return f.call::<MultiValue>(args).map_err(untraced);
                        }
                    }
                    if name == "GetScale" {
                        return crate::pivot::scale(
                            &this.ctx.dom(),
                            this.ctx.database(),
                            this.referent,
                        )
                        .ok_or_else(|| this.not_a_member(name))?
                        .into_lua_multi(lua);
                    }
                    let factor: f32 = lua.unpack(args.pop_front().unwrap_or(Value::Nil))?;
                    this.ctx.check_write(this.referent)?;
                    let scaled = crate::pivot::scale_to(
                        &mut this.ctx.dom_mut(),
                        this.ctx.database(),
                        this.referent,
                        factor,
                    );
                    match scaled {
                        Some(result) => result.map_err(mlua::Error::runtime)?.into_lua_multi(lua),
                        None => Err(this.not_a_member(name)),
                    }
                },
            );
        }
        methods.add_method("Destroy", |lua, this, ()| {
            crate::engine::parallel::check_method(lua, "Destroy")?;
            this.ctx.check_write(this.referent)?;
            if this.is_service() {
                return Err(mlua::Error::runtime(format!(
                    "The Parent property of {} is locked",
                    this.instance_name()?
                )));
            }
            let left = crate::description::link(&this.ctx.dom(), this.referent);
            crate::engine::changes::destroy(lua, &this.ctx, this.referent)?;
            if let Some(left) = left {
                crate::description::child_changed(&mut this.ctx.dom_mut(), left);
            }
            Ok(())
        });
        methods.add_method("AddTag", |lua, this, args: MultiValue| {
            crate::engine::parallel::check_method(lua, "AddTag")?;
            if let Some(answer) =
                tags::service_call(lua, &this.ctx, this.referent, "AddTag", &args)?
            {
                return Ok(answer);
            }
            let tag = tag_text(args, lua)?;
            if tags::set(&this.ctx, this.referent, &tag, true)?
                && lua
                    .app_data_ref::<std::rc::Rc<crate::engine::Engine>>()
                    .is_some()
            {
                crate::engine::collection::changed(lua, &[this.referent])?;
            }
            Ok(MultiValue::new())
        });
        methods.add_method("RemoveTag", |lua, this, args: MultiValue| {
            crate::engine::parallel::check_method(lua, "RemoveTag")?;
            if let Some(answer) =
                tags::service_call(lua, &this.ctx, this.referent, "RemoveTag", &args)?
            {
                return Ok(answer);
            }
            let tag = tag_text(args, lua)?;
            if tags::set(&this.ctx, this.referent, &tag, false)?
                && lua
                    .app_data_ref::<std::rc::Rc<crate::engine::Engine>>()
                    .is_some()
            {
                crate::engine::collection::changed(lua, &[this.referent])?;
            }
            Ok(MultiValue::new())
        });
        methods.add_method("HasTag", |lua, this, args: MultiValue| {
            if let Some(answer) =
                tags::service_call(lua, &this.ctx, this.referent, "HasTag", &args)?
            {
                return Ok(answer);
            }
            let tag = tag_text(args, lua)?;
            tags::get(&this.ctx, this.referent)
                .contains(&tag)
                .into_lua_multi(lua)
        });
        methods.add_method("GetTags", |lua, this, args: MultiValue| {
            if let Some(answer) =
                tags::service_call(lua, &this.ctx, this.referent, "GetTags", &args)?
            {
                return Ok(answer);
            }
            tags::get(&this.ctx, this.referent).into_lua_multi(lua)
        });
        // Deprecated: parents the instance to nil, children and all.
        methods.add_method("Remove", |lua, this, mut args: MultiValue| {
            crate::engine::parallel::check_method(lua, "Remove")?;
            // Methods answer before `__index`, so `Selection:Remove`, an
            // unrelated method with the same name, has to be sent on from here.
            if matches!(this.class().as_deref(), Ok("Selection")) {
                if let Some(hooks) = crate::hooks::hooks(lua) {
                    let member =
                        hooks.index(lua, &this.ctx, this.referent, "Selection", "Remove")?;
                    if let Some(Value::Function(remove)) = member {
                        args.push_front(Value::Nil);
                        return remove.call::<MultiValue>(args);
                    }
                }
            }
            this.ctx.check_write(this.referent)?;
            let scripts = crate::engine::changes::scripts_under(lua, &this.ctx, &[this.referent]);
            let mut dom = this.ctx.dom_mut();
            let left = crate::description::link(&dom, this.referent);
            dom.unparent(this.referent);
            if let Some(left) = left {
                crate::description::child_changed(&mut dom, left);
            }
            drop(dom);
            crate::engine::scheduler::stop(lua, &scripts)?;
            Ok(MultiValue::new())
        });
        methods.add_method("GetActor", |_, this, ()| {
            let dom = this.ctx.dom();
            let db = this.ctx.database();
            let mut current = Some(this.referent);
            while let Some(referent) = current {
                if dom
                    .get(referent)
                    .is_some_and(|i| db.is_subclass_of(i.class(), "Actor"))
                {
                    return Ok(Some(LuaInstance::new(referent, this.ctx.clone())));
                }
                current = tree::parent_of(&dom, referent);
            }
            Ok(None)
        });
        methods.add_method("Clone", |lua, this, ()| {
            if this.is_service() {
                return Err(mlua::Error::runtime(format!(
                    "{} cannot be cloned",
                    this.instance_name()?
                )));
            }
            // nil for an instance whose `Archivable` is off (a player's
            // character, until a script turns it on).
            if !tree::archivable(&this.ctx.dom(), this.referent) {
                return Ok(None);
            }
            let (copy, copies) = tree::deep_clone(&mut this.ctx.dom_mut(), this.referent, None)
                .ok_or_else(property::missing_instance)?;
            this.ctx.dom_mut().unparent(copy);
            crate::leaks::created(lua, copy, &this.class()?);
            if let Some(making) = crate::engine::simulation::making(lua) {
                let dom = this.ctx.dom();
                let ids: Vec<(Ref, u64)> = copies
                    .iter()
                    .filter_map(|(source, copy)| {
                        let class = dom.get(*copy)?.class().to_owned();
                        Some((*copy, making.id(&class, Some(*source))))
                    })
                    .collect();
                drop(dom);
                for (copy, id) in ids {
                    crate::engine::simulation::made(lua, copy, id);
                }
            }
            Ok(Some(LuaInstance::new(copy, this.ctx.clone())))
        });
        methods.add_meta_function(MetaMethod::Index, |lua, (ud, key): (AnyUserData, Value)| {
            let key = member_key(lua, key)?;
            let this = &*ud.borrow::<Self>()?;
            if key.starts_with(|c: char| c.is_ascii_lowercase()) {
                let class = this.class()?;
                match crate::compat::old_member(lua, this.ctx.database(), &class, &key)? {
                    Some(OldMember::Named(name)) => return ObjectLike::get(&ud, name),
                    Some(OldMember::Method(forwarder)) => return Ok(Value::Function(forwarder)),
                    None => {}
                }
            }
            crate::engine::parallel::check_method(lua, &key)?;
            crate::engine::simulation::check_index(lua, this.ctx.database(), &this.class()?, &key)?;
            match key.as_str() {
                "Name" => return this.instance_name()?.into_lua(lua),
                "ClassName" => return this.class()?.into_lua(lua),
                "Parent" => {
                    // Reject an unknown instance before reporting "no parent";
                    // a destroyed one has none.
                    this.class()?;
                    if this.ctx.dom().get(this.referent).is_none() {
                        return Ok(Value::Nil);
                    }
                    let parent = tree::parent_of(&this.ctx.dom(), this.referent);
                    return match parent {
                        Some(referent) => {
                            LuaInstance::new(referent, this.ctx.clone()).into_lua(lua)
                        }
                        // A root is a service (its parent is `game`) or an
                        // instance nothing holds (nil).
                        None if this.ctx.database().is_service(&this.class()?) => {
                            LuaGame::shared(lua, &this.ctx)
                        }
                        None => Ok(Value::Nil),
                    };
                }
                "ContentText" => {
                    let text =
                        content_text::of(&this.ctx.dom(), this.ctx.database(), this.referent);
                    if let Some(text) = text {
                        return text.into_lua(lua);
                    }
                }
                _ => {}
            }

            if let Some(hooks) = crate::hooks::hooks(lua) {
                let class = this.class()?;
                if let Some(value) = hooks.index(lua, &this.ctx, this.referent, &class, &key)? {
                    return Ok(value);
                }
            }
            if let Some(value) = property::get(lua, &this.ctx, this.referent, &key)? {
                return Ok(value);
            }
            if let Some(value) = crate::csg::script::member(lua, &this.ctx, &this.class()?, &key)? {
                return Ok(value);
            }
            let class = this.class()?;
            let value =
                crate::material_service::member(lua, &this.ctx, this.referent, &class, &key)?;
            if let Some(value) = value {
                return Ok(value);
            }
            // A member only some classes have answers on those; anywhere
            // else a child of that name wins, as in Roblox.
            if let Some(owners) = owners(&key) {
                let database = this.ctx.database();
                if owners
                    .iter()
                    .any(|owner| class == *owner || database.is_subclass_of(&class, owner))
                {
                    return ObjectLike::get::<Value>(&ud, hidden(&key));
                }
            }
            let child = tree::find_child(&this.ctx.dom(), this.referent, &key, false);
            if let Some(referent) = child {
                return LuaInstance::new(referent, this.ctx.clone()).into_lua(lua);
            }
            if let Some(hooks) = crate::hooks::hooks(lua) {
                let class = this.class()?;
                if let Some(value) = hooks.fallback(lua, &this.ctx, this.referent, &class, &key)? {
                    return Ok(value);
                }
            }
            let signal = || crate::engine::events::instance_key(this.referent, key.as_str());
            match crate::unsimulated::index(lua, this.ctx.database(), &this.class()?, &key, signal)?
            {
                Some(value) => Ok(value),
                None => Err(this.not_a_member(&key)),
            }
        });
        methods.add_meta_method(
            MetaMethod::NewIndex,
            |lua, this, (key, value): (Value, Value)| {
                let mut key = member_key(lua, key)?;
                if key.starts_with(|c: char| c.is_ascii_lowercase()) {
                    let class = this.class()?;
                    if let Some(OldMember::Named(name)) =
                        crate::compat::old_member(lua, this.ctx.database(), &class, &key)?
                    {
                        key = name;
                    }
                }
                crate::engine::parallel::check_write(
                    lua,
                    this.ctx.database(),
                    &this.class()?,
                    &key,
                )?;
                crate::engine::simulation::check_write(lua, &this.ctx, this.referent, &key)?;
                match key.as_str() {
                    "Name" => {
                        // A number is written as its text, as for any
                        // string property.
                        let text = match &value {
                            Value::String(text) => text.to_str()?.to_string(),
                            Value::Integer(_) | Value::Number(_) => value.to_string()?,
                            _ => {
                                return Err(mlua::Error::runtime(format!(
                                    "Unable to assign property Name. string expected, got {}",
                                    typeof_name(&value)
                                )))
                            }
                        };
                        this.ctx.check_write(this.referent)?;
                        this.ctx
                            .dom_mut()
                            .set_name(this.referent, short_name(&text))
                            .map_err(|error| mlua::Error::runtime(error.to_string()))?;
                        return crate::hooks::wrote(lua);
                    }
                    "ClassName" => {
                        return Err(mlua::Error::runtime(
                            "Unable to assign property ClassName. Property is read only",
                        ))
                    }
                    "Parent" => {
                        let target = parent_target(lua, &value)?;
                        this.ctx.check_write(this.referent)?;
                        if this.is_service() && (target.is_some() || value.is_nil()) {
                            let dom = this.ctx.dom();
                            let new = target
                                .and_then(|p| dom.get_or_destroyed(p))
                                .map_or("NULL", |p| p.name());
                            return Err(mlua::Error::runtime(format!(
                                "The Parent property of {} is locked, current parent: game, new parent {new}",
                                this.instance_name()?
                            )));
                        }
                        if this.ctx.dom().get(this.referent).is_none() {
                            // Roblox locks a destroyed instance's Parent;
                            // setting it to nil again is no change.
                            let dom = this.ctx.dom();
                            if target.is_none() && dom.destroyed(this.referent).is_some() {
                                return Ok(());
                            }
                            let new = target
                                .and_then(|p| dom.get_or_destroyed(p))
                                .map_or("NULL", |p| p.name());
                            return Err(mlua::Error::runtime(format!(
                                "The Parent property of {} is locked, current parent: NULL, new parent {new}",
                                this.instance_name()?
                            )));
                        }
                        if let Some(parent) = target {
                            this.ctx.check_adopt(parent, this.referent)?;
                            let dom = this.ctx.dom();
                            if dom.get_or_destroyed(parent).is_none() {
                                return Err(property::missing_instance());
                            }
                            if parent == this.referent {
                                return Err(mlua::Error::runtime(format!(
                                    "Attempt to set {} as its own parent",
                                    tree::full_name(&dom, parent).unwrap_or_default()
                                )));
                            }
                            if tree::is_ancestor_of(&dom, this.referent, parent) {
                                return Err(mlua::Error::runtime(format!(
                                    "Attempt to set parent of {} to {} would result in circular reference",
                                    tree::full_name(&dom, this.referent).unwrap_or_default(),
                                    tree::full_name(&dom, parent).unwrap_or_default()
                                )));
                            }
                        }
                        {
                            let mut dom = this.ctx.dom_mut();
                            let left = crate::description::link(&dom, this.referent);
                            match target {
                                Some(_) => dom.set_parent(this.referent, target),
                                None => dom.unparent(this.referent),
                            }
                            let joined = crate::description::link(&dom, this.referent);
                            for link in left.into_iter().chain(joined) {
                                crate::description::child_changed(&mut dom, link);
                            }
                        }
                        return crate::hooks::wrote(lua);
                    }
                    _ => {}
                }

                if let Some(hooks) = crate::hooks::hooks(lua) {
                    let class = this.class()?;
                    if hooks.new_index(lua, &this.ctx, this.referent, &class, &key, &value)? {
                        return Ok(());
                    }
                }
                if property::set(&this.ctx, this.referent, &key, &value)? {
                    return crate::hooks::wrote(lua);
                }
                let db = this.ctx.database();
                if crate::unsimulated::new_index(lua, db, &this.class()?, &key, &value)? {
                    return Ok(());
                }
                Err(this.not_a_member(&key))
            },
        );
        methods.add_meta_method(MetaMethod::ToString, |_, this, ()| this.instance_name());
        methods.add_meta_method(MetaMethod::Eq, |_, this, other: mlua::UserDataRef<Self>| {
            Ok(this.referent == other.referent)
        });
    }
}

pub(crate) fn constructors(lua: &Lua, ctx: Ctx) -> Result<Table> {
    let table = lua.create_table()?;
    let ctx_for_existing = ctx.clone();
    table.set(
        "new",
        lua.create_function(
            move |lua, (class, parent): (Option<String>, Option<Value>)| -> Result<InstanceRef> {
                let class = class.ok_or_else(|| {
                    let message = "missing argument #1 to 'new' (string expected)";
                    crate::datatypes::located(lua, message)
                })?;
                if class == "Player" {
                    return Err(mlua::Error::runtime(crate::unreleased::lacking(
                        "create",
                        &class,
                        "WritePlayer",
                    )));
                }
                if ctx.database().class(&class).is_none() {
                    return Err(mlua::Error::runtime(format!(
                        "Unable to create an Instance of type \"{class}\""
                    )));
                }
                if let Some(message) = crate::unreleased::creation(&class) {
                    return Err(mlua::Error::runtime(message));
                }
                let db = ctx.database();
                if not_creatable::is_blocked(&class)
                    || !db.is_creatable(&class)
                    || db.is_service(&class)
                {
                    return Err(mlua::Error::runtime(format!(
                        "Unable to create an Instance of type \"{class}\""
                    )));
                }
                let target = match &parent {
                    Some(value) => parent_target(lua, value).map_err(|_| {
                        let message = format!(
                            "invalid argument #2 to 'new' (Instance expected, got {})",
                            typeof_name(value)
                        );
                        crate::datatypes::located(lua, &message)
                    })?,
                    None => None,
                };
                if let Some(parent) = target {
                    ctx.check_write(parent)?;
                }
                let name = defaults::name(&class);
                let referent = ctx.dom_mut().new_instance(&class, name, target);
                if target.is_none() {
                    ctx.dom_mut().unparent(referent);
                }
                defaults::apply(&ctx, &class, referent);
                crate::leaks::created(lua, referent, &class);
                if let Some(making) = crate::engine::simulation::making(lua) {
                    crate::engine::simulation::made(lua, referent, making.id(&class, None));
                }
                Ok(LuaInstance::new(referent, ctx.clone()))
            },
        )?,
    )?;
    let ctx = ctx_for_existing;
    table.set(
        "fromExisting",
        lua.create_function(move |lua, existing: mlua::UserDataRef<LuaInstance>| {
            let source = existing.referent;
            let class = existing.class()?;
            let db = ctx.database();
            if not_creatable::is_blocked(&class)
                || !db.is_creatable(&class)
                || db.is_service(&class)
            {
                return Err(mlua::Error::runtime(format!(
                    "Unable to create an Instance of type \"{class}\""
                )));
            }
            let copy = tree::copy_one(&mut ctx.dom_mut(), source)
                .ok_or_else(property::missing_instance)?;
            // A copy has no parent, which is not the same as being a child of
            // `game`.
            ctx.dom_mut().unparent(copy);
            crate::leaks::created(lua, copy, &class);
            if let Some(making) = crate::engine::simulation::making(lua) {
                crate::engine::simulation::made(lua, copy, making.id(&class, Some(source)));
            }
            Ok(LuaInstance::new(copy, ctx.clone()))
        })?,
    )?;
    Ok(table)
}

/// A run's hook called from a method: Luau hands the script the hook's own
/// message, without the traceback mlua adds on the way through Rust.
pub(crate) fn untraced(error: mlua::Error) -> mlua::Error {
    match error {
        mlua::Error::RuntimeError(message) => mlua::Error::RuntimeError(
            message
                .split("\nstack traceback:")
                .next()
                .unwrap_or_default()
                .to_owned(),
        ),
        other => other,
    }
}
