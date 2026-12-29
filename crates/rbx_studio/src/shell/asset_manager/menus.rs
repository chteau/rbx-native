//! The browser's menus: the right-click one, the sort, and the folders when
//! the dock is too narrow for the tree.

use gpui_kit::assets::IconName;
use gpui_kit::*;
use rbx_assets::{beside, AssetRef};

use super::collect::{id_of, Kind};
use super::facts::Rights;
use super::filter::{Folder, SortBy};
use super::Shell;
use crate::shell::menu::{self, Item, MenuId};
use crate::shell::ribbon::model_tiles::import_items;
use crate::shell::sound_preview::SoundState;

impl Shell {
    /// A right-click on an asset: selects it unless it already is, and asks
    /// for its menu.
    pub(super) fn open_asset_menu(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.asset_manager.menu_at = position;
        menu::focus_for_pointer_menu(self, MenuId::AssetContext, window, cx);
        cx.notify();
    }

    pub(super) fn asset_menu(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.open_menu != Some(MenuId::AssetContext) {
            return None;
        }
        let items = self.asset_menu_items(cx);
        let at = self.asset_manager.menu_at;
        menu::at_pointer(self, MenuId::AssetContext, at, items, window, cx)
    }

    fn asset_menu_items(&mut self, cx: &mut Context<Self>) -> Vec<Item> {
        let picked = self.picked_assets(cx);
        let used = picked
            .iter()
            .any(|(key, _)| self.asset_manager.in_place(key).is_some());
        let editable = self.assets_editable();
        let mut items = Vec::new();
        if let [(key, Kind::Sound)] = picked.as_slice() {
            let key = key.clone();
            let (label, icon) = match self.sound_preview.state_of(&key.uri()) {
                SoundState::Stopped => (t!("misc9-sound-play"), IconName::Play),
                _ => (t!("misc9-sound-pause"), IconName::Pause),
            };
            items.push(
                menu::item(label)
                    .icon(icon)
                    .on_click(move |shell, cx| shell.play_asset_sound(&key, cx)),
            );
        }
        items.push(enabled(
            menu::item(t!("assetmanager-insert"))
                .icon(IconName::Plus)
                .on_click(|shell, cx| shell.insert_picked_assets(cx)),
            editable && !picked.is_empty(),
        ));
        items.push(enabled(
            menu::item(t!("assetmanager-select-users"))
                .icon(IconName::MousePointerClick)
                .on_click(|shell, cx| shell.select_asset_users(cx)),
            used,
        ));
        let only = match picked.as_slice() {
            [(key, _)] => Some(key.clone()),
            _ => None,
        };
        if let Some(key) = &only {
            let from = key.clone();
            items.push(enabled(
                menu::item(t!("assetmanager-replace"))
                    .icon(IconName::Replace)
                    .on_click(move |shell, cx| shell.ask_replace_asset(from.clone(), cx)),
                editable && used,
            ));
        }
        items.push(menu::separator());
        items.push(
            menu::item(t!("assetmanager-copy-id"))
                .icon(IconName::Copy)
                .on_click(|shell, cx| shell.copy_asset_ids(cx)),
        );
        let idle = editable && !self.asset_manager.local.busy;
        let local: Vec<(AssetRef, Kind)> = (picked.iter())
            .filter(|(key, _)| beside::name_of(key).is_some())
            .cloned()
            .collect();
        if !local.is_empty() {
            items.push(enabled(
                menu::item(t!("assetmanager-local-upload"))
                    .icon(IconName::CloudUpload)
                    .on_click(move |shell, cx| shell.ask_upload_local(local.clone(), cx)),
                idle,
            ));
        }
        let uploads: Vec<AssetRef> = (picked.iter())
            .map(|(key, _)| key.clone())
            .filter(|key| id_of(key).is_some())
            .filter(|key| self.asset_manager.facts.rights(key) == Rights::Goes)
            .collect();
        if !uploads.is_empty() {
            items.push(enabled(
                menu::item(t!("assetmanager-local-keep"))
                    .icon(IconName::HardDrive)
                    .on_click(move |shell, cx| shell.keep_assets_local(uploads.clone(), cx)),
                idle,
            ));
        }
        let Some(key) = only else {
            return items;
        };
        if id_of(&key).is_some() {
            let page = key.clone();
            items.push(
                menu::item(t!("assetmanager-open-web"))
                    .icon(IconName::ExternalLink)
                    .on_click(move |shell, cx| shell.open_asset_page(&page, cx)),
            );
        }
        let mine = self.asset_manager.facts.rights(&key) == Rights::Goes;
        items.push(enabled(
            menu::item(t!("assetmanager-save-copy"))
                .icon(IconName::Download)
                .hint(t!("assetmanager-save-copy-hint"))
                .on_click(move |shell, cx| shell.save_asset_copy(key.clone(), cx)),
            mine,
        ));
        items
    }

    /// What the import button offers: a file for this computer only, or the
    /// uploads the Model tab has.
    pub(super) fn asset_import_items(&self) -> Vec<Item> {
        let mut items = vec![menu::item(t!("assetmanager-local-add"))
            .icon(IconName::HardDrive)
            .hint(t!("assetmanager-local-add-hint"))
            .on_click(|shell, cx| shell.add_local_assets(cx))];
        if !crate::offline::blocked() {
            items.push(menu::separator());
            items.extend(import_items());
        }
        items
    }

    pub(super) fn asset_sort_items(&self) -> Vec<Item> {
        let sort = self.asset_manager.sort;
        SortBy::ALL
            .into_iter()
            .map(|by| {
                let icon = match (sort.by == by, sort.descending) {
                    (true, true) => Some(IconName::ArrowDownWideNarrow),
                    (true, false) => Some(IconName::ArrowUpNarrowWide),
                    _ => None,
                };
                let item = menu::item(by.label()).on_click(move |shell, cx| {
                    shell.sort_assets(by, cx);
                });
                match icon {
                    Some(icon) => item.icon(icon),
                    None => item,
                }
            })
            .collect()
    }

    pub(super) fn sort_assets(&mut self, by: SortBy, cx: &mut Context<Self>) {
        let manager = &mut self.asset_manager;
        manager.sort = manager.sort.clicked(by);
        cx.notify();
    }

    /// The tree as a menu.
    pub(super) fn asset_folder_items(&mut self) -> Vec<Item> {
        let groups = self.asset_folders();
        let open = self.asset_manager.folder;
        let mut items = Vec::new();
        for group in groups {
            if !items.is_empty() {
                items.push(menu::separator());
            }
            items.extend(group.into_iter().map(|row| {
                let label = match row.count {
                    Some(count) => format!("{}  {count}", row.label),
                    None => row.label.to_string(),
                };
                let folder: Folder = row.folder;
                menu::item(label)
                    .icon(row.icon)
                    .checked(folder == open)
                    .on_click(move |shell, cx| shell.set_asset_folder(folder, cx))
            }));
        }
        items
    }
}

fn enabled(item: Item, on: bool) -> Item {
    match on {
        true => item,
        false => item.disabled(),
    }
}
