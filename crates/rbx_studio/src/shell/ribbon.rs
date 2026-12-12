//! **Row C**: the ribbon: grouped commands for whichever category tab Row
//! B has selected (Row B itself lives in `shell::chrome`, since it is a tab
//! strip like Row A's, not ribbon content).
//!
//! Two button shapes, both the frame's:
//!
//! - a **tile**, 42px wide, icon over label, filling the ribbon's height,
//!   for the commands worth aiming at;
//! - a **stack**, 78px wide, three rows of icon-beside-label, for the
//!   ones that belong to the tile beside them (Copy's paste/cut/duplicate)
//!   or that are really a readout (the snap increments).
//!
//! Which tiles each tab shows, and in what order, is `layout`'s: Roblox
//! Studio 0.748's ribbon, with this editor's own commands beside their
//! nearest Studio neighbour. A Studio command this editor doesn't have
//! isn't drawn at all; a tile that is drawn but has nothing to act on yet
//! (Copy with nothing selected, Play mid-test) greys with the reason on
//! hover, the same rule `menu_bar`'s greyed items follow.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::roving::Roving;

use std::cell::Cell;

use crate::script_templates::ScriptTemplates;
use crate::tokens;
use crate::transform::Tool;

use super::layout::BarPlace;
use super::menu::{self, MenuId};
use super::play::{session::StopReason, Phase};
use super::Shell;

mod commands;
mod items;
pub(super) mod layout;
pub(super) mod model_tiles;
mod overflow;
mod toggles;
mod vertical;

#[cfg(test)]
pub(super) use commands::PART_INSERTS;
pub(super) use commands::{palette_entries, RibbonCommand, GUI_INSERTS, SUN_BODIES, SUN_MODES};
use commands::{Insert, SCRIPT_INSERTS};
pub(super) use model_tiles::is_locked;
pub(super) use overflow::RibbonScroll;
pub(super) use toggles::dock_face;
pub(super) use vertical::{column_width, tab_grid};

/// The ribbon's category tabs: Studio's, in Studio's order, plus Test,
/// which holds what Studio 0.748 keeps in its quick-access row and Test
/// menu (Play, Stop, the device and controller emulators).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(crate) enum Tab {
    #[default]
    Home,
    Avatar,
    Ui,
    Script,
    Model,
    Test,
    Plugins,
}

impl Tab {
    pub(super) const ALL: [Tab; 7] = [
        Tab::Home,
        Tab::Avatar,
        Tab::Ui,
        Tab::Script,
        Tab::Model,
        Tab::Test,
        Tab::Plugins,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Tab::Home => t!("ribbon-tab-home"),
            Tab::Avatar => t!("ribbon-tab-avatar"),
            Tab::Ui => t!("ribbon-tab-ui"),
            Tab::Script => t!("ribbon-tab-script"),
            Tab::Model => t!("ribbon-tab-model"),
            Tab::Test => t!("ribbon-tab-test"),
            Tab::Plugins => t!("ribbon-tab-plugins"),
        }
    }
}

impl Shell {
    /// Row C laid out for `place`: one scrolling row of groups, or on a
    /// side of the window a column where each group's buttons wrap into
    /// rows of the strip's own height (see `vertical`).
    pub(super) fn ribbon(&mut self, place: BarPlace, cx: &mut Context<Self>) -> AnyElement {
        // The ribbon is one Tab stop whose control count depends on the
        // open page, so the group is opened here and closed once the page
        // has actually been built (see `shell::roving`).
        self.ribbon_nav.begin(&self.tab_order, None, cx);
        let mut groups: Vec<Vec<AnyElement>> = Vec::new();
        let tab = self.ribbon_tab;
        let side = place.is_vertical();
        let page = layout::groups(tab, layout::Gates::current());
        let level = self.ribbon_scroll.level(tab, side);
        let dense = layout::dense(tab, level);
        DENSE.with(|cell| cell.set(dense));
        for group in layout::compacted(tab, page, level) {
            if group == [layout::Item::PluginToolbars] {
                groups.extend(self.plugin_toolbar_groups(cx));
                continue;
            }
            groups.push(
                group
                    .into_iter()
                    .flat_map(|item| self.ribbon_item(item, cx))
                    .collect(),
            );
        }

        // One separator between groups, none at either end, the frame's own
        // rhythm, and the reason the groups are built as a list of lists
        // rather than one flat row.
        let gap = px(if dense { 2. } else { 5. });
        let mut children: Vec<AnyElement> = Vec::new();
        for group in groups.into_iter().filter(|group| !group.is_empty()) {
            if !children.is_empty() {
                children.push(match side {
                    true => vertical::separator(),
                    false => separator(),
                });
            }
            children.push(match side {
                true => vertical::group(group, gap),
                false => h_flex()
                    .flex_none()
                    .h_full()
                    .items_stretch()
                    .gap(gap)
                    .children(group)
                    .into_any_element(),
            });
        }
        DENSE.with(|cell| cell.set(false));

        self.ribbon_nav.finish();

        let strip = match side {
            true => vertical::strip(),
            false => h_flex()
                .id("ribbon")
                .w_full()
                .h(tokens::ribbon_height())
                .flex_none()
                .items_stretch()
                // Scrolls rather than clips, with a chevron at each end that
                // has more (see `overflow`). A narrow window or a 2x UI scale
                // makes a page wider than the window, and a ribbon that
                // simply loses its last buttons is WCAG 1.4.4's "loss of
                // content".
                .overflow_x_scroll()
                .pt(tokens::ribbon_pad_top())
                .px(px(if dense { 8. } else { 16. }))
                .pb(tokens::ribbon_pad_bottom())
                .gap(px(if dense { 6. } else { 14. }))
                .bg(tokens::chrome())
                .map(|this| match place {
                    BarPlace::Bottom => this.border_t(px(1.)),
                    BarPlace::Floating => this,
                    _ => this.border_b(px(1.)),
                })
                .border_color(tokens::border()),
        }
        // Arrow keys move between the ribbon's buttons rather than leaving
        // it; Enter and Space are left alone, because GPUI already turns
        // those into a click on whichever button holds focus.
        .on_key_down(cx.listener(|shell, event: &KeyDownEvent, window, cx| {
            if shell.ribbon_nav.key(&event.keystroke, window, cx) {
                cx.stop_propagation();
                cx.notify();
            }
        }))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|shell, event: &MouseDownEvent, window, cx| {
                shell.open_ribbon_menu(event.position, window, cx);
            }),
        )
        .children(children);
        self.ribbon_with_overflow(strip, side, cx)
    }

    /// Studio's first Avatar button, in a group of its own: the orange
    /// figure with a gear that opens the Avatar Settings dock.
    fn avatar_settings_tile(&self, cx: &mut Context<Self>) -> AnyElement {
        let size = tokens::ribbon_icon();
        let badge = div()
            .absolute()
            .right(px(-2.))
            .bottom(px(-1.))
            .size(px(10.))
            .rounded_full()
            .bg(tokens::tile())
            .flex()
            .items_center()
            .justify_center()
            .child(
                Icon::new(IconName::Cog)
                    .size(px(9.))
                    .text_color(tokens::text_full()),
            );
        let icon = div()
            .relative()
            .flex_none()
            .size(size)
            .text_color(tokens::warning())
            .child(crate::ribbon_icons::fill(IconName::PersonStanding, size))
            .child(badge);
        let tile = tile_frame(
            "ribbon-avatar-settings",
            icon,
            t!("ribbon-avatar-settings"),
            true,
        );
        self.ribbon_nav
            .claim(tile, cx)
            .tooltip(|window, cx| {
                super::tooltip::text(t!("ribbon-avatar-settings-tooltip"), window, cx)
            })
            .on_click(cx.listener(|shell, _, _, cx| shell.toggle_avatar_settings(cx)))
            .into_any_element()
    }

    /// Avatar's Setup tile: Studio's tool turns a character mesh into a
    /// rig, which is what the auto-rigger does.
    fn avatar_setup_tile(&self, cx: &mut Context<Self>) -> AnyElement {
        tile(
            &self.ribbon_nav,
            "ribbon-avatar-setup",
            IconName::Settings,
            t!("ribbon-avatar-setup"),
            cx,
        )
        .tooltip(|window, cx| super::tooltip::text(t!("ribbon-avatar-setup-tooltip"), window, cx))
        .on_click(cx.listener(|shell, _, _, cx| shell.choose_autorig(cx)))
        .into_any_element()
    }

    /// The UI tab's Style Editor, as in Studio: the UI Editor on its
    /// Stylesheet sub-tab, lit while that is up.
    fn style_editor_tile(&self, cx: &mut Context<Self>) -> AnyElement {
        let shown = self.stylesheet_shown();
        tile(
            &self.ribbon_nav,
            "ribbon-style-editor",
            IconName::Palette,
            t!("ribbon-style-editor"),
            cx,
        )
        .when(shown, |this| {
            this.bg(tokens::accent_soft())
                .text_color(tokens::check_on())
        })
        .tooltip(|window, cx| super::tooltip::text(t!("ribbon-style-editor-tooltip"), window, cx))
        .on_click(cx.listener(|shell, _, _, cx| shell.reveal_style_editor(cx)))
        .into_any_element()
    }

    fn insert_gui(&self, cx: &mut Context<Self>) -> impl IntoElement + 'static {
        menu::dropdown_in_group(
            self,
            MenuId::InsertGui,
            super::chrome::Trigger::new(tile(
                &self.ribbon_nav,
                "ribbon-insert-gui",
                IconName::AppWindow,
                t!("ribbon-gui"),
                cx,
            )),
            vec![
                insert_item(&GUI_INSERTS[0]),
                insert_item(&GUI_INSERTS[1]),
                insert_item(&GUI_INSERTS[2]),
                insert_item(&GUI_INSERTS[3]),
            ],
            cx,
        )
    }
}

/// A primary or destructive tile's 44x44 floor (WCAG 2.5.5), whatever the
/// UI scale or Large Click Targets say.
pub(super) fn primary(id: &'static str, tile: Stateful<Div>) -> Stateful<Div> {
    tile.debug_selector(|| id.into())
        .min_w(tokens::primary_target())
        .min_h(tokens::primary_target())
}

/// `ROADMAP.md`'s Play/Test section still lists the sandbox-place design
/// all of these would need as open.
impl Shell {
    /// Studio's "Current: Client / Server" switch: which game tree the
    /// Explorer and Properties show while a test runs.
    fn view_tile(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        use super::local_run::windows::Role;
        use super::play::live::View;
        // Server & Clients: the Server window can show the first player's
        // client; a player window shows its own.
        match self.local_run_role() {
            Some(Role::Server { client_view }) => {
                let (icon, label) = if client_view {
                    (IconName::Globe, t!("ribbon-view-current-client"))
                } else {
                    (IconName::Server, t!("ribbon-view-current-server"))
                };
                return tile(&self.ribbon_nav, "ribbon-view", icon, label, cx)
                    .tooltip(|window, cx| {
                        super::tooltip::text(t!("ribbon-view-switch-tooltip"), window, cx)
                    })
                    .on_click(
                        cx.listener(|shell, _, _, cx| shell.local_run_toggle_server_view(cx)),
                    );
            }
            Some(Role::Player) => {
                return unavailable_tile(
                    "ribbon-view",
                    IconName::Globe,
                    t!("ribbon-view-client"),
                    t!("ribbon-view-player-reason"),
                );
            }
            _ => {}
        }
        // Play (local): the server, then each local player's client.
        if let Some((peer, label)) = self.local_run_view() {
            let icon = match peer {
                rbx_sim::Peer::Server => IconName::Server,
                rbx_sim::Peer::Client(_) => IconName::Globe,
            };
            let tile = base_tile("ribbon-view", icon, SharedString::from(label.clone()), true);
            return self
                .ribbon_nav
                .claim(tile, cx)
                .tooltip(move |window, cx| {
                    super::tooltip::text(t!("ribbon-view-next-tooltip", view = label), window, cx)
                })
                .on_click(cx.listener(|shell, _, _, cx| shell.local_run_next_view(cx)));
        }
        let view = self.play.live.view;
        let (icon, label) = match view {
            View::Client => (IconName::Globe, t!("ribbon-view-client")),
            View::Server => (IconName::Server, t!("ribbon-view-server")),
        };
        if self.play.phase == Phase::Running {
            let next = match view {
                View::Client => View::Server,
                View::Server => View::Client,
            };
            tile(&self.ribbon_nav, "ribbon-view", icon, label, cx)
                .on_click(cx.listener(move |shell, _, _, cx| shell.live_set_view(next, cx)))
        } else {
            unavailable_tile("ribbon-view", icon, label, t!("ribbon-reason-no-test"))
        }
    }

    /// The running game's numbers beside the test tiles: one row per side
    /// (`play::session::stats_line`), every number in the row's tooltip.
    /// Nothing while no test runs.
    fn stats_readout(&self) -> Option<Div> {
        use super::play::session::{stats_details, stats_line};
        use rbx_play::protocol::Side;
        if self.play.phase != Phase::Running {
            return None;
        }
        let row = |id: &'static str, icon: IconName, side: Side, metrics| {
            let (line, details) = match metrics {
                Some(metrics) => (stats_line(side, metrics), stats_details(metrics)),
                None => ("\u{2014}".to_owned(), t!("ribbon-stats-waiting").to_owned()),
            };
            h_flex()
                .id(id)
                .w_full()
                .flex_1()
                .items_center()
                .gap(px(6.))
                .px(px(7.))
                .rounded(tokens::radius())
                .when_some(
                    tokens::on_surface(tokens::tile(), tokens::chrome()),
                    |this, bg| this.bg(bg),
                )
                .text_size(tokens::text_xs())
                .line_height(tokens::line_xs())
                .text_color(tokens::text_label())
                .child(crate::ribbon_icons::glyph(icon, tokens::text_xs()))
                .child(div().flex_1().truncate().child(line))
                .tooltip(move |window, cx| super::tooltip::text(details.clone(), window, cx))
        };
        Some(
            v_flex()
                .flex_none()
                .w(px(190.))
                .h_full()
                .gap(px(4.))
                .child(row(
                    "ribbon-stats-client",
                    IconName::Globe,
                    Side::Client,
                    self.play.stats.client.as_ref(),
                ))
                .child(row(
                    "ribbon-stats-server",
                    IconName::Server,
                    Side::Server,
                    self.play.stats.server.as_ref(),
                )),
        )
    }

    fn test_tiles(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let nav = &self.ribbon_nav;
        let idle = self.play.phase == Phase::Idle;
        let local_active = self.local_run_active();
        let legacy = self.play.client == super::PlayClient::Legacy;
        let play = if local_active {
            unavailable_tile(
                "ribbon-play",
                IconName::Play,
                t!("ribbon-play"),
                t!("ribbon-reason-local-run-running"),
            )
        } else if self.play.live.local.starting {
            unavailable_tile(
                "ribbon-play",
                IconName::Play,
                t!("ribbon-play"),
                t!("ribbon-reason-local-run-already"),
            )
        } else if idle && legacy && rbx_net::is_offline() {
            let why = t!("ribbon-play-offline-tooltip");
            base_tile("ribbon-play", IconName::Play, t!("ribbon-play"), false)
                .tooltip(move |window, cx| super::tooltip::text(why, window, cx))
        } else if idle {
            let tip = if legacy {
                t!("ribbon-play-legacy-tooltip")
            } else {
                t!("ribbon-play-tooltip")
            };
            tile(nav, "ribbon-play", IconName::Play, t!("ribbon-play"), cx)
                .tooltip(move |window, cx| super::tooltip::text(tip, window, cx))
                .on_click(cx.listener(|shell, _, window, cx| shell.play_start(window, cx)))
        } else {
            unavailable_tile(
                "ribbon-play",
                IconName::Play,
                t!("ribbon-play"),
                t!("ribbon-reason-test-running"),
            )
        };
        // Playing someone else's session: only its host ends it.
        let stop = if self.local_run_remote_viewer() {
            tile(nav, "ribbon-stop", IconName::LogOut, t!("ribbon-leave"), cx)
                .tooltip(|window, cx| super::tooltip::text(t!("ribbon-leave-tooltip"), window, cx))
                .on_click(cx.listener(|shell, _, _, cx| shell.local_run_stop(cx)))
        } else if self.local_run_role().is_some() {
            tile(
                nav,
                "ribbon-stop",
                IconName::Square,
                t!("ribbon-end-session"),
                cx,
            )
            .tooltip(|window, cx| {
                super::tooltip::text(t!("ribbon-end-session-tooltip"), window, cx)
            })
            .on_click(cx.listener(|shell, _, _, cx| shell.local_run_stop(cx)))
        } else if local_active || self.play.live.local.starting {
            tile(nav, "ribbon-stop", IconName::Square, t!("ribbon-stop"), cx)
                .on_click(cx.listener(|shell, _, _, cx| shell.local_run_stop(cx)))
        } else if idle {
            unavailable_tile(
                "ribbon-stop",
                IconName::Square,
                t!("ribbon-stop"),
                t!("ribbon-reason-nothing-running"),
            )
        } else {
            tile(nav, "ribbon-stop", IconName::Square, t!("ribbon-stop"), cx)
                .on_click(cx.listener(|shell, _, _, cx| shell.play_stop(StopReason::Stopped, cx)))
        };
        let invite = if self.play.job_id.is_some() {
            tile(
                nav,
                "ribbon-invite",
                IconName::Users,
                t!("ribbon-invite"),
                cx,
            )
            .on_click(cx.listener(|shell, _, _, cx| shell.play_copy_join_link(cx)))
        } else {
            unavailable_tile(
                "ribbon-invite",
                IconName::Users,
                t!("ribbon-invite"),
                t!("ribbon-reason-no-server"),
            )
        };
        let (mut play, mut stop, mut invite) = (Some(play), Some(stop), Some(invite));
        let mut stacks = Some(self.local_run_stacks(cx).map(Some));
        let mut tiles = Vec::new();
        for slot in test_tile_order() {
            let mut stack_at = |i: usize| stacks.as_mut().and_then(|s| s[i].take());
            let element = match slot {
                TestTile::Play => play
                    .take()
                    .map(|t| primary("ribbon-play", t).into_any_element()),
                TestTile::PlayHere => stack_at(0),
                TestTile::ServerClients => stack_at(1),
                TestTile::Replay => stack_at(2),
                // Stop is a tile of its own rather than a third stack row:
                // three rows in an 80px ribbon are ~25px each, and Stop is
                // the control a person reaches for in a hurry.
                TestTile::Stop => stop
                    .take()
                    .map(|t| primary("ribbon-stop", t).into_any_element()),
                // The real server's join link: the legacy client only.
                TestTile::Invite => invite
                    .take()
                    .filter(|_| legacy || !idle)
                    .map(IntoElement::into_any_element),
                TestTile::View => Some(self.view_tile(cx).into_any_element()),
                TestTile::Players => Some(self.players_tile(cx)),
                TestTile::Data => Some(self.data_tile(cx)),
                TestTile::Offline => Some(self.offline_tile(cx)),
                TestTile::Network => Some(self.network_tile(cx)),
                TestTile::Device => Some(self.device_tile(cx)),
                TestTile::Controller => Some(self.controller_tile(cx).into_any_element()),
            };
            tiles.extend(element);
        }
        tiles.extend(self.stats_readout().map(IntoElement::into_any_element));
        tiles
    }

    /// Local Run's three stacks: Play Here over Run, Server & Clients over
    /// Pause, Replay over Save run.
    fn local_run_stacks(&self, cx: &mut Context<Self>) -> [AnyElement; 3] {
        let nav = &self.ribbon_nav;
        let idle = self.play.phase == Phase::Idle;
        let local_active = self.local_run_active();
        // Paused, the Run row steps the game one frame at a time.
        let run = if local_active && self.local_run_paused() {
            live_stack_row(
                nav,
                "ribbon-run",
                IconName::SkipForward,
                t!("ribbon-step"),
                cx,
            )
            .tooltip(|window, cx| super::tooltip::text(t!("ribbon-step-tooltip"), window, cx))
            .on_click(cx.listener(|shell, _, _, cx| shell.local_run_step_frame(cx)))
        } else if local_active {
            unavailable_row(
                "ribbon-run",
                IconName::SquarePlay,
                t!("ribbon-run"),
                t!("ribbon-reason-local-run-already"),
            )
        } else if idle {
            live_stack_row(
                nav,
                "ribbon-run",
                IconName::SquarePlay,
                t!("ribbon-run"),
                cx,
            )
            .on_click(cx.listener(|shell, _, _, cx| shell.run_local(cx)))
        } else {
            unavailable_row(
                "ribbon-run",
                IconName::SquarePlay,
                t!("ribbon-run"),
                t!("ribbon-reason-test-running"),
            )
        };
        let play_here = if local_active || self.play.live.local.starting {
            unavailable_row(
                "ribbon-play-here",
                IconName::PersonStanding,
                t!("ribbon-play-here"),
                t!("ribbon-reason-local-run-already"),
            )
        } else if idle {
            live_stack_row(
                nav,
                "ribbon-play-here",
                IconName::PersonStanding,
                t!("ribbon-play-here"),
                cx,
            )
            .tooltip(|window, cx| super::tooltip::text(t!("ribbon-play-here-tooltip"), window, cx))
            .on_click(cx.listener(|shell, _, _, cx| shell.play_here(cx)))
        } else {
            unavailable_row(
                "ribbon-play-here",
                IconName::PersonStanding,
                t!("ribbon-play-here"),
                t!("ribbon-reason-test-running"),
            )
        };
        let server_clients = if idle && !local_active {
            live_stack_row(
                nav,
                "ribbon-server-clients",
                IconName::Users,
                t!("ribbon-server-clients"),
                cx,
            )
            .tooltip(|window, cx| {
                super::tooltip::text(t!("ribbon-server-clients-tooltip"), window, cx)
            })
            .on_click(cx.listener(|shell, _, _, cx| shell.server_and_clients(cx)))
        } else {
            unavailable_row(
                "ribbon-server-clients",
                IconName::Users,
                t!("ribbon-server-clients"),
                t!("ribbon-reason-test-running"),
            )
        };
        let pause = if local_active {
            let paused = self.local_run_paused();
            live_stack_row(nav, "ribbon-pause", IconName::Pause, t!("ribbon-pause"), cx)
                .when(paused, |this| {
                    this.bg(tokens::accent_soft())
                        .text_color(tokens::check_on())
                })
                .on_click(cx.listener(|shell, _, _, cx| shell.local_run_pause(cx)))
        } else {
            unavailable_row(
                "ribbon-pause",
                IconName::Pause,
                t!("ribbon-pause"),
                t!("ribbon-reason-no-run-to-pause"),
            )
        };
        // Every Local Run is recorded: Replay plays it back frame for
        // frame, Save run keeps its recording.
        let recorded = self.local_run_has_recording();
        let replay = if recorded && !self.local_run_replaying() {
            live_stack_row(
                nav,
                "ribbon-replay",
                IconName::Film,
                t!("ribbon-replay"),
                cx,
            )
            .tooltip(|window, cx| super::tooltip::text(t!("ribbon-replay-tooltip"), window, cx))
            .on_click(cx.listener(|shell, _, _, cx| shell.local_run_replay(cx)))
        } else {
            unavailable_row(
                "ribbon-replay",
                IconName::Film,
                t!("ribbon-replay"),
                if recorded {
                    t!("ribbon-reason-replay-running")
                } else {
                    t!("ribbon-reason-run-first")
                },
            )
        };
        let save_recording = if recorded {
            live_stack_row(
                nav,
                "ribbon-save-recording",
                IconName::Save,
                t!("ribbon-save-run"),
                cx,
            )
            .tooltip(|window, cx| super::tooltip::text(t!("ribbon-save-run-tooltip"), window, cx))
            .on_click(cx.listener(|shell, _, _, cx| shell.local_run_save_recording(cx)))
        } else {
            unavailable_row(
                "ribbon-save-recording",
                IconName::Save,
                t!("ribbon-save-run"),
                t!("ribbon-reason-run-first"),
            )
        };
        [
            stack(vec![play_here, run]).into_any_element(),
            stack(vec![server_clients, pause]).into_any_element(),
            stack(vec![replay, save_recording]).into_any_element(),
        ]
    }
}

impl Shell {
    /// Test › Players: how many local players the next Play
    /// starts, picked from a menu as in Studio.
    fn players_tile(&self, cx: &mut Context<Self>) -> AnyElement {
        use super::local_run::windows::Role;
        const LABELS: [&str; super::local_run::MAX_PLAYERS] = [
            key!("ribbon-players-1"),
            key!("ribbon-players-2"),
            key!("ribbon-players-3"),
            key!("ribbon-players-4"),
            key!("ribbon-players-5"),
            key!("ribbon-players-6"),
            key!("ribbon-players-7"),
            key!("ribbon-players-8"),
        ];
        let legacy = self.play.client == super::PlayClient::Legacy;
        if legacy && self.play.clients.wanted > 1 && self.play.phase == Phase::Running {
            return self.client_switch_tile(cx);
        }
        // The real client's Play runs fewer clients than Local Run players.
        let most = match legacy {
            true => super::play::clients::MAX_CLIENTS,
            false => LABELS.len(),
        };
        let count = self.play.live.local.players.clamp(1, most);
        let label = crate::i18n::text(LABELS[count - 1]);
        // Server & Clients: a player window's Exit, Add Clients elsewhere.
        match self.local_run_role() {
            Some(Role::Player) => {
                return tile(
                    &self.ribbon_nav,
                    "ribbon-players",
                    IconName::LogOut,
                    t!("ribbon-exit"),
                    cx,
                )
                .tooltip(|window, cx| super::tooltip::text(t!("ribbon-exit-tooltip"), window, cx))
                .on_click(cx.listener(|shell, _, _, cx| shell.local_run_exit_client(cx)))
                .into_any_element();
            }
            Some(_) => {
                return tile(
                    &self.ribbon_nav,
                    "ribbon-players",
                    IconName::UserPlus,
                    t!("ribbon-add-client"),
                    cx,
                )
                .tooltip(|window, cx| {
                    super::tooltip::text(t!("ribbon-add-client-tooltip"), window, cx)
                })
                .on_click(cx.listener(|shell, _, _, cx| shell.local_run_add_client(cx)))
                .into_any_element();
            }
            None => {}
        }
        if let Some(count) = self.local_run_player_count().filter(|n| *n > 1) {
            const RUNNING: [&str; super::local_run::MAX_PLAYERS - 1] = [
                key!("ribbon-running-players-2"),
                key!("ribbon-running-players-3"),
                key!("ribbon-running-players-4"),
                key!("ribbon-running-players-5"),
                key!("ribbon-running-players-6"),
                key!("ribbon-running-players-7"),
                key!("ribbon-running-players-8"),
            ];
            let label = crate::i18n::text(RUNNING[count.clamp(2, RUNNING.len() + 1) - 2]);
            return tile(
                &self.ribbon_nav,
                "ribbon-players",
                IconName::Users,
                label,
                cx,
            )
            .tooltip(|window, cx| {
                super::tooltip::text(t!("ribbon-remove-player-tooltip"), window, cx)
            })
            .on_click(cx.listener(|shell, _, _, cx| shell.local_run_remove_player(cx)))
            .into_any_element();
        }
        if self.local_run_active() {
            return unavailable_tile(
                "ribbon-players",
                IconName::Users,
                label,
                t!("ribbon-reason-next-play-local"),
            )
            .into_any_element();
        }
        let trigger = tile(
            &self.ribbon_nav,
            "ribbon-players",
            IconName::Users,
            label,
            cx,
        );
        let items = (1..=most)
            .map(|players| {
                menu::item(crate::i18n::text(LABELS[players - 1]))
                    .checked(players == count)
                    .on_click(move |shell, cx| shell.set_local_run_players(players, cx))
            })
            .collect();
        menu::dropdown_in_group(
            self,
            MenuId::TestPlayers,
            super::chrome::Trigger::new(trigger).tooltip(t!("ribbon-players-menu-tooltip")),
            items,
            cx,
        )
        .into_any_element()
    }

    /// Test › Data: whether Local Run keeps this place's DataStores between
    /// runs, starts them empty, uses the experience's real ones, or has API
    /// access off, picked from a menu as in Studio, so Live is never one
    /// stray click away.
    fn data_tile(&self, cx: &mut Context<Self>) -> AnyElement {
        use super::local_run::data;
        let mode = data::mode(&self.path);
        let trigger = tile(
            &self.ribbon_nav,
            "ribbon-data",
            IconName::Database,
            mode.label(),
            cx,
        );
        let items = data::DataMode::ALL
            .into_iter()
            .map(|choice| {
                menu::item(choice.label())
                    .checked(choice == mode)
                    .hint(choice.hint())
                    .on_click(move |shell, cx| {
                        data::set_mode(&shell.path, choice);
                        cx.notify();
                    })
            })
            .collect();
        menu::dropdown_in_group(
            self,
            MenuId::TestData,
            super::chrome::Trigger::new(trigger).tooltip(t!("ribbon-data-menu-tooltip")),
            items,
            cx,
        )
        .into_any_element()
    }

    /// Test › Controller: the Controller Emulator window.
    fn controller_tile(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        tile(
            &self.ribbon_nav,
            "ribbon-controller",
            IconName::Gamepad2,
            t!("ribbon-controller"),
            cx,
        )
        .on_click(cx.listener(|shell, _, _, cx| shell.open_controller_emulator(cx)))
    }
}

/// The Test tab's tiles, in order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum TestTile {
    Play,
    PlayHere,
    ServerClients,
    Replay,
    Stop,
    Invite,
    View,
    Players,
    Data,
    Offline,
    Network,
    Device,
    Controller,
}

pub(super) fn test_tile_order() -> Vec<TestTile> {
    use TestTile::*;
    vec![
        Play,
        PlayHere,
        ServerClients,
        Replay,
        Stop,
        Invite,
        View,
        Players,
        Data,
        Offline,
        Network,
        Device,
        Controller,
    ]
}

/// The Play and Stop tiles in isolation, for the 44x44 layout check.
#[cfg(test)]
fn test_tiles() -> Vec<AnyElement> {
    vec![
        primary(
            "ribbon-play",
            unavailable_tile("ribbon-play", IconName::Play, "Play", "test"),
        )
        .into_any_element(),
        primary(
            "ribbon-stop",
            unavailable_tile("ribbon-stop", IconName::Square, "Stop", "test"),
        )
        .into_any_element(),
    ]
}

/// The tooltip of the Show UI tile for the overlay's current state.
fn show_ui_tooltip(shown: bool) -> &'static str {
    if shown {
        t!("ribbon-show-ui-hide-tooltip")
    } else {
        t!("ribbon-show-ui-draw-tooltip")
    }
}

/// The Fullbright tile's tooltip, with its key when it has one.
fn fullbright_tooltip(on: bool) -> String {
    let what = if on {
        t!("ribbon-fullbright-off-tooltip")
    } else {
        t!("ribbon-fullbright-on-tooltip")
    };
    match crate::shortcuts::hint(crate::shortcuts::Command::Fullbright) {
        Some(key) => t!("ribbon-tooltip-with-key", what = what, key = key),
        None => what.to_owned(),
    }
}

/// One insert-menu row, running the same [`RibbonCommand`] the command
/// palette lists for it.
fn insert_item(item: &'static Insert) -> menu::Item {
    menu::item(item.label)
        .icon(item.icon)
        .on_click(move |shell, cx| RibbonCommand::Insert(item).run(shell, cx))
}

/// The three built-in script classes, the way into the templates window,
/// then whatever the user has put in their templates directory, labelled
/// `"<name> (<class>)"` so two templates of different classes can share a
/// name without being ambiguous. Rebuilt every frame, so a template added on
/// disk shows up as soon as `Shell` reloads the list.
fn script_items(templates: &ScriptTemplates) -> Vec<menu::Item> {
    let mut items: Vec<menu::Item> = SCRIPT_INSERTS.iter().map(insert_item).collect();
    items.extend([
        menu::separator(),
        menu::item(t!("ribbon-manage-templates"))
            .icon(IconName::Pencil)
            .on_click(|shell, cx| shell.open_script_templates(cx)),
    ]);
    if !templates.extras().is_empty() {
        items.push(menu::separator());
    }
    items.extend(
        templates
            .extras()
            .iter()
            .enumerate()
            .map(|(index, template)| {
                let icon = if template.class == "ModuleScript" {
                    IconName::Package
                } else {
                    IconName::FileCode
                };
                menu::item(format!("{} ({})", template.name, template.class))
                    .icon(icon)
                    .on_click(move |shell, cx| shell.insert_user_template(index, cx))
            }),
    );
    items
}

pub(super) fn tool_icon(tool: Tool) -> IconName {
    match tool {
        Tool::Select => IconName::MousePointer2,
        Tool::Move => IconName::Move3d,
        Tool::Scale => IconName::Scale3d,
        Tool::Rotate => IconName::Rotate3d,
        // Roblox's own glyph is a bounding box with a handle at each corner
        // this project ships no Roblox icon assets (see `CONTRIBUTING.md`), so a
        // generic Lucide glyph standing for the same idea, a frame with its
        // own corner handles, is this editor's equivalent rather than a copy.
        Tool::Transform => IconName::SquareDashed,
        Tool::Sun => IconName::Sun,
        Tool::Pivot => IconName::LocateFixed,
        Tool::Terrain => IconName::Mountain,
        Tool::Constraint => IconName::Spline,
    }
}

/// Each transform tool's own pastel, spent only on that tool's button while
/// it is the active one.
pub(super) fn tool_accent(tool: Tool) -> Rgba {
    match tool {
        Tool::Select => tokens::tool_select(),
        Tool::Move => tokens::tool_move(),
        Tool::Scale => tokens::tool_scale(),
        Tool::Rotate => tokens::tool_rotate(),
        Tool::Transform => tokens::tool_transform(),
        Tool::Sun => tokens::tool_sun(),
        Tool::Pivot => tokens::tool_pivot(),
        // Scale's green: the closest of the existing tool hues to terrain.
        Tool::Terrain => tokens::tool_scale(),
        Tool::Constraint => tokens::tool_pivot(),
    }
}

/// Marks a tool button as the active one.
///
/// Three cues, not one: a wash of the tool's pastel, a 1.5px border in the
/// same pastel, and the icon itself tinted. WCAG 1.4.1 forbids colour as
/// the *only* means of conveying state, and the border is the part that
/// survives grayscale and every kind of colour blindness, the tools
/// already differ by icon shape, so between the two an active tool is
/// identifiable with no hue perception at all.
pub(super) fn selected(tile: Stateful<Div>, accent: Rgba) -> Stateful<Div> {
    tile.bg(tokens::tool_wash(accent))
        .border(tokens::tool_border())
        .border_color(accent)
        .text_color(accent)
}

/// The frame's tile: icon over label, one hit target, full ribbon height.
pub(super) fn tile(
    nav: &Roving,
    id: impl Into<ElementId>,
    icon: IconName,
    label: &'static str,
    cx: &mut App,
) -> Stateful<Div> {
    nav.claim(base_tile(id, icon, label, true), cx)
}

/// The arrow half of a split tile: a narrow strip beside it whose click
/// opens the tile's menu of kinds, as Studio's Attachment, Constraint and
/// Weld tiles have.
pub(super) fn arrow_strip(nav: &Roving, id: impl Into<ElementId>, cx: &mut App) -> Stateful<Div> {
    let el = div()
        .id(id.into())
        .flex_none()
        .w(px(14.))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .rounded(tokens::radius_tile())
        .cursor_pointer()
        .text_color(tokens::text_muted())
        .hover(|this| {
            tokens::hover_fx(this)
                .bg(tokens::hover())
                .text_color(tokens::text_full())
        })
        .focus_visible(|this| this.shadow(tokens::focus_ring(tokens::dock())))
        .child(Icon::new(IconName::ChevronDown).size(px(10.)));
    nav.claim(el, cx)
}

/// A disabled control is deliberately **not** claimed into the roving
/// group: the APG's toolbar pattern focuses the first non-disabled control
/// on entry and arrows skip the rest, and a keyboard user landing on a
/// button that cannot do anything is a dead end with no way to tell why.
/// The tooltip still explains it on hover.
///
/// The same greyed, unclaimed tile with a reason on hover: either a command
/// that cannot act right now (nothing selected, an empty clipboard), which
/// the person at the keyboard can fix in a second, or one this editor can't
/// offer at all, where the reason names what is missing.
///
/// Offering the click and doing nothing is the worst of the options, which
/// is what this exists to stop.
/// A tile whose command needs Roblox: greyed out with "You're offline"
/// while offline (and out of the roving group, as [`unavailable_tile`]),
/// an ordinary [`tile`] with `tip` otherwise.
fn cloud_tile(
    nav: &Roving,
    id: &'static str,
    icon: IconName,
    label: &'static str,
    tip: &'static str,
    run: fn(&mut Shell, &mut Context<Shell>),
    cx: &mut Context<Shell>,
) -> AnyElement {
    if crate::offline::blocked() {
        return base_tile(id, icon, label, false)
            .tooltip(|window, cx| super::tooltip::text(crate::offline::TIP, window, cx))
            .into_any_element();
    }
    tile(nav, id, icon, label, cx)
        .tooltip(move |window, cx| super::tooltip::text(tip, window, cx))
        .on_click(cx.listener(move |shell, _, _, cx| run(shell, cx)))
        .into_any_element()
}

pub(super) fn unavailable_tile(
    id: impl Into<ElementId>,
    icon: IconName,
    label: &'static str,
    reason: &'static str,
) -> Stateful<Div> {
    base_tile(id, icon, label, false).tooltip(move |window, cx| {
        super::tooltip::text(
            t!("ribbon-unavailable", label = label, reason = reason),
            window,
            cx,
        )
    })
}

pub(super) fn base_tile(
    id: impl Into<ElementId>,
    icon: IconName,
    label: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<Div> {
    tile_frame(id, icon_zone(icon, tokens::ribbon_icon()), label, enabled)
}

/// [`tile`] with a badge beside its icon (the Network tile's connection
/// pill). The tile grows past the usual width to fit it, so the badge never
/// covers the icon whatever its text.
pub(super) fn tile_with_badge(
    nav: &Roving,
    id: impl Into<ElementId>,
    icon: IconName,
    label: &'static str,
    badge: impl IntoElement,
    cx: &mut App,
) -> Stateful<Div> {
    let row = h_flex()
        .flex_none()
        .gap(px(3.))
        .items_center()
        .child(icon_zone(icon, tokens::ribbon_icon()))
        .child(badge);
    let tile = tile_frame(id, row, label, true).px(px(6.));
    nav.claim(tile, cx)
}

/// A tile's box, states and label, under `top` (its icon).
fn tile_frame(
    id: impl Into<ElementId>,
    top: impl IntoElement,
    label: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    let logged = label.clone();
    v_flex()
        .id(id.into())
        .relative()
        .flex_none()
        .min_w(tile_min_width())
        .h_full()
        .gap(tokens::ribbon_tile_gap())
        .px(tile_padding())
        .py(tile_padding())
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
                // No `tab_index` here: the ribbon is one Tab stop and
                // `shell::roving` decides which of its controls currently
                // holds it.
                this.focus_visible(|this| this.shadow(tokens::focus_ring(tokens::chrome())))
                    .cursor_pointer()
                    .text_color(tokens::text_label())
                    .hover(|this| {
                        tokens::hover_fx(this)
                            .bg(tokens::hover())
                            .text_color(tokens::text_full())
                    })
                    .active(|this| this.bg(tokens::ribbon_tab_active()))
                    .on_click(move |_, _, _| log_click(&logged))
            } else {
                this.cursor_not_allowed()
                    .text_color(tokens::text_disabled())
            }
        })
        .group("ribbon-tile")
        .on_mouse_down(MouseButton::Right, {
            let label = label.clone();
            move |_, _, _| super::bars::note_tile(label.clone())
        })
        // A colour drawing ignores the disabled text colour an outline
        // glyph takes, so a greyed tile fades it instead.
        .map(|this| {
            if !enabled && crate::ribbon_icons::colour() {
                this.child(div().opacity(0.4).child(top))
            } else {
                this.child(top)
            }
        })
        // The whole label, the tile as wide as it needs: Studio sizes its
        // buttons to their names rather than cutting them short.
        .child(
            div()
                .w_full()
                .text_center()
                .whitespace_nowrap()
                .debug_selector(|| "tile-label".into())
                .child(label),
        )
}

/// The session log's line for a ribbon button run, beside the handler that
/// runs it.
fn log_click(label: &str) {
    crate::activity::info(format_args!("ribbon: {label}"));
}

thread_local! {
    /// Whether the page being built is drawn dense (`layout::dense`). The
    /// tile and stack builders are free functions every page's code calls,
    /// so they read it here rather than each caller passing it through.
    static DENSE: Cell<bool> = const { Cell::new(false) };
}

fn dense() -> bool {
    DENSE.with(Cell::get)
}

/// A tile's least width, and its side padding: narrower on a dense page.
fn tile_min_width() -> Pixels {
    tokens::tile_width() * if dense() { 0.8 } else { 1. }
}

/// A stack's width, narrower on a dense page.
pub(super) fn stack_width() -> Pixels {
    tokens::stack_width() * if dense() { 0.84 } else { 1. }
}

fn tile_padding() -> Pixels {
    if dense() {
        px(3.)
    } else {
        tokens::ribbon_tile_pad()
    }
}

/// A ribbon button's icon, and its hover lift.
///
/// The spec asks for a 120ms 1.06x scale. GPUI has no element transform, so
/// the lift is a size change on an inner box the drawing fills, centred in
/// a fixed slot it overflows: the tile's layout, and the label under the
/// icon, don't move. The vendored GPUI eases a hover's pixel sizes over
/// `tokens::DURATION_HOVER` (the spec's 120ms), given an id to keep the blend
/// in, and drops the easing under reduced motion; the lift itself is dropped
/// there too, since a jump is still a change and the background hover
/// carries the whole affordance without it.
fn icon_zone(icon: IconName, size: Pixels) -> Stateful<Div> {
    let lifted = px(f32::from(size) * 1.06);

    let lift = div()
        .id("icon-lift")
        .flex_none()
        .size(size)
        .when(!tokens::reduced_motion(), |this| {
            this.group_hover("ribbon-tile", move |this| this.size(lifted))
        })
        .child(crate::ribbon_icons::fill(icon, size));
    div()
        .id("icon-zone")
        .flex_none()
        .size(size)
        .flex()
        .items_center()
        .justify_center()
        .debug_selector(|| "tile-icon".into())
        .child(lift)
}

/// The column of narrow rows that sits beside a tile.
pub(super) fn stack(rows: Vec<Stateful<Div>>) -> Div {
    v_flex()
        .flex_none()
        .min_w(stack_width())
        .h_full()
        .gap(px(4.))
        .children(rows)
}

/// [`unavailable_tile`]'s stack row: the same reason, the same reasoning.
pub(super) fn unavailable_row(
    id: &'static str,
    icon: IconName,
    label: &'static str,
    reason: &'static str,
) -> Stateful<Div> {
    base_row(id, icon, label)
        .cursor_not_allowed()
        .text_color(tokens::text_disabled())
        .tooltip(move |window, cx| {
            super::tooltip::text(
                t!("ribbon-unavailable", label = label, reason = reason),
                window,
                cx,
            )
        })
}

/// A stack row that does something: the same geometry as [`unavailable_row`] with
/// [`base_tile`]'s enabled styling (hover wash, pressed wash, keyboard focus
/// ring) and a place in the ribbon's roving group.
pub(super) fn live_stack_row(
    nav: &Roving,
    id: &'static str,
    icon: IconName,
    label: &'static str,
    cx: &mut App,
) -> Stateful<Div> {
    let row = base_row(id, icon, label)
        .focus_visible(|this| this.shadow(tokens::focus_ring(tokens::chrome())))
        .cursor_pointer()
        .text_color(tokens::text_label())
        .hover(|this| {
            tokens::hover_fx(this)
                .bg(tokens::hover())
                .text_color(tokens::text_full())
        })
        .active(|this| this.bg(tokens::ribbon_tab_active()))
        .on_click(move |_, _, _| log_click(label))
        .on_mouse_down(MouseButton::Right, move |_, _, _| {
            super::bars::note_tile(label.into())
        });
    nav.claim(row, cx)
}

fn base_row(id: &'static str, icon: IconName, label: &'static str) -> Stateful<Div> {
    h_flex()
        .id(id)
        .w_full()
        .flex_1()
        .items_center()
        .gap(px(6.))
        .px(px(7.))
        .rounded(tokens::radius())
        .when_some(
            tokens::on_surface(tokens::tile(), tokens::chrome()),
            |this, bg| this.bg(bg),
        )
        .text_size(tokens::text_xs())
        .line_height(tokens::line_xs())
        .child(crate::ribbon_icons::glyph(icon, tokens::text_xs()))
        .child(div().flex_1().whitespace_nowrap().child(label))
}

/// Between two groups: the frame's hairline, inset from the ribbon's own
/// padding so it stops short of both edges.
fn separator() -> AnyElement {
    div()
        .flex_none()
        .self_center()
        .w(px(1.))
        .h(tokens::separator_height())
        .bg(tokens::border())
        .into_any_element()
}

#[cfg(test)]
#[path = "ribbon_tests.rs"]
mod tests;

impl Shell {
    /// Test › Players during a real-client Play with several clients: which
    /// client the 3D view shows.
    fn client_switch_tile(&self, cx: &mut Context<Self>) -> AnyElement {
        let shown = self.play.clients.shown;
        let trigger = self.ribbon_nav.claim(
            base_tile(
                "ribbon-players",
                IconName::Users,
                super::output::client_label(shown),
                true,
            ),
            cx,
        );
        let items = self
            .play
            .clients
            .entries(self.play_first_client_label())
            .into_iter()
            .map(|(number, name)| {
                let label = match name.is_empty() {
                    true => super::output::client_label(number),
                    false => format!("{} · {name}", super::output::client_label(number)),
                };
                menu::item(label)
                    .checked(number == shown)
                    .on_click(move |shell, cx| shell.play_show_client(number, cx))
            })
            .collect();
        menu::dropdown_in_group(
            self,
            MenuId::TestPlayers,
            super::chrome::Trigger::new(trigger).tooltip(t!("ribbon-client-switch-tooltip")),
            items,
            cx,
        )
        .into_any_element()
    }
}
