//! The published place an asset is loaded for.
//!
//! A restricted image, decal or mesh loads only in a game its owner let use
//! it (creator-docs `projects/assets/privacy.md`), and asset delivery is
//! told which game is asking by the `Roblox-Place-Id` header, as the Roblox
//! clients tell it. Unpublished, nothing is named.

use std::sync::RwLock;

use crate::client::GetBuilder;

/// The place id of the editor in front, for clients that follow it.
static CURRENT: RwLock<Option<u64>> = RwLock::new(None);

/// Sets the place [`crate::Client::signed_in`] clients load assets for;
/// `None` while the open file isn't linked to a published place.
pub fn set_current(place_id: Option<u64>) {
    *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = place_id;
}

pub fn current() -> Option<u64> {
    *CURRENT.read().unwrap_or_else(|e| e.into_inner())
}

/// `request` naming `place_id` as the game the asset is for.
pub(crate) fn tag(request: GetBuilder, place_id: Option<u64>) -> GetBuilder {
    match place_id {
        Some(place_id) => request.header("Roblox-Place-Id", place_id.to_string()),
        None => request,
    }
}
