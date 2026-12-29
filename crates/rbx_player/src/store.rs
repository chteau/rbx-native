//! The only assets a running game has, and the door shut behind them.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use rbx_assets::sealed::{self, SealedStore};
use rbx_assets::{AssetFetcher, AssetRef, FetchError};

use crate::bundle::Bundle;
use rbx_own::{self as replace, Look};

/// The bundle's assets, then our own stand-ins, then nothing.
pub struct Store {
    packed: HashMap<AssetRef, Vec<u8>>,
    /// Sky panels left out, see [`crate::policy::Sorted::sky`].
    sky: BTreeMap<u64, &'static str>,
    look: Look,
}

impl Store {
    pub fn new(bundle: &Bundle) -> Store {
        Store {
            packed: bundle
                .assets()
                .map(|(reference, bytes)| (reference.clone(), bytes.to_vec()))
                .collect(),
            sky: bundle.meta.sky.clone(),
            look: bundle.meta.look,
        }
    }
}

impl SealedStore for Store {
    fn get(&self, reference: &AssetRef) -> Option<Vec<u8>> {
        let panel = || match reference {
            AssetRef::Id(id) => {
                let side = *self.sky.get(id)?;
                replace::bytes(&AssetRef::Native(side.into()), self.look)
            }
            _ => None,
        };
        self.packed
            .get(reference)
            .cloned()
            .or_else(panel)
            .or_else(|| replace::bytes(reference, self.look))
    }
}

/// Shuts this process in with `bundle`'s assets, for good: no network of any
/// kind, no asset cache, no Roblox install or package, no stored key or
/// sign-in. Before anything else of a game runs; it can't be undone, so an
/// editor must never call it. `false` when the process was closed off
/// already, with another game's assets.
#[must_use]
pub fn close_off(bundle: &Bundle) -> bool {
    rbx_net::seal();
    sealed::seal(Arc::new(Store::new(bundle)))
}

/// Answers the simulation's own requests by id from the sealed store.
pub(crate) struct Shut;

impl AssetFetcher for Shut {
    fn fetch_id(&self, id: u64) -> Result<Vec<u8>, FetchError> {
        // The caches in front of this already answered with everything
        // there is.
        Err(FetchError::NotFound(id))
    }
}
