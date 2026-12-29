//! The dock as a whole: its toolbar, and the tree, the assets and the
//! detail pane laid out for the room there is.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::drag::DraggedAssets;
use super::facts::Account;
use super::filter::Folder;
use super::grid::{self, Grid, GAP};
use super::side::SideDrag;
use super::{Load, Shell, Shown};
use crate::launcher::ui;
use crate::shell::menu::{self, MenuId};
use crate::shell::{chrome, Panel};
use crate::tokens;

/// The dock's width from which the tree fits beside the assets; under it
/// the folders are a menu.
const WITH_SIDE: f32 = 460.;
/// The width from which the detail pane stands beside them; under it, it
/// is a strip along the bottom.
const WITH_PANE: f32 = 720.;
/// The height a strip needs to leave the assets some room.
const WITH_STRIP: f32 = 260.;
/// The two lines under a tile's picture.
const CAPTION: f32 = 38.;
const LIST_ROW: f32 = 30.;

/// What fits in the room the dock has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Room {
    side: bool,
    detail: Detail,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Detail {
    Pane,
    Strip,
    None,
}

fn room(width: f32, height: f32) -> Room {
    Room {
        side: width >= WITH_SIDE,
        detail: match () {
            _ if width >= WITH_PANE => Detail::Pane,
            _ if height >= WITH_STRIP => Detail::Strip,
            _ => Detail::None,
        },
    }
}

/// How the assets are laid out: tiles, or a list with one to a row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct AssetGrid {
    pub(super) grid: Grid,
    /// A tile's width; `None` for the list.
    pub(super) tile: Option<f32>,
    pub(super) row: f32,
}

fn asset_grid(count: usize, width: f32, tile: Option<f32>, scale: f32) -> AssetGrid {
    let Some(tile) = tile else {
        return AssetGrid {
            grid: Grid { columns: 1, count },
            tile: None,
            row: LIST_ROW * scale,
        };
    };
    let columns = grid::columns(width, tile);
    // Stretched to the full width, so no strip is left empty at the right.
    let tile = ((width - GAP) / columns as f32 - GAP).floor().max(24.);
    AssetGrid {
        grid: Grid { columns, count },
        tile: Some(tile),
        row: tile + CAPTION * scale + GAP,
    }
}

/// `child`, whose size goes in `size`. A change asks for one more draw, so
/// a resize settles at once.
fn measured(size: Rc<Cell<Size<Pixels>>>, shell: EntityId, child: AnyElement) -> Div {
    div()
        .size_full()
        .on_children_prepainted(move |bounds, window, cx| {
            let Some(bounds) = bounds.first() else {
                return;
            };
            let (old, new) = (size.get(), bounds.size);
            let moved = |a: Pixels, b: Pixels| (f32::from(a) - f32::from(b)).abs() >= 0.5;
            if !moved(old.width, new.width) && !moved(old.height, new.height) {
                return;
            }
            size.set(new);
            cx.notify(shell);
            // A floated dock is its own window and doesn't draw on the
            // shell's notify; a refresh during a draw is dropped.
            let handle = window.window_handle();
            cx.defer(move |cx| {
                let _ = handle.update(cx, |_, window, _| window.refresh());
            });
        })
        .child(child)
}

/// A message where the assets would be, under `glyph`.
fn message(glyph: AnyElement, text: impl Into<SharedString>, color: Rgba) -> Div {
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .px(px(24.))
        .child(div().text_color(tokens::text3()).child(glyph))
        .child(
            div()
                .max_w(px(320.))
                .text_center()
                .whitespace_normal()
                .text_size(tokens::text_sm())
                .line_height(tokens::line_sm())
                .text_color(color)
                .child(text.into()),
        )
}

fn notice(icon: IconName, text: impl Into<SharedString>) -> Div {
    let glyph = Icon::new(icon).size(px(22.)).into_any_element();
    message(glyph, text, tokens::text2())
}

fn trouble(why: &str) -> Div {
    let glyph = Icon::new(IconName::TriangleAlert).size(px(22.));
    message(
        glyph.into_any_element(),
        why.to_owned(),
        tokens::text_error(),
    )
}

fn waiting(text: impl Into<SharedString>) -> Div {
    message(ui::spinner("assets-wait", 22.), text, tokens::text2())
}

impl Shell {
    pub(super) fn asset_grid(&self, count: usize) -> AssetGrid {
        let manager = &self.asset_manager;
        asset_grid(
            count,
            f32::from(manager.grid_size.get().width),
            manager.prefs.tile(),
            f32::from(tokens::scaled(1.)),
        )
    }

    /// How many whole rows of assets show, for the page keys.
    pub(super) fn asset_rows_on_screen(&self) -> usize {
        let height = f32::from(self.asset_manager.grid_size.get().height);
        (height / self.asset_grid(0).row).floor().max(1.) as usize
    }

    pub(in crate::shell) fn asset_manager_dock(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Option<AnyElement>, Option<AnyElement>) {
        self.ensure_asset_query(window, cx);
        self.rescan_assets(cx);
        self.open_replace_asset(window, cx);
        self.asset_manager.previews.begin();
        let overflow = menu::dropdown(
            self,
            MenuId::AssetManagerOverflow,
            chrome::dock_options_trigger(
                "assets-overflow",
                IconName::Ellipsis,
                16.,
                t!("assetmanager-options"),
            ),
            self.move_items(Panel::AssetManager),
            cx,
        );
        let size = self.asset_manager.size.get();
        let room = room(f32::from(size.width), f32::from(size.height));
        let toolbar = self.asset_toolbar(room.side, window, cx);
        let account = self.asset_account(cx);
        let content = self.asset_content(cx);
        let places = self.asset_manager.folder == Folder::Places;
        let (pane, strip) = match room.detail {
            _ if places => (None, None),
            Detail::Pane => (Some(self.asset_pane(cx)), None),
            Detail::Strip => (None, self.asset_strip(cx)),
            Detail::None => (None, None),
        };
        let side = room.side.then(|| {
            let side = self.asset_side(cx);
            [side, self.asset_splitter()]
        });
        let menu = self.asset_menu(window, cx);
        self.load_asset_previews(cx);
        let middle = h_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .items_start()
            .on_drag_move(
                cx.listener(|shell, event: &DragMoveEvent<SideDrag>, _, cx| {
                    let x = event.event.position.x - event.bounds.left();
                    shell.drag_asset_side(x, cx);
                }),
            )
            .on_drop(cx.listener(|shell, _: &SideDrag, _, _| shell.save_settings()))
            .children(side.into_iter().flatten())
            .child(div().flex_1().min_w_0().h_full().child(content))
            .children(pane);
        let mut body = v_flex()
            .size_full()
            .p(px(10.))
            .gap(px(8.))
            .on_key_down(cx.listener(|shell, event: &KeyDownEvent, window, cx| {
                if shell.asset_key(event, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(toolbar)
            .children(account)
            .child(middle)
            .children(strip)
            .children(menu);
        if let Some(focus) = &self.asset_manager.focus {
            // Listed for Tab like every other stop of the window.
            self.tab_order.register(focus);
            let focus = focus
                .clone()
                .tab_index(self.tab_order.next())
                .tab_stop(true);
            body = body.track_focus(&focus);
        }
        let shell = cx.entity_id();
        let body = measured(
            self.asset_manager.size.clone(),
            shell,
            body.into_any_element(),
        );
        (
            Some(overflow.into_any_element()),
            Some(body.into_any_element()),
        )
    }

    /// The assets themselves, or why there are none to see.
    fn asset_content(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let folder = self.asset_manager.folder;
        if folder == Folder::Places {
            return self.asset_places(cx);
        }
        let shown = self.shown_assets(cx);
        if shown.len() == 0 {
            return self.asset_nothing(&shown).into_any_element();
        }
        let layout = self.asset_grid(shown.len());
        let list = uniform_list(
            "assets-grid",
            layout.grid.rows(),
            cx.processor(move |shell, range: std::ops::Range<usize>, _, cx| {
                shell.asset_rows(range, cx)
            }),
        )
        .track_scroll(&self.asset_manager.scroll)
        .size_full()
        .into_any_element();
        let grid = measured(self.asset_manager.grid_size.clone(), cx.entity_id(), list);
        v_flex()
            .size_full()
            .when(layout.tile.is_none(), |this| {
                this.child(self.asset_list_head(cx))
            })
            .child(div().flex_1().min_h_0().w_full().child(grid))
            .into_any_element()
    }

    /// The rows of tiles, or of the list, that `range` asks for.
    fn asset_rows(
        &mut self,
        range: std::ops::Range<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let shown = self.shown_assets(cx);
        let layout = self.asset_grid(shown.len());
        let many = (self.asset_manager.selection.len() > 1).then(|| {
            let assets = self.picked_assets(cx);
            DraggedAssets {
                label: tn!(assets.len(), "assetmanager-assets").into(),
                assets: assets.into(),
            }
        });
        let rows = range
            .map(|row| match layout.tile {
                Some(tile) => {
                    self.asset_tiles(&shown, layout.grid.items(row), tile, many.as_ref(), cx)
                }
                None => self.asset_list_row(&shown, row, many.as_ref(), cx),
            })
            .collect();
        self.load_asset_previews(cx);
        rows
    }

    fn asset_nothing(&self, shown: &Shown) -> Div {
        let manager = &self.asset_manager;
        let query = shown.made_from.query.trim();
        if let Some(shelf) = manager.shelves.get(&manager.folder) {
            match &shelf.load {
                Load::Failed(why) => return trouble(why),
                Load::Loading | Load::Idle => {
                    return waiting(t!("assetmanager-inventory-loading"));
                }
                Load::Ready => {}
            }
        }
        if !shown.pool.is_empty() && !query.is_empty() {
            let text = t!("assetmanager-no-match", query = query);
            return notice(IconName::Search, text);
        }
        let account = &manager.facts.account;
        let fine = IconName::CircleCheck;
        match manager.folder {
            folder if !folder.is_place() => {
                notice(IconName::Package, t!("assetmanager-inventory-empty"))
            }
            _ if manager.index_stamp == 0 => waiting(t!("assetmanager-place-loading")),
            Folder::Missing => match manager.checking() {
                Some((known, all)) => {
                    waiting(t!("assetmanager-checking", known = known, all = all))
                }
                None if *account == Account::Offline => {
                    notice(IconName::WifiOff, t!("assetmanager-offline"))
                }
                None => notice(fine, t!("assetmanager-empty-missing")),
            },
            Folder::NotYours if *account == Account::SignedOut => {
                notice(IconName::UserX, t!("assetmanager-makers-signed-out"))
            }
            Folder::NotYours => notice(fine, t!("assetmanager-empty-not-yours")),
            Folder::Local => notice(IconName::HardDrive, t!("assetmanager-local-empty")),
            Folder::Idle => notice(fine, t!("assetmanager-empty-idle")),
            Folder::Large => notice(fine, t!("assetmanager-empty-large")),
            _ => notice(IconName::Images, t!("assetmanager-place-empty")),
        }
    }

    fn asset_places(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let query = self.asset_query_text(cx);
        let rows = self.place_items(&query, cx);
        let nothing = match &self.asset_manager.places_load {
            Load::Idle => notice(IconName::Map, t!("assetmanager-places-unlinked")),
            Load::Loading => waiting(t!("assetmanager-places-loading")),
            Load::Failed(why) => trouble(why),
            Load::Ready if rows.is_empty() => {
                let text = t!("assetmanager-places-no-match", query = query.trim());
                notice(IconName::Search, text)
            }
            Load::Ready => {
                return v_flex()
                    .id("assets-places")
                    .size_full()
                    .overflow_y_scroll()
                    .children(rows)
                    .into_any_element();
            }
        };
        nothing.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn a_narrow_dock_folds_the_tree_then_moves_the_detail_down() {
        let wide = room(900., 300.);
        assert_eq!((wide.side, wide.detail), (true, Detail::Pane));
        let middle = room(500., 400.);
        assert_eq!((middle.side, middle.detail), (true, Detail::Strip));
        let narrow = room(300., 600.);
        assert_eq!((narrow.side, narrow.detail), (false, Detail::Strip));
        // Too low for a strip to leave anything.
        assert_eq!(room(500., 180.).detail, Detail::None);
    }

    #[::core::prelude::v1::test]
    fn tiles_fill_the_width_and_the_smallest_size_is_a_list() {
        let tiles = asset_grid(100, 640., Some(96.), 1.);
        assert_eq!(tiles.grid.columns, 6);
        let side = tiles.tile.unwrap();
        let used = tiles.grid.columns as f32 * (side + GAP) + GAP;
        assert!(side >= 96. && used <= 640. && used > 640. - 6.);
        let list = asset_grid(100, 640., None, 1.);
        assert_eq!((list.grid.columns, list.grid.rows()), (1, 100));
    }
}
