//! `rbxnative.build` and `rbxnative.check` in the Command Bar (and so in
//! MCP's `execute_luau`): Luau helpers for building out of parts and a
//! linter for what was built. Both are plain Luau over the engine API, kept
//! in `kits/` so the text is edited without touching code. Tests:
//! `tests/kits.rs`.

use mlua::{Function, Lua, Result, Table};

const BUILD: &str = include_str!("kits/build.luau");
const CHECK: &str = include_str!("kits/check.luau");
const DETAIL: &str = include_str!("kits/detail.luau");

/// Sets the `rbxnative` global to `{version, build, check}`. Call after the
/// engine globals and before sandboxing.
pub(crate) fn install(lua: &Lua) -> Result<()> {
    let table = lua.create_table()?;
    table.set("version", env!("CARGO_PKG_VERSION"))?;
    let build: Table = lua.load(BUILD).set_name("=rbxnative.build").call(())?;
    let detail: Function = lua
        .load(DETAIL)
        .set_name("=rbxnative.build.detail")
        .call(())?;
    detail.call::<()>(build.clone())?;
    table.set("build", build)?;
    let check: Table = lua.load(CHECK).set_name("=rbxnative.check").call(())?;
    table.set("check", check)?;
    lua.globals().set("rbxnative", table)
}
