//! The services' side of a Local Run snapshot: a copy of the DataStores
//! (and test purchases) and of the MemoryStores, put back on restore.
//!
//! The DataStores are plain data on this side, so a snapshot holds a copy.
//! The MemoryStores live in the server VM's own module, so the module keeps
//! its copy itself, under the snapshot's name, and dies with the VM.

use mlua::Function;

use super::{loaded, store::Data};
use crate::server::ServerVm;

const MEMORY_STORE: &str = "MemoryStoreService";

/// What a snapshot keeps of the DataStores; `None` while the run uses the
/// experience's real ones, which no snapshot can put back.
pub struct Stores {
    data: Option<Data>,
}

/// What a restore put back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoresRestored {
    /// The DataStores and test purchases (not when they are the
    /// experience's real ones).
    pub data_stores: bool,
    /// The MemoryStores this server keeps itself: all of them, or only the
    /// hash maps when sorted maps and queues are the experience's real ones.
    pub memory_stores: bool,
    /// Sorted maps and queues are the experience's real ones, left as they
    /// are.
    pub live_memory: bool,
}

impl ServerVm {
    /// Copies the DataStores and MemoryStores under `name`.
    pub fn snapshot_stores(&self, name: &str) -> Result<Stores, String> {
        let live = self.services.config.borrow().live.is_some();
        let data = (!live).then(|| self.services.data(|data| data.clone()));
        self.memory_store("save", (name,))?;
        Ok(Stores { data })
    }

    /// Puts back what [`ServerVm::snapshot_stores`] kept under `name`, its
    /// MemoryStore expiries moved `later` seconds on (the game clock is not
    /// turned back).
    pub fn restore_stores(
        &self,
        name: &str,
        stores: &Stores,
        later: f64,
    ) -> Result<StoresRestored, String> {
        if let Some(kept) = &stores.data {
            self.services.data(|data| data.restore(kept));
        }
        let memory = self.memory_store("restore", (name, later))?;
        Ok(StoresRestored {
            data_stores: stores.data.is_some(),
            memory_stores: memory,
            live_memory: self.services.config.borrow().live.is_some(),
        })
    }

    /// Drops the MemoryStore copy kept under `name`.
    pub fn forget_stores(&self, name: &str) -> Result<(), String> {
        self.memory_store("forget", (name,)).map(|_| ())
    }

    /// Calls the MemoryStore module's `function`; `false` when no script
    /// has used MemoryStoreService yet, so there is nothing to keep.
    fn memory_store(&self, function: &str, args: impl mlua::IntoLuaMulti) -> Result<bool, String> {
        let module = loaded(&self.lua, MEMORY_STORE).map_err(|err| err.to_string())?;
        let Some(module) = module else {
            return Ok(false);
        };
        module
            .get::<Function>(function)
            .and_then(|f| f.call::<()>(args))
            .map_err(|err| err.to_string())?;
        Ok(true)
    }
}
