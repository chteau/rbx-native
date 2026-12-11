//! Home: New / Recent / My Games, the sidebar with its
//! key card, and the open flow, LocalCopy, Downloading, DownloadError,
//! that ends in the editor. State and flows live here; the pages are drawn
//! in `view`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::select::{SearchableVec, SelectEvent, SelectState};
use gpui_kit::component::{IndexPath, Root};
use gpui_kit::*;
use rbx_cloud::{Experience, Experiences, Grant, KeyReport};

use super::cache::GamesCache;
use super::{fixtures, Boot};
use crate::home::{self, RecentPlace};

mod archived;
mod capture;
mod games;
mod new_experience;
mod open;
mod recent_actions;
mod shared;
mod view;

use capture::PAGE_VARIABLE;
pub(super) use recent_actions::RecentMenu;
use shared::Shared;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    Home,
    Recent,
    MyGames,
    Shared,
}

/// What Home knows about the stored key.
pub(super) enum KeyState {
    Missing,
    Checking,
    Ready {
        owner: String,
        report: KeyReport,
    },
    /// Stored, but the check failed (refused, network), Home still lists
    /// what it can.
    Unchecked,
}

pub(super) enum Games {
    Loading,
    Loaded(Experiences),
    Failed(String),
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum LinkState {
    Idle,
    Resolving,
    NotALink,
    NoPlace(u64),
    NoAccess,
    Unreachable,
}

pub(super) enum Dialog {
    LocalCopy {
        experience: Experience,
        path: PathBuf,
        replace: bool,
    },
    Downloading {
        experience: Experience,
    },
    /// The editor is loading `name`: Home blocks while it does, so this is
    /// on screen first.
    Opening {
        name: String,
    },
    Error {
        experience: Option<Experience>,
        title: String,
        status: Option<u16>,
        reason: String,
    },
    /// Recent's Archive, or Restore when `restore`, asking first; `busy`
    /// while the call runs, `error` when Roblox refused it.
    Archive {
        place: RecentPlace,
        restore: bool,
        busy: bool,
        error: Option<String>,
    },
    /// Right-click on a user template in New, asking before it is deleted.
    DeleteTemplate {
        template: crate::place_templates::PlaceTemplate,
        error: Option<String>,
    },
    /// The game picker's New experience form; `busy` while Roblox creates
    /// it, `error` when it refused.
    NewExperience {
        busy: bool,
        error: Option<String>,
    },
}

pub(crate) struct HomeWindow {
    pub(super) boot: Boot,
    /// A place is on its way into the editor: more clicks must not make
    /// more copies of it.
    pub(super) opening: bool,
    pub(super) page: Page,
    pub(super) key: KeyState,
    /// The account's name from the last check that reached Roblox, for the
    /// sidebar card while this launch's check is running or can't run.
    pub(super) known_owner: Option<String>,
    pub(super) games: Games,
    pub(super) icons: HashMap<u64, Arc<RenderImage>>,
    pub(super) recent: Vec<RecentPlace>,
    /// Every list of games and places as rows rather than the grid of
    /// cards; saved in settings.
    pub(super) list_layout: bool,
    /// "Shared with me", listed for the web sign-in.
    pub(super) shared: Shared,
    /// A cached shared list is showing while the fresh one loads.
    pub(super) shared_refreshing: bool,
    pub(super) recent_menu: Option<RecentMenu>,
    /// The user's saved place templates, listed after the built-in ones.
    pub(super) templates: Vec<crate::place_templates::PlaceTemplate>,
    /// The editor's Roblox web sign-in, which Archive needs.
    pub(super) session: Option<rbx_cloud::heartbeats::SessionCookie>,
    /// Auto-Recovery copies no editor owns, read as Home opens.
    pub(super) recovered: Vec<crate::recovery::Leftover>,
    pub(super) search: Entity<InputState>,
    pub(super) link: Entity<InputState>,
    pub(super) link_state: LinkState,
    /// The "Add by link" field row, when the note that normally holds it is
    /// hidden (see [`HomeWindow::note_visible`]).
    pub(super) link_open: bool,
    /// Whether the link field has the caret: unfocused, a long link shows
    /// ellipsized instead of clipped (the kit's input can only scroll).
    pub(super) link_focused: bool,
    pub(super) dialog: Option<Dialog>,
    /// Bumped per open, so Cancel drops a download still in flight.
    pub(super) serial: u64,
    pub(super) handle: AnyWindowHandle,
    /// The key's account, once checked: whose cache file is in use.
    pub(super) user_id: Option<u64>,
    pub(super) cache: GamesCache,
    /// A cached listing is showing while the fresh one loads.
    pub(super) refreshing: bool,
    /// My Games' owner filter: `None` is the key's own account, `Some` a
    /// group id.
    pub(super) owner: Option<u64>,
    /// The group whose games are being fetched.
    pub(super) group_loading: Option<u64>,
    pub(super) owner_select: Entity<SelectState<SearchableVec<SharedString>>>,
    /// The dropdown's rows, in order: `None` is "You".
    pub(super) owner_options: Vec<(Option<u64>, SharedString)>,
    /// The rows changed; handed to the dropdown on the next render, which
    /// is where a window to do it with is at hand.
    pub(super) owner_options_dirty: bool,
    /// Set when this is the editor's game picker rather than Home: My Games
    /// alone, and a card or an added link hands its experience here instead
    /// of opening it.
    pub(super) pick: Option<Pick>,
    /// The picker offers New experience: only when it picks where to publish.
    pub(super) offer_new: bool,
    pub(super) new_experience: new_experience::NewExperienceForm,
    /// Help, in the title bar (macOS has it in the system menu bar).
    #[cfg(not(target_os = "macos"))]
    pub(super) help: Entity<crate::menu_bar::MenuBar>,
    /// The language the cached input and dropdown texts were made in.
    lang: usize,
    _subscriptions: Vec<Subscription>,
}

/// Where the game picker hands the picked experience. For an experience
/// added by place ID or link, `root_place_id` is that place (see
/// `rbx_cloud::Client::experience_of_place`).
/// The note, when there is one, is a warning to show beside the link.
pub(crate) type Pick = Rc<dyn Fn(Experience, Option<String>, &mut App)>;

/// `RBX_STUDIO_LAUNCHER_PAGE=home|recent|games|shared` and
/// `RBX_STUDIO_LAUNCHER_DIALOG=localcopy|downloading|error|newexperience` (with
/// `RBX_STUDIO_LAUNCHER_LINK=<text>|<text>@resolving|@notlink|@noplace|@noaccess`):
impl HomeWindow {
    pub(super) fn new(boot: Boot, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(t!("launcher-search-placeholder")));
        let link =
            cx.new(|cx| InputState::new(window, cx).placeholder(t!("launcher-link-placeholder")));
        let owner_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(vec![SharedString::from(t!("launcher-owner-you"))]),
                Some(IndexPath::new(0)),
                window,
                cx,
            )
        });
        let new_experience = new_experience::NewExperienceForm::new(window, cx);
        let subscriptions = vec![
            new_experience::follow_creator(&new_experience, cx),
            cx.subscribe(&owner_select, |this, _, event: &SelectEvent<_>, cx| {
                let SelectEvent::Confirm(Some(label)) = event else {
                    return;
                };
                if let Some(&(owner, _)) = this.owner_options.iter().find(|(_, l)| l == label) {
                    this.pick_owner(owner, cx);
                }
            }),
            cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe_in(
                &link,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => {
                        if this.link_state != LinkState::Resolving {
                            this.link_state = LinkState::Idle;
                        }
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => this.add_link(window, cx),
                    InputEvent::Focus => {
                        this.link_focused = true;
                        cx.notify();
                    }
                    InputEvent::Blur => {
                        this.link_focused = false;
                        if this.link.read(cx).value().is_empty() {
                            this.link_open = false;
                        }
                        cx.notify();
                    }
                },
            ),
        ];
        let list_layout = boot.borrow().as_ref().map_or_else(
            || crate::settings::Settings::load().home_list,
            |boot| boot.settings.home_list,
        );
        let mut this = HomeWindow {
            boot,
            opening: false,
            page: match std::env::var(PAGE_VARIABLE).as_deref() {
                Ok("recent") => Page::Recent,
                Ok("games") => Page::MyGames,
                Ok("shared") => Page::Shared,
                _ => Page::Home,
            },
            key: KeyState::Missing,
            known_owner: None,
            games: Games::Loading,
            icons: HashMap::new(),
            recent: home::recent(),
            list_layout,
            // Until the keyring says whether there is a sign-in.
            shared: Shared::Loading,
            shared_refreshing: false,
            recent_menu: None,
            templates: Vec::new(),
            session: None,
            recovered: crate::recovery::folder()
                .map(|folder| crate::recovery::leftovers(&folder))
                .unwrap_or_default(),
            search,
            link,
            link_state: LinkState::Idle,
            link_open: false,
            link_focused: false,
            dialog: None,
            serial: 0,
            handle: window.window_handle(),
            user_id: None,
            cache: GamesCache::default(),
            refreshing: false,
            owner: None,
            group_loading: None,
            owner_select,
            owner_options: vec![(None, t!("launcher-owner-you").into())],
            owner_options_dirty: true,
            pick: None,
            offer_new: false,
            new_experience,
            #[cfg(not(target_os = "macos"))]
            help: crate::menu_bar::home_bar(cx),
            lang: crate::i18n::generation(),
            _subscriptions: subscriptions,
        };
        this.reload(cx);
        this.follow_network(cx);
        this.load_session(cx);
        this.apply_capture_state(window, cx);
        this.apply_recent_capture(window, cx);
        this
    }

    /// Draws again whenever the network comes or goes: what needs Roblox is
    /// greyed out offline (`crate::offline`), and checks the key again when
    /// it comes back.
    /// Home opens before any editor, so it starts the network watch.
    fn follow_network(&mut self, cx: &mut Context<Self>) {
        rbx_net::watch();
        cx.spawn(async move |this, cx| {
            let mut net = rbx_net::status();
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(2))
                    .await;
                let now = rbx_net::status();
                let was = std::mem::replace(&mut net, now);
                let alive = this.update(cx, |this, cx| {
                    // Back online: a key check that couldn't reach Roblox
                    // runs again, rather than saying so until Home reopens.
                    if was.offline() && !now.offline() && matches!(this.key, KeyState::Unchecked) {
                        this.reload(cx);
                    }
                    if was != now {
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// Keeps how this window is (where, how big, maximized) for the next
    /// Home, which File › Close Place opens.
    pub(super) fn follow_bounds(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        super::remember_home_bounds(window.window_bounds(), cx);
        self._subscriptions
            .push(cx.observe_window_bounds(window, |_, window, cx| {
                super::remember_home_bounds(window.window_bounds(), cx);
            }));
    }

    /// The editor's game picker: Home's My Games page, listing, cache and
    /// add-by-link, with no editor to boot from it.
    pub(super) fn picker(
        pick: Pick,
        shell: Option<WeakEntity<crate::shell::Shell>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self::new(Rc::new(RefCell::new(None)), window, cx);
        this.page = Page::MyGames;
        this.pick = Some(pick);
        this.offer_new = shell.is_some();
        if let Some(shell) = shell.and_then(|shell| shell.upgrade()) {
            // The keyring read in `new` misses a sign-in that lands while
            // the picker is open; follow the shell's whenever it changes.
            let mut seen = shell.read(cx).roblox_session().is_some();
            this._subscriptions
                .push(cx.observe(&shell, move |this, shell, cx| {
                    let session = shell.read(cx).roblox_session();
                    if session.is_some() != seen {
                        seen = session.is_some();
                        this.session = session;
                        cx.notify();
                    }
                }));
        }
        this
    }

    /// The groups the owner dropdown lists after "You", by name.
    pub(super) fn set_groups(&mut self, mut groups: Vec<rbx_cloud::Group>) {
        groups.sort_by_key(|g| g.name.to_lowercase());
        let you: (Option<u64>, SharedString) = (None, t!("launcher-owner-you").into());
        let options: Vec<(Option<u64>, SharedString)> = std::iter::once(you)
            .chain(groups.into_iter().map(|g| (Some(g.id), g.name.into())))
            .collect();
        if options != self.owner_options {
            self.owner_options = options;
            self.owner_options_dirty = true;
        }
        if self
            .owner
            .is_some_and(|id| !self.owner_options.iter().any(|(o, _)| *o == Some(id)))
        {
            self.owner = None;
        }
    }

    /// The report's grants, when the key was checked.
    fn report(&self) -> Option<&KeyReport> {
        match &self.key {
            KeyState::Ready { report, .. } => Some(report),
            _ => None,
        }
    }

    fn granted(&self, scope: &str) -> bool {
        self.report().is_some_and(|report| {
            report
                .checks
                .iter()
                .any(|c| c.permission.scope == scope && c.grant.granted())
        })
    }

    /// The partial-listing note shows unless My Games is already complete:
    /// the key lists private experiences through the Inventory API, or
    /// every scope it holds is restricted to named universes.
    pub(super) fn note_visible(&self) -> bool {
        // Nothing to say until the key has been checked.
        let Some(report) = self.report() else {
            return false;
        };
        let all_restricted = report
            .checks
            .iter()
            .filter(|c| c.grant.granted())
            .all(|c| matches!(c.grant, Grant::Universes(_)));
        !self.granted("user.inventory-item:read") && !all_restricted
    }

    pub(super) fn groups_off(&self) -> bool {
        self.report().is_some() && !self.granted("legacy-group:manage")
    }

    pub(super) fn has_key(&self) -> bool {
        !matches!(self.key, KeyState::Missing)
    }
}

/// Re-reads the key and My Games in every open Home window: the Keychain
/// answered after startup stopped waiting on it.
pub(crate) fn reload_all(cx: &mut App) {
    for window in cx.windows() {
        let Some(root) = window.downcast::<Root>() else {
            continue;
        };
        let _ = root.update(cx, |root, _, cx| {
            let view = crate::window_blur::content(root.view(), cx);
            if let Ok(home) = view.downcast::<HomeWindow>() {
                home.update(cx, |home, cx| home.reload(cx));
            }
        });
    }
}

pub(super) fn decode_icon(bytes: &[u8]) -> Option<Arc<RenderImage>> {
    let rgba = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = rgba.dimensions();
    crate::render_image::to_render_image(rgba.into_raw(), w, h)
}

pub(super) fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

impl Render for HomeWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if crate::i18n::changed(&mut self.lang) {
            self.search.update(cx, |input, cx| {
                input.set_placeholder(t!("launcher-search-placeholder"), window, cx)
            });
            self.link.update(cx, |input, cx| {
                input.set_placeholder(t!("launcher-link-placeholder"), window, cx)
            });
            if let Some((None, label)) = self.owner_options.first_mut() {
                *label = t!("launcher-owner-you").into();
                self.owner_options_dirty = true;
            }
            self.new_experience.relabel(window, cx);
            if self.pick.is_some() {
                window.set_window_title(t!("launcher-link-title"));
            }
        }
        self.render_view(window, cx)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_grid_follows_the_column_rule() {
        // 1440 wide: 1440 - 232 - 64 = 1144 of content, 6 columns.
        assert_eq!(super::view::columns(1144.), 6);
        assert_eq!(super::view::columns(500.), 3);
        assert_eq!(super::view::columns(3000.), 8);
    }

    #[test]
    fn a_path_under_home_reads_with_a_tilde() {
        let Ok(home) = std::env::var("HOME") else {
            return;
        };
        let path = std::path::PathBuf::from(format!("{home}/RbxNative/a.rbxl"));
        assert_eq!(super::view::display_path(&path), "~/RbxNative/a.rbxl");
    }
}
