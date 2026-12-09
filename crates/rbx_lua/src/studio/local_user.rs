//! The `LocalUserSecurity` members, which only the Command Bar may use.
//! What each returns or raises was read from real Studio 0.749's Command
//! Bar in edit mode (2026-12-09). The ones that need Roblox's servers
//! (notifications, purchases from other platforms, access tokens, abuse
//! reports) fail with the message Studio gives when it can't serve them.

mod args;
mod flags;
mod players;
mod virtual_user;

#[cfg(test)]
mod tests;

use md5::{Digest, Md5};
use mlua::{Function, Lua, MetaMethod, Result, UserData, UserDataFields, UserDataMethods, Value};
use rbx_dom::{Ref, Variant};

use crate::ctx::Ctx;
use crate::engine::signal::{LuaSignal, Owner, SignalKey};

use super::services::{arg, fail, func, signal, void};
use args::{check, P};

const BASE_URL: &str = "rbxn.base_url";

/// Members of instances of `class`; `None` for anything else.
pub(crate) fn member(
    lua: &Lua,
    ctx: &Ctx,
    referent: Ref,
    class: &str,
    key: &str,
) -> Result<Option<Value>> {
    let is = |base: &str| ctx.database().is_subclass_of(class, base);
    let checked = |params: &'static [P], required: usize| {
        let ctx = ctx.clone();
        void(lua, move |lua, args| {
            check(lua, &ctx, &args, params, required)
        })
    };
    match (class, key) {
        ("ContentProvider", "BaseUrl") => {
            let url: Option<String> = lua.named_registry_value(BASE_URL)?;
            let url = url.unwrap_or_else(|| "https://www.roblox.com/".to_owned());
            Ok(Some(Value::String(lua.create_string(url)?)))
        }
        ("ContentProvider", "SetBaseUrl") => {
            let ctx = ctx.clone();
            void(lua, move |lua, args| {
                check(lua, &ctx, &args, &[P::Str], 1)?;
                let mut url = arg(&args, 0).to_string()?;
                if !url.ends_with('/') {
                    url.push('/');
                }
                lua.set_named_registry_value(BASE_URL, url)
            })
        }
        ("Debris", "SetLegacyMaxItems") => checked(&[P::Bool], 1),
        ("GuiService", "SetUiMessage") => checked(&[P::Enum("UiMessageType"), P::Str], 1),
        ("HttpService", "RequestAccessTokenScopesAsync") => {
            let ctx = ctx.clone();
            func(lua, move |lua, args| {
                check(lua, &ctx, &args, &[P::Array], 1)?;
                let first: Value = arg(&args, 0)
                    .as_table()
                    .map_or(Ok(Value::Nil), |t| t.raw_get(1))?;
                Err(match first {
                    Value::Nil => fail("Failed to obtain access token with requested scopes"),
                    scope => fail(&format!(
                        "Scope '{}' has not been granted",
                        scope.to_string()?
                    )),
                })
            })
        }
        ("MarketplaceService", "PromptThirdPartyPurchase") => {
            let ctx = ctx.clone();
            void(lua, move |lua, args| {
                check(lua, &ctx, &args, &[P::Instance, P::Str], 2)?;
                let player = arg(&args, 0).as_userdata().and_then(|u| {
                    u.borrow::<crate::instance::LuaInstance>()
                        .ok()
                        .map(|i| i.referent())
                });
                let is_player = player
                    .and_then(|p| ctx.dom().get(p).map(|i| i.class() == "Player"))
                    .unwrap_or(false);
                // Studio takes a real player's request and shows nothing in
                // edit mode.
                if is_player {
                    return Ok(());
                }
                Err(fail(
                    "MarketplaceService:PromptThirdPartyPurchase(): player should be of type Player.",
                ))
            })
        }
        ("MarketplaceService", "ThirdPartyPurchaseFinished") => signal(lua, referent, key),
        ("NotificationService", "CancelAllNotification") => checked(&[P::Num("int64")], 1),
        ("NotificationService", "CancelNotification") => {
            checked(&[P::Num("int64"), P::Num("int")], 2)
        }
        ("NotificationService", "ScheduleNotification") => {
            checked(&[P::Num("int64"), P::Num("int"), P::Str, P::Num("int")], 4)
        }
        ("NotificationService", "GetScheduledNotifications") => {
            let ctx = ctx.clone();
            func(lua, move |lua, args| {
                check(lua, &ctx, &args, &[P::Num("int64")], 1)?;
                Err(fail("Notification Service Not Available"))
            })
        }
        (_, "GetHash") if is("Script") => {
            let ctx = ctx.clone();
            func(lua, move |lua, _| {
                let source = match ctx
                    .dom()
                    .get(referent)
                    .and_then(|i| i.properties().get("Source"))
                {
                    Some(Variant::String(text)) => text.clone(),
                    _ => String::new(),
                };
                let hash = Md5::digest(source.as_bytes());
                let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
                Ok(Value::String(lua.create_string(hex)?))
            })
        }
        (_, "FirstPersonTransition") if is("Camera") => signal(lua, referent, key),
        ("Workspace", "ExperimentalSolverIsEnabled") => func(lua, |_, _| Ok(Value::Boolean(true))),
        ("Workspace", "SetPhysicsThrottleEnabled") => checked(&[P::Bool], 1),
        ("PhysicsService", "LocalIkSolve") => {
            let ctx = ctx.clone();
            let solve = local_ik_solve(lua)?;
            void(lua, move |lua, args| {
                let params = [P::Instance, P::CFrame, P::Num("float"), P::Num("float")];
                check(lua, &ctx, &args, &params, 4)?;
                solve.call::<()>((arg(&args, 0), arg(&args, 1), arg(&args, 2), arg(&args, 3)))
            })
        }
        ("Players" | "Player", _) => players::member(lua, ctx, referent, class, key),
        ("VirtualUser", _) => virtual_user::member(lua, ctx, key),
        _ => Ok(None),
    }
}

/// Members of `game` itself.
pub(crate) fn game_member(lua: &Lua, key: &str) -> Result<Option<Value>> {
    let ctx = || crate::engine::engine(lua).ctx.clone();
    match key {
        "GetEngineFeature" => {
            let ctx = ctx();
            func(lua, move |lua, args| {
                check(lua, &ctx, &args, &[P::Str], 1)?;
                Ok(Value::Boolean(false))
            })
        }
        "Load" => {
            let ctx = ctx();
            void(lua, move |lua, args| check(lua, &ctx, &args, &[P::Str], 1))
        }
        // Studio's edit DataModel carries on, as here.
        "Shutdown" => void(lua, |_, _| Ok(())),
        "CloseLate" => Ok(Some(Value::UserData(
            lua.create_userdata(crate::engine::events::game_signal(key))?,
        ))),
        _ => flags::member(lua, key),
    }
}

/// `PhysicsService:LocalIkSolve` in edit mode: Studio solves the part toward
/// the target in 16 steps and moves its whole rigid assembly by as much,
/// unless any of it is anchored or it's outside the Workspace. Each step
/// closes `translateStiffness` (at most 1) of the distance left, which fits
/// every measured stiffness exactly, and turns by at most an angle that
/// grows with `rotateStiffness`: fitted to the turns Studio made toward a
/// target 90 degrees away (2.60, 7.03, 16.31, 29.13 and 47.98 degrees for
/// 0.1, 0.25, 0.5, 0.75 and 1 or more), as Roblox doesn't document its
/// solver.
fn local_ik_solve(lua: &Lua) -> Result<Function> {
    lua.load(
        r#"
        local part, target, translate, rotate = ...
        if typeof(part) ~= "Instance" or not part:IsA("BasePart") or not part:IsDescendantOf(workspace) then
            return
        end
        local rigid = { Weld = true, ManualWeld = true, ManualGlue = true, Glue = true, Snap = true,
            Motor6D = true, WeldConstraint = true }
        local links = {}
        for _, joint in workspace:GetDescendants() do
            if rigid[joint.ClassName] and joint.Part0 and joint.Part1 then
                links[joint.Part0] = links[joint.Part0] or {}
                links[joint.Part1] = links[joint.Part1] or {}
                table.insert(links[joint.Part0], joint.Part1)
                table.insert(links[joint.Part1], joint.Part0)
            end
        end
        local assembly, seen = { part }, { [part] = true }
        local i = 1
        while assembly[i] do
            for _, other in links[assembly[i]] or {} do
                if not seen[other] then
                    seen[other] = true
                    table.insert(assembly, other)
                end
            end
            i += 1
        end
        for _, each in assembly do
            if each.Anchored then
                return
            end
        end
        local per_step = { { 0, 0 }, { 0.1, 0.16235 }, { 0.25, 0.43947 }, { 0.5, 1.01957 },
            { 0.75, 1.82063 }, { 1, 2.99857 } }
        local stiffness = math.clamp(tonumber(rotate) or 0, 0, 1)
        local turn = 0
        for i = 2, #per_step do
            local a, b = per_step[i - 1], per_step[i]
            if stiffness <= b[1] then
                turn = math.rad(a[2] + (b[2] - a[2]) * (stiffness - a[1]) / (b[1] - a[1]))
                break
            end
        end
        local move = math.clamp(tonumber(translate) or 0, 0, 1)
        local position, rotation = part.Position, part.CFrame.Rotation
        for _ = 1, 16 do
            position += (target.Position - position) * move
            local axis, angle = (rotation:Inverse() * target.Rotation):ToAxisAngle()
            if angle > 1e-3 then
                rotation *= CFrame.fromAxisAngle(axis, math.min(angle, turn))
            end
        end
        local delta = (CFrame.new(position) * rotation) * part.CFrame:Inverse()
        for _, each in assembly do
            each.CFrame = delta * each.CFrame
        end
        "#,
    )
    .set_name("=LocalIkSolve")
    .into_function()
}

/// `DebuggerManager()` in the Command Bar: debugging is always on in
/// Studio, so `EnableDebugging` has nothing left to do.
struct DebuggerManager;

impl UserData for DebuggerManager {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_meta_field(MetaMethod::Type, "Instance");
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::Index, |lua, _, key: String| {
            Ok(match key.as_str() {
                "EnableDebugging" => Value::Function(lua.create_function(|_, _: Value| Ok(()))?),
                "DebuggingEnabled" => Value::Boolean(true),
                "Name" | "ClassName" => Value::String(lua.create_string("DebuggerManager")?),
                "DebuggerAdded" => Value::UserData(lua.create_userdata(LuaSignal(
                    SignalKey::new(Owner::Debugger, "DebuggerAdded"),
                ))?),
                _ => {
                    return Err(fail(&format!(
                        "{key} is not a valid member of DebuggerManager"
                    )))
                }
            })
        });
        methods.add_meta_method(MetaMethod::ToString, |_, _, ()| Ok("DebuggerManager"));
    }
}

/// The Command Bar's `DebuggerManager` global. Call before sandboxing.
pub(crate) fn install(lua: &Lua) -> Result<()> {
    let manager = lua.create_userdata(DebuggerManager)?;
    lua.globals().set(
        "DebuggerManager",
        lua.create_function(move |_, ()| Ok(manager.clone()))?,
    )
}
