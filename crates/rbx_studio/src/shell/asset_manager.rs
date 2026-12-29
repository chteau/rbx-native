//! Home › Assets: the Asset Manager dock, a browser over everything the
//! place uses. A tree of folders on the left (by kind, plus the ones worth
//! a look: not yours, unused, missing, large), then the signed-in user's
//! inventory, their groups' uploads and the experience's places; tiles or a
//! list on the right; and what is known about the selected asset beside or
//! under it.
//!
//! The place is read on a background thread (`collect`), again only when a
//! change could matter, and only while the dock shows. Who made each asset
//! (`makers`) and the pictures (`previews`) arrive after it. What shows is
//! worked out once per change (`Shell::shown_assets`), and only the rows on
//! screen are built (`grid`).

mod actions;
pub(super) mod collect;
mod comments;
mod detail;
pub(super) mod drag;
mod facts;
mod filter;
mod grid;
mod inventory;
mod keys;
mod list;
mod local;
mod makers;
mod menus;
mod places;
mod places_view;
mod previews;
mod replace;
mod selection;
mod side;
mod tiles;
mod toolbar;
mod view;
pub(super) mod wave;

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::slider::SliderState;
use gpui_kit::*;
use rbx_assets::AssetRef;
use rbx_dom::Change;

use super::Shell;
use crate::settings::AssetBrowser;
use collect::Asset;
use facts::Facts;
use filter::{Folder, Query, Sort};
use inventory::Shelf;
use previews::Previews;
use selection::Selection;

/// How long the place has to settle before it is read again.
const SETTLE: Duration = Duration::from_millis(400);

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub(super) enum Load {
    #[default]
    Idle,
    Loading,
    Ready,
    Failed(String),
}

/// The index's and the facts' stamps something was worked out at.
type Stamps = (u64, u64);

#[derive(Default)]
pub(crate) struct AssetManager {
    prefs: AssetBrowser,
    folder: Folder,
    query: Option<Entity<InputState>>,
    _query_changed: Option<Subscription>,
    lang: usize,
    sort: Sort,

    /// What the place uses, as last read, and a count of those reads (0
    /// before the first).
    index: Arc<Vec<Asset>>,
    index_stamp: u64,
    /// Whether `index` still says what the place holds.
    fresh: bool,
    scanning: bool,

    facts: Facts,
    makers: makers::Asking,
    /// The user's inventory and each group's uploads, once opened.
    shelves: HashMap<Folder, Shelf>,
    shelves_stamp: u64,

    shown: Option<Shown>,
    /// How many each folder holds, for the index and facts they were
    /// counted from.
    counts: Option<(Stamps, Rc<HashMap<Folder, usize>>)>,

    selection: Selection,
    previews: Previews,
    focus: Option<FocusHandle>,
    scroll: UniformListScrollHandle,
    /// The tile size slider, made with the first draw.
    zoom: Option<Entity<SliderState>>,
    /// The size the last frame gave the dock and its grid.
    size: Rc<Cell<Size<Pixels>>>,
    grid_size: Rc<Cell<Size<Pixels>>>,
    /// Where the open context menu was asked for.
    menu_at: Point<Pixels>,
    replace: replace::Replacing,
    local: local::Local,

    /// The linked experience's places; `None` before a fetch or unlinked.
    places: Option<places::Listing>,
    /// Idle means the file isn't linked to a published place.
    places_load: Load,
    /// The place being downloaded to open, if any.
    opening: Option<u64>,
    /// The place the open file is linked to, read at the last refresh.
    places_here: Option<u64>,
    places_generation: u64,
}

/// What the list shows: positions in `pool`, in order.
#[derive(Clone)]
struct Shown {
    made_from: ShownFrom,
    pool: Arc<Vec<Asset>>,
    order: Rc<Vec<usize>>,
}

#[derive(Clone, PartialEq)]
struct ShownFrom {
    folder: Folder,
    query: String,
    sort: Sort,
    stamps: [u64; 3],
}

impl Shown {
    fn len(&self) -> usize {
        self.order.len()
    }

    fn get(&self, at: usize) -> Option<&Asset> {
        self.pool.get(*self.order.get(at)?)
    }

    fn keys(&self) -> impl Iterator<Item = &AssetRef> {
        self.order
            .iter()
            .filter_map(|&at| self.pool.get(at))
            .map(|asset| &asset.key)
    }

    fn position(&self, key: &AssetRef) -> Option<usize> {
        self.keys().position(|have| have == key)
    }
}

impl AssetManager {
    pub(crate) fn new(prefs: AssetBrowser) -> Self {
        AssetManager {
            prefs,
            ..AssetManager::default()
        }
    }

    pub(crate) fn prefs(&self) -> AssetBrowser {
        self.prefs
    }

    /// The asset `key` names: from the place when it uses it, else from
    /// whichever inventory has it.
    fn asset(&self, key: &AssetRef) -> Option<&Asset> {
        self.in_place(key).or_else(|| {
            self.shelves
                .values()
                .find_map(|shelf| shelf.assets.iter().find(|asset| asset.key == *key))
        })
    }

    /// `index` is in the order of its keys.
    fn in_place(&self, key: &AssetRef) -> Option<&Asset> {
        let at = self.index.binary_search_by(|asset| asset.key.cmp(key));
        at.ok().map(|at| &self.index[at])
    }

    /// What the open folder draws from: the place's assets, or a shelf's
    /// with what the place knows about them added.
    fn pool(&self) -> Arc<Vec<Asset>> {
        if self.folder.is_place() {
            return self.index.clone();
        }
        let Some(shelf) = self.shelves.get(&self.folder) else {
            return Arc::default();
        };
        let assets = shelf.assets.iter().map(|asset| {
            let used = self.in_place(&asset.key);
            Asset {
                users: used.map(|used| used.users.clone()).unwrap_or_default(),
                texts: used.map(|used| used.texts.clone()).unwrap_or_default(),
                ..asset.clone()
            }
        });
        Arc::new(assets.collect())
    }
}

impl Shell {
    /// The search field, made the first time the dock shows, and kept in
    /// the interface's language.
    fn ensure_asset_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
        let changed = cx.subscribe_in(
            &query,
            window,
            |shell, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    let scroll = &shell.asset_manager.scroll;
                    scroll.scroll_to_item(0, ScrollStrategy::Top);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => shell.leave_asset_search(window, cx),
                _ => {}
            },
        );
        self.asset_manager.query = Some(query);
        self.asset_manager._query_changed = Some(changed);
        self.asset_manager.focus = Some(cx.focus_handle());
    }

    fn asset_query_text(&self, cx: &App) -> String {
        self.asset_manager
            .query
            .as_ref()
            .map(|query| query.read(cx).value().to_string())
            .unwrap_or_default()
    }

    fn set_asset_folder(&mut self, folder: Folder, cx: &mut Context<Self>) {
        let manager = &mut self.asset_manager;
        if manager.folder != folder {
            manager.folder = folder;
            manager.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        match folder {
            Folder::Places if manager.places_load == Load::Idle => self.refresh_places(cx),
            Folder::Inventory | Folder::Group(_) => self.load_shelf(folder, false, cx),
            // Signed out, what is gone is only looked for on request.
            Folder::Missing => self.ask_makers(cx),
            _ => {}
        }
        cx.notify();
    }

    /// The button: the place read again, and everything Roblox answered
    /// that could have changed asked again.
    fn refresh_assets(&mut self, cx: &mut Context<Self>) {
        let manager = &mut self.asset_manager;
        manager.fresh = false;
        manager.previews.retry();
        self.forget_makers();
        let folder = self.asset_manager.folder;
        match folder {
            Folder::Places => self.refresh_places(cx),
            Folder::Inventory | Folder::Group(_) => self.load_shelf(folder, true, cx),
            _ => {}
        }
        self.ask_makers(cx);
        cx.notify();
    }

    /// `changes` were made to the place: whether to read it again.
    pub(super) fn assets_dom_changed(&mut self, changes: &[Change]) {
        let manager = &mut self.asset_manager;
        if manager.fresh && collect::touches_assets(&self.dom, changes) {
            manager.fresh = false;
        }
    }

    /// Reads the place again if it changed, off the UI thread. Called by
    /// the dock's draw, so a hidden dock costs nothing.
    fn rescan_assets(&mut self, cx: &mut Context<Self>) {
        // While something runs, the tree is the running game's.
        let running = self.live_shown() || self.local_run_shown();
        let manager = &mut self.asset_manager;
        if manager.fresh || manager.scanning || running {
            return;
        }
        manager.scanning = true;
        let settle = manager.index_stamp > 0;
        cx.spawn(async move |this, cx| {
            if settle {
                cx.background_executor().timer(SETTLE).await;
            }
            let Ok((dom, folder)) = this.update(cx, |shell, _| {
                shell.asset_manager.fresh = true;
                let folder = rbx_assets::beside::folder_of(&shell.path);
                (shell.dom.clone(), folder)
            }) else {
                return;
            };
            let assets = cx
                .background_spawn(async move { local::with_files(collect::collect(&dom), &folder) })
                .await;
            let _ = this.update(cx, |shell, cx| {
                let manager = &mut shell.asset_manager;
                manager.scanning = false;
                if manager.index_stamp == 0 || *manager.index != assets {
                    manager.index = Arc::new(assets);
                    manager.index_stamp += 1;
                }
                shell.measure_assets(cx);
                shell.ask_makers(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// What the open folder, the search and the sort leave, worked out
    /// again only when one of them or what they look at changed.
    fn shown_assets(&mut self, cx: &App) -> Shown {
        let query = self.asset_query_text(cx);
        let manager = &mut self.asset_manager;
        let made_from = ShownFrom {
            folder: manager.folder,
            query,
            sort: manager.sort,
            stamps: [
                manager.index_stamp,
                manager.facts.stamp,
                manager.shelves_stamp,
            ],
        };
        if let Some(shown) = &manager.shown {
            if shown.made_from == made_from {
                return shown.clone();
            }
        }
        let pool = manager.pool();
        let order = filter::order(
            &pool,
            &manager.facts,
            made_from.folder,
            &Query::parse(&made_from.query),
            made_from.sort,
        );
        let shown = Shown {
            made_from,
            pool,
            order: Rc::new(order),
        };
        manager.shown = Some(shown.clone());
        shown
    }

    fn asset_counts(&mut self) -> Rc<HashMap<Folder, usize>> {
        let manager = &mut self.asset_manager;
        let stamp = (manager.index_stamp, manager.facts.stamp);
        if let Some((counted, counts)) = &manager.counts {
            if *counted == stamp {
                return counts.clone();
            }
        }
        let counts = Rc::new(filter::counts(&manager.index, &manager.facts));
        manager.counts = Some((stamp, counts.clone()));
        counts
    }
}
