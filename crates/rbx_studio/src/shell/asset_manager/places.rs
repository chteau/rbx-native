//! The Asset Manager's Places folder: every place of the experience the
//! open file is linked to, start place first, like Studio's. Opening one
//! downloads it (or reuses its local copy) the way Home opens a game, in a
//! window of its own, or focuses the window that already has it.

use gpui_kit::*;
use rbx_cloud::{Experience, PlaceSummary, Universe};

use super::Load;
use crate::shell::Shell;

/// One place of the experience, a row of the Places folder.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::shell) struct PlaceRow {
    pub(in crate::shell) id: u64,
    pub(in crate::shell) name: String,
    pub(in crate::shell) start: bool,
}

/// The experience the folder lists and its places, as one fetch found them.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::shell) struct Listing {
    pub(in crate::shell) experience: Experience,
    pub(in crate::shell) rows: Vec<PlaceRow>,
}

/// The rows of `places`: the start place first, the rest in Roblox's order.
pub(super) fn place_rows(places: Vec<PlaceSummary>, start: u64) -> Vec<PlaceRow> {
    let mut rows: Vec<PlaceRow> = places
        .into_iter()
        .map(|place| PlaceRow {
            start: place.id == start,
            id: place.id,
            name: place.name,
        })
        .collect();
    rows.sort_by_key(|row| !row.start);
    rows
}

/// The places `query` keeps: a name or an id containing it, case aside.
pub(in crate::shell) fn matching_places<'a>(
    rows: &'a [PlaceRow],
    query: &str,
) -> Vec<&'a PlaceRow> {
    let query = query.trim().to_ascii_lowercase();
    rows.iter()
        .filter(|row| {
            query.is_empty()
                || row.name.to_ascii_lowercase().contains(&query)
                || row.id.to_string().contains(&query)
        })
        .collect()
}

/// The listing of `universe_id` from its universe and its places.
pub(super) fn listing(universe_id: u64, universe: Universe, places: Vec<PlaceSummary>) -> Listing {
    Listing {
        rows: place_rows(places, universe.root_place_id),
        experience: Experience {
            universe_id,
            root_place_id: universe.root_place_id,
            name: universe.display_name,
            visibility: universe.visibility,
            owner: universe.owner,
        },
    }
}

/// `experience` aimed at `place_id`, which is what Home's open downloads.
pub(super) fn opening(experience: &Experience, place_id: u64) -> Experience {
    Experience {
        root_place_id: place_id,
        ..experience.clone()
    }
}

/// The experience and its places, signed in: blocking, for a background thread.
fn fetch_places(universe_id: u64) -> Result<Listing, String> {
    let client = rbx_cloud::Client::signed_in();
    if !client.is_signed_in() {
        return Err(t!("assetmanager-places-signed-out").to_owned());
    }
    let universe = client
        .universe(universe_id)
        .map_err(|err| err.to_string())?;
    let places = client
        .universe_places(universe_id)
        .map_err(|err| err.to_string())?;
    Ok(listing(universe_id, universe, places))
}

/// The place an editor window has open, by its file's link.
fn linked_place_of(shell: &Shell) -> Option<u64> {
    crate::home::link_of(&shell.path).map(|link| link.place_id)
}

impl Shell {
    /// Refresh on Places: the link read again and the experience re-asked.
    pub(super) fn refresh_places(&mut self, cx: &mut Context<Self>) {
        let manager = &mut self.asset_manager;
        manager.places_generation += 1;
        manager.places = None;
        let link = crate::home::link_of(&self.path);
        manager.places_here = link.as_ref().map(|link| link.place_id);
        let Some(link) = link else {
            manager.places_load = Load::Idle;
            cx.notify();
            return;
        };
        if crate::offline::blocked() {
            manager.places_load = Load::Failed(t!("assetmanager-offline").to_owned());
            cx.notify();
            return;
        }
        manager.places_load = Load::Loading;
        let generation = manager.places_generation;
        let universe_id = link.universe_id;
        cx.spawn(async move |this, cx| {
            let reply = cx
                .background_spawn(async move { fetch_places(universe_id) })
                .await;
            let _ = this.update(cx, |shell, cx| {
                let manager = &mut shell.asset_manager;
                if manager.places_generation != generation {
                    return;
                }
                match reply {
                    Ok(listing) => {
                        manager.places = Some(listing);
                        manager.places_load = Load::Ready;
                    }
                    Err(err) => manager.places_load = Load::Failed(err),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// A place row's double-click or Open: the window that has it comes to
    /// the front; otherwise its local copy opens in a new window, downloaded
    /// first when there is none.
    pub(super) fn open_experience_place(&mut self, place_id: u64, cx: &mut Context<Self>) {
        let manager = &mut self.asset_manager;
        let Some(listing) = &manager.places else {
            return;
        };
        if manager.opening.is_some() || manager.places_here == Some(place_id) {
            return;
        }
        let experience = opening(&listing.experience, place_id);
        manager.opening = Some(place_id);
        cx.notify();
        // Deferred: the other windows are read outside this one's update.
        cx.spawn(async move |this, cx| {
            let focused = cx.update(|cx| focus_window_with(place_id, cx));
            if focused {
                let _ = this.update(cx, |shell, cx| {
                    shell.asset_manager.opening = None;
                    cx.notify();
                });
                return;
            }
            let downloaded = cx
                .background_spawn(async move {
                    let client = rbx_cloud::Client::signed_in();
                    if !client.is_signed_in() {
                        return Err(t!("assetmanager-places-signed-out").to_owned());
                    }
                    crate::home::open_experience(&client, &experience, false)
                        .map(|opened| match opened {
                            crate::home::Opened::Downloaded(path)
                            | crate::home::Opened::LocalCopy(path) => path,
                        })
                        .map_err(|err| err.message)
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.asset_manager.opening = None;
                let path = match downloaded {
                    Ok(path) => path,
                    Err(err) => return shell.warn(t!("misc4-open-failed", error = err), cx),
                };
                let this = cx.weak_entity();
                // Deferred: opening renders a window, not from inside an update.
                cx.defer(move |cx| {
                    if let Err(err) = crate::open_place(&path, cx) {
                        let _ = this.update(cx, |shell, cx| {
                            shell.warn(t!("misc4-open-failed", error = err), cx)
                        });
                    }
                });
                cx.notify();
            });
        })
        .detach();
    }
}

/// Brings the editor window whose file is linked to `place_id` to the
/// front; false when no window has it.
fn focus_window_with(place_id: u64, cx: &mut App) -> bool {
    for window in cx.windows() {
        let Some(root) = window.downcast::<gpui_kit::component::Root>() else {
            continue;
        };
        let found = root
            .update(cx, |root, window, cx| {
                let view = crate::window_blur::content(root.view(), cx);
                let has = view
                    .downcast::<Shell>()
                    .is_ok_and(|shell| linked_place_of(shell.read(cx)) == Some(place_id));
                if has {
                    window.activate_window();
                }
                has
            })
            .unwrap_or(false);
        if found {
            return true;
        }
    }
    false
}

#[cfg(test)]
#[path = "tests/places.rs"]
mod tests;
