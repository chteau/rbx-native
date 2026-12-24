//! The Command Bar's local player: `Players:CreateLocalPlayer()` makes the
//! edit DataModel a `Player` named "Player" (user id 0) that
//! `Players.LocalPlayer` then gives, `ResetLocalPlayer` takes it out again,
//! and `Player:RemoveCharacter()` lets go of its character, leaving the
//! model where it is. Measured in Studio 0.749's Command Bar.

use mlua::{Function, Lua, Result, Value};
use rbx_dom::Ref;

use crate::ctx::Ctx;
use crate::instance::LuaInstance;

use super::super::services::{fail, func, signal, void};
use super::args::{check, P};

const LOCAL: &str = "rbxn.local_player";

/// The local player, while it's still in `players`.
fn local_player(lua: &Lua, ctx: &Ctx, players: Ref) -> Result<Option<Value>> {
    let Some(Value::UserData(player)) = lua.named_registry_value::<Option<Value>>(LOCAL)? else {
        return Ok(None);
    };
    let referent = player.borrow::<LuaInstance>()?.referent();
    let present = ctx.dom().parent(referent) == Some(players);
    Ok(present.then_some(Value::UserData(player)))
}

fn chunk(lua: &Lua, source: &str) -> Result<Function> {
    lua.load(source).set_name("=Players").into_function()
}

pub(super) fn member(
    lua: &Lua,
    ctx: &Ctx,
    referent: Ref,
    class: &str,
    key: &str,
) -> Result<Option<Value>> {
    let ctx = ctx.clone();
    match (class, key) {
        ("Players", "LocalPlayer") => Ok(Some(
            local_player(lua, &ctx, referent)?.unwrap_or(Value::Nil),
        )),
        ("Players", "GetPlayers") => func(lua, move |lua, _| {
            let found = local_player(lua, &ctx, referent)?;
            Ok(Value::Table(lua.create_sequence_from(found)?))
        }),
        ("Players", "CreateLocalPlayer") => {
            let make = chunk(
                lua,
                "local players, player = ... \
                 player.DisplayName = 'Player' player.Parent = players return player",
            )?;
            func(lua, move |lua, _| {
                if local_player(lua, &ctx, referent)?.is_some() {
                    return Err(fail("Local player already exists"));
                }
                // Scripts can't make one, so not through `Instance.new`.
                let made = ctx.dom_mut().new_instance("Player", "Player", None);
                ctx.dom_mut().unparent(made);
                crate::defaults::apply(&ctx, "Player", made);
                let player: Value = make.call((
                    LuaInstance::new(referent, ctx.clone()),
                    LuaInstance::new(made, ctx.clone()),
                ))?;
                lua.set_named_registry_value(LOCAL, player.clone())?;
                Ok(player)
            })
        }
        ("Players", "ResetLocalPlayer") => {
            let remove = chunk(lua, "local player = ... player.Parent = nil")?;
            void(lua, move |lua, _| {
                if let Some(player) = local_player(lua, &ctx, referent)? {
                    remove.call::<()>(player)?;
                }
                lua.set_named_registry_value(LOCAL, Value::Nil)
            })
        }
        ("Players", "ReportAbuse") => void(lua, move |lua, args| {
            check(lua, &ctx, &args, &[P::Instance, P::Str, P::Str], 3)?;
            Err(fail("You can only report-abuse from a client machine"))
        }),
        ("Players", "WhisperChat") => void(lua, move |lua, args| {
            check(lua, &ctx, &args, &[P::Str, P::Instance], 2)
        }),
        (
            "Players",
            "PlayerChatted" | "PlayerConnecting" | "PlayerDisconnecting" | "PlayerRejoining",
        )
        | ("Player", "SimulationRadiusChanged") => signal(lua, referent, key),
        ("Player", "RemoveCharacter") => {
            let drop = chunk(lua, "local player = ... player.Character = nil")?;
            void(lua, move |_, _| {
                drop.call::<()>(LuaInstance::new(referent, ctx.clone()))
            })
        }
        _ => Ok(None),
    }
}
