//! What the signed-in user has: their inventory, and each group's uploads.
//! Read page by page in the background, showing as it comes in.

use std::sync::Arc;

use gpui_kit::*;
use rbx_assets::AssetRef;
use rbx_cloud::{Client, CloudError};

use super::collect::{Asset, Kind};
use super::filter::Folder;
use super::{Load, Shell};

/// The Open Cloud types an inventory is asked for.
const TYPES: [&str; 7] = [
    "MODEL",
    "PACKAGE",
    "DECAL",
    "AUDIO",
    "MESH_PART",
    "VIDEO",
    "ANIMATION",
];
const PAGE: u32 = 100;

#[derive(Default)]
pub(super) struct Shelf {
    pub(super) assets: Arc<Vec<Asset>>,
    pub(super) load: Load,
    generation: u64,
}

/// Where the next page is: a group's uploads come one type at a time.
#[derive(Default)]
struct Bookmark {
    kind: usize,
    cursor: Option<String>,
    /// The first refusal, told only when nothing else came.
    refused: Option<String>,
}

fn asset(id: u64, name: String, asset_type: &str, added: &str) -> Asset {
    Asset {
        // The day is enough.
        added: added.get(..10).unwrap_or(added).to_owned(),
        ..Asset::new(AssetRef::Id(id), Kind::of_type(asset_type), name)
    }
}

/// One page of the user's inventory and where the next is; blocking.
fn inventory_page(client: &Client, at: Bookmark) -> Result<(Vec<Asset>, Option<Bookmark>), String> {
    let said = |err: CloudError| err.to_string();
    let user = client.whoami().map_err(said)?.id;
    let page = client
        .inventory_assets(user, &TYPES, PAGE, at.cursor.as_deref())
        .map_err(said)?;
    let assets = page
        .assets
        .into_iter()
        .map(|item| asset(item.asset_id, item.name, &item.asset_type, &item.added))
        .collect();
    let next = page.next_page_token.map(|cursor| Bookmark {
        cursor: Some(cursor),
        ..at
    });
    Ok((assets, next))
}

/// One page of a group's uploads; blocking. A type Roblox won't list for
/// this account is passed over.
fn group_page(
    client: &Client,
    group: u64,
    at: Bookmark,
) -> Result<(Vec<Asset>, Option<Bookmark>), String> {
    let asset_type = TYPES[at.kind];
    let (page, cursor, refused) =
        match client.group_uploads(group, asset_type, at.cursor.as_deref()) {
            Ok((page, cursor)) => (page, cursor, at.refused),
            Err(err) => (Vec::new(), None, at.refused.or(Some(err.to_string()))),
        };
    let assets = page
        .into_iter()
        .map(|item| asset(item.asset_id, item.name, asset_type, ""))
        .collect();
    let next = Bookmark {
        kind: at.kind + usize::from(cursor.is_none()),
        cursor,
        refused,
    };
    if next.kind < TYPES.len() {
        return Ok((assets, Some(next)));
    }
    match next.refused {
        Some(why) if assets.is_empty() => Err(why),
        _ => Ok((assets, None)),
    }
}

fn page(folder: Folder, at: Bookmark) -> Result<(Vec<Asset>, Option<Bookmark>), String> {
    let client = Client::signed_in();
    if !client.is_signed_in() {
        return Err(t!("assetmanager-signed-out").to_owned());
    }
    match folder {
        Folder::Group(group) => group_page(&client, group, at),
        _ => inventory_page(&client, at),
    }
}

impl Shell {
    /// Reads the inventory or the group `folder` shows, once, or again with
    /// `anew`.
    pub(super) fn load_shelf(&mut self, folder: Folder, anew: bool, cx: &mut Context<Self>) {
        let shelf = self.asset_manager.shelves.entry(folder).or_default();
        let wanted = anew || matches!(shelf.load, Load::Idle | Load::Failed(_));
        if !wanted {
            return;
        }
        shelf.generation += 1;
        if crate::offline::blocked() {
            shelf.load = Load::Failed(t!("assetmanager-offline").to_owned());
            cx.notify();
            return;
        }
        shelf.load = Load::Loading;
        let generation = shelf.generation;
        cx.spawn(async move |this, cx| {
            let mut read: Vec<Asset> = Vec::new();
            let mut at = Bookmark::default();
            loop {
                let reply = cx.background_spawn(async move { page(folder, at) }).await;
                let next = this.update(cx, |shell, cx| {
                    let manager = &mut shell.asset_manager;
                    let shelf = manager.shelves.get_mut(&folder)?;
                    if shelf.generation != generation {
                        return None;
                    }
                    cx.notify();
                    let next = match reply {
                        Ok((assets, next)) => {
                            read.extend(assets);
                            next
                        }
                        // What came before the failure still shows.
                        Err(_) if !read.is_empty() => None,
                        Err(why) => {
                            shelf.load = Load::Failed(why);
                            return None;
                        }
                    };
                    shelf.assets = Arc::new(read.clone());
                    if next.is_none() {
                        shelf.load = Load::Ready;
                    }
                    manager.shelves_stamp += 1;
                    shell.ask_makers(cx);
                    next
                });
                match next {
                    Ok(Some(next)) => at = next,
                    _ => return,
                }
            }
        })
        .detach();
        cx.notify();
    }
}
