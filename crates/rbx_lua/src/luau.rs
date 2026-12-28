//! The Luau we embed, kept at the version live Roblox ships, with Roblox's
//! own switches: the fast flags Roblox has on, and the Studio betas that
//! turn on more.
//!
//! Bumping: see `vendor/README.md` (`luau0-src`). The guard test below
//! fails when the linked Luau is older than [`LUAU_VERSION`].

use std::sync::Once;

/// The Luau release live Roblox runs: Studio 0.751 ships Luau 0.751 (every
/// flag it adds or removes matches Studio's live settings). Raise it when
/// Roblox and upstream move on.
pub const LUAU_VERSION: &str = "0.751";

/// Luau's own fast flags (VM, compiler, code generator) that Roblox has on,
/// from Studio's live settings (`clientsettingscdn.roblox.com`,
/// `PCStudioApp`) on 2026-12-19. A flag Roblox leaves at its default (off)
/// is not listed. The allocator's memory-cage flags (`LuauBufferCage`,
/// `LuauBufferSweep`, `LuauCageSplitData`) are left out on purpose: they
/// change how pages are laid out, so flipping them while any VM in the
/// process is alive would corrupt it.
pub(crate) const ROBLOX_FFLAGS: &[&str] = &[
    "DebugLuauReportReturnTypeVariadicWithTypeSuffix",
    "LuauBufferVectorFastcalls",
    "LuauBufferVectorLibrary",
    "LuauCodegenA64AlignTValue",
    "LuauCodegenBufferMergeStrict",
    "LuauCodegenDseResultTags",
    "LuauCodegenDseStackRange",
    "LuauCodegenFastcallArgumentLiveness",
    "LuauCodegenMaterializingInvalidation",
    "LuauCodegenMultiLaneDot",
    "LuauCodegenNoCondFallbacks",
    "LuauCodegenNoStringLenSink",
    "LuauCodegenNopPadding",
    "LuauCodegenRuntimeFeedback",
    "LuauCodegenSinkConstantLoads",
    "LuauCodegenTruthyRestore",
    "LuauCodegenTypeofVersionTracking",
    "LuauCodegenUseLinkedReg",
    "LuauCodegenVmRegEffects",
    "LuauCompileConstantModelIife",
    "LuauCompileConstantRecordFix",
    "LuauCompileRequireNoInline",
    "LuauCompileTableBuiltinsCreateClear",
    "LuauCompileTableFoldConditionLocals",
    "LuauCoroResumeSpace",
    "LuauCoroWrapFinalizeClear",
    "LuauGcHeapShrinkFix",
    "LuauInlinerNamecallSelfFromMove",
    "LuauNoInline",
    "LuauOptimizeStringGsub",
    "LuauRbsConfigAliasResolution",
    "LuauSaltedInterningTable",
    "LuauSkipDebugLocked",
];

/// What Studio's "If Local/Const Bindings" beta turns on: `if local`,
/// `if const` (statement and expression) and `while local`/`while const`.
pub const IF_LOCAL_FFLAGS: &[&str] = &[
    "LuauExperimentalIfLocalSyntax",
    "LuauExperimentalWhileLocalSyntax",
];

static ROBLOX: Once = Once::new();

/// The compiler every script VM runs with. Luau's import optimization
/// resolves and caches `a.b.c` chains rooted at a global once per chunk,
/// which would make `workspace.Part.Size` return a stale value after a
/// script wrote to it, so the DOM-backed globals are mutable, which turns
/// that caching off for them, as Roblox does, and for `shared`, which other
/// scripts write to. `pcall`/`xpcall` too: in a
/// safe environment a call to the imported builtin skips the global that
/// hands scripts a binding error's message rather than its error object
/// (`globals::install_error_strings`). `Vector3.new` is the vector
/// constructor builtin, as in Roblox, so a constant one is folded and the
/// rest are fastcalls.
pub(crate) fn script_compiler() -> mlua::chunk::Compiler {
    mlua::chunk::Compiler::new()
        .set_mutable_globals([
            "game",
            "workspace",
            "Workspace",
            "script",
            "shared",
            "pcall",
            "xpcall",
        ])
        .set_vector_ctor("Vector3.new")
        .set_vector_type("Vector3")
}

/// A Luau VM with Roblox's fast flags set. Every VM that runs place code
/// starts here, so the flags are in place before anything compiles.
/// `_VERSION` is Roblox's bare `"Luau"`, not mlua's `"Luau 0.748"`, and
/// `loadstring` is Roblox's (see [`loadstring`]).
pub(crate) fn new_vm() -> mlua::Lua {
    ROBLOX.call_once(|| {
        for flag in ROBLOX_FFLAGS {
            // A flag of a part this binary doesn't link (the code generator
            // outside `rbx_bytecode`) isn't registered, and doesn't matter.
            let _ = mlua::Lua::set_fflag(flag, true);
        }
    });
    let lua = mlua::Lua::new();
    let globals = lua.globals();
    globals
        .raw_set("_VERSION", "Luau")
        .and_then(|()| globals.raw_set("loadstring", lua.create_function(loadstring)?))
        .expect("a fresh VM's globals are writable");
    // Roblox locks the string metatable: `getmetatable("")` is a message.
    lua.load("return getmetatable('')")
        .eval::<mlua::Table>()
        .and_then(|meta| meta.raw_set("__metatable", "The metatable is locked"))
        .expect("a fresh VM's string metatable is writable");
    lua
}

/// Locks the metatables of Roblox's types: `getmetatable(workspace)` is a
/// message, as `getmetatable("")` is, where mlua answers `false`. mlua keeps
/// one metatable a type, so one value of each will do.
pub(crate) fn lock_metatables(lua: &mlua::Lua) -> mlua::Result<()> {
    use mlua::ffi;
    let values: mlua::MultiValue = lua
        .load(
            "return game, Enum, Enum.Material, Enum.Material.Plastic, CFrame.new(), Color3.new(),\
             Vector2.new(), UDim.new(), UDim2.new(), BrickColor.new(1), NumberRange.new(0),\
             NumberSequence.new(0), ColorSequence.new(Color3.new()), Rect.new(), TweenInfo.new(),\
             RaycastParams.new(), OverlapParams.new(), PhysicalProperties.new(1, 1, 1), Random.new(1),\
             Font.fromEnum(Enum.Font.Arial), Ray.new(Vector3.zero, Vector3.one), Region3.new(Vector3.zero, Vector3.one), DateTime.now(),\
             game.Changed, workspace",
        )
        .set_name("=types")
        .eval()?;
    for value in values {
        let mlua::Value::UserData(value) = value else {
            continue;
        };
        // SAFETY: the userdata is the one value on the stack; its metatable
        // is unlocked for one raw write of a string and locked again, and
        // the stack is left empty.
        unsafe {
            lua.exec_raw::<()>(value, |state| {
                if ffi::lua_getmetatable(state, 1) != 0 {
                    let locked = ffi::lua_getreadonly(state, -1);
                    ffi::lua_setreadonly(state, -1, 0);
                    ffi::lua_pushstring(state, c"The metatable is locked".as_ptr());
                    ffi::lua_rawsetfield(state, -2, c"__metatable".as_ptr());
                    ffi::lua_setreadonly(state, -1, locked);
                }
                ffi::lua_settop(state, 0);
            })?;
        }
    }
    Ok(())
}

/// Compiles a script's `source` to run in `scope`, a "safe" environment as
/// a Roblox script's is (until it calls getfenv/setfenv): `pairs`/`next`
/// loops walk the table by index, so keys a loop adds as it goes are still
/// visited (HD Admin's Janitor aliases its methods that way). Luau resolves
/// a safe chunk's globals (`GETIMPORT`) once, at load, against the loading
/// thread's globals, so `scope` stands in for them while it loads.
pub(crate) fn load_scoped(
    lua: &mlua::Lua,
    source: impl AsRef<[u8]>,
    name: String,
    scope: mlua::Table,
) -> mlua::Result<mlua::Function> {
    use mlua::ffi;
    scope.set_safeenv(true);
    // SAFETY: only swaps the current thread's globals for a table and back;
    // nothing raises in between.
    let globals = unsafe {
        lua.exec_raw::<mlua::Table>(scope.clone(), |state| {
            ffi::lua_pushvalue(state, ffi::LUA_GLOBALSINDEX);
            ffi::lua_insert(state, 1);
            ffi::lua_replace(state, ffi::LUA_GLOBALSINDEX);
        })?
    };
    let chunk = lua
        .load(source.as_ref())
        .set_name(name)
        .set_environment(scope)
        .into_function();
    // SAFETY: as above, putting the thread's own globals back.
    unsafe {
        lua.exec_raw::<()>(globals, |state| {
            ffi::lua_replace(state, ffi::LUA_GLOBALSINDEX);
        })?;
    }
    chunk
}

/// Roblox's `loadstring(source, chunkname?)`: code that doesn't compile
/// returns `nil` and the message rather than raising, and the chunk is
/// named after its source (`[string "return 1i"]:1: Malformed number`),
/// as Studio's Command Bar shows.
fn loadstring(
    lua: &mlua::Lua,
    (source, name): (mlua::LuaString, Option<String>),
) -> mlua::Result<(Option<mlua::Function>, Option<String>)> {
    let name = name.unwrap_or_else(|| source.to_string_lossy());
    match lua
        .load(source.as_bytes().to_vec())
        .set_name(name)
        .into_function()
    {
        Ok(function) => Ok((Some(function), None)),
        Err(mlua::Error::SyntaxError { message, .. }) => Ok((None, Some(message))),
        Err(error) => Err(error),
    }
}

/// Turns Studio's "If Local/Const Bindings" beta on or off for every VM in
/// the process. Call it before any script compiles.
pub fn set_if_local(on: bool) {
    for flag in IF_LOCAL_FFLAGS {
        mlua::Lua::set_fflag(flag, on).expect("Luau knows the if-local flags");
    }
}

/// The Luau release this build links (`"0.748"`).
pub fn linked_version() -> &'static str {
    mlua::ffi::luau_version().expect("luau0-src reports its Luau version")
}

#[cfg(test)]
mod tests;
