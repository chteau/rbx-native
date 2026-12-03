//! Roblox's newest API dump, so a build that shipped months ago still knows
//! the classes, members and enum items a place or script uses today.
//!
//! At startup the dump the last run downloaded goes to the reflection
//! database before anything builds it (`rbx_reflection`'s `overlay`
//! merges it over the bundled one, additively). Then, on its own thread
//! and at most once a day, the current Studio release is asked for, from
//! the same URLs the daily `sync-api-dump` workflow reads; a release this
//! cache doesn't have yet is downloaded, checked and cached. It applies to
//! this session only if nothing has built the database yet, otherwise from
//! the next start: a running session never sees its classes change.
//!
//! Offline mode skips the check, and every request goes through `rbx_net`.
//! Turning it off in Settings skips both the check and the cached dump, so
//! the next start runs on the bundled one alone.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use rbx_reflection::ReflectionDatabase;

/// What the Studio bootstrapper itself reads for the current release.
pub(crate) const VERSION_URL: &str =
    "https://clientsettingscdn.roblox.com/v2/client-version/WindowsStudio64";
const DUMP_BASE: &str = "https://setup.rbxcdn.com";
const EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// The dump is about 7 MB, past `ureq`'s default body limit.
const MAX_BODY: u64 = 64 * 1024 * 1024;

const DUMP: &str = "API-Dump.json";
const VERSION: &str = "version";
/// Touched on every check, so its age is the time since the last one.
const CHECKED: &str = "checked";

/// Where the two requests go; tests point them at a local server.
struct Endpoints<'a> {
    version: &'a str,
    dump_base: &'a str,
}

const ROBLOX: Endpoints<'static> = Endpoints {
    version: VERSION_URL,
    dump_base: DUMP_BASE,
};

fn dir() -> Option<PathBuf> {
    rbx_assets::cache_root().map(|root| root.join("api-dump"))
}

/// Hands the reflection database the cached dump, then checks Roblox for
/// a newer one off this thread. Call before anything reads the database.
pub(crate) fn startup() {
    if !crate::updater::api_dump() {
        return;
    }
    let Some(dir) = dir() else { return };
    if let Some((json, version)) = cached(&dir) {
        ReflectionDatabase::install_overlay(json, version);
    }
    if rbx_net::is_offline() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("api dump".to_owned())
        .spawn(move || match refresh(&ROBLOX, &dir, SystemTime::now()) {
            Ok(Some((json, version))) => {
                let when = if ReflectionDatabase::install_overlay(json, version.clone()) {
                    "this session"
                } else {
                    "the next start"
                };
                eprintln!("rbxstudio: downloaded the Roblox API dump for {version}, it applies from {when}");
            }
            Ok(None) => {}
            Err(error) => eprintln!("rbxstudio: could not update the Roblox API dump: {error}"),
        });
}

/// The cached dump and the release it came from.
fn cached(dir: &Path) -> Option<(String, String)> {
    let version = fs::read_to_string(dir.join(VERSION)).ok()?;
    let json = fs::read_to_string(dir.join(DUMP)).ok()?;
    Some((json, version.trim().to_owned()))
}

/// Downloads the current release's dump into `dir` when the last check is a
/// day old and that release isn't the cached one: `Some` with the dump and
/// its release when it did. Blocking.
fn refresh(
    endpoints: &Endpoints,
    dir: &Path,
    now: SystemTime,
) -> Result<Option<(String, String)>, String> {
    let checked = dir.join(CHECKED);
    let last = fs::metadata(&checked).and_then(|meta| meta.modified());
    // A stamp slightly ahead of `now` is as recent; one far ahead is a
    // clock that was wrong, and must not hold checks off for good.
    let age = |last| match now.duration_since(last) {
        Ok(age) => age,
        Err(ahead) => ahead.duration(),
    };
    if last.is_ok_and(|last| age(last) < EVERY) {
        return Ok(None);
    }
    let version = studio_version(endpoints.version)?;
    fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    fs::write(&checked, &version).map_err(|error| error.to_string())?;
    if cached(dir).is_some_and(|(_, cached)| cached == version) {
        return Ok(None);
    }
    let url = format!("{}/{version}-API-Dump.json", endpoints.dump_base);
    let mut json = get(&url)?;
    ReflectionDatabase::from_json_str(&json)
        .map_err(|error| error.to_string())
        .and_then(|dump| dump.check_whole())
        .map_err(|error| format!("{version}'s dump looks wrong, kept the cached one: {error}"))?;
    // The full dump spells each property's default, what a member this
    // build doesn't know reads and saves as; it also lists hidden members
    // the plain one leaves out, so only its defaults are taken.
    if let Ok(full) = get(&format!(
        "{}/{version}-Full-API-Dump.json",
        endpoints.dump_base
    )) {
        if let Ok(with) = with_defaults(&json, &full) {
            json = with;
        }
    }
    // Renamed into place so a reader never sees half a file.
    let partial = dir.join(format!("{DUMP}.{}.partial", std::process::id()));
    fs::write(&partial, &json).map_err(|error| error.to_string())?;
    fs::rename(&partial, dir.join(DUMP)).map_err(|error| error.to_string())?;
    fs::write(dir.join(VERSION), &version).map_err(|error| error.to_string())?;
    Ok(Some((json, version)))
}

/// `dump` with each property's `Default` from `full`, the same release's
/// `Full-API-Dump.json`.
fn with_defaults(dump: &str, full: &str) -> serde_json::Result<String> {
    use serde_json::Value;
    let full: Value = serde_json::from_str(full)?;
    let mut defaults = std::collections::HashMap::new();
    for class in full["Classes"].as_array().into_iter().flatten() {
        for member in class["Members"].as_array().into_iter().flatten() {
            if let (Some(name), Some(default)) = (member["Name"].as_str(), member.get("Default")) {
                defaults.insert((class["Name"].as_str(), name), default.clone());
            }
        }
    }
    let mut dump: Value = serde_json::from_str(dump)?;
    for class in dump["Classes"].as_array_mut().into_iter().flatten() {
        let class_name = class["Name"].as_str().map(str::to_owned);
        for member in class["Members"].as_array_mut().into_iter().flatten() {
            let key = (
                class_name.as_deref(),
                member["Name"].as_str().unwrap_or_default(),
            );
            if let Some(default) = defaults.get(&key).cloned() {
                member["Default"] = default;
            }
        }
    }
    serde_json::to_string(&dump)
}

fn get(url: &str) -> Result<String, String> {
    let agent: ureq::Agent = rbx_net::config()
        .timeout_global(Some(Duration::from_secs(60)))
        .build()
        .into();
    agent
        .get(url)
        .call()
        .map_err(|error| error.to_string())?
        .body_mut()
        .with_config()
        .limit(MAX_BODY)
        .read_to_string()
        .map_err(|error| error.to_string())
}

/// The current Studio release, `version-…`.
pub(crate) fn studio_version(url: &str) -> Result<String, String> {
    let reply = client_version(url)?;
    match reply["clientVersionUpload"].as_str() {
        Some(version) if version.starts_with("version-") => Ok(version.to_owned()),
        _ => Err(format!("unexpected Studio version reply: {reply}")),
    }
}

/// The current Studio release's number, `0.749.0.7491426`.
pub(crate) fn studio_release(url: &str) -> Result<String, String> {
    let reply = client_version(url)?;
    match reply["version"].as_str() {
        Some(version) if version.starts_with("0.") => Ok(version.to_owned()),
        _ => Err(format!("unexpected Studio version reply: {reply}")),
    }
}

fn client_version(url: &str) -> Result<serde_json::Value, String> {
    serde_json::from_str(&get(url)?).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests;
