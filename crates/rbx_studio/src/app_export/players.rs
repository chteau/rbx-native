//! The ready-made players an app is made with, one per system. They come
//! with each release of RbxNative and are downloaded the first time a system
//! is asked for, checked against the release's signed list like an update.

use std::path::{Path, PathBuf};

use rbx_player::export::Target;

pub(crate) const TARGETS: [Target; 5] = [
    Target::Windows,
    Target::Linux,
    Target::MacOs,
    Target::Android,
    Target::Ios,
];

/// Points at a folder of players built from source: `<folder>/<system>/...`.
const FOLDER_VARIABLE: &str = "RBXNATIVE_PLAYERS";

/// The system's word in folder and package names.
fn word(target: Target) -> &'static str {
    match target {
        Target::Linux => "linux-x64",
        Target::Windows => "windows-x64",
        Target::MacOs => "macos-arm64",
        Target::Android => "android",
        Target::Ios => "ios-arm64",
    }
}

/// What `.github/release/player.sh` calls the package.
fn package(target: Target, version: &str) -> String {
    let kind = match target {
        Target::Windows => "zip",
        _ => "tar.gz",
    };
    format!("RbxNative-{version}-player-{}.{kind}", word(target))
}

fn kept(target: Target, version: &str) -> Option<PathBuf> {
    let root = rbx_assets::cache_root()?.join("players");
    Some(root.join(version).join(word(target)))
}

/// The player in `folder`: a program, or for Android the folder itself.
fn within(folder: &Path, target: Target) -> Option<PathBuf> {
    let name = match target {
        Target::Windows => "rbxplayer.exe",
        Target::Android => {
            let library =
                |file: std::fs::DirEntry| file.path().extension().is_some_and(|end| end == "so");
            let mut files = std::fs::read_dir(folder).ok()?.flatten();
            return files.any(library).then(|| folder.to_owned());
        }
        _ => "rbxplayer",
    };
    Some(folder.join(name)).filter(|file| file.is_file())
}

/// The player for `target`, if there is one here.
pub(crate) fn find(target: Target) -> Option<PathBuf> {
    if let Some(folder) = std::env::var_os(FOLDER_VARIABLE) {
        return within(&Path::new(&folder).join(word(target)), target);
    }
    if let Some(version) = crate::updater::current() {
        return within(&kept(target, &version.to_string())?, target);
    }
    // Built from source: the player cargo put beside this program.
    let program = std::env::current_exe().ok()?;
    (target == Target::here())
        .then(|| within(program.parent()?, target))
        .flatten()
}

/// [`find`], downloading it when it isn't here yet. Slow.
pub(crate) fn fetch(target: Target) -> Result<PathBuf, String> {
    if let Some(player) = find(target) {
        return Ok(player);
    }
    let Some(version) = crate::updater::current().map(|v| v.to_string()) else {
        return Err(t!("appexport-player-missing", system = target.name()));
    };
    let folder = kept(target, &version).ok_or(t!("appexport-player-no-folder"))?;
    crate::updater::fetch_companion(&package(target, &version), &folder)?;
    within(&folder, target).ok_or_else(|| t!("appexport-player-missing", system = target.name()))
}

/// The system the server of a game for `target` runs on: the game's own,
/// or this computer's for a phone game.
pub(crate) fn server_system(target: Target) -> Target {
    match target {
        Target::Android | Target::Ios => Target::here(),
        _ => target,
    }
}

/// `rbxserver` for a game exported for `target`. It comes in the same
/// package as the player of its system. Slow, like [`fetch`].
pub(crate) fn fetch_server(target: Target) -> Result<PathBuf, String> {
    let system = server_system(target);
    let name = match system {
        Target::Windows => "rbxserver.exe",
        _ => "rbxserver",
    };
    let file = fetch(system)?.with_file_name(name);
    match file.is_file() {
        true => Ok(file),
        false => Err(t!("appexport-server-missing", system = system.name())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_player_is_found_by_the_name_its_system_gives_it() {
        let dir = tempfile::tempdir().unwrap();
        for target in TARGETS {
            assert_eq!(within(dir.path(), target), None);
        }
        for file in ["rbxplayer", "rbxplayer.exe", "librbx_player.so"] {
            std::fs::write(dir.path().join(file), b"x").unwrap();
        }
        let file = |name: &str| Some(dir.path().join(name));
        assert_eq!(within(dir.path(), Target::Linux), file("rbxplayer"));
        assert_eq!(within(dir.path(), Target::Windows), file("rbxplayer.exe"));
        assert_eq!(
            within(dir.path(), Target::Android),
            Some(dir.path().to_owned())
        );
    }

    #[test]
    fn packages_are_named_as_the_release_names_them() {
        assert_eq!(
            package(Target::Windows, "0.5.1"),
            "RbxNative-0.5.1-player-windows-x64.zip"
        );
        assert_eq!(
            package(Target::Android, "0.5.1"),
            "RbxNative-0.5.1-player-android.tar.gz"
        );
    }
}
