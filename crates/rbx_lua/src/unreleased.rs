//! Members the API dump lists that Studio hasn't switched on yet, or keeps
//! for plugins or Roblox's own tests. Each answers in Studio's own words, so
//! a script's `pcall` sees here what it sees there. Read from real Studio
//! 0.749 (2026-12-02): game scripts from a Play server, plugins from the
//! Command Bar, which runs with the plugin capability. `VirtualFileSystem`
//! was read from Studio 0.750's Command Bar (2026-12-11).

use mlua::{Lua, MultiValue, Result, Value};
use rbx_dom::Ref;

use crate::engine::signal::{LuaSignal, Owner, SignalKey};

/// Who is asking: a game script, or a plugin and the Command Bar.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Caller {
    Game,
    Plugin,
}

pub(crate) fn lacking(verb: &str, name: &str, capability: &str) -> String {
    format!("The current thread cannot {verb} '{name}' (lacking capability {capability})")
}

const ANIMATED_IMAGE: [&str; 5] = [
    "AddAnimatedImageClipAsync",
    "GetAnimatedImageClipFramesAsync",
    "GetAnimatedImageClipsAsync",
    "GetAnimatedImageClipsChangedSignal",
    "GetAnimatedImageFrameIndexAtTimeAsync",
];

/// `VirtualFileSystem`'s plugin methods: Studio 0.750 has the service but
/// none of them switched on.
const VIRTUAL_FILE_SYSTEM: [&str; 10] = [
    "CreateDirectoryAsync",
    "ExistsAsync",
    "GetInfoAsync",
    "GetMountsAsync",
    "ListAsync",
    "ListInfoAsync",
    "ReadAsync",
    "RemoveAsync",
    "UnmountAsync",
    "WriteAsync",
];

/// Whether `class:key()` checks its first argument before refusing:
/// Studio's `ExistsAsync()` says "Argument 1 missing or nil" first.
fn takes_path(class: &str, key: &str) -> bool {
    class == "VirtualFileSystem" && VIRTUAL_FILE_SYSTEM.contains(&key) && key != "GetMountsAsync"
}

/// What calling `class:key()` raises, when Studio refuses the call.
fn refusal(class: &str, key: &str, caller: Caller) -> Option<String> {
    let plugin_only = matches!(
        (class, key),
        (
            "StarterPlayer",
            "GetLoadCharacterLayeredClothing" | "SetLoadCharacterLayeredClothing"
        ) | ("AssetService", "GetComposedDecalLayers")
    );
    Some(match (class, key) {
        ("AnimationClipProvider", _) if ANIMATED_IMAGE.contains(&key) => {
            "AnimatedImage is not enabled".to_owned()
        }
        ("AnimationPlayer", "GetParameter" | "SetParameter") => {
            format!("AnimationPlayer:{key} is not available yet!")
        }
        ("InputBinding", "Recalibrate") => "InputBinding:Recalibrate() is not enabled".to_owned(),
        ("QueueService", "GetStandardQueue") => "QueueService is not enabled.".to_owned(),
        // What the emotes menu plays with (read off the real client).
        ("Humanoid", "PlayEmoteAndGetAnimTrackById")
        | ("VirtualFileSystem", "GetRealPathAsync" | "MountAsync") => {
            lacking("call", key, "RobloxScript")
        }
        // Only the Command Bar's answer was read.
        ("VirtualFileSystem", _)
            if VIRTUAL_FILE_SYSTEM.contains(&key) && caller == Caller::Plugin =>
        {
            format!("VirtualFileSystem:{key} is not yet enabled")
        }
        _ if plugin_only && caller == Caller::Game => lacking("call", key, "PluginOrOpenCloud"),
        // Only the getters' wording was read; the setter's is taken to match.
        _ if plugin_only => format!("{class}:{key} is not yet enabled"),
        ("AnimationTrack", "GetInternalDebugData")
        | ("AvatarCreationService", "ClearMockSelfieInput" | "SetMockSelfieInput") => {
            lacking("call", key, "InternalTest")
        }
        _ => return None,
    })
}

/// `class.key` as Studio hands it out, when it is one of these.
pub(crate) fn member(
    lua: &Lua,
    referent: Ref,
    class: &str,
    key: &str,
    caller: Caller,
) -> Result<Option<Value>> {
    // An `AnimationPlayer` takes the calls but never plays: `IsPlaying`
    // stays false and `TimePosition` 0, under a Model, a Humanoid or an
    // Animator, with or without an animation, and neither event fires.
    if class == "AnimationPlayer" {
        match key {
            "Play" | "Pause" | "Stop" => {
                let f = lua.create_function(|_, _: MultiValue| Ok(()))?;
                return Ok(Some(Value::Function(f)));
            }
            "Ended" | "Stopped" => {
                let signal = LuaSignal(SignalKey::new(Owner::Instance(referent), key));
                return Ok(Some(Value::UserData(lua.create_userdata(signal)?)));
            }
            _ => {}
        }
    }
    let Some(message) = refusal(class, key, caller) else {
        return Ok(None);
    };
    let checks_path = takes_path(class, key);
    let f = lua.create_function(move |_, args: MultiValue| -> Result<()> {
        // `args` starts with the instance itself, from the `:` call.
        if checks_path && args.get(1).is_none_or(Value::is_nil) {
            return Err(mlua::Error::runtime("Argument 1 missing or nil"));
        }
        Err(mlua::Error::runtime(message.clone()))
    })?;
    Ok(Some(Value::Function(f)))
}

/// What reading (`write` false) or writing a property raises for a game
/// script: `StarterGui.InteractionMode` is for plugins and Open Cloud, and
/// so is setting `Lighting.LightingStyle` or `PrioritizeLightingQuality`
/// (Studio 0.751, from a Play server and client), which still read fine.
pub(crate) fn game_property(class: &str, key: &str, write: bool) -> Option<mlua::Error> {
    let refused = match (class, key) {
        ("StarterGui", "InteractionMode") => true,
        ("Lighting", "LightingStyle" | "PrioritizeLightingQuality") => write,
        _ => false,
    };
    refused.then(|| {
        let verb = if write { "write" } else { "read" };
        mlua::Error::runtime(lacking(verb, key, "PluginOrOpenCloud"))
    })
}

/// What `Instance.new(class)` raises, for a class only Roblox's own scripts
/// or tests may make.
pub(crate) fn creation(class: &str) -> Option<String> {
    let capability = match class {
        "CustomFaceControls" => "RobloxScript",
        "NavigationGenerator" | "NavigationLink" | "NavigationModifier" => "InternalTest",
        _ => return None,
    };
    Some(lacking("create", class, capability))
}

/// Services `GetService` and `FindService` give nil for: Studio has them in
/// the dump but not in the data model yet.
pub(crate) fn switched_off(class: &str) -> bool {
    matches!(
        class,
        "DataModelChangeLogService" | "NavigationService" | "ScriptDiagnosticsService"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_only_calls_are_refused_differently_by_caller() {
        let game = refusal("AssetService", "GetComposedDecalLayers", Caller::Game);
        let plugin = refusal("AssetService", "GetComposedDecalLayers", Caller::Plugin);
        assert_eq!(
            game.as_deref(),
            Some("The current thread cannot call 'GetComposedDecalLayers' (lacking capability PluginOrOpenCloud)")
        );
        assert_eq!(
            plugin.as_deref(),
            Some("AssetService:GetComposedDecalLayers is not yet enabled")
        );
    }

    #[test]
    fn the_virtual_file_system_is_not_switched_on() {
        for key in VIRTUAL_FILE_SYSTEM {
            assert_eq!(
                refusal("VirtualFileSystem", key, Caller::Plugin),
                Some(format!("VirtualFileSystem:{key} is not yet enabled"))
            );
        }
        for key in ["MountAsync", "GetRealPathAsync"] {
            let want =
                format!("The current thread cannot call '{key}' (lacking capability RobloxScript)");
            assert_eq!(
                refusal("VirtualFileSystem", key, Caller::Plugin),
                Some(want)
            );
        }
        assert!(takes_path("VirtualFileSystem", "ExistsAsync"));
        assert!(!takes_path("VirtualFileSystem", "GetMountsAsync"));
    }

    #[test]
    fn anything_else_is_left_alone() {
        assert_eq!(
            refusal(
                "AnimationClipProvider",
                "GetAnimationClipAsync",
                Caller::Game
            ),
            None
        );
        assert_eq!(
            game_property("StarterGui", "ShowDevelopmentGui", false).map(|e| e.to_string()),
            None
        );
        assert_eq!(creation("Part"), None);
        assert!(!switched_off("QueueService"));
    }
}
