//! The Plugins ribbon tab: one group per plugin toolbar (and per WASM
//! plugin's commands), then Manage / Folder / Reload.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gpui_kit::component::{v_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_lua::plugin::{Input, UiId};

use crate::menu_bar::PluginMenu;
use crate::shell::Shell;
use crate::tokens;

/// Asset ids a download is already running for, so a redraw does not start
/// the same request again.
static REQUESTED: Mutex<Option<HashSet<u64>>> = Mutex::new(None);

impl Shell {
    /// The plugins' own groups, as `ribbon` lays them out. A button is a tile with
    /// its icon (resolved by `icon_path`, a generic plug icon otherwise),
    /// its text, its tooltip, the selected look while `active`, disabled
    /// while not `enabled`; clicking it sends `Input::ButtonClicked`.
    pub(in crate::shell) fn plugin_toolbar_groups(
        &self,
        cx: &mut Context<Self>,
    ) -> Vec<Vec<AnyElement>> {
        let mut groups = Vec::new();

        for toolbar in &self.plugins.ui.toolbars {
            let mut tiles = Vec::new();
            for button in &toolbar.buttons {
                let id = button.id;
                let icon = icon_path(&button.icon);
                let mut tile = plugin_tile(
                    ("plugin-button", id as usize),
                    SharedString::from(button.text.clone()),
                    icon,
                    "plug-2",
                    button.enabled,
                );
                if button.active && button.enabled {
                    tile = crate::shell::ribbon::selected(tile, crate::launcher::ui::accent());
                }
                if !button.tooltip.is_empty() {
                    let tip = format!("{} — {}", button.text, button.tooltip);
                    tile = tile.tooltip(move |window, cx| {
                        crate::shell::tooltip::text(tip.clone(), window, cx)
                    });
                }
                if button.enabled {
                    tile = self.ribbon_nav.claim(tile, cx).on_click(cx.listener(
                        move |shell, _, _, cx| shell.plugin_input(Input::ButtonClicked(id), cx),
                    ));
                }
                tiles.push(tile.into_any_element());
            }
            if !tiles.is_empty() {
                groups.push(tiles);
            }
        }

        for (index, entry) in self.plugins.wasm.iter().enumerate() {
            let mut tiles = Vec::new();
            for (command, text, tooltip) in &entry.commands {
                let command_id = command.clone();
                let mut tile = plugin_tile(
                    ElementId::from(SharedString::from(format!("wasm-{index}-{command}"))),
                    SharedString::from(text.clone()),
                    None,
                    "plug-2",
                    true,
                );
                if !tooltip.is_empty() {
                    let tip = format!("{text} — {tooltip}");
                    tile = tile.tooltip(move |window, cx| {
                        crate::shell::tooltip::text(tip.clone(), window, cx)
                    });
                }
                tile = self.ribbon_nav.claim(tile, cx).on_click(cx.listener(
                    move |shell, _, _, cx| shell.wasm_command(index, command_id.clone(), cx),
                ));
                tiles.push(tile.into_any_element());
            }
            if !tiles.is_empty() {
                groups.push(tiles);
            }
        }

        groups
    }

    /// Popular, Manage, Folder and Reload, after the plugins' own groups.
    pub(in crate::shell) fn plugin_tools(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let popular = self
            .ribbon_nav
            .claim(
                plugin_tile(
                    "plugins-popular",
                    t!("plugins2-ribbon-popular").into(),
                    None,
                    "store",
                    true,
                )
                .tooltip(|window, cx| {
                    crate::shell::tooltip::text(t!("plugins2-popular-plugins"), window, cx)
                }),
                cx,
            )
            .on_click(cx.listener(|shell, _, window, cx| shell.open_plugin_catalog(window, cx)));
        let manage = self
            .ribbon_nav
            .claim(
                plugin_tile(
                    "plugins-manage",
                    t!("plugins2-ribbon-manage").into(),
                    None,
                    "settings",
                    true,
                )
                .tooltip(|window, cx| {
                    crate::shell::tooltip::text(t!("plugins2-manage-plugins"), window, cx)
                }),
                cx,
            )
            .on_click(cx.listener(|shell, _, window, cx| shell.open_plugin_manager(window, cx)));
        let folder = self
            .ribbon_nav
            .claim(
                plugin_tile(
                    "plugins-folder",
                    t!("plugins2-ribbon-folder").into(),
                    None,
                    "folder-open",
                    true,
                )
                .tooltip(|window, cx| {
                    crate::shell::tooltip::text(t!("plugins2-ribbon-folder-tooltip"), window, cx)
                }),
                cx,
            )
            .on_click(cx.listener(|_, _, _, cx| open_plugins_folder(cx)));
        let reload = self
            .ribbon_nav
            .claim(
                plugin_tile(
                    "plugins-reload",
                    t!("plugins2-reload").into(),
                    None,
                    "rotate-ccw",
                    true,
                )
                .tooltip(|window, cx| {
                    crate::shell::tooltip::text(t!("plugins2-ribbon-reload-tooltip"), window, cx)
                }),
                cx,
            )
            .on_click(cx.listener(|shell, _, _, cx| shell.plugins_reload(cx)));
        vec![
            popular.into_any_element(),
            manage.into_any_element(),
            folder.into_any_element(),
            reload.into_any_element(),
        ]
    }
}

impl Shell {
    /// Plugins › Manage Plugins.
    pub(crate) fn menu_manage_plugins(&self, cx: &mut Context<Self>) {
        self.with_window(cx, |shell, window, cx| {
            shell.open_plugin_manager(window, cx)
        });
    }

    /// Plugins › Popular Plugins.
    pub(crate) fn menu_popular_plugins(&self, cx: &mut Context<Self>) {
        self.with_window(cx, |shell, window, cx| {
            shell.open_plugin_catalog(window, cx)
        });
    }

    /// Plugins › Plugins Folder.
    pub(crate) fn menu_plugins_folder(&self, cx: &mut Context<Self>) {
        open_plugins_folder(cx);
    }

    /// A toolbar button picked from its Plugins submenu.
    pub(crate) fn menu_plugin_button(&mut self, id: UiId, cx: &mut Context<Self>) {
        self.plugin_input(Input::ButtonClicked(id), cx);
    }

    /// What the Plugins menu lists for the plugins' toolbars now.
    fn plugin_menus(&self) -> Vec<PluginMenu> {
        self.plugins
            .ui
            .toolbars
            .iter()
            .map(|toolbar| PluginMenu {
                toolbar: toolbar.name.clone(),
                buttons: toolbar
                    .buttons
                    .iter()
                    .map(|b| (b.id, b.text.clone(), b.enabled))
                    .collect(),
            })
            .collect()
    }

    /// Rebuilds the menu bar when the plugins' toolbars no longer match
    /// what its Plugins menu lists, which is rarely: a button's active
    /// look changing, or a widget repainting, leaves it alone.
    pub(super) fn sync_plugin_menus(&mut self, cx: &mut Context<Self>) {
        let menus = self.plugin_menus();
        if menus != self.plugins.menus {
            crate::menu_bar::refresh(&self.menu_bar, self.script_templates.extras(), &menus, cx);
            self.plugins.menus = menus;
        }
    }

    /// Plugins › Reload Plugins.
    pub(crate) fn menu_reload_plugins(&mut self, cx: &mut Context<Self>) {
        self.plugins_reload(cx);
    }
}

/// The folder this editor loads local plugins from, created if missing, in
/// the desktop's file manager: the Plugins tab's Folder and Plugins ›
/// Plugins Folder.
fn open_plugins_folder(cx: &mut App) {
    if let Some(dir) = super::discover::own_dir() {
        let _ = std::fs::create_dir_all(&dir);
        cx.open_url(&format!("file://{}", dir.display()));
    }
}

/// A ribbon tile with a dynamic label, styled like the frame's own tiles.
/// A `None` icon draws the generic plugin glyph.
fn plugin_tile(
    id: impl Into<ElementId>,
    label: SharedString,
    icon: Option<PathBuf>,
    // The toolkit icon drawn when `icon` has no image (yet).
    fallback: &'static str,
    enabled: bool,
) -> Stateful<Div> {
    let size = px(20.);
    let glyph = match icon {
        Some(path) => img(Arc::<Path>::from(path.as_path()))
            .size(size)
            .into_any_element(),
        None => Icon::empty()
            .path(SharedString::from(format!("icons/{fallback}.svg")))
            .size(size)
            .into_any_element(),
    };
    v_flex()
        .id(id.into())
        .relative()
        .flex_none()
        // As wide as its label, as a built-in tile, up to two tiles' worth
        // for a plugin's long button names.
        .min_w(tokens::tile_width())
        .max_w(tokens::tile_width() * 2.)
        .h_full()
        .gap(px(6.))
        .px(px(5.))
        .py(px(5.))
        .items_center()
        .justify_center()
        .rounded(tokens::radius())
        .when_some(
            tokens::on_surface(tokens::tile(), tokens::chrome()),
            |this, bg| this.bg(bg),
        )
        .text_size(tokens::text_xs())
        .line_height(tokens::line_xs())
        .map(|this| {
            if enabled {
                this.focus_visible(|this| this.shadow(tokens::focus_ring(tokens::chrome())))
                    .cursor_pointer()
                    .text_color(tokens::text_label())
                    .hover(|this| {
                        tokens::hover_fx(this)
                            .bg(tokens::hover())
                            .text_color(tokens::text_full())
                    })
                    .active(|this| this.bg(tokens::ribbon_tab_active()))
            } else {
                this.cursor_not_allowed()
                    .text_color(tokens::text_disabled())
            }
        })
        .child(
            div()
                .flex_none()
                .size(size)
                .flex()
                .items_center()
                .justify_center()
                .child(glyph),
        )
        .child(div().w_full().text_center().truncate().child(label))
}

/// A local image for a plugin icon: an existing file path as is,
/// `rbxasset://textures/...` under Studio's content folder when found,
/// `rbxassetid://<id>` from the asset cache once downloaded (requesting it
/// otherwise); `None` while unavailable.
pub(crate) fn icon_path(icon: &str) -> Option<std::path::PathBuf> {
    let icon = icon.trim();
    if icon.is_empty() {
        return None;
    }
    let assets = rbx_assets::cache_root()?.join("assets");
    if let Some(relative) = icon.strip_prefix("rbxasset://") {
        let path = assets.join("native").join(relative);
        return path.is_file().then_some(path);
    }
    if let Some(id) = icon.strip_prefix("rbxassetid://") {
        let id: u64 = id.trim().parse().ok()?;
        let path = assets.join("ids").join(id.to_string());
        if path.is_file() {
            return Some(path);
        }
        request_download(id);
        return None;
    }
    let path = PathBuf::from(icon);
    path.is_file().then_some(path)
}

fn request_download(id: u64) {
    {
        let mut requested = REQUESTED.lock().unwrap_or_else(|e| e.into_inner());
        if !requested.get_or_insert_with(HashSet::new).insert(id) {
            return;
        }
    }
    std::thread::spawn(move || {
        let client = rbx_cloud::Client::signed_in();
        if let (Ok(content), Ok(cache)) = (client.asset(id), rbx_assets::AssetCache::new(None)) {
            let _ = cache.put_id(id, &content.bytes);
        }
    });
}
