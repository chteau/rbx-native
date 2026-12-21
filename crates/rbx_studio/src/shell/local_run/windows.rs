//! Test › Server & Clients, Studio's multi-client test: one session, its
//! server and each test player in a tab of one test window (`tabs`), while
//! the window that started it stays on the edited place.
//!
//! Studio (0.748) opens a full Studio window per peer, titled `Server` or
//! after the place; here each tab is a whole editor (`Shell`), its own
//! viewport, Explorer, Properties and Output, built with
//! `Launch::test_peer` so it starts nothing of its own. They are views on
//! the session, never copies of it: the starting window owns the session
//! (on its thread, see `worker`) and its one frame loop, and hands each tab
//! its peer's changes, camera, core GUI and printed lines ([`Shown`]); the
//! keys and mouse go to the shown player tab's client alone. Edits made in a tab go to its
//! peer's DataModel, as a Play (local) edit does.
//!
//! Studio's controls: Pause / Step Forward, End Session (closes the test
//! window), Add Clients (a tab more), a player tab's Exit or close (that
//! player leaves); closing the test window ends the session. The Server tab
//! can show the first player's client (Current: Client), as older Studio's
//! server toggle did.

use gpui_kit::component::Root;
use gpui_kit::*;
use rbx_dom::{CFrameData, Change, Ref, WeakDom};
use rbx_lua::server::ChatLine;
use rbx_sim::remote::Down;
use rbx_sim::replay::Action;
use rbx_sim::{MouseBehavior, Peer};

use super::frame::{Frame, View, ViewAsk};
use super::tabs::TestWindow;
use super::worker::Slot;
use super::{
    dedupe, editable_bindings, eye_and_target, pad_inputs, play_projection, push_row, push_rows,
    structural, Running, MAX_PLAYERS,
};
use crate::command_bar::Feedback;
use crate::properties::Properties;
use crate::shell::Shell;
use crate::workspace_view::core_gui::CoreAction;

/// Which peer a test window was opened for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Home {
    Server,
    Player(Ref),
}

/// What a window is to a running Server & Clients session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    /// The window that started it, on the edited place.
    Edit,
    /// `client_view`: showing the first player's client.
    Server {
        client_view: bool,
    },
    Player,
}

/// The one test window holding every peer's tab.
pub(in crate::shell) struct TestWindowHandle {
    pub(super) handle: AnyWindowHandle,
    view: WeakEntity<TestWindow>,
}

impl TestWindowHandle {
    /// Takes `home`'s tab out of the window.
    fn remove(&self, home: Home, cx: &mut App) {
        let view = self.view.clone();
        let _ = self.handle.update(cx, |_, window, cx| {
            let _ = view.update(cx, |tabs, cx| tabs.remove(home, window, cx));
        });
    }

    /// The player the shown tab is (or the popped-out window with the
    /// keyboard), who alone gets the keys and mouse.
    fn input_target(&self, cx: &App) -> Option<Ref> {
        self.view.upgrade()?.read(cx).tabs().input_target()
    }

    /// Closes the window and every peer's popped out of it.
    pub(super) fn close(&self, cx: &mut App) {
        let windows = match self.view.upgrade() {
            Some(view) => view.read(cx).windows(),
            None => vec![self.handle],
        };
        // Once the update that ended the session is over: a window can't
        // be closed while it's handling the click that asked.
        cx.defer(move |cx| {
            for window in windows {
                let _ = window.update(cx, |_, window, _| window.remove_window());
            }
        });
    }
}

/// A peer's tab, as the session's owner sees it.
pub(in crate::shell) struct PeerWindow {
    pub(super) home: Home,
    pub(super) name: String,
    pub(super) shell: WeakEntity<Shell>,
    /// The Server window's Current: Client.
    client_view: bool,
    /// Its view switched: the next frame starts it over on its peer's
    /// DataModel as of that frame (changes pending at the switch are in
    /// the copy already).
    resync: bool,
    /// The player was kicked: the window keeps their last frame under the
    /// message.
    kicked: bool,
}

/// A test window's side: the session it shows.
pub(in crate::shell) struct PeerLink {
    pub(super) host: WeakEntity<Shell>,
    pub(super) home: Home,
    /// The peer shown now.
    pub(super) view: Peer,
    pub(super) paused: bool,
    /// The test window this tab is in.
    pub(super) tabs: WeakEntity<TestWindow>,
    /// This tab is the one the test window shows.
    pub(in crate::shell) tab_shown: bool,
    /// Popped out of the test window into a window of its own.
    pub(in crate::shell) detached: bool,
    /// The peer whose tab this editor's row is dragging.
    pub(super) dragging: Option<Home>,
    /// The peer whose tab was right-clicked, and where.
    pub(super) tab_menu: Option<(Home, Point<Pixels>)>,
    /// A collaborator's view of their player in someone else's session
    /// (`remote`): `host` is this editor's own window, which holds the
    /// connection.
    pub(in crate::shell) remote: bool,
    /// The session's Remote inspector captures.
    pub(super) remotes: crate::shell::remote_inspector::Shared,
}

impl PeerLink {
    /// The window that started the session.
    pub(in crate::shell) fn host(&self) -> Option<Entity<Shell>> {
        self.host.upgrade()
    }

    /// The session's owner and the peer this tab shows.
    pub(in crate::shell) fn shown_peer(&self) -> (WeakEntity<Shell>, Peer) {
        (self.host.clone(), self.view)
    }
}

/// One frame of a peer, for its window.
pub(super) struct Shown {
    /// What the tab's copy needs after `changes` (see `frame::snapshots`).
    pub(super) snapshots: Vec<rbx_dom::Snapshot>,
    pub(super) changes: Vec<Change>,
    /// A player window: its client's core GUI and input.
    pub(super) input: bool,
    pub(super) client: bool,
    pub(super) camera: Option<(CFrameData, f32)>,
    pub(super) mouse: MouseBehavior,
    pub(super) player_gui: Option<Ref>,
    pub(super) core: Option<rbx_sim::gui::CoreGui>,
    pub(super) chat: Vec<ChatLine>,
    pub(super) notices: Vec<(String, String)>,
    pub(super) dialog: Option<(String, String)>,
    pub(super) bursts: Vec<(Ref, Option<u32>)>,
    pub(super) rows: Vec<(Peer, rbx_lua::Output)>,
    pub(super) editables: bool,
    pub(super) paused: bool,
    /// Performance Stats' reading, while it shows.
    pub(super) perf: Option<crate::workspace_view::core_gui::PerfSample>,
    pub(super) authority: Option<Option<rbx_sim::AuthorityStats>>,
}

/// What `peer` printed, taken out of `output`.
fn take_rows(
    output: &mut Vec<(Peer, rbx_lua::Output)>,
    peer: Option<Peer>,
) -> Vec<(Peer, rbx_lua::Output)> {
    let (mine, rest) = std::mem::take(output)
        .into_iter()
        .partition(|(p, _)| Some(*p) == peer);
    *output = rest;
    mine
}

/// Most frames of lines kept for tabs that aren't open yet.
const MOST_UNROUTED: usize = 512;

/// What is left of a frame's lines once every open tab took its own, to
/// keep for the tabs still to open: a player's LocalScripts print from
/// their first frame, a few frames before their tab is there. Lines of a
/// client that is gone are dropped.
fn unrouted(
    mut output: Vec<(Peer, rbx_lua::Output)>,
    clients: usize,
) -> Vec<(Peer, rbx_lua::Output)> {
    output.retain(|(peer, output)| {
        !output.is_empty()
            && match peer {
                Peer::Server => true,
                Peer::Client(i) => *i < clients,
            }
    });
    let extra = output.len().saturating_sub(MOST_UNROUTED);
    output.drain(..extra);
    output
}

/// The shown player tab's keys and mouse to that player's client, every
/// player's screen size to theirs; the Controller Emulator's pad to the
/// player whose tab last had input.
pub(super) fn take_inputs(
    run: &mut Running,
    pad: Option<rbx_play::gamepad::PadState>,
    cx: &mut Context<Shell>,
) {
    let target = run.test_window.as_ref().and_then(|t| t.input_target(cx));
    for window in &run.windows {
        let Home::Player(player) = window.home else {
            continue;
        };
        let (Some(i), Some(shell)) = (run.status.index_of(player), window.shell.upgrade()) else {
            continue;
        };
        // A collaborator's player takes their own editor's input.
        if window.kicked || run.status.afar.contains(&player) {
            continue;
        }
        let (inputs, size, safe) = shell.update(cx, |shell, cx| {
            shell.viewport.update(cx, |viewport, _| {
                (
                    viewport.play.as_mut().map(|p| p.take()).unwrap_or_default(),
                    viewport.play_viewport_size(),
                    viewport.play_safe_insets(),
                )
            })
        });
        run.act(Peer::Client(i), Action::Viewport(size));
        run.act(Peer::Client(i), Action::SafeInsets(safe));
        if target != Some(player) {
            continue;
        }
        if !inputs.is_empty() {
            run.audible = Some(player);
        }
        for input in inputs {
            run.input(i, input);
        }
    }
    if let Some(player) = run.audible {
        let Some(i) = run.status.index_of(player) else {
            return;
        };
        let mut inputs = pad_inputs(run.pad, pad);
        let shell = run
            .windows
            .iter()
            .find(|w| w.home == Home::Player(player))
            .and_then(|w| w.shell.upgrade());
        if let Some(shell) = shell {
            inputs = shell.update(cx, |shell, cx| {
                shell.viewport.update(cx, |viewport, cx| {
                    let kept = super::pad_through_menu(inputs, &mut viewport.core_gui);
                    cx.notify();
                    kept
                })
            });
        }
        for input in inputs {
            run.input(i, input);
        }
        run.pad = pad;
    }
}

/// The peer a tab shows now: its player's client, or the server (its
/// first player's client with Current: Client); `None` once the player is
/// gone.
fn peer_of(run: &Running, home: Home, client_view: bool) -> Option<Peer> {
    match home {
        Home::Server if client_view && !run.status.clients.is_empty() => Some(Peer::Client(0)),
        Home::Server => Some(Peer::Server),
        Home::Player(player) => run.status.index_of(player).map(Peer::Client),
    }
}

/// What each tab's next frame needs: its peer's changes, and for a player
/// tab their core GUI and figures; tabs still to open get their peer's
/// whole DataModel.
pub(super) fn asks(run: &mut Running, cx: &mut Context<Shell>) -> Vec<ViewAsk> {
    let perf = crate::game_settings::get().performance_stats;
    let mut out = Vec::new();
    for k in 0..run.windows.len() {
        let window = &run.windows[k];
        let Some(shell) = window.shell.upgrade() else {
            continue;
        };
        if window.kicked {
            continue;
        }
        let Some(peer) = peer_of(run, window.home, window.client_view) else {
            continue;
        };
        let input = matches!(window.home, Home::Player(_));
        let (clear_authority, authority) = match input {
            true => {
                let viewport = shell.read(cx).viewport.clone();
                viewport.update(cx, |viewport, _| super::authority_ask(viewport, peer))
            }
            false => (false, false),
        };
        out.push(ViewAsk {
            slot: Slot::Tab(window.home),
            peer,
            reset: std::mem::take(&mut run.windows[k].resync),
            input,
            perf: input && perf,
            clear_authority,
            authority,
            leaks: shell.read(cx).leak_finder_open(),
        });
    }
    for home in &run.opening {
        if let Some(peer) = peer_of(run, *home, false) {
            out.push(ViewAsk {
                slot: Slot::Tab(*home),
                peer,
                reset: true,
                input: false,
                perf: false,
                clear_authority: false,
                authority: false,
                leaks: false,
            });
        }
    }
    out
}

impl Shell {
    /// Test › Server & Clients: the server and Test › Players' count of
    /// test players, each in a tab of the test window.
    pub(crate) fn server_and_clients(&mut self, cx: &mut Context<Self>) {
        let count = self.play.live.local.players;
        self.play_local_in(Some(count), cx);
    }

    /// What this window is to a running Server & Clients session.
    pub(crate) fn local_run_role(&self) -> Option<Role> {
        if let Some(peer) = &self.play.live.local.peer {
            return Some(match peer.home {
                Home::Server => Role::Server {
                    client_view: peer.view != Peer::Server,
                },
                Home::Player(_) => Role::Player,
            });
        }
        let run = self.play.live.local.running.as_ref()?;
        run.windowed.then_some(Role::Edit)
    }

    /// A test window's viewport frame: Studio's green for the server's
    /// view, blue for a client's.
    pub(crate) fn local_run_frame(&self) -> Option<Rgba> {
        let peer = self.play.live.local.peer.as_ref()?;
        Some(match peer.view {
            Peer::Server => rgb(0x01854b),
            Peer::Client(_) => rgb(0x335fff),
        })
    }

    /// In a test window, does `f` to the session's owner instead.
    pub(super) fn local_run_forward(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Shell, &mut Context<Shell>) + 'static,
    ) -> bool {
        let Some(peer) = &self.play.live.local.peer else {
            return false;
        };
        // Later: the host updates this window's shell back (and End Session
        // closes it), which it can't while this update runs.
        let host = peer.host.clone();
        cx.defer(move |cx| {
            let _ = host.update(cx, f);
        });
        cx.notify();
        true
    }

    /// Opens the test window on the Server's tab (`server`, the server's
    /// DataModel), a tab per player already in, then shows each what its
    /// peer printed so far.
    pub(super) fn local_run_open_windows(
        &mut self,
        server: WeakDom,
        output: Vec<(Peer, rbx_lua::Output)>,
        cx: &mut Context<Self>,
    ) {
        self.local_run_open_window(Home::Server, server, cx);
        self.local_run_open_player_windows(cx);
        self.local_run_route_rows(output, cx);
    }

    /// Who the test players play as, in the Server tab's Output, where
    /// the test's own lines are (this window's Output stays the edit
    /// place's).
    pub(super) fn local_run_server_note(&mut self, note: String, cx: &mut Context<Self>) {
        let server = self.play.live.local.running.as_ref().and_then(|run| {
            run.windows
                .iter()
                .find(|w| w.home == Home::Server)
                .and_then(|w| w.shell.upgrade())
        });
        match server {
            Some(shell) => shell.update(cx, |shell, cx| {
                push_row(&mut shell.output, Feedback::Info(note));
                cx.notify();
            }),
            None => push_row(&mut self.output, Feedback::Info(note)),
        }
    }

    /// A tab for each player who has none: the test players once they
    /// joined. They open on the next frame, which brings their DataModel.
    pub(super) fn local_run_open_player_windows(&mut self, _cx: &mut Context<Self>) {
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        let new: Vec<Home> = (run.status.clients.iter())
            .map(|(player, _)| Home::Player(*player))
            .filter(|home| !run.windows.iter().any(|w| w.home == *home))
            .filter(|home| !run.opening.contains(home))
            .collect();
        run.opening.extend(new);
    }

    /// `home`'s tab, on `dom`, its peer's DataModel.
    fn local_run_open_window(&mut self, home: Home, mut dom: WeakDom, cx: &mut Context<Self>) {
        let pose = self.viewport.read(cx).pose();
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        run.opening.retain(|h| *h != home);
        let (peer, name) = match home {
            Home::Server => (Peer::Server, "Server".to_owned()),
            Home::Player(player) => {
                let Some(i) = run.status.index_of(player) else {
                    return;
                };
                (Peer::Client(i), run.status.clients[i].1.clone())
            }
        };
        // The server's free camera starts where the edit view's is, as
        // Studio's Server window does.
        if home == Home::Server {
            if let Some(pose) = pose {
                crate::camera::write_pose(&mut dom, pose);
            }
        }
        let host = cx.entity().downgrade();
        let existing = run.test_window.as_ref().map(|t| (t.handle, t.view.clone()));
        let link = PeerLink {
            host: host.clone(),
            home,
            view: peer,
            paused: false,
            tabs: existing
                .as_ref()
                .map_or_else(WeakEntity::new_invalid, |(_, view)| view.clone()),
            tab_shown: existing.is_none(),
            detached: false,
            dragging: None,
            tab_menu: None,
            remote: false,
            remotes: run.remotes.clone(),
        };
        let Some(build) = self.peer_shell(dom, &name, link) else {
            return;
        };
        let badges = self.viewport.read(cx).core_gui.badges.clone();
        let (handle, shell) = match existing {
            Some((handle, view)) => {
                let made = handle.update(cx, |_, window, cx| {
                    let shell = build(window, cx);
                    let _ = view.update(cx, |tabs, cx| tabs.add(home, shell.clone(), cx));
                    shell
                });
                let Ok(shell) = made else {
                    return;
                };
                (None, shell)
            }
            None => {
                let title = SharedString::new_static(t!("localrun3-server-clients"));
                let options = crate::window_options(&title, cx);
                let mut made = None;
                let opened = cx.open_window(options, |window, cx| {
                    let shell = build(window, cx);
                    let handle = window.window_handle();
                    let view = cx.new(|_| TestWindow::new(home, shell.clone(), handle));
                    shell.update(cx, |shell, _| {
                        if let Some(link) = shell.play.live.local.peer.as_mut() {
                            link.tabs = view.downgrade();
                        }
                    });
                    made = Some((shell, view.downgrade()));
                    window.on_window_should_close(cx, move |_, cx| {
                        let host = host.clone();
                        cx.defer(move |cx| {
                            let _ = host.update(cx, |host, cx| host.local_run_stop(cx));
                        });
                        // It closes with the session, at End Session.
                        false
                    });
                    cx.new(|cx| Root::new(crate::window_blur::wrap(view, cx), window, cx))
                });
                let (Ok(handle), Some((shell, view))) = (opened, made) else {
                    return;
                };
                (
                    Some(TestWindowHandle {
                        handle: handle.into(),
                        view,
                    }),
                    shell,
                )
            }
        };
        // Each new editor takes the menus; they stay this window's.
        crate::menu_bar::retarget(&cx.entity(), cx);
        shell.update(cx, |shell, cx| {
            shell.viewport.update(cx, |viewport, _| {
                viewport.core_gui.badges = badges;
                viewport.set_play_local(home != Home::Server);
            });
            // The server has no player: Studio's Server view draws no
            // screen, StarterGui's included.
            if home == Home::Server {
                shell.show_player_gui(Some(rbx_viewer::NO_PLAYER_GUI), cx);
            }
        });
        if let Some(run) = self.play.live.local.running.as_mut() {
            if handle.is_some() {
                run.test_window = handle;
            }
            run.windows.push(PeerWindow {
                home,
                name,
                shell: shell.downgrade(),
                client_view: false,
                resync: false,
                kicked: false,
            });
        }
    }

    /// What builds a test tab's editor on `dom` (a peer's DataModel, a
    /// place nobody saves), linked by `link`; it starts nothing of its own.
    /// `None` when its viewer can't be made (said in the Output).
    pub(super) fn peer_shell(
        &mut self,
        mut dom: WeakDom,
        name: &str,
        link: PeerLink,
    ) -> Option<impl FnOnce(&mut Window, &mut App) -> Entity<Shell> + 'static> {
        dom.take_changes();
        let viewer = match rbx_viewer::Headless::from_dom_shared(&dom) {
            Ok(viewer) => viewer,
            Err(why) => {
                push_row(
                    &mut self.output,
                    Feedback::Error(t!(
                        "localrun3-window-failed",
                        name = match link.home {
                            Home::Server => t!("localrun3-server"),
                            Home::Player(_) => name,
                        },
                        why = why
                    )),
                );
                return None;
            }
        };
        // Never saved: a test tab's place is the running game's.
        let path = std::env::temp_dir()
            .join(format!("rbxnative-test-{}", std::process::id()))
            .join(format!("{name}.rbxl"));
        let place = crate::Place {
            explorer: crate::explorer::Explorer::from_dom(
                &dom,
                self.icon_pack,
                &self.folder_colors,
                &path,
            ),
            properties: Properties::new(self.database.clone()),
            selected: None,
            camera: crate::camera::PlaceCamera::from_dom(&dom),
            viewer,
            dom,
            database: self.database.clone(),
            path,
            format: self.format,
            folder_colors: self.folder_colors.clone(),
        };
        let boot = crate::fresh_boot();
        let settings = crate::settings::Settings {
            auto_recovery: false,
            ..boot.settings
        };
        let launch = crate::cli::Launch {
            test_peer: true,
            ..Default::default()
        };
        let user = boot.user;
        let title = match link.home {
            Home::Server => SharedString::new_static(t!("localrun3-server")),
            Home::Player(_) => SharedString::from(name.to_owned()),
        };
        Some(move |window: &mut Window, cx: &mut App| {
            cx.new(|cx| {
                let mut shell = Shell::new(title, place, settings, launch, user, window, cx);
                shell.play.live.local.peer = Some(link);
                shell
            })
        })
    }

    /// The test window showed this tab (`shown`) or another: a tab put
    /// away lets go of every key and button its player held, so nothing
    /// stays down on a client nobody is looking at; the shown one takes the
    /// keyboard, in its viewport on a player's tab.
    pub(in crate::shell) fn local_run_tab_shown(
        &mut self,
        shown: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(link) = self.play.live.local.peer.as_mut() else {
            return;
        };
        link.tab_shown = shown;
        let player = matches!(link.home, Home::Player(_));
        if !shown {
            self.viewport.update(cx, |viewport, _| {
                if let Some(play) = viewport.play.as_mut() {
                    play.release();
                }
            });
            return;
        }
        let focus = if player {
            self.viewport.read(cx).focus_handle()
        } else {
            self.root_focus.clone()
        };
        window.focus(&focus, cx);
        cx.notify();
    }

    /// Each peer's printed lines to the window opened for it (the Server
    /// window keeps the server's whatever it shows, as each Studio window
    /// has its own process's Output).
    fn local_run_route_rows(
        &mut self,
        mut output: Vec<(Peer, rbx_lua::Output)>,
        cx: &mut Context<Self>,
    ) {
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        for window in &run.windows {
            let home = match window.home {
                Home::Server => Some(Peer::Server),
                Home::Player(player) => run.status.index_of(player).map(Peer::Client),
            };
            let rows = take_rows(&mut output, home);
            if let (false, Some(shell)) = (rows.is_empty(), window.shell.upgrade()) {
                shell.update(cx, |shell, cx| {
                    push_rows(&mut shell.output, rows, true);
                    cx.notify();
                });
            }
        }
        let clients = run.status.clients.len();
        run.unrouted.extend(unrouted(output, clients));
    }

    /// One frame of the session to every test window: each its peer's
    /// changes, camera, core GUI and lines; then what each player did in
    /// their core GUI goes to their client.
    pub(super) fn local_run_present_windows(&mut self, mut frame: Frame, cx: &mut Context<Self>) {
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        for (name, message) in &frame.kicked {
            push_row(
                &mut self.output,
                Feedback::Info(t!("localrun3-kicked", name = name, message = message)),
            );
        }
        let generation = rbx_dom::editable::generation();
        let editables = generation != run.editables;
        run.editables = generation;
        if run.playtest {
            let said = super::playtest::output_logs(run.status.time, &frame.output);
            super::playtest::feed(&mut self.playtests.recorder, said);
            super::playtest::feed(
                &mut self.playtests.recorder,
                std::mem::take(&mut frame.uplinks),
            );
        }
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        match frame.sound.take() {
            Some((voices, graph)) => run.sound.update(voices, graph, !run.paused),
            None => run.sound.update(Vec::new(), Vec::new(), false),
        }
        // Tabs opening on this frame's copy of their peer's DataModel.
        let opened: Vec<(Home, WeakDom)> = frame
            .views
            .iter_mut()
            .filter_map(|view| match view.slot {
                Slot::Tab(home) if run.opening.contains(&home) => {
                    view.reset.take().map(|dom| (home, dom))
                }
                _ => None,
            })
            .collect();
        let mut output = std::mem::take(&mut run.unrouted);
        output.append(&mut frame.output);
        let mut done = Vec::new();
        let mut closed = Vec::new();
        let mut dropped = Vec::new();
        for k in 0..run.windows.len() {
            let window = &run.windows[k];
            let Some(shell) = window.shell.upgrade() else {
                closed.push(k);
                continue;
            };
            if window.kicked {
                continue;
            }
            let home = match window.home {
                Home::Server => Peer::Server,
                Home::Player(player) => match run.status.index_of(player) {
                    Some(i) => Peer::Client(i),
                    None => {
                        match frame.kicked.iter().find(|(name, _)| *name == window.name) {
                            Some((_, message)) => {
                                dropped.push((player, message.clone()));
                                run.windows[k].kicked = true;
                                let message = message.clone();
                                shell.update(cx, |shell, cx| shell.local_run_kicked(message, cx));
                            }
                            None => closed.push(k),
                        }
                        continue;
                    }
                },
            };
            let Some(view) = frame
                .views
                .iter()
                .position(|v| v.slot == Slot::Tab(window.home))
            else {
                continue;
            };
            let view = frame.views.swap_remove(view);
            let input = matches!(window.home, Home::Player(_));
            let player = match view.peer {
                Peer::Client(i) => run.status.clients.get(i).map(|(p, _)| *p),
                Peer::Server => None,
            };
            let rows = take_rows(&mut output, Some(home));
            let dialog = (frame.dialog.as_ref())
                .filter(|(p, _)| input && Some(*p) == player)
                .map(|(_, text)| text.clone());
            let notices = (frame.notices.iter())
                .filter(|n| input && (n.player.is_none() || n.player == player))
                .map(|n| (n.title.clone(), n.text.clone()))
                .collect();
            let afar = player.filter(|p| input && run.status.afar.contains(p));
            let paused = run.paused;
            let (actions, menu_open) = shell.update(cx, |shell, cx| {
                shell.local_run_tab_frame(view, input, rows, dialog, notices, editables, paused, cx)
            });
            // What the host does in a collaborator's tab stays there: their
            // own editor plays them.
            if let (true, Some(player), None) = (input, player, afar) {
                done.push((player, actions, menu_open));
            }
        }
        run.unrouted = unrouted(output, run.status.clients.len());
        let mut leaving = Vec::new();
        let mut changed = None;
        for (player, actions, menu_open) in done {
            let Some(i) = run.status.index_of(player) else {
                continue;
            };
            let peer = Peer::Client(i);
            run.act(peer, Action::MenuOpen(menu_open));
            for action in actions {
                match action {
                    CoreAction::Say(text) => run.act(peer, Action::Chat(text)),
                    CoreAction::Reset => run.act(peer, Action::Reset),
                    CoreAction::EmotesMenu(open) => run.act(peer, Action::EmotesMenu(open)),
                    CoreAction::PlayEmote(slot) => run.act(peer, Action::PlayEmote(slot)),
                    CoreAction::Settings(settings) => changed = Some(settings),
                    CoreAction::Purchase(bought) => run.purchased(bought),
                    CoreAction::Leave => leaving.push(player),
                }
            }
        }
        for k in closed.into_iter().rev() {
            let window = run.windows.remove(k);
            if let Home::Player(player) = window.home {
                let index = run.status.index_of(player);
                if let Some(i) = index {
                    run.status.clients.remove(i);
                }
                dropped.push((player, t!("localrun3-you-left").into()));
                run.worker.post(move |side| {
                    if let Some(i) = side.index_of(player) {
                        side.session.leave(i);
                    }
                });
            }
            if let Some(test_window) = &run.test_window {
                test_window.remove(window.home, cx);
            }
        }
        for (player, message) in dropped {
            self.local_run_drop_remote(player, message, cx);
        }
        for (home, dom) in opened {
            self.local_run_open_window(home, dom, cx);
        }
        if let Some(settings) = changed {
            self.local_run_settings(settings, cx);
        }
        for player in leaving {
            self.local_run_exit_player(player, cx);
        }
        if !frame.kicked.is_empty() {
            cx.notify();
        }
    }

    /// A collaborator's player is out of the session: their editor hears
    /// `message`.
    pub(super) fn local_run_drop_remote(
        &mut self,
        player: Ref,
        message: String,
        cx: &mut Context<Self>,
    ) {
        let Some(run) = self.play.live.local.running.as_ref() else {
            return;
        };
        if !run.status.afar.contains(&player) {
            return;
        }
        let gone = run.worker.ask(move |side| side.remote.drop_player(player));
        cx.spawn(async move |this, cx| {
            if let Ok(Some(to)) = gone.await {
                let _ = this.update(cx, |shell, _| {
                    shell
                        .play
                        .live
                        .local
                        .remote
                        .send_down(to, &Down::Ended(message));
                });
            }
        })
        .detach();
    }

    /// A test tab shows one frame of its peer (`view`); what its player did
    /// in the core GUI, and whether its menu is open.
    #[allow(clippy::too_many_arguments)]
    fn local_run_tab_frame(
        &mut self,
        view: View,
        input: bool,
        rows: Vec<(Peer, rbx_lua::Output)>,
        dialog: Option<(String, String)>,
        notices: Vec<(String, String)>,
        editables: bool,
        paused: bool,
        cx: &mut Context<Self>,
    ) -> (Vec<CoreAction>, bool) {
        let client = matches!(view.peer, Peer::Client(_));
        if let Some(dom) = view.reset {
            if let Some(link) = self.play.live.local.peer.as_mut() {
                link.view = view.peer;
            }
            self.local_run_resync(dom, view.changes, view.snapshots, client, cx);
            return (Vec::new(), false);
        }
        let shown = Shown {
            snapshots: view.snapshots,
            changes: view.changes,
            input,
            client,
            camera: view.camera,
            mouse: view.mouse,
            player_gui: view.player_gui,
            core: view.core,
            chat: view.chat,
            notices,
            dialog,
            bursts: view.bursts,
            rows,
            editables,
            paused,
            perf: view.perf,
            authority: view.authority,
        };
        if let Some(leaks) = view.leaks {
            self.leak_feed(leaks, cx);
        }
        self.local_run_show_frame(shown, cx)
    }

    /// A test window shows one frame of its peer; what its player did in
    /// the core GUI, and whether its menu is open.
    pub(super) fn local_run_show_frame(
        &mut self,
        shown: Shown,
        cx: &mut Context<Self>,
    ) -> (Vec<CoreAction>, bool) {
        let Shown {
            snapshots,
            changes,
            input,
            client,
            camera,
            mouse,
            player_gui,
            core,
            chat,
            notices,
            dialog,
            bursts,
            rows,
            editables,
            paused,
            perf,
            authority,
        } = shown;
        let mut repaint = !rows.is_empty() || input;
        if let Some(peer) = self.play.live.local.peer.as_mut() {
            repaint |= peer.paused != paused;
            peer.paused = paused;
        }
        push_rows(&mut self.output, rows, true);
        let (mut changes, mut snapshots) = (changes, snapshots);
        super::frame::mirror_shown(&mut self.dom, &mut snapshots);
        if editables {
            let painted = editable_bindings(&self.dom);
            snapshots.extend(self.dom.snapshot(&painted));
            changes = dedupe([changes, painted].concat());
        }
        if client {
            self.show_player_gui(player_gui, cx);
        }
        let projection = client.then(|| play_projection(&self.dom)).flatten();
        let dom = &self.dom;
        let taken = self.viewport.update(cx, |viewport, _| {
            viewport.particle_bursts(bursts);
            if let Some((cframe, fov)) = camera {
                let (eye, target) = eye_and_target(&cframe);
                viewport.look_at_with(eye, target, fov);
            }
            if client {
                viewport.set_play_projection(projection);
            }
            if !input {
                return (Vec::new(), false);
            }
            viewport.core_gui.push_chat(chat);
            let actions = viewport.core_gui.take_actions();
            // The prompt just answered stays closed; the next shows next frame.
            if !actions.iter().any(|a| matches!(a, CoreAction::Purchase(_))) {
                viewport.core_gui.purchase = dialog;
            }
            if let Some(mut core) = core {
                core.notifications.extend(notices);
                viewport.core_gui.update(core);
            }
            if let Some(perf) = perf {
                viewport.core_gui.push_perf(perf);
            }
            if let Some(stats) = authority {
                viewport.core_gui.authority.push(stats);
            }
            viewport.translate_gui(dom);
            if let Some(play) = viewport.play.as_mut() {
                play.mouse = mouse;
            }
            (actions, viewport.core_gui.menu_open())
        });
        if !changes.is_empty() {
            repaint = true;
            let sent = changes.clone();
            self.viewport
                .update(cx, |viewport, _| viewport.apply_changes(snapshots, sent));
            self.properties.dom_changed(&changes);
            if structural(&changes) {
                self.rebuild_explorer(cx);
            }
        }
        if repaint {
            cx.notify();
        }
        taken
    }

    /// A kicked player's window: their last frame under the message.
    pub(super) fn local_run_kicked(&mut self, message: String, cx: &mut Context<Self>) {
        self.viewport.update(cx, |viewport, _| {
            viewport.play = None;
            viewport.core_gui.state = None;
            viewport.core_gui.kicked = Some(message);
        });
        cx.notify();
    }

    /// Shows `dom` (a peer's whole DataModel) instead of what this window
    /// showed; `changes` and `snapshots` turn one into the other.
    pub(super) fn local_run_resync(
        &mut self,
        dom: WeakDom,
        changes: Vec<Change>,
        snapshots: Vec<rbx_dom::Snapshot>,
        client: bool,
        cx: &mut Context<Self>,
    ) {
        self.deselect(cx);
        self.dom = dom;
        self.dom.take_changes();
        if !client {
            self.show_player_gui(Some(rbx_viewer::NO_PLAYER_GUI), cx);
        }
        self.viewport
            .update(cx, |viewport, _| viewport.apply_changes(snapshots, changes));
        self.properties = Properties::new(self.database.clone());
        self.rebuild_explorer(cx);
        cx.notify();
    }

    /// The Server window's Current: Server / Client.
    pub(crate) fn local_run_toggle_server_view(&mut self, cx: &mut Context<Self>) {
        if self.local_run_forward(cx, |host, cx| host.local_run_toggle_server_view(cx)) {
            return;
        }
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        if run.status.clients.is_empty() {
            return;
        }
        let Some(window) = run.windows.iter_mut().find(|w| w.home == Home::Server) else {
            return;
        };
        window.client_view = !window.client_view;
        window.resync = true;
    }

    /// Add Clients: one more test player, in a tab of their own.
    pub(crate) fn local_run_add_client(&mut self, cx: &mut Context<Self>) {
        if self.local_run_forward(cx, |host, cx| host.local_run_add_client(cx)) {
            return;
        }
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        if !run.windowed || run.status.clients.len() >= MAX_PLAYERS {
            return;
        }
        let template = run.player.as_ref().and_then(|p| p.character.clone());
        let joined = run.worker.ask(move |side| {
            let joined = side.session.join_test_players(1, template.as_ref())?;
            let [i] = joined.as_slice() else {
                return Err(String::new());
            };
            let client = &mut side.session.clients[*i];
            client.sim.watch_view_changes();
            Ok((client.player, client.name.clone()))
        });
        cx.spawn(async move |this, cx| {
            let Ok(joined) = joined.await else {
                return;
            };
            let _ = this.update(cx, |shell, cx| match joined {
                Ok((player, name)) => {
                    if let Some(run) = shell.play.live.local.running.as_mut() {
                        if run.status.index_of(player).is_none() {
                            run.status.clients.push((player, name));
                        }
                        run.opening.push(Home::Player(player));
                    }
                }
                Err(why) if !why.is_empty() => {
                    push_row(
                        &mut shell.output,
                        Feedback::Error(t!("localrun3-add-clients-failed", why = why)),
                    );
                    cx.notify();
                }
                Err(_) => {}
            });
        })
        .detach();
    }

    /// A player tab's Exit (or its close): that player leaves and the tab
    /// closes.
    pub(crate) fn local_run_exit_client(&mut self, cx: &mut Context<Self>) {
        let Some(Home::Player(player)) = self.play.live.local.peer.as_ref().map(|p| p.home) else {
            return;
        };
        self.local_run_close_tab(player, cx);
    }

    /// `player`'s tab closed (its ×, a middle click): they leave.
    pub(in crate::shell) fn local_run_close_tab(&mut self, player: Ref, cx: &mut Context<Self>) {
        self.local_run_forward(cx, move |host, cx| host.local_run_exit_player(player, cx));
    }

    pub(super) fn local_run_exit_player(&mut self, player: Ref, cx: &mut Context<Self>) {
        if self.remote_guest_leave(cx) {
            return;
        }
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        let afar = run.status.afar.contains(&player);
        if let Some(i) = run.status.index_of(player) {
            let name = run.status.clients[i].1.clone();
            run.status.clients.remove(i);
            run.worker.post(move |side| {
                if let Some(i) = side.index_of(player) {
                    side.session.leave(i);
                }
            });
            push_row(
                &mut self.output,
                Feedback::Info(t!("localrun3-left-game", name = name)),
            );
        }
        if afar {
            self.local_run_drop_remote(player, t!("localrun3-host-removed-you").into(), cx);
        }
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        if let Some(k) = run
            .windows
            .iter()
            .position(|w| w.home == Home::Player(player))
        {
            let window = run.windows.remove(k);
            if let Some(test_window) = &run.test_window {
                test_window.remove(window.home, cx);
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use rbx_sim::Peer;

    use super::{take_rows, unrouted, MOST_UNROUTED};

    fn said(peer: Peer, line: &str) -> (Peer, rbx_lua::Output) {
        let mut output = rbx_lua::Output::default();
        output.push_text(rbx_lua::LineKind::Print, line.to_owned());
        (peer, output)
    }

    /// A client's first prints come before its tab is open: they wait for
    /// it instead of being dropped with the frame, in order, while a tab
    /// that is open takes its own and a client that left leaves nothing.
    #[test]
    fn lines_printed_before_a_tab_opens_wait_for_it() {
        let mut frame = vec![
            said(Peer::Server, "server"),
            said(Peer::Client(0), "first frame"),
            (Peer::Client(0), rbx_lua::Output::default()),
            said(Peer::Client(3), "gone"),
        ];
        let server = take_rows(&mut frame, Some(Peer::Server));
        assert_eq!(server.len(), 1);
        let mut waiting = unrouted(frame, 1);
        assert_eq!(waiting.len(), 1);
        // The next frame's lines come after the ones that waited.
        waiting.push(said(Peer::Client(0), "second frame"));
        let lines: Vec<String> = take_rows(&mut waiting, Some(Peer::Client(0)))
            .iter()
            .flat_map(|(_, o)| o.lines().to_vec())
            .collect();
        assert_eq!(lines, ["first frame", "second frame"]);
        let flood = (0..MOST_UNROUTED + 9)
            .map(|_| said(Peer::Server, "x"))
            .collect();
        assert_eq!(unrouted(flood, 0).len(), MOST_UNROUTED);
    }
}
