//! The bar under the title bar, laid out as Studio's: the test mode and
//! Play, Pause and Stop on the left, the ribbon's tabs centred on the
//! window, and the people, sharing and update notice on the right.
//!
//! The tabs sit here only while the ribbon is docked on top; anywhere else
//! the ribbon carries its own (see `bars_across`), and this bar keeps the
//! test controls and the right-hand group (`people`).

mod people;

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::chrome::Trigger;
use super::layout::BarPlace;
use super::menu::{self, MenuId};
use super::play::{session::StopReason, Phase};
use super::Shell;
use crate::shortcuts::{self, Command};
use crate::tokens;

/// What the Play button starts, picked from the bar's mode menu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TestMode {
    #[default]
    Play,
    /// Play in Local Run, whatever the Play client setting says.
    PlayLocal,
    PlayHere,
    Run,
    ServerClients,
}

impl TestMode {
    pub(crate) const ALL: [TestMode; 5] = [
        TestMode::Play,
        TestMode::PlayLocal,
        TestMode::PlayHere,
        TestMode::Run,
        TestMode::ServerClients,
    ];

    fn label(self) -> &'static str {
        match self {
            TestMode::Play => t!("ribbon-play"),
            TestMode::PlayLocal => t!("ribbon-play-local"),
            TestMode::PlayHere => t!("ribbon-play-here"),
            TestMode::Run => t!("ribbon-run"),
            TestMode::ServerClients => t!("ribbon-server-clients"),
        }
    }

    fn icon(self) -> IconName {
        match self {
            TestMode::Play => IconName::Play,
            TestMode::PlayLocal => IconName::MonitorPlay,
            TestMode::PlayHere => IconName::PersonStanding,
            TestMode::Run => IconName::SquarePlay,
            TestMode::ServerClients => IconName::Users,
        }
    }

    fn shortcut(self) -> Option<Command> {
        match self {
            TestMode::Play => Some(Command::Play),
            TestMode::Run => Some(Command::Run),
            TestMode::ServerClients => Some(Command::ServerClients),
            TestMode::PlayLocal | TestMode::PlayHere => None,
        }
    }
}

/// `what`, with its key when it has one.
fn with_key(what: &str, command: Option<Command>) -> SharedString {
    match command.and_then(shortcuts::hint) {
        Some(key) => t!("ribbon-tooltip-with-key", what = what, key = key).into(),
        None => SharedString::from(what.to_owned()),
    }
}

/// One of the bar's square icon buttons. A disabled one says why on hover
/// and stays out of the Tab order, as the ribbon's tiles do.
fn square(
    id: &'static str,
    icon: IconName,
    tint: Option<Rgba>,
    enabled: bool,
    tip: SharedString,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .min_w(tokens::hit_target() + px(4.))
        .h(tokens::hit_target())
        .flex()
        .items_center()
        .justify_center()
        .rounded(tokens::radius())
        .map(|this| match (enabled, tint) {
            (false, _) => this
                .cursor_not_allowed()
                .text_color(tokens::text_disabled()),
            (true, tint) => this
                .cursor_pointer()
                .text_color(tint.unwrap_or_else(tokens::text_label))
                .hover(|this| tokens::hover_fx(this).bg(tokens::hover()))
                .active(|this| this.bg(tokens::ribbon_tab_active()))
                .focus_visible(|this| this.shadow(tokens::focus_ring(tokens::black()))),
        })
        .tooltip(move |window, cx| super::tooltip::text(tip.clone(), window, cx))
        .child(Icon::new(icon).size(tokens::text_md()))
}

fn unavailable(label: &'static str, reason: &'static str) -> SharedString {
    t!("ribbon-unavailable", label = label, reason = reason).into()
}

impl Shell {
    /// The bar itself. A right-click on it is the ribbon's menu while the
    /// tabs are here, as on the ribbon's own tab strip.
    pub(super) fn play_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let tabs_here = self.layout.bars().ribbon == BarPlace::Top;
        h_flex()
            .id("play-bar")
            .w_full()
            .h(tokens::ribbon_tabs_height())
            .flex_none()
            .items_center()
            .gap(px(8.))
            .px(px(8.))
            .when_some(tokens::on_ground(tokens::black()), |this, bg| this.bg(bg))
            .when(tabs_here, |this| {
                this.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|shell, event: &MouseDownEvent, window, cx| {
                        shell.open_ribbon_menu(event.position, window, cx);
                    }),
                )
            })
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .items_center()
                    .when(tabs_here, |this| {
                        this.child(super::bars::grip(super::bars::BarId::Ribbon, false, cx))
                    })
                    .child(self.test_mode_menu(cx))
                    .child(self.play_button(cx))
                    .child(self.pause_button(cx))
                    .child(self.stop_button(cx))
                    .child(div().w(px(1.)).h(px(14.)).mx(px(4.)).bg(tokens::border2()))
                    .child(self.client_server_toggle(cx)),
            )
            .when(tabs_here, |this| this.child(self.centred_tabs(cx)))
            .child(self.play_bar_people(cx))
            .into_any_element()
    }

    /// The ribbon's category tabs, one roving group, and the "+" that adds
    /// a toolbar of the user's own, Studio's "+" for a custom tab.
    fn centred_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        self.ribbon_tabs_nav
            .begin(&self.tab_order, Some(super::ribbon::Tab::ALL.len()), cx);
        h_flex()
            .id("ribbon-tabs")
            .flex_none()
            .h_full()
            .items_center()
            .gap(tokens::ribbon_tab_gap())
            .on_key_down(cx.listener(|shell, event: &KeyDownEvent, window, cx| {
                if shell.ribbon_tabs_nav.key(&event.keystroke, window, cx) {
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .children(self.ribbon_tab_buttons(false, cx))
            .child(
                square(
                    "ribbon-tab-add",
                    IconName::Plus,
                    Some(tokens::text3()),
                    true,
                    t!("bars-new-toolbar").into(),
                )
                .track_focus(&self.tab_order.claim(cx))
                .on_click(cx.listener(|shell, _, _, cx| shell.new_toolbar(None, cx))),
            )
            .into_any_element()
    }

    /// "Play ▾": which way Play starts the game.
    fn test_mode_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let mode = self.play.mode;
        let trigger = h_flex()
            .id("play-bar-mode")
            .flex_none()
            .h(tokens::hit_target())
            .pl(px(8.))
            .pr(px(6.))
            .mr(px(2.))
            .gap(px(6.))
            .items_center()
            .rounded(tokens::radius())
            .cursor_pointer()
            .text_size(tokens::text_sm())
            .text_color(tokens::text_label())
            .hover(|this| {
                tokens::hover_fx(this)
                    .bg(tokens::hover())
                    .text_color(tokens::text_full())
            })
            .child(mode.label())
            .child(Icon::new(IconName::ChevronDown).size(px(10.)));
        let items = TestMode::ALL
            .into_iter()
            .map(|choice| {
                let item = menu::item(choice.label())
                    .icon(choice.icon())
                    .checked(choice == mode);
                match choice.shortcut().and_then(shortcuts::hint) {
                    Some(key) => item.hint(key),
                    None => item,
                }
                .on_click(move |shell, cx| {
                    shell.play.mode = choice;
                    cx.notify();
                })
            })
            .collect();
        menu::dropdown(
            self,
            MenuId::TestMode,
            Trigger::new(trigger).tooltip(t!("topbar-test-mode-tooltip")),
            items,
            cx,
        )
        .into_any_element()
    }

    /// ▶, starting the picked mode; greyed with the reason while a test runs.
    fn play_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let mode = self.play.mode;
        let idle = self.play.phase == Phase::Idle;
        let starts = self.play_starts();
        let busy = if self.local_run_active() {
            Some(t!("ribbon-reason-local-run-running"))
        } else if self.play.live.local.starting {
            Some(t!("ribbon-reason-local-run-already"))
        } else if !idle {
            Some(t!("ribbon-reason-test-running"))
        } else {
            None
        };
        if let Some(reason) = busy {
            return square(
                "play-bar-play",
                IconName::Play,
                None,
                false,
                unavailable(mode.label(), reason),
            )
            .into_any_element();
        }
        if mode == TestMode::Play
            && self.play.client == super::PlayClient::Legacy
            && rbx_net::is_offline()
        {
            let tip = t!("ribbon-play-offline-tooltip").into();
            return square("play-bar-play", IconName::Play, None, false, tip).into_any_element();
        }
        let what = match mode {
            TestMode::Play => starts.tooltip(),
            TestMode::PlayLocal => t!("ribbon-play-tooltip"),
            TestMode::PlayHere => t!("ribbon-play-here-tooltip"),
            TestMode::ServerClients => t!("ribbon-server-clients-tooltip"),
            TestMode::Run => mode.label(),
        };
        square(
            "play-bar-play",
            mode.icon(),
            Some(tokens::check_on()),
            true,
            with_key(what, mode.shortcut()),
        )
        .track_focus(&self.tab_order.claim(cx))
        .on_click(cx.listener(move |shell, _, window, cx| match mode {
            TestMode::Play => shell.play_start(window, cx),
            TestMode::PlayLocal => shell.play_local(cx),
            TestMode::PlayHere => shell.play_here(cx),
            TestMode::Run => shell.run_local(cx),
            TestMode::ServerClients => shell.server_and_clients(cx),
        }))
        .into_any_element()
    }

    /// ⏸ and its menu: pausing a Local Run, and stepping it a frame while
    /// paused.
    fn pause_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let active = self.local_run_active();
        let paused = active && self.local_run_paused();
        let pause = if active {
            square(
                "play-bar-pause",
                IconName::Pause,
                None,
                true,
                t!("ribbon-pause").into(),
            )
            .when(paused, |this| {
                this.bg(tokens::accent_soft())
                    .text_color(tokens::check_on())
            })
            .track_focus(&self.tab_order.claim(cx))
            .on_click(cx.listener(|shell, _, _, cx| shell.local_run_pause(cx)))
        } else {
            square(
                "play-bar-pause",
                IconName::Pause,
                None,
                false,
                unavailable(t!("ribbon-pause"), t!("ribbon-reason-no-run-to-pause")),
            )
        };
        let step = menu::item(t!("ribbon-step"))
            .icon(IconName::SkipForward)
            .hint(t!("ribbon-step-tooltip"));
        let step = match paused {
            true => step.on_click(|shell, cx| shell.local_run_step_frame(cx)),
            false => step.disabled(),
        };
        let arrow = div()
            .id("play-bar-pause-menu")
            .flex_none()
            .w(px(14.))
            .h(tokens::hit_target())
            .flex()
            .items_center()
            .justify_center()
            .rounded(tokens::radius())
            .cursor_pointer()
            .text_color(tokens::text_muted())
            .hover(|this| {
                tokens::hover_fx(this)
                    .bg(tokens::hover())
                    .text_color(tokens::text_full())
            })
            .child(Icon::new(IconName::ChevronDown).size(px(10.)));
        h_flex()
            .flex_none()
            .items_center()
            .child(pause)
            .child(menu::dropdown(
                self,
                MenuId::PauseOptions,
                Trigger::new(arrow).tooltip(t!("topbar-pause-options")),
                vec![step],
                cx,
            ))
            .into_any_element()
    }

    /// ■, red while there is something to stop. Someone else's session is
    /// left rather than ended, and a Server & Clients session ends whole.
    fn stop_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let stop_key = |what: &str| with_key(what, Some(Command::StopTest));
        let red = Some(tokens::text_error());
        let button = if self.local_run_remote_viewer() {
            square(
                "play-bar-stop",
                IconName::LogOut,
                red,
                true,
                t!("ribbon-leave-tooltip").into(),
            )
            .on_click(cx.listener(|shell, _, _, cx| shell.local_run_stop(cx)))
        } else if self.local_run_role().is_some() {
            square(
                "play-bar-stop",
                IconName::Square,
                red,
                true,
                t!("ribbon-end-session-tooltip").into(),
            )
            .on_click(cx.listener(|shell, _, _, cx| shell.local_run_stop(cx)))
        } else if self.local_run_active() || self.play.live.local.starting {
            square(
                "play-bar-stop",
                IconName::Square,
                red,
                true,
                stop_key(t!("ribbon-stop")),
            )
            .on_click(cx.listener(|shell, _, _, cx| shell.local_run_stop(cx)))
        } else if self.play.phase == Phase::Idle {
            return square(
                "play-bar-stop",
                IconName::Square,
                None,
                false,
                unavailable(t!("ribbon-stop"), t!("ribbon-reason-nothing-running")),
            )
            .into_any_element();
        } else {
            square(
                "play-bar-stop",
                IconName::Square,
                red,
                true,
                stop_key(t!("ribbon-stop")),
            )
            .on_click(cx.listener(|shell, _, _, cx| shell.play_stop(StopReason::Stopped, cx)))
        };
        button
            .track_focus(&self.tab_order.claim(cx))
            .into_any_element()
    }

    /// Studio's client/server switch: which game tree the Explorer and
    /// Properties show while a test runs.
    fn client_server_toggle(&self, cx: &mut Context<Self>) -> AnyElement {
        use super::local_run::windows::Role;
        use super::play::live::View;
        type Act = Box<dyn Fn(&mut Shell, &mut Context<Shell>)>;
        let (icon, tip, act): (IconName, SharedString, Option<Act>) = match self.local_run_role() {
            // Server & Clients: the Server window can show the first
            // player's client; a player window shows its own.
            Some(Role::Server { client_view }) => {
                let (icon, label) = match client_view {
                    true => (IconName::Globe, t!("ribbon-view-current-client")),
                    false => (IconName::Server, t!("ribbon-view-current-server")),
                };
                let tip = format!("{label}. {}", t!("ribbon-view-switch-tooltip"));
                (
                    icon,
                    tip.into(),
                    Some(Box::new(|shell, cx| shell.local_run_toggle_server_view(cx))),
                )
            }
            Some(Role::Player) => (
                IconName::Globe,
                unavailable(t!("ribbon-view-client"), t!("ribbon-view-player-reason")),
                None,
            ),
            _ => match self.local_run_view() {
                // Play (local): the server, then each local player's client.
                Some((peer, label)) => (
                    match peer {
                        rbx_sim::Peer::Server => IconName::Server,
                        rbx_sim::Peer::Client(_) => IconName::Globe,
                    },
                    t!("ribbon-view-next-tooltip", view = label).into(),
                    Some(Box::new(|shell, cx| shell.local_run_next_view(cx))),
                ),
                None => {
                    let view = self.play.live.view;
                    let (icon, label, next) = match view {
                        View::Client => (IconName::Globe, t!("ribbon-view-client"), View::Server),
                        View::Server => (IconName::Server, t!("ribbon-view-server"), View::Client),
                    };
                    match self.play.phase == Phase::Running {
                        true => (
                            icon,
                            label.into(),
                            Some(Box::new(move |shell, cx| shell.live_set_view(next, cx))),
                        ),
                        false => (icon, unavailable(label, t!("ribbon-reason-no-test")), None),
                    }
                }
            },
        };
        let button = square("play-bar-view", icon, None, act.is_some(), tip);
        match act {
            Some(act) => button
                .track_focus(&self.tab_order.claim(cx))
                .on_click(cx.listener(move |shell, _, _, cx| act(shell, cx)))
                .into_any_element(),
            None => button.into_any_element(),
        }
    }
}
