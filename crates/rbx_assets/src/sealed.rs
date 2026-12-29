//! Closing a process off from every asset it didn't bring along.
//!
//! The renderer, the simulation and the sounds each open the shared asset
//! cache, the Studio packages and the local installs on their own. A
//! standalone game must reach none of them: the cache alone may hold files
//! of Roblox's the machine's editor downloaded. So rather than pass a store
//! through every one of those callers, [`seal`] swaps it in underneath them:
//! [`crate::AssetCache`] then answers from the store and nothing else, and
//! the package, install and catalogue lookups find nothing.

use std::sync::{Arc, OnceLock};

use crate::AssetRef;

/// Every asset a sealed process has.
pub trait SealedStore: Send + Sync {
    fn get(&self, reference: &AssetRef) -> Option<Vec<u8>>;
}

static STORE: OnceLock<Arc<dyn SealedStore>> = OnceLock::new();

/// Makes `store` the only source of assets until the process exits. `false`
/// if it was sealed already, in which case the first store stays.
pub fn seal(store: Arc<dyn SealedStore>) -> bool {
    STORE.set(store).is_ok()
}

pub fn is_sealed() -> bool {
    STORE.get().is_some()
}

pub(crate) fn store() -> Option<&'static dyn SealedStore> {
    STORE.get().map(|store| &**store)
}
