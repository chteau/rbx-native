//! Classic `rbxasset://` paths no content package holds any more.
//!
//! The gear and hats of 2008-era places name files such as
//! `rbxasset://fonts/sword.mesh` or `rbxasset://sounds/swordlunge.wav`. No
//! Studio or client package on `setup.rbxcdn.com` has carried them for years
//! (checked back to 2021 builds, older ones are purged): Roblox uploaded
//! each one as a public asset from its own account (user 1), and the
//! asset's description is the old path, `\fonts\sword.mesh`.
//!
//! Those uploads sit in short runs of ids, so `scripts/legacy-content-scan.py`
//! walked them through the public economy asset details and wrote path → id
//! to [`SHIPPED`] (ids only, the bytes are fetched at run time). A path is
//! looked up there first.
//!
//! A path the list doesn't have is looked up on the Creator Store search,
//! filtered to assets by Roblox, and a candidate only counts once its
//! economy details say Roblox made it and its description is that path. The
//! answer is kept beside the cached packages as [`FILE`], so a path is
//! searched once, ever, and an offline run never needs the search. A path
//! nothing matched is searched again on the next run, at most once per run.
//! The search only indexes some asset types (sounds yes, Mesh and Image
//! no), which is why the list exists.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use serde_json::Value;

const FILE: &str = "legacy-content-ids.tsv";
/// `path<TAB>id<TAB>type` lines, `#` comments; see the file's header.
const SHIPPED: &str = include_str!("legacy/content_ids.tsv");
const SEARCH: &str = "https://apis.roblox.com/toolbox-service/v1/marketplace";
const DETAILS: &str = "https://economy.roblox.com/v2/assets";
const ROBLOX_USER: u64 = 1;
/// Search hits checked per query: the right one, when the search has it,
/// comes first or close to it.
const CHECKED_PER_QUERY: usize = 10;

/// Roblox could not be asked (offline, network down, rate limited past the
/// retries), as opposed to asked with no match.
#[derive(Debug)]
pub(crate) struct Unreachable;

/// `Ok(None)` for an answer that is not a hit (a 4xx, a deleted asset).
pub(crate) type Get<'a> = dyn FnMut(&str) -> Result<Option<Value>, Unreachable> + 'a;

/// Path to asset id, cached on disk, plus the paths already searched this
/// run.
pub(crate) struct LegacyIds {
    file: PathBuf,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    known: Option<HashMap<String, u64>>,
    searched: HashSet<String>,
}

impl LegacyIds {
    pub(crate) fn new(dir: PathBuf) -> Self {
        Self {
            file: dir.join(FILE),
            state: Mutex::default(),
        }
    }

    /// The asset standing in for `path`: from the file, else through
    /// `search` once per run. A search that could not reach Roblox doesn't
    /// count, so going back online retries it.
    pub(crate) fn id_for(
        &self,
        path: &str,
        search: impl FnOnce(&str) -> Result<Option<u64>, Unreachable>,
    ) -> Option<u64> {
        let key = normalize(path);
        if let Some(id) = shipped_id(&key) {
            return Some(id);
        }
        {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let known = state.known.get_or_insert_with(|| {
                std::fs::read_to_string(&self.file)
                    .map(|text| parse(&text))
                    .unwrap_or_default()
            });
            if let Some(id) = known.get(&key) {
                return Some(*id);
            }
            if !state.searched.insert(key.clone()) {
                return None;
            }
        }
        // Unlocked: a search can sit in a rate-limit backoff, and paths
        // already known shouldn't wait on it.
        let found = search(&key);
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        match found {
            Ok(Some(id)) => {
                let known = state.known.get_or_insert_with(HashMap::new);
                known.insert(key, id);
                let _ = crate::native::write_atomic(&self.file, format(known).as_bytes());
                Some(id)
            }
            Ok(None) => None,
            Err(Unreachable) => {
                state.searched.remove(&key);
                None
            }
        }
    }
}

/// Whether `id` is one of Roblox's own uploads of a classic content file.
pub(crate) fn is_shipped_upload(id: u64) -> bool {
    static IDS: OnceLock<HashSet<u64>> = OnceLock::new();
    IDS.get_or_init(|| parse(SHIPPED).into_values().collect())
        .contains(&id)
}

/// The id [`SHIPPED`] has for the normalized `key`.
fn shipped_id(key: &str) -> Option<u64> {
    static LIST: OnceLock<HashMap<String, u64>> = OnceLock::new();
    LIST.get_or_init(|| {
        parse(SHIPPED)
            .into_iter()
            .map(|(path, id)| (normalize(&path), id))
            .collect()
    })
    .get(key)
    .copied()
}

/// [`search_with`] over HTTP.
pub(crate) fn search_catalog(path: &str) -> Result<Option<u64>, Unreachable> {
    search_with(path, &mut get_json)
}

/// The Roblox asset whose description is `path`, searched by file name,
/// then by the path in both slash styles, in the store category its file
/// type would be in.
pub(crate) fn search_with(path: &str, get: &mut Get) -> Result<Option<u64>, Unreachable> {
    let key = normalize(path);
    let file = key.rsplit('/').next().unwrap_or(&key);
    let queries = [
        file.to_string(),
        format!("\\{}", key.replace('/', "\\")),
        key.clone(),
    ];
    let category = category(file);
    let mut checked = HashSet::new();
    for query in queries {
        let url = format!(
            "{SEARCH}/{category}?keyword={}&creatorTargetId={ROBLOX_USER}&creatorType=1&limit={CHECKED_PER_QUERY}",
            encode(&query)
        );
        let Some(found) = get(&url)? else {
            continue;
        };
        let ids = found["data"].as_array().into_iter().flatten();
        for id in ids.filter_map(|hit| hit["id"].as_u64()) {
            if !checked.insert(id) {
                continue;
            }
            if let Some(details) = get(&format!("{DETAILS}/{id}/details"))? {
                if is_roblox_upload_of(&details, &key) {
                    return Ok(Some(id));
                }
            }
        }
    }
    Ok(None)
}

/// Whether economy `details` are of an asset the Roblox account made with
/// `key` as its description.
fn is_roblox_upload_of(details: &Value, key: &str) -> bool {
    let creator = &details["Creator"];
    creator["Id"].as_u64() == Some(ROBLOX_USER)
        && creator["CreatorType"] == "User"
        && details["Description"]
            .as_str()
            .is_some_and(|description| normalize(description) == key)
}

/// The toolbox's category ids: Audio, Decal, MeshPart.
fn category(file: &str) -> u32 {
    match file.rsplit('.').next() {
        Some("wav" | "mp3" | "ogg") => 3,
        Some("png" | "jpg" | "jpeg" | "tga" | "bmp" | "dds") => 13,
        _ => 40,
    }
}

/// Case-blind and separator-blind, like Studio on Windows.
fn normalize(path: &str) -> String {
    path.trim()
        .replace('\\', "/")
        .trim_start_matches('/')
        .to_ascii_lowercase()
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn format(known: &HashMap<String, u64>) -> String {
    let mut lines: Vec<String> = known
        .iter()
        .map(|(path, id)| format!("{path}\t{id}\n"))
        .collect();
    lines.sort();
    lines.concat()
}

fn parse(text: &str) -> HashMap<String, u64> {
    text.lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let mut columns = line.split('\t');
            let (path, id) = (columns.next()?, columns.next()?);
            Some((path.to_string(), id.parse().ok()?))
        })
        .collect()
}

/// A GET as JSON, backing off on HTTP 429 (2, 4, then 8 s). Offline,
/// `rbx_net`'s gate refuses it at once.
#[cfg(not(target_arch = "wasm32"))]
fn get_json(url: &str) -> Result<Option<Value>, Unreachable> {
    for attempt in 0..4 {
        match rbx_net::agent().get(url).call() {
            Ok(mut response) => {
                let text = response
                    .body_mut()
                    .read_to_string()
                    .map_err(|_| Unreachable)?;
                return Ok(serde_json::from_str(&text).ok());
            }
            Err(ureq::Error::StatusCode(429)) if attempt < 3 => {
                std::thread::sleep(std::time::Duration::from_secs(2 << attempt));
            }
            Err(ureq::Error::StatusCode(status)) if status != 429 && status < 500 => {
                return Ok(None)
            }
            Err(_) => return Err(Unreachable),
        }
    }
    Err(Unreachable)
}

#[cfg(target_arch = "wasm32")]
fn get_json(_url: &str) -> Result<Option<Value>, Unreachable> {
    Err(Unreachable)
}

#[cfg(test)]
mod tests;
