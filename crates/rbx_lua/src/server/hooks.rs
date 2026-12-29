//! The members a running server adds: `RunService`'s frame signals and
//! run-mode flags, `BasePart`'s touch signals, network ownership and
//! impulses, `PhysicsService`'s collision groups (also on every
//! `WorldRoot`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use mlua::{Function, IntoLua, Lua, MultiValue, ObjectLike, Result, Value};
use rbx_dom::Ref;

use super::{fire_fresh, Physics};
use crate::ctx::Ctx;
use crate::engine::events::{self, instance_key};
use crate::engine::signal;
use crate::engine::signal::{deferred_signals, LuaSignal, Owner, SignalKey};
use crate::engine::{collection, json};
use crate::hooks::Hooks;
use crate::instance::LuaInstance;
use crate::plugin::api::Arg;
use crate::plugin::arg;
use crate::unreleased::Caller;

/// The frame signals a server has. `PreRender`/`RenderStepped` exist on
/// the server too but never fire there (Roblox fires them on clients only).
/// `RunService:BindToSimulationParallel`/`BindToAnimationParallel`: only a
/// script under an Actor may bind (a live server's error otherwise,
/// NewApis `bind_sim`); the function then runs every `frequency`'s worth of
/// frames before simulation or animation, in the parallel phase (see
/// `engine::parallel`).
const BIND_PARALLEL: &str = r#"
local name, signal, parallel = ...
local EVERY = { Hz60 = 1, Hz30 = 2, Hz15 = 4, Hz10 = 6, Hz5 = 12, Hz1 = 60 }
return function(self, callback, frequency)
	if not parallel.underActor() then
		error("RunService:" .. name .. ": The calling script must be rooted under an Actor.", 2)
	end
	local every = EVERY[if frequency then frequency.Name else "Hz30"] or 2
	local frame = 0
	callback = parallel.inParallel(callback)
	return self[signal]:Connect(function(dt)
		frame += 1
		if frame % every == 0 then
			callback(dt * every)
		end
	end)
end
"#;

const RUN_SERVICE_SIGNALS: &[&str] = &[
    "Misprediction",
    "Rollback",
    "PreRender",
    "RenderStepped",
    "PreAnimation",
    "PreSimulation",
    "Stepped",
    "PostSimulation",
    "Heartbeat",
];

/// The collision group calls `WorldRoot` shares with `PhysicsService`.
pub(super) const WORLD_ROOT_GROUPS: &[&str] = &[
    "RegisterCollisionGroup",
    "UnregisterCollisionGroup",
    "RenameCollisionGroup",
    "CollisionGroupSetCollidable",
    "CollisionGroupsAreCollidable",
    "GetRegisteredCollisionGroups",
    "IsCollisionGroupRegistered",
    "GetMaxCollisionGroups",
];

/// Roblox's cap on collision groups, `PhysicsService:GetMaxCollisionGroups`.
const MAX_GROUPS: usize = 32;
const DEFAULT_GROUP: &str = "Default";

/// `PhysicsService`'s registered groups and the pairs that don't collide.
/// `Default` is always there and can't be removed.
#[derive(Debug, Clone, PartialEq)]
pub struct CollisionGroups {
    names: Vec<String>,
    /// The pairs that don't collide, sorted: a query asks for every part
    /// near it, so finding one must not build the two names.
    apart: Vec<(String, String)>,
}

/// What Roblox says to a script that removes or renames `Default`.
const DEFAULT_LOCKED: &str = "Can not use/change the Default collision group.";

impl Default for CollisionGroups {
    fn default() -> Self {
        CollisionGroups {
            names: vec![DEFAULT_GROUP.to_owned()],
            apart: Vec::new(),
        }
    }
}

impl CollisionGroups {
    fn pair(a: &str, b: &str) -> (String, String) {
        if a <= b {
            (a.to_owned(), b.to_owned())
        } else {
            (b.to_owned(), a.to_owned())
        }
    }

    pub fn is_registered(&self, name: &str) -> bool {
        self.names.iter().any(|n| n == name)
    }

    /// Whether parts in `a` and `b` collide. An unregistered name counts as
    /// `Default`, which is what a part in a removed group falls back to.
    pub fn collides(&self, a: &str, b: &str) -> bool {
        let known = |n| {
            if self.is_registered(n) {
                n
            } else {
                DEFAULT_GROUP
            }
        };
        self.apart.is_empty() || self.find(known(a), known(b)).is_err()
    }

    /// Where the pair is in `apart`, or would be.
    fn find(&self, a: &str, b: &str) -> std::result::Result<usize, usize> {
        let pair = (a.min(b), a.max(b));
        self.apart
            .binary_search_by(|(a, b)| (a.as_str(), b.as_str()).cmp(&pair))
    }

    /// The index of a group, for the physics engine's bit masks.
    pub fn index(&self, name: &str) -> usize {
        self.names.iter().position(|n| n == name).unwrap_or(0)
    }

    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// The pairs that don't collide.
    pub fn apart(&self) -> &[(String, String)] {
        &self.apart
    }

    /// Groups as another peer has them ([`Self::names`], [`Self::apart`]);
    /// `None` for what no server could have registered.
    pub fn from_parts(names: Vec<String>, apart: Vec<(String, String)>) -> Option<Self> {
        let known = |name: &String| names.contains(name);
        let sound = names.first().is_some_and(|n| n == DEFAULT_GROUP)
            && names.len() <= MAX_GROUPS
            && apart.iter().all(|(a, b)| known(a) && known(b));
        let mut apart: Vec<_> = apart.iter().map(|(a, b)| Self::pair(a, b)).collect();
        apart.sort_unstable();
        apart.dedup();
        sound.then_some(CollisionGroups { names, apart })
    }

    fn register(&mut self, name: &str) -> std::result::Result<(), String> {
        if name.is_empty() {
            return Err("Collision group requires a valid name.".to_owned());
        }
        if name == DEFAULT_GROUP {
            return Err(DEFAULT_LOCKED.to_owned());
        }
        if self.is_registered(name) {
            return Ok(());
        }
        if self.names.len() >= MAX_GROUPS {
            return Err(format!(
                "Could not create collision group, one with that name already exists or the limit of {MAX_GROUPS} groups was reached."
            ));
        }
        self.names.push(name.to_owned());
        Ok(())
    }

    fn unregister(&mut self, name: &str) -> std::result::Result<(), String> {
        if name == DEFAULT_GROUP {
            return Err(DEFAULT_LOCKED.to_owned());
        }
        self.names.retain(|n| n != name);
        self.apart.retain(|(a, b)| a != name && b != name);
        Ok(())
    }

    /// The bits of the groups `name` collides with, by index, as Roblox's
    /// `GetRegisteredCollisionGroups` gives them: slots no group holds
    /// are set.
    pub fn mask(&self, name: &str) -> i32 {
        let mut bits = u32::MAX;
        for (index, other) in self.names.iter().enumerate().take(32) {
            if !self.collides(name, other) {
                bits &= !(1 << index);
            }
        }
        bits as i32
    }

    /// Renames a group, its pairs with it; parts keep the old name, which
    /// no longer names a group (so they collide as `Default`). Renaming a
    /// group that isn't there does nothing, as on Roblox.
    fn rename(&mut self, from: &str, to: &str) -> std::result::Result<(), String> {
        if from == DEFAULT_GROUP || to == DEFAULT_GROUP {
            return Err(DEFAULT_LOCKED.to_owned());
        }
        if !self.is_registered(from) {
            return Ok(());
        }
        if self.is_registered(to) {
            return Err(format!("Collision group already exists: {to}"));
        }
        for name in &mut self.names {
            if name == from {
                *name = to.to_owned();
            }
        }
        self.apart = self
            .apart
            .drain(..)
            .map(|(a, b)| {
                let swap = |n: String| if n == from { to.to_owned() } else { n };
                Self::pair(&swap(a), &swap(b))
            })
            .collect();
        self.apart.sort_unstable();
        Ok(())
    }

    fn set_collidable(&mut self, a: &str, b: &str, on: bool) -> std::result::Result<(), String> {
        for name in [a, b] {
            if !self.is_registered(name) {
                return Err(format!("Collision group does not exist: {name}"));
            }
        }
        match self.find(a, b) {
            Ok(at) if on => {
                self.apart.remove(at);
            }
            Err(at) if !on => self.apart.insert(at, Self::pair(a, b)),
            _ => {}
        }
        Ok(())
    }
}

pub(super) struct ServerHooks {
    pub(super) physics: Rc<dyn Physics>,
    pub(super) groups: Rc<RefCell<CollisionGroups>>,
    pub(super) fired: Rc<Cell<usize>>,
    /// The change log's length when the write or engine call in progress
    /// started, so a reparenting it made fires at once.
    pub(super) mark: Cell<usize>,
    /// A client's VM: render steps and input work, remotes go to the
    /// server.
    pub(super) client: Rc<Cell<bool>>,
    pub(super) remotes: super::remote::Shared,
    pub(super) chat: super::chat::Chat,
    /// `game:IsLoaded()`: a client's is false until the place arrived.
    pub(super) loaded: Rc<Cell<bool>>,
    pub(super) services: Rc<super::services::Runtime>,
    pub(super) styles: super::styles::Shared,
}

impl ServerHooks {
    /// What this VM's editables can reach.
    fn editables(&self, ctx: &Ctx) -> Rc<crate::editable::Env> {
        let config = self.services.config.borrow();
        Rc::new(crate::editable::Env {
            ctx: ctx.clone(),
            physics: Some(self.physics.clone()),
            assets: config.assets.clone(),
            owners: config.asset_owners.clone(),
            universe: config.game_id as u64,
            cache_dir: config.cache_dir.clone(),
            client: self.client.get(),
            edit: false,
        })
    }
}

fn method<A, R>(lua: &Lua, f: impl Fn(&Lua, A) -> Result<R> + 'static) -> Result<Option<Value>>
where
    A: mlua::FromLuaMulti,
    R: mlua::IntoLuaMulti,
{
    Ok(Some(Value::Function(lua.create_function(f)?)))
}

/// Destroys the welds and other joints holding `parts` (`BreakJoints`).
fn break_joints(lua: &Lua, physics: &dyn Physics, parts: &[Ref]) -> Result<()> {
    let ctx = crate::engine::engine(lua).ctx.clone();
    for part in parts {
        let joints = match physics.call(*part, "Part", "GetJoints", Vec::new()) {
            Ok(reply) => match reply.values.into_iter().next() {
                Some(Arg::Instances(list)) => list,
                _ => continue,
            },
            Err(_) => continue,
        };
        for joint in joints {
            let rigid = ctx.dom().get(joint).is_some_and(|i| {
                ctx.database().is_subclass_of(i.class(), "JointInstance")
                    || i.class() == "WeldConstraint"
            });
            if rigid {
                let instance = LuaInstance::new(joint, ctx.clone()).into_lua(lua)?;
                if let Value::UserData(data) = instance {
                    data.call_method::<()>("Destroy", ())?;
                }
            }
        }
    }
    Ok(())
}

/// An instance argument.
fn instance_arg(value: &Value) -> Result<Ref> {
    value
        .as_userdata()
        .and_then(|u| u.borrow::<LuaInstance>().ok())
        .map(|i| i.referent())
        .ok_or_else(|| mlua::Error::runtime("Argument 1 missing or nil"))
}

/// An `Enum.<enum_name>` item argument, as its value; anything else is
/// refused (the ServerAuthority golden's `client_set_bad`: "Unable to cast
/// double to PredictionMode").
fn enum_arg(lua: &Lua, value: &Value, enum_name: &str) -> Result<u32> {
    let refused =
        |what: &str| mlua::Error::runtime(format!("Unable to cast {what} to {enum_name}"));
    match arg::from_lua(value) {
        Arg::Enum { enum_name: e, item } if e == enum_name => crate::engine::engine(lua)
            .ctx
            .database()
            .enum_value(enum_name, &item)
            .ok_or_else(|| refused("EnumItem")),
        Arg::Enum { .. } => Err(refused("EnumItem")),
        _ => Err(refused(match value {
            Value::Integer(_) | Value::Number(_) => "double",
            Value::Boolean(_) => "bool",
            other => other.type_name(),
        })),
    }
}

fn flag(lua: &Lua, on: bool) -> Result<Option<Value>> {
    method(lua, move |_, _: MultiValue| Ok(on))
}

fn vector(value: &Value) -> Result<[f64; 3]> {
    match value {
        Value::Vector(v) => Ok([v.x().into(), v.y().into(), v.z().into()]),
        other => Err(mlua::Error::runtime(format!(
            "Unable to cast {} to Vector3",
            other.type_name()
        ))),
    }
}

impl ServerHooks {
    /// What the simulation itself answers: its signals, its methods (whose
    /// reply's signals fire before the method returns) and its live
    /// properties.
    fn engine_member(
        &self,
        lua: &Lua,
        ctx: &Ctx,
        referent: Ref,
        class: &str,
        key: &str,
    ) -> Result<Option<Value>> {
        if self.physics.engine_signal(class, key) {
            let signal = LuaSignal(instance_key(referent, key));
            return lua
                .create_userdata(signal)
                .map(|u| Some(Value::UserData(u)));
        }
        if self.physics.signal_method(class, key) {
            let key = key.to_owned();
            return method(lua, move |lua, args: MultiValue| {
                let name = match args.get(1) {
                    Some(Value::String(s)) => s.to_str()?.to_string(),
                    _ => return Err(mlua::Error::runtime("Argument 1 missing or nil")),
                };
                let signal = LuaSignal(instance_key(referent, format!("{key}:{name}")));
                lua.create_userdata(signal)
            });
        }
        if self.physics.engine_method(class, key) {
            let physics = self.physics.clone();
            let ctx = ctx.clone();
            let class = class.to_owned();
            let key = key.to_owned();
            let fired = self.fired.clone();
            return method(lua, move |lua, args: MultiValue| {
                let args: Vec<Arg> = args.iter().skip(1).map(arg::from_lua).collect();
                let mut method = key.clone();
                loop {
                    let before = ctx.dom().changes().len();
                    let reply = physics
                        .call(referent, &class, &method, args.clone())
                        .map_err(mlua::Error::runtime)?;
                    // What the call reparented fires first, deferred or
                    // not (a tool's `ChildAdded` before its `Equipped`).
                    let reparented = ctx.dom().changes().get(before..).is_some_and(|fresh| {
                        fresh
                            .iter()
                            .any(|c| matches!(c, rbx_dom::Change::Parent { .. }))
                    });
                    if reparented {
                        super::fire_fresh(lua, &fired)?;
                    } else {
                        crate::hooks::wrote(lua)?;
                    }
                    for (owner, name, args) in &reply.fire {
                        signal::fire(lua, &instance_key(*owner, name.as_str()), args)?;
                    }
                    match reply.and_then {
                        Some(next) => method = next,
                        None => return arg::to_lua_multi(lua, &ctx, &reply.values),
                    }
                }
            });
        }
        match self.physics.engine_property(referent, class, key) {
            Some(value) => arg::to_lua(lua, ctx, &value).map(Some),
            None => Ok(None),
        }
    }

    fn run_service(&self, lua: &Lua, key: &str) -> Result<Option<Value>> {
        if RUN_SERVICE_SIGNALS.contains(&key) {
            let signal = LuaSignal(SignalKey::new(Owner::Service("RunService"), key));
            return lua
                .create_userdata(signal)
                .map(|u| Some(Value::UserData(u)));
        }
        let client = self.client.get();
        match key {
            // Studio's Run and Play: running, in Studio, a server's VM or
            // a client's.
            "IsStudio" | "IsRunning" | "IsRunMode" => flag(lua, true),
            // Locked to Roblox's own tests (the ServerAuthority golden).
            "FrameNumber" => Err(mlua::Error::runtime(
                "The current thread cannot read 'FrameNumber' (lacking capability InternalTest)",
            )),
            // The live client corrects a misprediction without running the
            // bound functions again (the ServerAuthority golden's `push.*`).
            "IsResimulating" => flag(lua, false),
            "BindToSimulation" => method(lua, |lua, args: MultiValue| {
                let mut args = args.into_iter().skip(1);
                let Some(Value::Function(callback)) = args.next() else {
                    return Err(mlua::Error::runtime("Argument 1 missing or nil"));
                };
                let frequency = match args.next() {
                    None | Some(Value::Nil) => None,
                    Some(value) => Some(enum_arg(lua, &value, "StepFrequency")?),
                };
                let priority = match args.next() {
                    None | Some(Value::Nil) => 2000,
                    Some(Value::Integer(n)) => n,
                    Some(Value::Number(n)) => n as i64,
                    Some(other) => {
                        return Err(mlua::Error::runtime(format!(
                            "Unable to cast {} to int",
                            other.type_name()
                        )))
                    }
                };
                crate::engine::simulation::bind(lua, callback, frequency, priority)
            }),
            "GetPredictionStatus" => {
                let physics = self.physics.clone();
                method(lua, move |lua, (_, instance): (Value, Value)| {
                    let instance = instance_arg(&instance)?;
                    let status = physics.prediction_status(instance);
                    let ctx = crate::engine::engine(lua).ctx.clone();
                    let item = ctx
                        .database()
                        .enum_name("PredictionStatus", status)
                        .unwrap_or("None")
                        .to_owned();
                    arg::to_lua(
                        lua,
                        &ctx,
                        &Arg::Enum {
                            enum_name: "PredictionStatus".into(),
                            item,
                        },
                    )
                })
            }
            "SetPredictionMode" => {
                let physics = self.physics.clone();
                method(
                    lua,
                    move |lua, (_, instance, mode): (Value, Value, Value)| {
                        let instance = instance_arg(&instance)?;
                        let mode = enum_arg(lua, &mode, "PredictionMode")?;
                        physics
                            .set_prediction_mode(instance, mode)
                            .map_err(mlua::Error::runtime)
                    },
                )
            }
            "IsServer" => flag(lua, !client),
            "IsClient" => flag(lua, client),
            "IsEdit" => flag(lua, false),
            "BindToRenderStep" | "UnbindFromRenderStep" if client => {
                super::input::member(lua, None, "RunService", key, Default::default())
            }
            "BindToRenderStep" | "UnbindFromRenderStep" => method(lua, |_, _: MultiValue| {
                Err::<(), _>(mlua::Error::runtime(
                    "BindToRenderStep can only be called from a client",
                ))
            }),
            "BindToSimulationParallel" | "BindToAnimationParallel" => {
                let signal = if key == "BindToSimulationParallel" {
                    "PreSimulation"
                } else {
                    "PreAnimation"
                };
                lua.load(BIND_PARALLEL)
                    .set_name("=RunService")
                    .call::<Function>((key, signal, crate::engine::parallel::module(lua)?))
                    .map(|f| Some(Value::Function(f)))
            }
            _ => Ok(None),
        }
    }

    fn base_part(&self, lua: &Lua, referent: Ref, key: &str) -> Result<Option<Value>> {
        match key {
            "Touched" | "TouchEnded" => {
                let signal = LuaSignal(instance_key(referent, key));
                lua.create_userdata(signal)
                    .map(|u| Some(Value::UserData(u)))
            }
            "SetNetworkOwner" | "SetNetworkOwnershipAuto" => {
                let physics = self.physics.clone();
                let auto = key == "SetNetworkOwnershipAuto";
                let client = self.client.get();
                method(lua, move |_, args: MultiValue| {
                    if client {
                        return Err(mlua::Error::runtime(
                            "Network Ownership API can only be called from the Server.",
                        ));
                    }
                    let owner = match args.get(1) {
                        Some(Value::UserData(data)) => match data.borrow::<LuaInstance>() {
                            Ok(player) => Some(player.referent()),
                            Err(_) => {
                                return Err(mlua::Error::runtime("Unable to cast value to Object"))
                            }
                        },
                        _ => None,
                    };
                    physics
                        .set_network_owner(referent, owner, auto)
                        .map_err(mlua::Error::runtime)
                })
            }
            "GetNetworkOwner" => {
                let physics = self.physics.clone();
                method(lua, move |lua, _: MultiValue| {
                    let owner = physics
                        .network_owner(referent)
                        .map_err(mlua::Error::runtime)?;
                    let ctx = crate::engine::engine(lua).ctx.clone();
                    match owner {
                        Some(player) => LuaInstance::new(player, ctx).into_lua(lua),
                        None => Ok(Value::Nil),
                    }
                })
            }
            "GetNetworkOwnershipAuto" => {
                let physics = self.physics.clone();
                method(lua, move |_, _: MultiValue| {
                    physics
                        .network_ownership_auto(referent)
                        .map_err(mlua::Error::runtime)
                })
            }
            "CanSetNetworkOwnership" => {
                let physics = self.physics.clone();
                method(lua, move |lua, _: MultiValue| {
                    Ok(match physics.network_ownership_auto(referent) {
                        Ok(_) => (true, Value::Nil),
                        Err(why) => (false, Value::String(lua.create_string(why)?)),
                    })
                })
            }
            "GetMass" | "Mass" | "AssemblyMass" => {
                let physics = self.physics.clone();
                let assembly = key == "AssemblyMass";
                let mass = move || {
                    if assembly {
                        physics.assembly_mass(referent)
                    } else {
                        physics.mass(referent)
                    }
                    .unwrap_or(0.0)
                };
                if key == "GetMass" {
                    method(lua, move |_, _: MultiValue| Ok(mass()))
                } else {
                    Ok(Some(Value::Number(mass())))
                }
            }
            "ApplyImpulse" | "ApplyAngularImpulse" => {
                let physics = self.physics.clone();
                let angular = key == "ApplyAngularImpulse";
                method(lua, move |_, (_this, impulse): (Value, Value)| {
                    physics.apply_impulse(referent, vector(&impulse)?, angular);
                    Ok(())
                })
            }
            "BreakJoints" => {
                let physics = self.physics.clone();
                method(lua, move |lua, _: MultiValue| {
                    break_joints(lua, &*physics, &[referent])
                })
            }
            // Surface joints are gone from Roblox: nothing to make.
            "MakeJoints" => method(lua, |_, _: MultiValue| Ok(())),
            "CanCollideWith" => {
                let groups = self.groups.clone();
                method(
                    lua,
                    move |_, (this, other): (mlua::AnyUserData, mlua::AnyUserData)| {
                        let group = |p: &mlua::AnyUserData| p.get::<String>("CollisionGroup");
                        Ok(this != other
                            && this.get::<bool>("CanCollide")?
                            && other.get::<bool>("CanCollide")?
                            && groups.borrow().collides(&group(&this)?, &group(&other)?))
                    },
                )
            }
            _ => Ok(None),
        }
    }

    /// A member the simulation answers in Edit too (see `server::edit`).
    pub(super) fn simulated(
        &self,
        lua: &Lua,
        ctx: &Ctx,
        referent: Ref,
        class: &str,
        key: &str,
    ) -> Result<Option<Value>> {
        if let Some(value) = self.engine_member(lua, ctx, referent, class, key)? {
            return Ok(Some(value));
        }
        if class == "Workspace" {
            let physics = self.physics.clone();
            return method(lua, move |_, _: MultiValue| Ok(physics.awake_parts()));
        }
        match self.model(lua, ctx, referent, key)? {
            Some(value) if ctx.database().is_subclass_of(class, "Model") => Ok(Some(value)),
            _ => self.base_part(lua, referent, key),
        }
    }

    /// `Model:BreakJoints()` (deprecated): every part in it lets go.
    fn model(&self, lua: &Lua, ctx: &Ctx, referent: Ref, key: &str) -> Result<Option<Value>> {
        if key != "BreakJoints" {
            return Ok(None);
        }
        let physics = self.physics.clone();
        let ctx = ctx.clone();
        method(lua, move |lua, _: MultiValue| {
            let parts: Vec<Ref> = {
                let dom = ctx.dom();
                let db = ctx.database();
                let mut parts = Vec::new();
                let mut stack = vec![referent];
                while let Some(at) = stack.pop() {
                    let Some(i) = dom.get(at) else { continue };
                    stack.extend(i.children().iter().copied());
                    if db.is_subclass_of(i.class(), "BasePart") {
                        parts.push(at);
                    }
                }
                parts
            };
            break_joints(lua, &*physics, &parts)
        })
    }

    pub(super) fn physics_service(&self, lua: &Lua, key: &str) -> Result<Option<Value>> {
        let groups = self.groups.clone();
        let fail = |e: String| mlua::Error::runtime(e);
        match key {
            "RegisterCollisionGroup" => method(lua, move |_, (_s, name): (Value, String)| {
                groups.borrow_mut().register(&name).map_err(fail)
            }),
            "UnregisterCollisionGroup" => method(lua, move |_, (_s, name): (Value, String)| {
                groups.borrow_mut().unregister(&name).map_err(fail)
            }),
            "RenameCollisionGroup" => {
                method(lua, move |_, (_s, from, to): (Value, String, String)| {
                    groups.borrow_mut().rename(&from, &to).map_err(fail)
                })
            }
            "CollisionGroupSetCollidable" => method(
                lua,
                move |_, (_s, a, b, on): (Value, String, String, bool)| {
                    groups.borrow_mut().set_collidable(&a, &b, on).map_err(fail)
                },
            ),
            "CollisionGroupsAreCollidable" => {
                // An unknown group collides with everything (Studio: true).
                method(lua, move |_, (_s, a, b): (Value, String, String)| {
                    Ok(groups.borrow().collides(&a, &b))
                })
            }
            "IsCollisionGroupRegistered" => method(lua, move |_, (_s, name): (Value, String)| {
                Ok(groups.borrow().is_registered(&name))
            }),
            "GetMaxCollisionGroups" => method(lua, |_, _: MultiValue| Ok(MAX_GROUPS)),
            "GetRegisteredCollisionGroups" => method(lua, move |lua, _: MultiValue| {
                let groups = groups.borrow();
                let list = lua.create_table()?;
                for name in groups.names() {
                    let entry = lua.create_table()?;
                    entry.set("name", name.as_str())?;
                    entry.set("mask", groups.mask(name))?;
                    list.push(entry)?;
                }
                Ok(list)
            }),
            // The deprecated id-based calls: a group's id is its place in
            // the registered list, Default being 0.
            "CreateCollisionGroup" => method(lua, move |_, (_s, name): (Value, String)| {
                let mut groups = groups.borrow_mut();
                groups.register(&name).map_err(fail)?;
                Ok(groups.names().iter().position(|n| *n == name).unwrap_or(0))
            }),
            "RemoveCollisionGroup" => method(lua, move |_, (_s, name): (Value, String)| {
                groups.borrow_mut().unregister(&name).map_err(fail)
            }),
            "GetCollisionGroupId" => method(lua, move |_, (_s, name): (Value, String)| {
                groups
                    .borrow()
                    .names()
                    .iter()
                    .position(|n| *n == name)
                    .ok_or_else(|| fail(format!("Collision group does not exist: {name}")))
            }),
            "GetCollisionGroupName" => method(lua, move |_, (_s, id): (Value, usize)| {
                groups
                    .borrow()
                    .names()
                    .get(id)
                    .cloned()
                    .ok_or_else(|| fail(format!("Collision group {id} does not exist")))
            }),
            "GetCollisionGroups" => method(lua, move |lua, _: MultiValue| {
                let list = lua.create_table()?;
                let groups = groups.borrow();
                for (id, name) in groups.names().iter().enumerate() {
                    let entry = lua.create_table()?;
                    entry.set("name", name.as_str())?;
                    entry.set("id", id)?;
                    entry.set("mask", groups.mask(name))?;
                    list.push(entry)?;
                }
                Ok(list)
            }),
            "SetPartCollisionGroup" => method(
                lua,
                |_, (_s, part, name): (Value, mlua::AnyUserData, String)| {
                    part.set("CollisionGroup", name)
                },
            ),
            "CollisionGroupContainsPart" => method(
                lua,
                |_, (_s, name, part): (Value, String, mlua::AnyUserData)| {
                    Ok(part.get::<String>("CollisionGroup")? == name)
                },
            ),
            _ => Ok(None),
        }
    }
}

/// Game scripts can neither read nor write a property the API dump tags
/// `NotScriptable` (`Workspace.SignalBehavior`): Roblox answers as if the
/// member did not exist, which the SignalBehavior golden shows.
/// Whose code the running thread is in, by its innermost Luau frame.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Running {
    /// A script of the place (its environment holds `script`).
    Game,
    /// A Command Bar line, which Studio runs as the local user's
    /// plugin-level code.
    CommandBar,
    /// The engine's own Luau.
    Engine,
}

/// Whose code asked for what the running callback is doing. `direct`
/// asks who called it *as Luau*: native engine code in between (a binding
/// a script called, writing a property on its way) counts as the engine.
pub(crate) fn running(lua: &Lua, direct: bool) -> Running {
    for level in 1.. {
        let Some((what, source, game)) = lua.inspect_stack(level, |debug| {
            let source = debug.source();
            let game = debug
                .function()
                .environment()
                .is_some_and(|env| matches!(env.raw_get("script"), Ok(Value::UserData(_))));
            (
                source.what,
                source.source.map(|s| s.into_owned()).unwrap_or_default(),
                game,
            )
        }) else {
            break;
        };
        if source.starts_with("=__mlua") || source.starts_with("__mlua") {
            continue;
        }
        if what == "C" {
            if direct {
                break;
            }
            continue;
        }
        return match (game, source.as_str()) {
            (true, _) => Running::Game,
            (false, "=CommandBar") => Running::CommandBar,
            _ => Running::Engine,
        };
    }
    Running::Engine
}

/// Refuses a game script a property the API dump keeps for plugins, Open
/// Cloud, the local user or Roblox's tests (`MeshPart.CollisionFidelity`,
/// `Script.Source`, `HttpService.HttpEnabled`), in Roblox's words. A
/// Command Bar line keeps all but the test-only ones; the engine's own
/// Luau keeps everything. A write to a property the dump tags `ReadOnly`
/// (`Players.MaxPlayers`) is refused for both.
fn game_capability(lua: &Lua, ctx: &Ctx, class: &str, key: &str, write: bool) -> Result<()> {
    let Some((name, lacks, read_only)) = ctx.database().resolve_property(class, key).map(|p| {
        let lacks = if write {
            &p.game_write_lacks
        } else {
            &p.game_read_lacks
        };
        let read_only = write && p.tags.iter().any(|t| t == "ReadOnly");
        (p.name.clone(), lacks.clone(), read_only)
    }) else {
        return Ok(());
    };
    if lacks.is_none() && !read_only {
        return Ok(());
    }
    let running = running(lua, true);
    if running == Running::Engine {
        return Ok(());
    }
    if let Some(lacks) = lacks {
        let internal = matches!(lacks.as_str(), "InternalTest" | "RobloxScript");
        if running == Running::Game || internal {
            let verb = if write { "write" } else { "read" };
            return Err(mlua::Error::runtime(crate::unreleased::lacking(
                verb, &name, &lacks,
            )));
        }
    }
    if read_only {
        return Err(mlua::Error::runtime(format!(
            "Unable to assign property {name}. Property is read only"
        )));
    }
    Ok(())
}

fn not_scriptable(ctx: &Ctx, referent: Ref, class: &str, key: &str) -> Result<()> {
    let hidden = ctx
        .database()
        .resolve_property(class, key)
        .is_some_and(|p| p.tags.iter().any(|t| t == "NotScriptable"));
    if !hidden {
        return Ok(());
    }
    // Named by its full name, as for any member it lacks (the
    // ServerAuthority golden's `client_read_mode`).
    let name = crate::instance::tree::full_name(&ctx.dom(), referent).unwrap_or_default();
    Err(mlua::Error::runtime(format!(
        "{key} is not a valid member of {class} \"{name}\""
    )))
}

/// `WaitForChild(name, timeout?)`: the child when it is there, else the
/// thread waits for a `ChildAdded` of that name and resumes at the next
/// resumption point, after the rest of the replicated batch has landed
/// (a folder's children with it); or after `timeout` seconds with
/// `nil`. With no timeout, Roblox's "Infinite yield possible" warning
/// after 5 seconds, and the wait goes on.
const WAIT_FOR_CHILD: &str = r#"
return function(self, name, timeout)
	local found = self:FindFirstChild(name)
	if found then
		return found
	end
	if timeout and timeout <= 0 then
		error("illegal argument #2 (timeOut must be greater than 0)", 0)
	end
	local thread = coroutine.running()
	local done = false
	local conn
	conn = self.ChildAdded:Connect(function(child)
		if not done and child.Name == name then
			done = true
			conn:Disconnect()
			task.defer(thread, child)
		end
	end)
	if timeout then
		task.delay(timeout, function()
			if not done then
				done = true
				conn:Disconnect()
				task.spawn(thread, nil)
			end
		end)
	else
		task.delay(5, function()
			if not done then
				warn(string.format("Infinite yield possible on '%s:WaitForChild(\"%s\")'", self:GetFullName(), name))
			end
		end)
	end
	return coroutine.yield()
end
"#;

pub(crate) fn wait_for_child(lua: &Lua) -> Result<Function> {
    const KEY: &str = "rbxn.server.wait_for_child";
    if let Some(f) = lua.named_registry_value::<Option<Function>>(KEY)? {
        return Ok(f);
    }
    let f: Function = lua.load(WAIT_FOR_CHILD).set_name("=WaitForChild").eval()?;
    lua.set_named_registry_value(KEY, f.clone())?;
    Ok(f)
}

impl Hooks for ServerHooks {
    fn runs_game(&self) -> bool {
        true
    }

    fn simulates_touches(&self) -> bool {
        true
    }

    fn require_asset(&self, id: f64) -> std::result::Result<Option<Ref>, String> {
        let reply =
            self.physics
                .call(Ref::new(0), "require", "LoadModule", vec![Arg::Number(id)])?;
        match reply.values.first() {
            Some(Arg::Instance(module)) => Ok(Some(*module)),
            // Still on its way down.
            Some(Arg::Nil) => Ok(None),
            _ => Err(format!("Unable to load module asset {id}")),
        }
    }

    fn index(
        &self,
        lua: &Lua,
        ctx: &Ctx,
        referent: Ref,
        class: &str,
        key: &str,
    ) -> Result<Option<Value>> {
        // Studio's own calls, which a game script lacks the capability
        // for (Studio 0.751, server and client alike).
        let plugin_only = match (class, key) {
            ("RunService", "IsEdit") => Some("PluginOrOpenCloud"),
            ("RunService", "Run")
            | ("Selection", "Get")
            | ("ChangeHistoryService", "TryBeginRecording") => Some("Plugin"),
            _ => None,
        };
        if let Some(capability) = plugin_only.filter(|_| running(lua, true) == Running::Game) {
            let message = crate::unreleased::lacking("call", key, capability);
            return method(lua, move |_, _: MultiValue| -> Result<()> {
                Err(mlua::Error::runtime(message.clone()))
            });
        }
        if class == "ReflectionService" {
            if let Some(value) = super::reflection::member(lua, ctx, key)? {
                return Ok(Some(value));
            }
        }
        if let Some(value) = super::remote::member(
            lua,
            ctx,
            &self.remotes,
            self.client.get(),
            referent,
            class,
            key,
        )? {
            return Ok(Some(value));
        }
        if let Some(value) = events::index(lua, ctx, referent, class, key)? {
            return Ok(Some(value));
        }
        if let Some(value) = crate::studio::diagnostics(lua, ctx, referent, class, key)? {
            return Ok(Some(value));
        }
        // Its calls refuse a game script for want of the Plugin capability.
        if class == "ScriptProfilerService" {
            if let Some(value) = crate::studio::member(lua, ctx, referent, class, key)? {
                return Ok(Some(value));
            }
        }
        if key == "WaitForChild" {
            return wait_for_child(lua).map(|f| Some(Value::Function(f)));
        }
        not_scriptable(ctx, referent, class, key)?;
        if let Some(error) = crate::unreleased::game_property(class, key, false) {
            return Err(error);
        }
        game_capability(lua, ctx, class, key, false)?;
        if let Some(value) = crate::serialize::member(lua, ctx, class, key, Caller::Game)? {
            return Ok(Some(value));
        }
        if let Some(value) = crate::unreleased::member(lua, referent, class, key, Caller::Game)? {
            return Ok(Some(value));
        }
        // Nothing registers `GetCore`'s values on a server, and the call
        // waits forever there (rbx_sim's CoreGuiApi `server_get_core`).
        if class == "StarterGui" && key == "GetCore" && !self.client.get() {
            let start = lua.create_function(|lua, _: MultiValue| {
                Ok(crate::engine::scheduler::new_await(lua))
            })?;
            return crate::engine::scheduler::yielding(lua, start)
                .map(|f| Some(Value::Function(f)));
        }
        if let Some(value) = self.engine_member(lua, ctx, referent, class, key)? {
            return Ok(Some(value));
        }
        if class == "Workspace" {
            if let Some(value) = super::query::member(lua, ctx, &self.physics, key)? {
                return Ok(Some(value));
            }
        }
        // A WorldModel's queries see its own parts, which the physics index
        // never holds (one in a ViewportFrame isn't even under Workspace):
        // the same walk over them Edit's queries do.
        if class == "WorldModel" {
            if let Some(value) = crate::plugin::world::raycast::member(lua, ctx, referent, key)? {
                return Ok(Some(value));
            }
        }
        if let Some(value) = super::styles::member(lua, ctx, &self.styles, referent, class, key)? {
            return Ok(Some(value));
        }
        if let Some(value) = super::csg::member(lua, ctx, &self.physics, class, key)? {
            return Ok(Some(value));
        }
        if let Some(value) = super::services::world(lua, &self.services, ctx, referent, class, key)?
        {
            return Ok(Some(value));
        }
        if let Some(value) = super::curves::member(lua, ctx, referent, class, key)? {
            return Ok(Some(value));
        }
        if let Some(value) = super::services::member(lua, &self.services, referent, class, key)? {
            return Ok(Some(value));
        }
        let db = ctx.database();
        match class {
            "RunService" => self.run_service(lua, key),
            "SharedTableRegistry" => {
                let name = match key {
                    "GetSharedTable" => "getShared",
                    "SetSharedTable" => "setShared",
                    _ => return Ok(None),
                };
                crate::engine::parallel::module(lua)?
                    .get::<Function>(name)
                    .map(|f| Some(Value::Function(f)))
            }
            "PhysicsService" => self.physics_service(lua, key),
            "Workspace" if key == "GetNumAwakeParts" => {
                let physics = self.physics.clone();
                method(lua, move |_, _: MultiValue| Ok(physics.awake_parts()))
            }
            _ if WORLD_ROOT_GROUPS.contains(&key) && db.is_subclass_of(class, "WorldRoot") => {
                self.physics_service(lua, key)
            }
            "HttpService" => json::member(lua, key),
            "AssetService" => {
                let background = super::services::Background::of(&self.services);
                crate::editable::member(lua, &self.editables(ctx), Some(&background), key)
            }
            "MeshPart" if key == "ApplyMesh" => {
                crate::editable::mesh_part_member(lua, &self.editables(ctx), referent, key)
            }
            "Terrain" => match super::terrain::member(lua, ctx, &self.physics, key)? {
                Some(value) => Ok(Some(value)),
                None => self.base_part(lua, referent, key),
            },
            "CollectionService" => collection::member(lua, key),
            "TweenService" | "Tween" => super::tween::member(lua, referent, class, key),
            "TextChatService" | "TextChannel" | "TextChatCommand" | "ChatWindowConfiguration" => {
                super::chat::member(lua, &self.chat, referent, class, key)
            }
            "UserInputService" | "ContextActionService" | "InputObject" if self.client.get() => {
                let signals = (class == "UserInputService").then_some(referent);
                super::input::member(lua, signals, class, key, self.services.device())
            }
            _ if db.is_subclass_of(class, "BasePart") => self.base_part(lua, referent, key),
            "Model" => self.model(lua, ctx, referent, key),
            _ => Ok(None),
        }
    }

    fn new_index(
        &self,
        lua: &Lua,
        ctx: &Ctx,
        referent: Ref,
        class: &str,
        key: &str,
        value: &Value,
    ) -> Result<bool> {
        crate::property::refuse_read_only(ctx, class, key)?;
        if super::chat::set(lua, &self.chat, referent, class, key, value)? {
            return Ok(true);
        }
        let replaced = match super::services::set(lua, &self.services, referent, class, key, value)?
        {
            super::services::Write::Taken => return Ok(true),
            super::services::Write::Store(replaced) => replaced,
        };
        let value = replaced.as_ref().unwrap_or(value);
        not_scriptable(ctx, referent, class, key)?;
        if let Some(error) = crate::unreleased::game_property(class, key, true) {
            return Err(error);
        }
        game_capability(lua, ctx, class, key, true)?;
        self.mark.set(ctx.dom().changes().len());
        let mut written = false;
        if let Some(stored) = self
            .physics
            .engine_write(referent, class, key, &arg::from_lua(value))
        {
            let stored = arg::to_lua(lua, ctx, &stored)?;
            if crate::property::set(ctx, referent, key, &stored)? {
                crate::hooks::wrote(lua)?;
                written = true;
            }
        }
        if !written {
            written = events::new_index(lua, ctx, referent, class, key, value)?;
        }
        // The plain write, here rather than the caller's, so what it sets
        // off below runs after it.
        if !written && crate::property::set(ctx, referent, key, value)? {
            crate::hooks::wrote(lua)?;
            written = true;
        }
        if written {
            let disabled = matches!(
                (key, value),
                ("Enabled", Value::Boolean(false)) | ("Disabled", Value::Boolean(true))
            );
            if disabled && ctx.database().is_subclass_of(class, "BaseScript") {
                crate::engine::scheduler::stop(lua, &[referent])?;
            }
            super::styles::wrote(&self.styles, ctx, referent, class, key);
            for (owner, name, args) in self.physics.property_written(referent, class, key) {
                signal::fire(lua, &instance_key(owner, name.as_str()), &args)?;
            }
        }
        self.mark.set(usize::MAX);
        Ok(written)
    }

    fn service(&self, _lua: &Lua, _ctx: &Ctx, _name: &str) -> Result<Option<Value>> {
        Ok(None)
    }

    /// Roblox's core and Studio services are out of a game script's reach
    /// (`GetService` gives nil); the Command Bar and the engine keep them.
    fn hidden_service(&self, lua: &Lua, name: &str) -> bool {
        matches!(
            name,
            "CoreGui" | "RobloxReplicatedStorage" | "StudioService"
        ) && running(lua, true) == Running::Game
    }

    /// A game starts with its services in it, `game.RunService` as much as
    /// `game.Workspace`, and Studio puts its own (`game.Selection`) in a
    /// test's DataModels too.
    fn implicit_service(&self, name: &str) -> bool {
        crate::runtime::STUDIO_EDIT_SERVICES.contains(&name)
    }

    fn game_member(&self, lua: &Lua, key: &str) -> Result<Option<Value>> {
        match key {
            "IsLoaded" => flag(lua, self.loaded.get()),
            "Loaded" => lua
                .create_userdata(events::game_signal("Loaded"))
                .map(|u| Some(Value::UserData(u))),
            // Run when the server shuts down (`ServerVm::close`); a client
            // has no shutdown to wait on.
            "BindToClose" => {
                let client = self.client.get();
                method(lua, move |lua, (_this, f): (Value, Function)| {
                    if client {
                        return Err(mlua::Error::runtime(
                            "BindToClose can only be called on the server.",
                        ));
                    }
                    events::registry_table(lua, super::BIND_TO_CLOSE)?.push(f)
                })
            }
            "PlaceId" => Ok(Some(Value::Integer(self.services.place().0))),
            "GameId" => Ok(Some(Value::Integer(self.services.place().1))),
            "JobId" => {
                let job = self.services.job().0;
                Ok(Some(Value::String(lua.create_string(job)?)))
            }
            "PrivateServerId" | "VIPServerId" => {
                let job = self.services.job().1;
                Ok(Some(Value::String(lua.create_string(job)?)))
            }
            "PrivateServerOwnerId" | "VIPServerOwnerId" => Ok(Some(Value::Integer(0))),
            _ => events::game_member(lua, key),
        }
    }

    /// Outside `Deferred` signal behaviour, a write's events run before the
    /// write returns, as on a real server (the SignalBehavior golden:
    /// `Changed` runs ahead of the line after `value.Value = 1`). A
    /// reparenting's always do, deferred or not (the ReparentOrder golden:
    /// `ChildAdded` and the rest run ahead of the line after `x.Parent = b`).
    fn after_write(&self, lua: &Lua) -> Result<()> {
        let reparented = || {
            let ctx = engine_ctx(lua);
            let dom = ctx.dom();
            let all = dom.changes();
            let parent = |c: &rbx_dom::Change| matches!(c, rbx_dom::Change::Parent { .. });
            // `x.Parent = y` itself (written outside these hooks), or a
            // write here that reparented something.
            (all.len() > self.fired.get() && all.last().is_some_and(parent))
                || all
                    .get(self.mark.get()..)
                    .is_some_and(|fresh| fresh.iter().any(parent))
        };
        // A bound function's reparents under Server Authority fire after
        // it returns (the InstanceStitching golden: what it made is
        // already its own when `ChildAdded` runs).
        let binding = crate::engine::simulation::active(lua)
            && crate::engine::simulation::server_authority(lua);
        let hat = self.moved_accessory(lua);
        if !deferred_signals(lua) || (reparented() && !binding) {
            fire_fresh(lua, &self.fired)?;
        }
        // A character has its hat on by the time `hat.Parent = character`
        // returns, after `ChildAdded` ran (Studio 0.751).
        if let Some((accessory, old)) = hat {
            let args = old.map(Arg::Instance).into_iter().collect();
            let _ = self
                .physics
                .call(accessory, "Accoutrement", "Accoutrement#moved", args);
        }
        Ok(())
    }
}

impl ServerHooks {
    /// The accessory the write that just went through moved, and where from.
    fn moved_accessory(&self, lua: &Lua) -> Option<(Ref, Option<Ref>)> {
        let ctx = engine_ctx(lua);
        let dom = ctx.dom();
        let changes = dom.changes();
        if changes.len() <= self.fired.get() {
            return None;
        }
        let Some(rbx_dom::Change::Parent { referent, old, .. }) = changes.last() else {
            return None;
        };
        let class = dom.get(*referent)?.class();
        ctx.database()
            .is_subclass_of(class, "Accoutrement")
            .then_some((*referent, *old))
    }
}

fn engine_ctx(lua: &Lua) -> Ctx {
    crate::engine::engine(lua).ctx.clone()
}

#[cfg(test)]
mod tests {
    use super::CollisionGroups;

    #[test]
    fn collision_groups_say_what_a_set_of_pairs_does() {
        let mut groups = CollisionGroups::default();
        let names = ["B", "A", "Default", "D", "C"];
        for name in names.iter().filter(|n| **n != "Default") {
            groups.register(name).unwrap();
        }
        let mut apart = std::collections::BTreeSet::new();
        let mut dice = 3usize;
        for _ in 0..400 {
            dice = dice.wrapping_mul(1_103_515_245).wrapping_add(12_345) % (1 << 31);
            let (a, b, on) = (
                names[dice / 64 % 5],
                names[dice / 1024 % 5],
                (dice / 16384).is_multiple_of(2),
            );
            groups.set_collidable(a, b, on).unwrap();
            for pair in [(a, b), (b, a)] {
                if on {
                    apart.remove(&pair);
                } else {
                    apart.insert(pair);
                }
            }
            for a in names {
                for b in names {
                    assert_eq!(groups.collides(a, b), !apart.contains(&(a, b)));
                }
                // One nobody registered counts as Default.
                assert_eq!(groups.collides(a, "Gone"), groups.collides("Default", a));
            }
        }
    }
}
