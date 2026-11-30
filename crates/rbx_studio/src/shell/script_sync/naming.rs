//! Studio Script Sync's filename<->class convention, straight from
//! <https://create.roblox.com/docs/scripting/sync> ("Script and folder
//! names"):
//!
//! | File on disk        | Instance                      |
//! |---------------------|-------------------------------|
//! | `name.luau`         | ModuleScript                  |
//! | `name.server.luau`  | Script, `Server` RunContext   |
//! | `name.client.luau`  | Script, `Client` RunContext   |
//! | `name.local.luau`   | LocalScript                   |
//! | `name.legacy.luau`  | Script, `Legacy` RunContext   |
//! | `name.plugin.luau`  | Script, `Plugin` RunContext   |
//!
//! A directory whose own instance is a script carries an `init.*.luau` file
//! (the same suffix rules), so a script that has children becomes a folder
//! on disk with its code in that init file; a plain directory is a `Folder`.
//! Only `Script`, `LocalScript`, `ModuleScript` and `Folder` sync.

use rbx_dom::{Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

/// The extension every synced script file carries.
pub(super) const LUAU_EXT: &str = "luau";
/// The stem of the file a script-with-children keeps its own code in.
pub(super) const INIT_STEM: &str = "init";

/// What a filename's suffix (or an instance's class plus `RunContext`) picks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScriptKind {
    /// `name.luau`
    Module,
    /// `name.server.luau`
    Server,
    /// `name.client.luau`
    Client,
    /// `name.local.luau`
    Local,
    /// `name.legacy.luau`
    Legacy,
    /// `name.plugin.luau`
    Plugin,
}

impl ScriptKind {
    /// The infix before `.luau`, or `None` for a plain `ModuleScript`.
    fn infix(self) -> Option<&'static str> {
        match self {
            ScriptKind::Module => None,
            ScriptKind::Server => Some("server"),
            ScriptKind::Client => Some("client"),
            ScriptKind::Local => Some("local"),
            ScriptKind::Legacy => Some("legacy"),
            ScriptKind::Plugin => Some("plugin"),
        }
    }

    /// The instance class this kind creates.
    pub(super) fn class(self) -> &'static str {
        match self {
            ScriptKind::Module => "ModuleScript",
            ScriptKind::Local => "LocalScript",
            _ => "Script",
        }
    }

    /// The `RunContext` enum item a `Script` of this kind carries, if any.
    pub(super) fn run_context(self) -> Option<&'static str> {
        match self {
            ScriptKind::Server => Some("Server"),
            ScriptKind::Client => Some("Client"),
            ScriptKind::Legacy => Some("Legacy"),
            ScriptKind::Plugin => Some("Plugin"),
            _ => None,
        }
    }

    fn from_infix(infix: &str) -> Option<Self> {
        Some(match infix {
            "server" => ScriptKind::Server,
            "client" => ScriptKind::Client,
            "local" => ScriptKind::Local,
            "legacy" => ScriptKind::Legacy,
            "plugin" => ScriptKind::Plugin,
            _ => return None,
        })
    }
}

/// The file name a script instance of `name`/`kind` is written to (not an
/// init file — see [`init_file_name`]).
pub(super) fn file_name(name: &str, kind: ScriptKind) -> String {
    match kind.infix() {
        Some(infix) => format!("{name}.{infix}.{LUAU_EXT}"),
        None => format!("{name}.{LUAU_EXT}"),
    }
}

/// The init file a script-with-children of `kind` keeps its code in.
pub(super) fn init_file_name(kind: ScriptKind) -> String {
    file_name(INIT_STEM, kind)
}

/// Parses a `.luau` file name into its instance name and kind. `None` for a
/// name that is not a `.luau` file. An unknown infix (`a.config.luau`) is a
/// `ModuleScript` whose name keeps the extra segment, which is how Studio
/// treats a name that matches none of the reserved infixes.
pub(super) fn parse_file_name(file: &str) -> Option<(String, ScriptKind)> {
    let stem = file.strip_suffix(&format!(".{LUAU_EXT}"))?;
    if stem.is_empty() {
        return None;
    }
    if let Some((head, infix)) = stem.rsplit_once('.') {
        if let Some(kind) = ScriptKind::from_infix(infix) {
            if !head.is_empty() {
                return Some((head.to_string(), kind));
            }
        }
    }
    Some((stem.to_string(), ScriptKind::Module))
}

/// If `file` is an init file (`init.luau`, `init.server.luau`, ...), the kind
/// its directory's instance takes.
pub(super) fn init_kind(file: &str) -> Option<ScriptKind> {
    let (stem, kind) = parse_file_name(file)?;
    (stem == INIT_STEM).then_some(kind)
}

/// Whether instances of `class` are a script (`LuaSourceContainer`).
pub(super) fn is_script_class(db: &ReflectionDatabase, class: &str) -> bool {
    db.is_subclass_of(class, "LuaSourceContainer")
}

/// The [`ScriptKind`] of an existing script instance, reading `RunContext`
/// for a `Script`. A `Script` with no (or an unrecognised) `RunContext`
/// falls back to `Legacy`, matching how Studio treats a bare `Script`.
pub(super) fn kind_of(
    db: &ReflectionDatabase,
    dom: &WeakDom,
    referent: rbx_dom::Ref,
) -> Option<ScriptKind> {
    let instance = dom.get(referent)?;
    let class = instance.class();
    if db.is_subclass_of(class, "ModuleScript") {
        return Some(ScriptKind::Module);
    }
    if db.is_subclass_of(class, "LocalScript") {
        return Some(ScriptKind::Local);
    }
    if !db.is_subclass_of(class, "Script") {
        return None;
    }
    let run_context = match instance.properties().get("RunContext") {
        Some(Variant::Enum(value)) => run_context_name(db, *value),
        _ => None,
    };
    Some(match run_context.as_deref() {
        Some("Server") => ScriptKind::Server,
        Some("Client") => ScriptKind::Client,
        Some("Plugin") => ScriptKind::Plugin,
        _ => ScriptKind::Legacy,
    })
}

/// The numeric `RunContext` value for `kind`'s item name, resolved from the
/// reflection dump rather than hard-coded.
pub(super) fn run_context_value(db: &ReflectionDatabase, kind: ScriptKind) -> Option<u32> {
    let name = kind.run_context()?;
    db.enum_items("RunContext")?
        .iter()
        .find(|(item, _)| item == name)
        .map(|(_, value)| *value)
}

fn run_context_name(db: &ReflectionDatabase, value: u32) -> Option<String> {
    db.enum_items("RunContext")?
        .iter()
        .find(|(_, code)| *code == value)
        .map(|(name, _)| name.clone())
}
