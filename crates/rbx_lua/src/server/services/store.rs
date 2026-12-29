//! The data behind a Local Run's DataStores and its purchases: every
//! store's keys with all their versions, and what each user owns. One per
//! universe, kept in a JSON file per place when the run has one (written
//! after every change) or in memory only.
//!
//! Values are stored as the JSON text the Luau side encoded; the Luau side
//! keeps the API's rules (key and value limits, budgets, errors).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// A bucket's name in the map: `d` or `o` (ordered), the store's name and
/// its scope, separated by `\u{1}`.
const SEP: char = '\u{1}';

#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Data {
    #[serde(default)]
    stores: BTreeMap<String, Bucket>,
    /// User id → `pass:<id>` / `asset:<id>` / `product:<id>` items.
    #[serde(default)]
    owned: BTreeMap<String, BTreeSet<String>>,
    /// The last version number handed out.
    #[serde(default)]
    serial: u64,
    #[serde(skip)]
    file: Option<PathBuf>,
    /// Written when `unsaved` is asked, not on every change.
    #[serde(skip)]
    later: bool,
    #[serde(skip)]
    changed: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Bucket {
    created: i64,
    updated: i64,
    keys: BTreeMap<String, Vec<Version>>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Version {
    pub id: String,
    /// Unix milliseconds.
    pub created: i64,
    pub deleted: bool,
    /// The JSON text; `None` for a deletion.
    pub value: Option<String>,
    /// JSON arrays/objects as the Luau side encoded them.
    pub users: String,
    pub meta: String,
    /// When the key was made, once the versions before this one are gone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    made: Option<i64>,
}

/// A key's current state, as `GetAsync` and friends report it.
pub(crate) struct Entry {
    pub version: Version,
    /// When the key was first written (since it was last deleted).
    pub created: i64,
}

impl Data {
    /// The store kept in `file`, empty when there is none yet or it can't
    /// be read (what is there is then kept beside it, as `.damaged`);
    /// written back there after every change, or with `later` when
    /// [`Data::unsaved`] is written by whoever asked.
    pub fn open(file: Option<PathBuf>, later: bool) -> Data {
        let bytes = file.as_deref().and_then(|f| std::fs::read(f).ok());
        let mut data = Data::default();
        if let (Some(file), Some(bytes)) = (&file, bytes) {
            match serde_json::from_slice(&bytes) {
                Ok(read) => data = read,
                Err(_) => {
                    let _ = std::fs::copy(file, file.with_extension("damaged"));
                }
            }
        }
        data.file = file;
        data.later = later;
        data
    }

    pub fn readable(bytes: &[u8]) -> Result<(), String> {
        let read = serde_json::from_slice::<Data>(bytes);
        read.map(|_| ()).map_err(|error| error.to_string())
    }

    /// The file's new contents, when something changed since the last time
    /// this was asked.
    pub fn unsaved(&mut self) -> Option<Vec<u8>> {
        let changed = std::mem::take(&mut self.changed);
        changed.then(|| serde_json::to_vec(self).ok()).flatten()
    }

    /// What [`Data::unsaved`] gave could not be written.
    pub fn keep_unsaved(&mut self) {
        self.changed = true;
    }

    fn save(&mut self) {
        if self.later {
            self.changed = true;
            return;
        }
        let Some(file) = &self.file else { return };
        let Ok(text) = serde_json::to_vec(self) else {
            return;
        };
        let _ = write_whole(file, &text, false);
    }

    /// Whether every change is written as it is made.
    pub fn writes_itself(&self) -> bool {
        !self.later
    }

    /// Writes everything, and waits for the disk to have it.
    pub fn settle(&self) -> std::io::Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        write_whole(file, &serde_json::to_vec(self)?, true)
    }

    /// Takes `kept`'s stores and purchases, keeping this store's own file,
    /// which it writes.
    pub fn restore(&mut self, kept: &Data) {
        self.stores = kept.stores.clone();
        self.owned = kept.owned.clone();
        self.serial = kept.serial;
        self.save();
    }

    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    /// The current entry for `key`, `None` when it has no value.
    pub fn get(&self, bucket: &str, key: &str) -> Option<Entry> {
        let versions = self.stores.get(bucket)?.keys.get(key)?;
        let last = versions.last().filter(|v| !v.deleted)?;
        Some(Entry {
            version: last.clone(),
            created: since_deleted(versions),
        })
    }

    /// The version named `id`, whether it's current or not.
    pub fn version(&self, bucket: &str, key: &str, id: &str) -> Option<Entry> {
        let versions = self.stores.get(bucket)?.keys.get(key)?;
        let at = versions.iter().position(|v| v.id == id)?;
        Some(Entry {
            version: versions[at].clone(),
            created: since_deleted(&versions[..=at]),
        })
    }

    /// The version that was current at `time` (Unix ms).
    pub fn version_at(&self, bucket: &str, key: &str, time: i64) -> Option<Entry> {
        let versions = self.stores.get(bucket)?.keys.get(key)?;
        let at = versions.iter().rposition(|v| v.created <= time)?;
        Some(Entry {
            version: versions[at].clone(),
            created: since_deleted(&versions[..=at]),
        })
    }

    pub fn versions(&self, bucket: &str, key: &str) -> Vec<Version> {
        self.stores
            .get(bucket)
            .and_then(|b| b.keys.get(key))
            .cloned()
            .unwrap_or_default()
    }

    fn next_id(&mut self, now: i64) -> String {
        self.serial += 1;
        let ticks = (now.max(0) as u64) * 10_000;
        format!("{ticks:016X}.{:010}.{ticks:016X}.01", self.serial)
    }

    /// Writes a new version of `key` (`value: None` deletes it) and returns
    /// the entry it makes.
    pub fn put(
        &mut self,
        bucket: &str,
        key: &str,
        value: Option<String>,
        users: String,
        meta: String,
        now: i64,
    ) -> Entry {
        let id = self.next_id(now);
        let store = self.stores.entry(bucket.to_owned()).or_insert(Bucket {
            created: now,
            updated: now,
            keys: BTreeMap::new(),
        });
        store.updated = now;
        let versions = store.keys.entry(key.to_owned()).or_default();
        // Two writes in the same millisecond still go in order.
        let created = versions.last().map_or(now, |v| v.created.max(now));
        if self.later {
            prune(versions, now);
        }
        versions.push(Version {
            id,
            created,
            deleted: value.is_none(),
            value,
            users,
            meta,
            made: None,
        });
        let entry = Entry {
            version: versions.last().cloned().expect("just pushed"),
            created: since_deleted(versions),
        };
        self.save();
        entry
    }

    /// Deletes one version; `false` when there is no such version or it's
    /// the current one (Roblox keeps the current version).
    pub fn remove_version(&mut self, bucket: &str, key: &str, id: &str) -> bool {
        let Some(versions) = self
            .stores
            .get_mut(bucket)
            .and_then(|b| b.keys.get_mut(key))
        else {
            return false;
        };
        let Some(at) = versions.iter().position(|v| v.id == id) else {
            return false;
        };
        if at + 1 == versions.len() {
            return false;
        }
        versions.remove(at);
        self.save();
        true
    }

    /// Key names in a store (every scope's, as `scope/key`, for
    /// `scope: None`) starting with `prefix`, sorted.
    pub fn keys(
        &self,
        name: &str,
        scope: Option<&str>,
        prefix: &str,
        deleted: bool,
    ) -> Vec<String> {
        let mut out = Vec::new();
        for (bucket, store) in &self.stores {
            let mut parts = bucket.split(SEP);
            let (Some("d"), Some(n), Some(s)) = (parts.next(), parts.next(), parts.next()) else {
                continue;
            };
            if n != name || scope.is_some_and(|want| want != s) {
                continue;
            }
            for (key, versions) in &store.keys {
                if !deleted && versions.last().is_none_or(|v| v.deleted) {
                    continue;
                }
                let full = if scope.is_some() {
                    key.clone()
                } else {
                    format!("{s}/{key}")
                };
                if full.starts_with(prefix) {
                    out.push(full);
                }
            }
        }
        out.sort();
        out
    }

    /// The (non-ordered) stores whose name starts with `prefix`: name,
    /// created and updated (Unix ms), sorted by name.
    pub fn stores(&self, prefix: &str) -> Vec<(String, i64, i64)> {
        let mut out: BTreeMap<String, (i64, i64)> = BTreeMap::new();
        for (bucket, store) in &self.stores {
            let mut parts = bucket.split(SEP);
            let (Some("d"), Some(name)) = (parts.next(), parts.next()) else {
                continue;
            };
            if !name.starts_with(prefix) {
                continue;
            }
            let times = out
                .entry(name.to_owned())
                .or_insert((store.created, store.updated));
            times.0 = times.0.min(store.created);
            times.1 = times.1.max(store.updated);
        }
        out.into_iter().map(|(n, (c, u))| (n, c, u)).collect()
    }

    /// Every current entry of an ordered store: key and JSON value.
    pub fn entries(&self, bucket: &str) -> Vec<(String, String)> {
        let Some(store) = self.stores.get(bucket) else {
            return Vec::new();
        };
        store
            .keys
            .iter()
            .filter_map(|(key, versions)| {
                let last = versions.last().filter(|v| !v.deleted)?;
                Some((key.clone(), last.value.clone()?))
            })
            .collect()
    }

    /// Whether `text` is in a key there is, or in what it holds.
    pub fn mentions(&self, text: &str) -> bool {
        let buckets = self.stores.values();
        let mut keys = buckets.flat_map(|bucket| &bucket.keys);
        keys.any(|(key, versions)| {
            let last = versions.last().filter(|version| !version.deleted);
            last.is_some_and(|last| {
                let value = last.value.as_deref().unwrap_or_default();
                key.contains(text) || value.contains(text) || last.users.contains(text)
            })
        })
    }

    pub fn owns(&self, user: i64, item: &str) -> bool {
        self.owned
            .get(&user.to_string())
            .is_some_and(|items| items.contains(item))
    }

    pub fn grant(&mut self, user: i64, item: &str) {
        self.owned
            .entry(user.to_string())
            .or_default()
            .insert(item.to_owned());
        self.save();
    }

    pub fn revoke(&mut self, user: i64, item: &str) {
        if let Some(items) = self.owned.get_mut(&user.to_string()) {
            items.remove(item);
            self.save();
        }
    }
}

/// Writes `file` in one go: whoever reads it, and whatever happens
/// meanwhile, it is the old one or the new one. `sync` also waits for the
/// disk to have it.
pub(super) fn write_whole(file: &Path, bytes: &[u8], sync: bool) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let partial = file.with_extension("partial");
    let mut out = std::fs::File::create(&partial)?;
    std::io::Write::write_all(&mut out, bytes)?;
    if sync {
        out.sync_all()?;
    }
    drop(out);
    std::fs::rename(&partial, file)
}

/// Before a write: Roblox keeps one version for each hour a key was
/// written in, for 30 days after another took its place.
fn prune(versions: &mut Vec<Version>, now: i64) {
    const HOUR: i64 = 3_600_000;
    const KEPT: i64 = 30 * 24 * HOUR;
    let hour = |v: &Version| v.created.div_euclid(HOUR);
    let last = versions
        .last()
        .is_some_and(|v| hour(v) == now.div_euclid(HOUR));
    // A key that was deleted keeps the mark of it: `since_deleted` looks
    // for it to tell when the key was made.
    if last && versions.last().is_some_and(|v| !v.deleted) && versions.len() > 1 {
        versions.pop();
    }
    let kept = |i: usize, all: &[Version]| match all.get(i + 1) {
        Some(next) => now - next.created <= KEPT,
        None => true,
    };
    let from = (0..versions.len()).find(|&i| kept(i, versions));
    let from = from.unwrap_or(0);
    if from > 0 && !versions[from].deleted && !versions[from - 1].deleted {
        versions[from].made = Some(since_deleted(&versions[..=from]));
    }
    versions.drain(..from);
}

/// When the run of versions ending the slice started: the first version
/// after the last deletion before the end.
fn since_deleted(versions: &[Version]) -> i64 {
    let end = versions.len().saturating_sub(1);
    let start = versions[..end]
        .iter()
        .rposition(|v| v.deleted)
        .map_or(0, |i| i + 1);
    versions
        .get(start)
        .map_or(0, |v| v.made.unwrap_or(v.created))
}

pub(crate) fn bucket(ordered: bool, name: &str, scope: &str) -> String {
    format!("{}{SEP}{name}{SEP}{scope}", if ordered { "o" } else { "d" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_keys_and_persistence() {
        let dir = std::env::temp_dir().join(format!("rbx_lua_store_{}", std::process::id()));
        let file = dir.join("place.json");
        let b = bucket(false, "Coins", "global");
        {
            let mut data = Data::open(Some(file.clone()), false);
            let first = data.put(&b, "k", Some("1".into()), "[]".into(), "{}".into(), 1000);
            data.put(&b, "k", Some("2".into()), "[]".into(), "{}".into(), 2000);
            assert_eq!(
                data.get(&b, "k").unwrap().version.value.as_deref(),
                Some("2")
            );
            assert_eq!(data.get(&b, "k").unwrap().created, 1000);
            assert_eq!(
                data.version(&b, "k", &first.version.id)
                    .unwrap()
                    .version
                    .value
                    .as_deref(),
                Some("1")
            );
            assert_eq!(
                data.version_at(&b, "k", 1500)
                    .unwrap()
                    .version
                    .value
                    .as_deref(),
                Some("1")
            );
            data.put(&b, "gone", None, "[]".into(), "{}".into(), 3000);
            data.grant(5, "pass:7");
        }
        let data = Data::open(Some(file), false);
        assert_eq!(data.keys("Coins", Some("global"), "", false), vec!["k"]);
        assert_eq!(
            data.keys("Coins", None, "glo", true),
            vec!["global/gone", "global/k"]
        );
        assert!(data.get(&b, "gone").is_none());
        assert!(data.owns(5, "pass:7"));
        assert_eq!(data.stores("Co").len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_long_running_server_keeps_a_version_an_hour_for_a_month() {
        let mut data = Data::open(None, true);
        let b = bucket(false, "Coins", "global");
        let minute = 60_000;
        let mut put = |at: i64| {
            data.put(&b, "k", Some("1".into()), "[]".into(), "{}".into(), at);
            data.versions(&b, "k").len()
        };
        // Autosaves, every minute for two hours.
        for at in 0..119 {
            put(at * minute);
        }
        assert_eq!(put(119 * minute), 3, "the first, and one for each hour");
        assert_eq!(put(40 * 24 * 60 * minute), 2);
        assert_eq!(data.get(&b, "k").unwrap().created, 0, "made on day one");
        assert!(data.unsaved().is_some() && data.unsaved().is_none());
    }
}
