//! Assets that live beside a place and nowhere else: files in the folder
//! `<place>.assets`, named `rbxasset://local/<file>` in the place. Roblox
//! never hears of them, so they show here and in an exported app only.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use crate::AssetRef;

const PREFIX: &str = "local/";
/// Longer names are cut: some systems take no more than 255 bytes.
const MAX_NAME: usize = 80;

/// The folder of the place this process has open.
static FOLDER: RwLock<Option<PathBuf>> = RwLock::new(None);

/// Where `place`'s own assets are, whether or not it has any.
pub fn folder_of(place: &Path) -> PathBuf {
    place.with_extension("assets")
}

/// From now on `rbxasset://local/` is `place`'s folder, or nothing.
pub fn open(place: Option<&Path>) {
    let folder = place.map(folder_of);
    *FOLDER.write().unwrap_or_else(|err| err.into_inner()) = folder;
}

/// The folder of the place this process has open, if it has one open.
pub fn open_folder() -> Option<PathBuf> {
    let folder = FOLDER.read().unwrap_or_else(|err| err.into_inner());
    folder.clone()
}

/// The name of the file `reference` is, when it is one of these.
pub fn name_of(reference: &AssetRef) -> Option<&str> {
    match reference {
        AssetRef::Native(path) => path.strip_prefix(PREFIX).filter(|name| is_plain(name)),
        _ => None,
    }
}

pub fn reference(name: &str) -> AssetRef {
    AssetRef::Native(format!("{PREFIX}{name}"))
}

/// Whether `name` stays in the folder on every system.
fn is_plain(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\', ':', '\0'])
}

/// The file at `path` under `rbxasset://`, from the open place's folder.
pub(crate) fn file(path: &str) -> Option<Vec<u8>> {
    std::fs::read(path_to(path)?).ok()
}

pub(crate) fn has(path: &str) -> bool {
    path_to(path).is_some_and(|path| path.is_file())
}

fn path_to(path: &str) -> Option<PathBuf> {
    let name = path.strip_prefix(PREFIX).filter(|name| is_plain(name))?;
    Some(open_folder()?.join(name))
}

/// The files in `folder` by name, sorted. None when there is no folder.
pub fn list(folder: &Path) -> Vec<String> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut names: Vec<String> = files
        .filter(|file| file.path().is_file())
        .filter_map(|file| file.file_name().into_string().ok())
        .filter(|name| is_plain(name))
        .collect();
    names.sort();
    names
}

/// Keeps `bytes` in `folder` under a name like `wanted`, and answers with
/// the name it got. The same file added twice is there once, and one that is
/// there already is never written over.
pub fn add(folder: &Path, wanted: &str, bytes: &[u8]) -> io::Result<String> {
    use io::Write as _;
    std::fs::create_dir_all(folder)?;
    let clean = clean(wanted);
    let (stem, ending) = match clean.rsplit_once('.') {
        Some((stem, ending)) => (stem, format!(".{ending}")),
        None => (clean.as_str(), String::new()),
    };
    let mut name = clean.clone();
    for next in 2.. {
        let path = folder.join(&name);
        match std::fs::File::create_new(&path) {
            Ok(mut file) => {
                let written = file.write_all(bytes);
                if written.is_err() {
                    let _ = std::fs::remove_file(&path);
                }
                return written.map(|()| name);
            }
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                if std::fs::read(&path).is_ok_and(|there| there == bytes) {
                    return Ok(name);
                }
                name = format!("{stem}-{next}{ending}");
            }
            Err(err) => return Err(err),
        }
    }
    unreachable!("there is always another number")
}

/// `wanted` with only what every system, and a script's text, can hold.
fn clean(wanted: &str) -> String {
    let plain = |text: &str, most: usize| -> String {
        text.chars()
            .map(|c| match c.is_ascii_alphanumeric() || "-_".contains(c) {
                true => c,
                false => '_',
            })
            .take(most)
            .collect()
    };
    let (stem, ending) = wanted.rsplit_once('.').unwrap_or((wanted, ""));
    let stem = plain(stem, MAX_NAME);
    let stem = match stem.chars().all(|c| c == '_') {
        true => "asset",
        false => stem.as_str(),
    };
    match ending.is_empty() {
        true => stem.to_owned(),
        false => format!("{stem}.{}", plain(ending, 8).to_ascii_lowercase()),
    }
}

/// A place saved somewhere else takes its files along. What the new folder
/// already has by that name stays as it is.
pub fn copy(from: &Path, to: &Path) -> io::Result<()> {
    if from == to {
        return Ok(());
    }
    let names = list(from);
    if names.is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(to)?;
    for name in names {
        if !to.join(&name).exists() {
            std::fs::copy(from.join(&name), to.join(&name))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let name = format!("rbx_assets_beside_{name}_{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn a_file_is_there_once_and_never_written_over() {
        let at = folder("add");
        assert_eq!(add(&at, "My song!.OGG", b"one").unwrap(), "My_song_.ogg");
        assert_eq!(add(&at, "My song!.ogg", b"one").unwrap(), "My_song_.ogg");
        assert_eq!(add(&at, "My song!.ogg", b"two").unwrap(), "My_song_-2.ogg");
        assert_eq!(add(&at, "../été/.png", b"x").unwrap(), "____t__.png");
        assert_eq!(add(&at, "???", b"x").unwrap(), "asset");
        assert_eq!(std::fs::read(at.join("My_song_.ogg")).unwrap(), b"one");
        assert_eq!(list(&at).len(), 4);
        let other = folder("copy");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("asset"), b"kept").unwrap();
        copy(&at, &other).unwrap();
        assert_eq!(list(&other), list(&at));
        assert_eq!(std::fs::read(other.join("asset")).unwrap(), b"kept");
        let _ = std::fs::remove_dir_all(at);
        let _ = std::fs::remove_dir_all(other);
    }

    #[test]
    fn a_name_never_leaves_the_folder() {
        let named = |uri: &str| {
            let reference = AssetRef::parse(uri).unwrap();
            name_of(&reference).map(str::to_owned)
        };
        assert_eq!(named("rbxasset://local/a.png").as_deref(), Some("a.png"));
        for uri in [
            "rbxasset://local/../a.png",
            "rbxasset://local/..",
            "rbxasset://local/",
            "rbxasset://local/b\\a.png",
            "rbxasset://local/C:a.png",
            "rbxasset://textures/a.png",
            "rbxassetid://1",
        ] {
            assert_eq!(named(uri), None, "{uri}");
        }
        assert_eq!(name_of(&reference("a.png")), Some("a.png"));
    }
}
