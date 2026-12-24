//! Extension points for a host that adds members to the core bindings.
//!
//! Each VM installs one (as mlua app data). The command bar's gives
//! instances their events, attributes and bindables, plus `HttpService`'s
//! JSON and `CollectionService`; the plugin host's adds class-specific
//! plugin members, and `game:GetService` the services that have no
//! instance in a place file (`Selection`, `HttpService`, …).

use std::rc::Rc;

use mlua::{Lua, Result, Value};
use rbx_dom::Ref;

use crate::ctx::Ctx;

pub(crate) trait Hooks {
    /// `require(assetId)`: the asset's `MainModule`, loaded into the game.
    fn require_asset(&self, _id: f64) -> std::result::Result<Option<Ref>, String> {
        Err("Unable to require an asset id here".into())
    }

    /// Asked first by an instance's `__index` (after `Name`, `ClassName`
    /// and `Parent`): `Some` answers the read, `None` falls through to
    /// properties and children.
    fn index(
        &self,
        lua: &Lua,
        ctx: &Ctx,
        referent: Ref,
        class: &str,
        key: &str,
    ) -> Result<Option<Value>>;

    /// Asked first by an instance's `__newindex` (after `Name`, `ClassName`
    /// and `Parent`): `true` means handled, `false` falls through to the
    /// property write.
    fn new_index(
        &self,
        lua: &Lua,
        ctx: &Ctx,
        referent: Ref,
        class: &str,
        key: &str,
        value: &Value,
    ) -> Result<bool>;

    /// Asked first by `game:GetService(name)`.
    fn service(&self, lua: &Lua, ctx: &Ctx, name: &str) -> Result<Option<Value>>;

    /// Whether `game:GetService(name)` gives the running thread nil, as
    /// Roblox does a game script asking for `CoreGui`.
    fn hidden_service(&self, _lua: &Lua, _name: &str) -> bool {
        false
    }

    /// Whether `game.<name>` is the service `name` even before anything
    /// asked for it: Studio's edit DataModel starts with every service in
    /// it, so the command bar's `game.Selection` works.
    fn implicit_service(&self, _name: &str) -> bool {
        false
    }

    /// Whether the scripts are a running game's, which Roblox words some
    /// refusals differently for than the command bar's and a plugin's.
    fn runs_game(&self) -> bool {
        false
    }

    /// Asked for a method nothing else answered, before it counts as one
    /// that isn't implemented.
    fn fallback(
        &self,
        _lua: &Lua,
        _ctx: &Ctx,
        _referent: Ref,
        _class: &str,
        _key: &str,
    ) -> Result<Option<Value>> {
        Ok(None)
    }

    /// Asked by `game`'s `__index` for a member it does not have itself
    /// (its signals, in the plugin host).
    fn game_member(&self, _lua: &Lua, _key: &str) -> Result<Option<Value>> {
        Ok(None)
    }

    /// Told after a script's `Name`, `Parent` or property write went
    /// through (a running server fires that write's events right away).
    fn after_write(&self, _lua: &Lua) -> Result<()> {
        Ok(())
    }

    /// Whether parts here are simulated, so a touch connection gives its
    /// part a `TouchInterest` (not in the edited place).
    fn simulates_touches(&self) -> bool {
        false
    }
}

/// [`Hooks::after_write`] of the VM's hooks, if it has any.
pub(crate) fn wrote(lua: &Lua) -> Result<()> {
    match hooks(lua) {
        Some(hooks) => hooks.after_write(lua),
        None => Ok(()),
    }
}

/// The app-data slot a VM's hooks live in.
pub(crate) struct HookSlot(pub(crate) Rc<dyn Hooks>);

pub(crate) fn hooks(lua: &Lua) -> Option<Rc<dyn Hooks>> {
    lua.app_data_ref::<HookSlot>().map(|slot| slot.0.clone())
}
