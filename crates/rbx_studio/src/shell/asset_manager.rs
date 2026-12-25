//! Home › Assets: the Asset Manager dock, Studio's list of the assets a
//! place uses and the ones its owner has, with search, refresh and insert.
//!
//! "This place" is read from the place itself: every content property that
//! names an asset, grouped by asset, with the instances that use it (a
//! click selects them). "Inventory" asks Open Cloud for the key owner's
//! models, meshes, images, audio and packages and inserts one the way the
//! Toolbox does. "Places" lists the places of the experience the file is
//! linked to and opens one. Studio's bulk upload queue (its Import button) lives in
//! Import here, so it isn't repeated.

mod places;
#[cfg(test)]
mod tests;
mod view;

use std::collections::BTreeMap;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use rbx_dom::{Content, Ref, Variant, WeakDom};

use super::Shell;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum Source {
    #[default]
    Place,
    Inventory,
    Places,
}

impl Source {
    pub(super) const ALL: [Source; 3] = [Source::Place, Source::Inventory, Source::Places];

    pub(super) fn label(self) -> &'static str {
        match self {
            Source::Place => t!("assetmanager-source-place"),
            Source::Inventory => t!("assetmanager-source-inventory"),
            Source::Places => t!("assetmanager-source-places"),
        }
    }
}

/// One asset, a row of the list.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct AssetRow {
    pub(super) id: u64,
    pub(super) name: String,
    pub(super) kind: String,
    /// The instances that use it (This place only).
    pub(super) users: Vec<Ref>,
    /// When it was added to the inventory (Inventory only).
    pub(super) added: String,
}

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub(super) enum Load {
    #[default]
    Idle,
    Loading,
    Ready,
    Failed(String),
}

#[derive(Default)]
pub(crate) struct AssetManager {
    pub(super) source: Source,
    pub(super) query: Option<Entity<InputState>>,
    _query_changed: Option<Subscription>,
    pub(super) place: Vec<AssetRow>,
    pub(super) inventory: Vec<AssetRow>,
    pub(super) load: Load,
    /// The linked experience's places; `None` before a fetch or unlinked.
    pub(super) places: Option<places::Listing>,
    /// Idle means the file isn't linked to a published place.
    pub(super) places_load: Load,
    /// The place being downloaded to open, if any.
    pub(super) opening: Option<u64>,
    /// The place the open file is linked to, read at the last refresh.
    pub(super) places_here: Option<u64>,
    places_generation: u64,
    generation: u64,
    lang: usize,
}

/// The asset number in `rbxassetid://N` and `…/asset/?id=N` alike, `None`
/// for anything else (`rbxasset://` files, `rbxthumb://`, empty).
pub(super) fn asset_id(text: &str) -> Option<u64> {
    let lower = text.to_ascii_lowercase();
    let tail = if let Some(tail) = lower.strip_prefix("rbxassetid://") {
        tail
    } else if lower.contains("roblox.com/asset") {
        lower.rsplit("id=").next()?
    } else {
        return None;
    };
    let digits: String = tail.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok().filter(|&id| id != 0)
}

/// What kind of asset `property` holds, by its name as Studio's classes
/// spell it.
pub(super) fn kind_of(property: &str) -> &'static str {
    let p = property.to_ascii_lowercase();
    if p.contains("mesh") {
        "Mesh"
    } else if p.contains("sound") || p.contains("audio") {
        "Audio"
    } else if p.contains("animation") {
        "Animation"
    } else if p.contains("video") {
        "Video"
    } else if p.contains("font") {
        "Font"
    } else {
        "Image"
    }
}

/// Every asset the place's content properties name, each once with the
/// instances that use it, in id order.
pub(super) fn place_assets(dom: &WeakDom) -> Vec<AssetRow> {
    let mut found: BTreeMap<u64, AssetRow> = BTreeMap::new();
    let mut stack: Vec<Ref> = dom.root_refs().to_vec();
    while let Some(r) = stack.pop() {
        let Some(instance) = dom.get(r) else { continue };
        stack.extend(instance.children().iter().copied());
        for (property, value) in instance.properties() {
            let text = match value {
                Variant::Content(Content::Uri(uri)) | Variant::String(uri) => uri.as_str(),
                _ => continue,
            };
            let Some(id) = asset_id(text) else { continue };
            let row = found.entry(id).or_insert_with(|| AssetRow {
                id,
                name: format!("{}.{property}", instance.name()),
                kind: kind_of(property).to_owned(),
                users: Vec::new(),
                added: String::new(),
            });
            if !row.users.contains(&r) {
                row.users.push(r);
            }
        }
    }
    found.into_values().collect()
}

/// Open Cloud's inventory type names, as the list shows them.
fn inventory_kind(asset_type: &str) -> String {
    match asset_type {
        "MODEL" => "Model",
        "PACKAGE" => "Package",
        "DECAL" => "Decal",
        "IMAGE" => "Image",
        "AUDIO" => "Audio",
        "MESH_PART" | "MESH" => "Mesh",
        "VIDEO" => "Video",
        "ANIMATION" => "Animation",
        "PLUGIN" => "Plugin",
        other => other,
    }
    .to_owned()
}

/// A row's kind in the interface language; unknown Open Cloud types pass through.
pub(super) fn kind_label(kind: &str) -> &str {
    match kind {
        "Mesh" => t!("assetmanager-kind-mesh"),
        "Audio" => t!("assetmanager-kind-audio"),
        "Animation" => t!("assetmanager-kind-animation"),
        "Video" => t!("assetmanager-kind-video"),
        "Font" => t!("assetmanager-kind-font"),
        "Image" => t!("assetmanager-kind-image"),
        "Model" => t!("assetmanager-kind-model"),
        "Package" => t!("assetmanager-kind-package"),
        "Decal" => t!("assetmanager-kind-decal"),
        "Plugin" => t!("assetmanager-kind-plugin"),
        other => other,
    }
}

/// The rows `query` keeps: a name or an id containing it, case aside.
pub(super) fn matching<'a>(rows: &'a [AssetRow], query: &str) -> Vec<&'a AssetRow> {
    let query = query.trim().to_ascii_lowercase();
    rows.iter()
        .filter(|row| {
            query.is_empty()
                || row.name.to_ascii_lowercase().contains(&query)
                || row.id.to_string().contains(&query)
                || row.kind.to_ascii_lowercase().contains(&query)
                || kind_label(&row.kind).to_ascii_lowercase().contains(&query)
        })
        .collect()
}

/// The signed-in user's inventory, named: blocking, for a background thread.
fn fetch_inventory() -> Result<Vec<AssetRow>, String> {
    let client = rbx_cloud::Client::signed_in();
    if !client.is_signed_in() {
        return Err(t!("assetmanager-signed-out").to_owned());
    }
    let owner = client.whoami().map_err(|err| err.to_string())?.id;
    let types = [
        "MODEL",
        "PACKAGE",
        "DECAL",
        "AUDIO",
        "MESH_PART",
        "VIDEO",
        "ANIMATION",
    ];
    let page = client
        .inventory_assets(owner, &types, 100, None)
        .map_err(|err| err.to_string())?;
    let ids: Vec<u64> = page.assets.iter().map(|a| a.asset_id).collect();
    let names = client.asset_metadatas(&ids);
    Ok(page
        .assets
        .into_iter()
        .zip(names)
        .map(|(asset, meta)| AssetRow {
            id: asset.asset_id,
            name: meta
                .map(|m| m.display_name)
                .ok()
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| t!("assetmanager-unnamed", id = asset.asset_id)),
            kind: inventory_kind(&asset.asset_type),
            users: Vec::new(),
            added: asset.added.get(..10).unwrap_or(&asset.added).to_owned(),
        })
        .collect())
}

impl Shell {
    /// Home › Assets: opens the dock, reading the place's assets afresh.
    pub(super) fn ensure_asset_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(query) = self.asset_manager.query.clone() {
            if crate::i18n::changed(&mut self.asset_manager.lang) {
                query.update(cx, |state, cx| {
                    state.set_placeholder(t!("assetmanager-search"), window, cx)
                });
            }
            return;
        }
        self.asset_manager.lang = crate::i18n::generation();
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(t!("assetmanager-search")));
        let changed = cx.subscribe_in(&query, window, |_, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        self.asset_manager.query = Some(query);
        self.asset_manager._query_changed = Some(changed);
        self.refresh_assets(cx);
    }

    pub(super) fn asset_query_text(&self, cx: &App) -> String {
        self.asset_manager
            .query
            .as_ref()
            .map(|q| q.read(cx).value().to_string())
            .unwrap_or_default()
    }

    pub(super) fn set_asset_source(&mut self, source: Source, cx: &mut Context<Self>) {
        self.asset_manager.source = source;
        let manager = &self.asset_manager;
        if (source == Source::Inventory && manager.load == Load::Idle)
            || (source == Source::Places && manager.places_load == Load::Idle)
        {
            self.refresh_assets(cx);
        }
        cx.notify();
    }

    /// Refresh: the place re-read; the inventory or the experience's
    /// places re-asked when they show.
    pub(super) fn refresh_assets(&mut self, cx: &mut Context<Self>) {
        self.asset_manager.place = place_assets(&self.dom);
        if self.asset_manager.source == Source::Places {
            return self.refresh_places(cx);
        }
        if self.asset_manager.source != Source::Inventory {
            cx.notify();
            return;
        }
        if crate::offline::blocked() {
            self.asset_manager.load = Load::Failed(t!("assetmanager-offline").to_owned());
            cx.notify();
            return;
        }
        let manager = &mut self.asset_manager;
        manager.generation += 1;
        manager.load = Load::Loading;
        let generation = manager.generation;
        cx.spawn(async move |this, cx| {
            let reply = cx.background_spawn(async move { fetch_inventory() }).await;
            let _ = this.update(cx, |shell, cx| {
                let manager = &mut shell.asset_manager;
                if manager.generation != generation {
                    return;
                }
                match reply {
                    Ok(rows) => {
                        manager.inventory = rows;
                        manager.load = Load::Ready;
                    }
                    Err(err) => manager.load = Load::Failed(err),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// A place row's click: the instances using it, selected.
    pub(super) fn select_asset_users(&mut self, id: u64, cx: &mut Context<Self>) {
        let users = self
            .asset_manager
            .place
            .iter()
            .find(|row| row.id == id)
            .map(|row| row.users.clone())
            .unwrap_or_default();
        let users: Vec<Ref> = users
            .into_iter()
            .filter(|&r| self.dom.get(r).is_some())
            .collect();
        if !users.is_empty() {
            self.reselect(users, cx);
        }
    }
}
