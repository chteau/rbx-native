//! What every server of one universe shares, and how it is kept on disk.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError, Weak};

use super::{memory::Memory, store, Services};

pub(super) struct Universe {
    pub data: Mutex<store::Data>,
    pub bus: Mutex<Bus>,
    pub memory: Mutex<Memory>,
    /// Held while the files are written: who comes second knows then that
    /// the first is done.
    writing: Mutex<()>,
}

#[derive(Default)]
pub(super) struct Bus {
    pub next: u64,
    pub messages: Vec<(u64, String, String, f64)>,
}

static UNIVERSES: LazyLock<Mutex<HashMap<String, Weak<Universe>>>> = LazyLock::new(Mutex::default);

pub(super) fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The memory stores' file, beside the DataStores'.
fn memory_file(data: &Path) -> PathBuf {
    data.with_extension("memory.json")
}

pub(super) fn universe(config: &Services) -> Arc<Universe> {
    let fresh = || {
        let memory = config.data_file.as_deref().filter(|_| config.rooms);
        let memory = memory
            .and_then(|data| std::fs::read(memory_file(data)).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        Arc::new(Universe {
            data: Mutex::new(store::Data::open(config.data_file.clone(), config.rooms)),
            bus: Mutex::default(),
            memory: Mutex::new(memory.unwrap_or_default()),
            writing: Mutex::default(),
        })
    };
    let Some(key) = &config.universe else {
        return fresh();
    };
    let mut all = lock(&UNIVERSES);
    all.retain(|_, u| u.strong_count() > 0);
    if let Some(found) = all.get(key).and_then(Weak::upgrade) {
        let same_file = lock(&found.data).file().map(PathBuf::from) == config.data_file;
        if same_file {
            return found;
        }
    }
    let made = fresh();
    all.insert(key.clone(), Arc::downgrade(&made));
    made
}

impl Universe {
    /// Writes what changed since the last time, for rooms.
    fn save(&self) -> io::Result<()> {
        let _writing = lock(&self.writing);
        let (file, text) = {
            let mut data = lock(&self.data);
            let Some(file) = data.file().map(PathBuf::from) else {
                return Ok(());
            };
            (file, data.unsaved())
        };
        if let Some(text) = text {
            if let Err(error) = store::write_whole(&file, &text, true) {
                lock(&self.data).keep_unsaved();
                return Err(error);
            }
        }
        let mut memory = lock(&self.memory);
        if std::mem::take(&mut memory.changed) {
            let text = serde_json::to_vec(&*memory)?;
            drop(memory);
            if let Err(error) = store::write_whole(&memory_file(&file), &text, true) {
                lock(&self.memory).changed = true;
                return Err(error);
            }
        }
        Ok(())
    }
}

impl Drop for Universe {
    fn drop(&mut self) {
        let _ = self.save();
    }
}

/// Writes the DataStores and memory stores the rooms of this process
/// changed ([`Services::rooms`]). Takes as long as the disk does: not for a
/// room's own thread.
pub fn save_stores() -> io::Result<()> {
    let all: Vec<_> = lock(&UNIVERSES)
        .values()
        .filter_map(Weak::upgrade)
        .collect();
    all.iter().try_for_each(|universe| universe.save())
}

/// Has the disk hold everything the DataStores say now, whether it is
/// written on every change or not. For what must not be forgotten once
/// somebody else was told: a purchase that was given.
pub fn settle_stores() -> io::Result<()> {
    let all: Vec<_> = lock(&UNIVERSES)
        .values()
        .filter_map(Weak::upgrade)
        .collect();
    all.iter().try_for_each(|universe| {
        let data = lock(&universe.data);
        if data.writes_itself() {
            return data.settle();
        }
        drop(data);
        universe.save()
    })
}

/// Whether the DataStores in `file` can be read, for a server to look
/// before it starts over with nothing.
pub fn check_stores(file: &Path) -> Result<(), String> {
    match std::fs::read(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.to_string()),
        Ok(bytes) => store::Data::readable(&bytes),
    }
}

/// Whether any DataStore of this process has something under `user`'s
/// number: a key with it in, as scripts usually name them, or a value.
pub fn stores_mention(user: i64) -> bool {
    let all: Vec<_> = lock(&UNIVERSES)
        .values()
        .filter_map(Weak::upgrade)
        .collect();
    let number = user.to_string();
    all.iter()
        .any(|universe| lock(&universe.data).mentions(&number))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rooms(file: &Path) -> Services {
        Services {
            universe: Some(file.display().to_string()),
            data_file: Some(file.to_owned()),
            rooms: true,
            ..Services::default()
        }
    }

    #[test]
    fn rooms_share_stores_and_find_them_after_a_restart() {
        let dir = std::env::temp_dir().join(format!("rbx_lua_rooms_{}", std::process::id()));
        let file = dir.join("data.json");
        let bucket = store::bucket(false, "Coins", "global");
        {
            let (one, two) = (universe(&rooms(&file)), universe(&rooms(&file)));
            assert!(Arc::ptr_eq(&one, &two));
            let mut data = lock(&one.data);
            data.put(&bucket, "k", Some("1".into()), "[]".into(), "{}".into(), 5);
            drop(data);
            let args = ["m", "k", "2"].map(serde_json::Value::from);
            let more = [serde_json::json!(600), serde_json::Value::Null];
            let set = [&args[..], &more[..]].concat();
            lock(&two.memory).call("map_set", &set).unwrap();
            assert!(!file.exists(), "nobody asked for it yet");
            save_stores().unwrap();
            assert!(file.exists());
            assert!(lock(&one.data).unsaved().is_none(), "nothing new");
        }
        let again = universe(&rooms(&file));
        let entry = lock(&again.data).get(&bucket, "k").unwrap();
        assert_eq!(entry.version.value.as_deref(), Some("1"));
        assert!(!lock(&again.data).mentions("4503599627370497"));
        let key = "player_4503599627370497";
        lock(&again.data).put(&bucket, key, Some("1".into()), "[]".into(), "{}".into(), 5);
        assert!(stores_mention(4_503_599_627_370_497));
        let args = ["m", "k"].map(serde_json::Value::from);
        let item = lock(&again.memory).call("map_get", &args).unwrap();
        assert_eq!(item["value"], "2");
        assert_eq!(check_stores(&file), Ok(()));
        std::fs::write(&file, "{\"stores\": {").unwrap();
        assert!(check_stores(&file).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
