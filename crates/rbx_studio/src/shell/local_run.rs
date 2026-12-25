//! Test › Run (local): the place runs live on `rbx_sim`, off a copy of it.
//! The 3D viewport, Explorer and Properties show the simulation moving, the
//! Output streams what scripts print, Pause holds it and Stop puts the
//! edited place back exactly as it was. Behind its beta switch.
//!
//! Play (local) is the same run with a local player: their character (see
//! `avatars`) walks on WASD, jumps on Space, and the camera follows it,
//! turned by right-drag and zoomed by the wheel.
//!
//! The session runs on a thread of its own (see `worker`) and steps itself
//! there on its own clock (see `pace`): this thread posts it jobs and shows
//! the frames it sends, and the viewport gets the game's motion from it
//! directly.
//!
//! While it runs `Shell::dom` holds a mirror of the simulation's DOM and the
//! edited place sits in the run's stash (see `play::live` for the same swap
//! during Play). Each frame brings the mirror the instances its changes
//! name (see `frame`); edits made to the mirror are copied the other way
//! into the simulation, logged, so it routes them on its next step.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::StreamExt as _;
use gpui_kit::*;
use rbx_dom::{Change, Ref, Variant, WeakDom};

use super::output::game::Context as OutputContext;
use super::play::Phase;
use super::Shell;

pub(crate) mod avatars;
pub(crate) mod badges;
pub(crate) mod data;
mod experience;
mod frame;
mod live_prompt;
pub(in crate::shell) mod mcp;
mod memory;
mod offline;
pub(in crate::shell) mod owners;
mod pace;
mod playtest;
mod remote;
mod replay;
pub(in crate::shell) mod snapshots;
mod sound;
pub(crate) mod tabs;
mod warm;
pub(crate) mod windows;
mod worker;
use crate::command_bar::Feedback;
use crate::history::{History, DEFAULT_CAP};
use crate::properties::Properties;
use crate::workspace_view::core_gui::loading::Card;
use crate::workspace_view::core_gui::CoreAction;
pub(super) use frame::mirror_shown;
use frame::{Frame, Step, View, ViewAsk};
use rbx_sim::remote::Down;
use rbx_sim::replay::Action;
pub(crate) use worker::Status;
use worker::{Slot, Worker};

use crate::workspace_view::PlaySink;

const FRAME_HZ: f64 = 60.0;
/// Frames the session may owe its clock, so a slow frame never spirals.
const MAX_FRAMES_PER_TICK: u64 = 4;
const TICK: Duration = Duration::from_millis(8);
/// How often the editor looks at what the session should know when no
/// frame brings it round sooner (a paused run, a session slower than this).
const IDLE_TICK: Duration = Duration::from_millis(50);
/// How often the docks catch up with a run that only moved things.
const PANEL_REFRESH: Duration = Duration::from_millis(100);
/// How often the bars above and below the document do. Nothing a live run
/// changes by itself is shown in them (what the editor does to the run
/// notifies the shell when it does it), so this is only a net under that,
/// and it keeps the ribbon, the largest region there is, out of the ten
/// rebuilds a second the docks get.
const BARS_REFRESH: Duration = Duration::from_secs(1);

/// The edited place's state while the simulation's copy is shown.
pub(in crate::shell) struct Stash {
    pub(in crate::shell) dom: WeakDom,
    pub(in crate::shell) history: History,
    pub(in crate::shell) selection: Vec<Ref>,
}

struct Running {
    /// The session's thread.
    worker: Worker,
    /// The session as of the last frame.
    status: Status,
    /// Which peer's DataModel the Explorer, Properties and viewport show;
    /// a client view gets the keys and moves the camera.
    view: rbx_sim::Peer,
    stash: Stash,
    /// As the session's clock has it (see `pace::Clock`).
    paused: bool,
    /// Replay scrubs asked of the session so far.
    seeks: u64,
    /// The viewport gets the game's motion straight from the session
    /// (`WorkspaceView::start_play_feed`), not from this thread.
    fed: bool,
    /// When the docks are next refreshed for a frame that only moved
    /// things, see `local_run_show_main`.
    panels_due: Instant,
    /// When the bars are next refreshed with them, see [`BARS_REFRESH`].
    bars_due: Instant,
    /// Dropping it stops the frame loop.
    task: Option<Task<()>>,
    /// Play (local): a local player whose character the keys drive.
    playing: bool,
    /// Play (local)'s players are queued to join (`Session::join_later`).
    joining: bool,
    /// What the viewed peer hears.
    sound: sound::Mixer,
    /// Who Play (local) plays as, for a teleport's restart.
    player: Option<avatars::Player>,
    /// `rbx_dom::editable::generation` as of the last frame shown.
    editables: u64,
    /// The Controller Emulator's pad as the viewed client last heard it.
    pad: Option<rbx_play::gamepad::PadState>,
    /// Playing a recording back instead of taking input.
    replay: Option<replay::ReplayState>,
    /// The Playtests dock records the run (the session thread samples it).
    playtest: bool,
    /// Server & Clients: the session shows in a test window, a tab per
    /// peer (see `windows`), this window keeps the edited place.
    windowed: bool,
    windows: Vec<windows::PeerWindow>,
    test_window: Option<windows::TestWindowHandle>,
    /// The player whose window last had input: what the run plays aloud
    /// and the Controller Emulator drives.
    audible: Option<Ref>,
    /// Server & Clients: the tabs to open, on their peer's DataModel as
    /// the next frame has it.
    opening: Vec<windows::Home>,
    /// Server & Clients: lines printed by a peer whose tab isn't open yet
    /// (a player's first frames come before their tab), for that tab.
    unrouted: Vec<(rbx_sim::Peer, rbx_lua::Output)>,
    /// Warns when the system is nearly out of memory.
    memory: memory::Watch,
    /// What the Remote inspector captured, shared with every test tab's
    /// dock.
    remotes: crate::shell::remote_inspector::Shared,
    /// The main view starts over on its peer's DataModel next frame.
    resync: bool,
    /// MCP's Client and Server trees while its server runs, as of the last
    /// frame.
    mcp: Vec<(rbx_sim::Peer, WeakDom)>,
    /// MCP questions on their way, by id: their answers go here.
    asks: HashMap<u64, rbx_lua::Reported>,
    next_ask: u64,
}

impl Running {
    fn new(worker: Worker, status: Status, view: rbx_sim::Peer, stash: Stash) -> Running {
        Running {
            worker,
            status,
            view,
            stash,
            paused: false,
            seeks: 0,
            fed: false,
            panels_due: Instant::now(),
            bars_due: Instant::now(),
            task: None,
            playing: false,
            joining: false,
            sound: sound::Mixer::new(),
            editables: rbx_dom::editable::generation(),
            player: None,
            pad: None,
            replay: None,
            playtest: false,
            windowed: false,
            windows: Vec::new(),
            test_window: None,
            audible: None,
            opening: Vec::new(),
            unrouted: Vec::new(),
            memory: memory::Watch::default(),
            remotes: Default::default(),
            resync: false,
            mcp: Vec::new(),
            asks: HashMap::new(),
            next_ask: 0,
        }
    }

    fn act(&self, peer: rbx_sim::Peer, action: Action) {
        self.worker.post(move |side| side.session.act(peer, action));
    }

    /// Pauses or resumes the session's clock.
    fn pause(&mut self, paused: bool) {
        self.paused = paused;
        self.worker.post(move |side| side.clock.paused = paused);
    }

    fn input(&self, index: usize, input: rbx_sim::Input) {
        self.worker
            .post(move |side| side.session.input(index, input));
    }

    /// Client `index` leaves; it's gone from the status at once, so what
    /// this thread sends next names the clients as the session will.
    fn leave(&mut self, index: usize) {
        if index < self.status.clients.len() {
            self.status.clients.remove(index);
        }
        self.worker.post(move |side| side.session.leave(index));
    }

    /// The first purchase prompt waiting is answered.
    fn purchased(&self, bought: bool) {
        self.worker.post(move |side| {
            if let Some(prompt) = side.prompts.pop_front() {
                side.session.purchase_finished(&prompt, bought);
            }
        });
    }
}

/// What the session thread hands back once its session started: its
/// status, the shown peer's DataModel and what turns the edited place into
/// it, and what scripts printed meanwhile.
struct Started {
    status: Status,
    shown: WeakDom,
    changes: Vec<Change>,
    snapshots: Vec<rbx_dom::Snapshot>,
    output: Vec<(rbx_sim::Peer, rbx_lua::Output)>,
}

/// A reply on its way from the session thread.
type Pending<T> = futures::channel::oneshot::Receiver<Result<T, String>>;

/// What a start keeps for when its session is up.
struct Plan {
    playing: bool,
    windows: Option<usize>,
    /// Who the players play as, for the Output.
    note: Option<String>,
    player: Option<avatars::Player>,
}

/// What the session thread hands back once its session ended.
struct Stopped {
    recording: Option<rbx_sim::replay::Recording>,
    seconds: f64,
    output: Vec<(rbx_sim::Peer, rbx_lua::Output)>,
    /// Collaborators coming along on a teleport, and the ones told the
    /// session ended.
    carried: Vec<rbx_sim::remote::Offer>,
    ended: Vec<u64>,
}

/// What follows a stop once the session has ended.
enum AfterStop {
    /// A teleport's run starts, as `player` with `windows`.
    Teleport(Option<avatars::Player>, Option<usize>),
    /// Replay plays this recording, or the stopped run's.
    Replay(Option<rbx_sim::replay::Recording>),
}

/// What the next run starts from after a teleport: the place it lands in
/// (`None`: the edited one) and what each player brings.
struct Arriving {
    place: Option<WeakDom>,
    arrivals: std::collections::HashMap<i64, rbx_lua::server::Arrival>,
    guis: Vec<(i64, WeakDom)>,
    /// Collaborators playing from their own editors, coming along.
    carried: Vec<rbx_sim::remote::Offer>,
}

pub(crate) struct LocalRun {
    running: Option<Running>,
    /// Play is fetching the avatar, or a run works out what it can off
    /// this thread before it starts (see `warm`).
    pub(in crate::shell) starting: bool,
    /// Set to call the start under way off.
    cancel: Arc<std::sync::atomic::AtomicBool>,
    /// Test › Players: how many local players Play starts with.
    pub(in crate::shell) players: usize,
    /// A teleport's landing, taken by the run it restarts.
    arriving: Option<Arriving>,
    /// Test › Offline: the open place's offline pack.
    offline: offline::Offline,
    /// The last run's recording, for Replay and Save recording.
    recording: Option<rbx_sim::replay::Recording>,
    /// The `.rbxnrec` this window was opened on: its place is a throwaway
    /// copy, so Save is refused (Save to File As… keeps one).
    pub(in crate::shell) opened: Option<std::path::PathBuf>,
    /// The replay transport's scrub rail.
    rail: Option<Entity<gpui_kit::component::slider::SliderState>>,
    /// In a Server & Clients test window: the session it shows.
    pub(in crate::shell) peer: Option<windows::PeerLink>,
    /// The `PlayerGui` this window's viewport draws (see
    /// `WorkspaceView::set_player_gui`).
    shown_gui: Option<Ref>,
    /// Collaborators playing this editor's session, or this editor playing
    /// another's (see `remote`).
    pub(in crate::shell) remote: remote::RemotePlay,
    /// A start waiting on the live DataStores question (see `live_prompt`).
    live_prompt: Option<live_prompt::Pending>,
    /// A stopped session is still shutting down on its thread; the next
    /// starts once it has.
    stopping: bool,
    after_stop: Option<AfterStop>,
    /// Play Here: the editor camera's position and look when it was
    /// pressed, for the next start's first character.
    here: Option<([f32; 3], [f32; 3])>,
    /// The MCP input tools' steps on this run (see `mcp`).
    mcp: mcp::Mcp,
    /// The loading screen's experience card, from the last Play's start (a
    /// teleport's run keeps it).
    card: Option<Arc<Card>>,
}

impl Default for LocalRun {
    fn default() -> Self {
        LocalRun {
            running: None,
            starting: false,
            cancel: Arc::default(),
            players: 1,
            arriving: None,
            offline: offline::Offline::default(),
            recording: None,
            opened: None,
            rail: None,
            peer: None,
            shown_gui: None,
            remote: remote::RemotePlay::default(),
            live_prompt: None,
            stopping: false,
            after_stop: None,
            here: None,
            mcp: mcp::Mcp::default(),
            card: None,
        }
    }
}

/// What the Controller Emulator's pad going from `old` to `new` is to a
/// client: Gamepad1 plugged in or out, its buttons, sticks and triggers.
fn pad_inputs(
    old: Option<rbx_play::gamepad::PadState>,
    new: Option<rbx_play::gamepad::PadState>,
) -> Vec<rbx_sim::Input> {
    use rbx_play::gamepad::{Button, Side};
    use rbx_sim::Input;
    let mut out = Vec::new();
    if old.is_some() != new.is_some() {
        out.push(Input::Gamepad {
            pad: 1,
            connected: new.is_some(),
        });
    }
    let Some(new) = new else {
        return out;
    };
    let before = old.unwrap_or_default();
    for button in Button::ALL {
        let code = match button {
            Button::South => "ButtonA",
            Button::East => "ButtonB",
            Button::West => "ButtonX",
            Button::North => "ButtonY",
            Button::LeftBumper => "ButtonL1",
            Button::RightBumper => "ButtonR1",
            Button::Select => "ButtonSelect",
            Button::Start => "ButtonStart",
            Button::LeftStick => "ButtonL3",
            Button::RightStick => "ButtonR3",
            Button::DpadUp => "DPadUp",
            Button::DpadDown => "DPadDown",
            Button::DpadLeft => "DPadLeft",
            Button::DpadRight => "DPadRight",
            Button::Home => continue,
        };
        if new.pressed(button) != before.pressed(button) {
            out.push(Input::GamepadButton {
                pad: 1,
                code: code.into(),
                down: new.pressed(button),
            });
        }
    }
    for (side, stick, trigger) in [
        (Side::Left, "Thumbstick1", "ButtonL2"),
        (Side::Right, "Thumbstick2", "ButtonR2"),
    ] {
        if new.stick(side) != before.stick(side) {
            let (x, y) = new.stick(side);
            out.push(Input::GamepadAxis {
                pad: 1,
                code: stick.into(),
                position: [x, y, 0.0],
            });
        }
        if new.trigger(side) != before.trigger(side) {
            out.push(Input::GamepadAxis {
                pad: 1,
                code: trigger.into(),
                position: [0.0, 0.0, new.trigger(side)],
            });
        }
    }
    out
}

/// The Server Authority visualizer as `peer`'s next frame wants it: its
/// Clear pressed since, and whether it shows (off a client: neither).
pub(super) fn authority_ask(
    viewport: &mut crate::workspace_view::WorkspaceView,
    peer: rbx_sim::Peer,
) -> (bool, bool) {
    if !matches!(peer, rbx_sim::Peer::Client(_)) {
        return (false, false);
    }
    let viz = &mut viewport.core_gui.authority;
    (std::mem::take(&mut viz.clear), viz.shown())
}

/// The pad's inputs as the game gets them past the core GUI: Start and,
/// while the Escape menu is up, every button work the menu (see
/// `CoreGuiView::gamepad`), the left stick points at the emotes wheel's
/// slots while it's up (`CoreGuiView::left_stick`), and the game hears none
/// of what they took.
pub(super) fn pad_through_menu(
    inputs: Vec<rbx_sim::Input>,
    core: &mut crate::workspace_view::core_gui::CoreGuiView,
) -> Vec<rbx_sim::Input> {
    use rbx_sim::Input;
    let mut kept: Vec<Input> = inputs
        .into_iter()
        .filter(|input| match input {
            Input::GamepadButton {
                code, down: true, ..
            } => !core.gamepad(code),
            Input::GamepadAxis { code, position, .. } if code == "Thumbstick1" => {
                !core.left_stick(position[0], position[1])
            }
            _ => !core.menu_open(),
        })
        .collect();
    if core.take_stick_release() {
        kept.push(Input::GamepadAxis {
            pad: 1,
            code: "Thumbstick1".into(),
            position: [0.0; 3],
        });
    }
    kept
}

/// The most local players a test runs (Studio's Server & Clients count
/// goes to 8).
pub(crate) const MAX_PLAYERS: usize = 8;

/// Animations (the default ones, the catalog's) from Roblox's asset
/// delivery; they land in the asset cache for the next run. An offline
/// pack downloads through it too.
pub(in crate::shell) struct Fetcher(pub(in crate::shell) rbx_cloud::Client);

/// Local Run's signed-in reads, made here through `rbx_cloud`'s session
/// layer: the run asks, the editor signs, the cookie never enters it.
struct SignedReads;

impl rbx_lua::server::SignedWeb for SignedReads {
    fn get(&self, url: &str) -> Result<(u16, String), String> {
        rbx_cloud::Client::signed_in()
            .signed_get(url)
            .map_err(|err| err.to_string())
    }
}

impl rbx_assets::AssetFetcher for Fetcher {
    fn fetch_id(&self, id: u64) -> Result<Vec<u8>, rbx_assets::FetchError> {
        self.0
            .asset(id)
            .map(|content| content.bytes)
            .map_err(|err| {
                if needs_sign_in(&err) {
                    say_sign_in_once(id);
                }
                rbx_assets::FetchError::Other {
                    id,
                    message: err.to_string(),
                }
            })
    }

    fn fetch_thumb(&self, spec: &str) -> Result<Vec<u8>, rbx_assets::FetchError> {
        self.0
            .rbxthumb(spec)
            .map_err(|err| rbx_assets::FetchError::Other {
                id: 0,
                message: err.to_string(),
            })
    }
}

/// A refusal that is this editor's missing or expired sign-in, not the
/// asset's: Roblox serves no asset to nobody.
fn needs_sign_in(err: &rbx_cloud::CloudError) -> bool {
    use rbx_cloud::{AssetRefusal, CloudError};
    matches!(
        err,
        CloudError::NotSignedIn
            | CloudError::AuthRequired { .. }
            | CloudError::AssetRefused {
                why: AssetRefusal::SignedOut,
                ..
            }
    )
}

/// The game still warns for each asset that fails, as Roblox's client
/// would; why they all fail is said once, to the editor's log.
fn say_sign_in_once(id: u64) {
    static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
        eprintln!(
            "rbxstudio: asset {id} and any like it can't load: Roblox only serves assets \
             to a signed-in account (Settings › Account)"
        );
    }
}

/// The editor's own downloads for `AssetService` in the command bar and
/// plugins, with whatever key is set when the call comes.
struct EditFetcher;

/// Gives the command bar and plugins the asset download and the permission
/// check a run has. Before any script can run.
pub(crate) fn serve_edit_assets() {
    rbx_lua::set_asset_source(rbx_sim::asset_source(std::sync::Arc::new(EditFetcher)));
    rbx_lua::set_asset_owners(owners::shared(), owners::cache_dir());
}

impl rbx_assets::AssetFetcher for EditFetcher {
    fn fetch_id(&self, id: u64) -> Result<Vec<u8>, rbx_assets::FetchError> {
        Fetcher(rbx_cloud::Client::signed_in()).fetch_id(id)
    }

    fn fetch_thumb(&self, spec: &str) -> Result<Vec<u8>, rbx_assets::FetchError> {
        Fetcher(rbx_cloud::Client::signed_in()).fetch_thumb(spec)
    }
}

impl LocalRun {
    /// A session runs here, or this is one of its test windows.
    pub(in crate::shell) fn active(&self) -> bool {
        self.running.is_some() || self.peer.is_some()
    }

    pub(in crate::shell) fn paused(&self) -> bool {
        self.running.as_ref().is_some_and(|run| run.paused)
            || self.peer.as_ref().is_some_and(|peer| peer.paused)
    }

    /// The edited place, while the simulation's copy is shown.
    pub(in crate::shell) fn edited(&self) -> Option<&WeakDom> {
        self.stash().map(|stash| &stash.dom)
    }

    /// [`LocalRun::edited`] with its history and selection.
    pub(in crate::shell) fn stash(&self) -> Option<&Stash> {
        self.running
            .as_ref()
            .filter(|run| !run.windowed)
            .map(|run| &run.stash)
    }

    /// [`LocalRun::stash`] for the plugins, which go on working on the edited
    /// place during a run.
    pub(in crate::shell) fn stash_mut(&mut self) -> Option<&mut Stash> {
        self.running
            .as_mut()
            .filter(|run| !run.windowed)
            .map(|run| &mut run.stash)
    }

    /// This window shows a peer of a running session rather than the
    /// edited place.
    pub(in crate::shell) fn shown(&self) -> bool {
        self.running.as_ref().is_some_and(|run| !run.windowed) || self.peer.is_some()
    }
}

/// Play (local)'s players, you then the extra test players (noobs,
/// numbered as Studio numbers its test players), queued to join once the
/// server ran its first moments: the frame loop's ticks join them
/// (`local_run_joined`), the editor never waits for them.
/// Starts the server's scripts with the avatars already in: a server
/// Script's first lines may build a character, and Run builds them too
/// with no player of its own.
/// Scripts measure GUI text with the renderer's typesetter, `TextService`
/// and the layout's `TextBounds` alike, so what they read is what's drawn.
pub(crate) fn measure_text_as_drawn() {
    rbx_lua::server::set_text_measure(Arc::new(rbx_viewer::measure_text));
    rbx_sim::gui::set_text_fitter(Arc::new(DrawnText));
}

struct DrawnText;

impl rbx_sim::gui::TextFitter for DrawnText {
    fn fit(
        &self,
        properties: &rbx_dom::Properties,
        area: [f32; 2],
        scale: f32,
        size_bounds: Option<(f32, f32)>,
    ) -> ([f32; 2], bool) {
        rbx_viewer::text_fit(properties, area, scale, size_bounds)
    }

    fn generation(&self) -> u64 {
        rbx_viewer::text_faces_generation()
    }
}

fn start_with_avatars(session: &mut rbx_sim::Session, avatars: impl rbx_sim::Avatars + 'static) {
    session.set_avatars(Arc::new(avatars));
    session.start();
}

fn queue_players(
    session: &mut rbx_sim::Session,
    name: &str,
    user_id: i64,
    character: Option<WeakDom>,
    players: usize,
) {
    session.join_later(name, user_id, character);
    for n in 2..=players {
        session.join_later(&format!("Player{n}"), -(n as i64), None);
    }
}

/// Output's line for Server & Clients, whose players are Studio's test
/// players, `Player1` to `Player{count}`, all wearing the avatar `note`
/// says was resolved (`name`'s, or the noob and why).
fn test_players_note(count: usize, name: &str, note: &str) -> String {
    let players = match count {
        1 => "Player1".to_owned(),
        n => t!("localrun-player-range", n = n),
    };
    if note == t!("localrun2-playing-as", name = name) {
        t!("localrun-playing-wearing", players = players, name = name)
    } else {
        t!("localrun-playing-note", players = players, note = note)
    }
}

/// Puts `running` into `dom`'s place and returns the edited place it replaced.
fn stash_edited(dom: &mut WeakDom, running: WeakDom) -> WeakDom {
    std::mem::replace(dom, running)
}

/// Puts the edited place back, with a clean change log.
fn restore_edited(dom: &mut WeakDom, edited: WeakDom) {
    *dom = edited;
    dom.take_changes();
}

/// Copies `changes` from `from` into `into`: a property by value (or its
/// removal), an instance with its subtree and referents, a removal, a move,
/// a class. Writes are logged in `into`.
fn mirror(from: &WeakDom, into: &mut WeakDom, changes: &[Change]) {
    for change in changes {
        match change {
            Change::Property { referent, name } => {
                let (Some(source), true) = (from.get(*referent), into.get(*referent).is_some())
                else {
                    continue;
                };
                if name == "Name" {
                    let _ = into.set_name(*referent, source.name());
                } else if let Some(value) = source.properties().get(name.as_str()) {
                    let _ = into.set_property(*referent, name, value.clone());
                } else {
                    let _ = into.remove_property(*referent, name);
                }
            }
            // An instance outside the game's tree (an AnimationTrack, a script's
            // `Instance.new` not parented yet or under one that isn't, an old
            // character) stays out of the shown one.
            Change::Added(referent) if hidden(from, *referent) => {}
            Change::Added(referent) => copy_subtree(from, into, *referent),
            Change::Parent { referent, .. } if hidden(from, *referent) => {
                into.remove(*referent);
            }
            Change::Parent { referent, .. } => {
                if from.get(*referent).is_none() {
                    continue;
                }
                if into.get(*referent).is_none() {
                    copy_subtree(from, into, *referent);
                } else {
                    place(from, into, *referent);
                }
            }
            Change::Removed(referent) => {
                into.remove(*referent);
            }
            Change::Class(referent) => {
                if let (Some(source), true) = (from.get(*referent), into.get(*referent).is_some()) {
                    let _ = into.set_class(*referent, source.class());
                }
            }
        }
    }
}

/// Whether `referent` is parentless (an engine-made `InputObject`, a
/// script's `Instance.new`) or under something that is.
fn hidden(from: &WeakDom, referent: Ref) -> bool {
    from.parent(referent).is_none() || !from.in_tree(referent)
}

/// Inserts `root` and everything under it that `into` lacks, parents as in
/// `from`.
fn copy_subtree(from: &WeakDom, into: &mut WeakDom, root: Ref) {
    let mut stack = vec![root];
    while let Some(at) = stack.pop() {
        let Some(source) = from.get(at) else {
            continue;
        };
        stack.extend(source.children().iter().rev().copied());
        if into.get(at).is_some() {
            continue;
        }
        let mut copy = rbx_dom::Instance::new(at, source.class(), source.name());
        *copy.properties_mut() = source.properties().clone();
        into.insert(copy);
        place(from, into, at);
    }
}

/// Gives `referent` in `into` the parent it has in `from`.
fn place(from: &WeakDom, into: &mut WeakDom, referent: Ref) {
    match from.parent(referent) {
        Some(parent) if into.get(parent).is_some() => into.set_parent(referent, Some(parent)),
        Some(_) => {}
        None if from.root_refs().contains(&referent) => into.set_parent(referent, None),
        None => into.unparent(referent),
    }
}

/// Every instance under `dom`'s roots, parents before children.
fn all_refs(dom: &WeakDom) -> Vec<Ref> {
    let mut out = Vec::new();
    let mut stack: Vec<Ref> = dom.root_refs().iter().rev().copied().collect();
    while let Some(at) = stack.pop() {
        if let Some(instance) = dom.get(at) {
            out.push(at);
            stack.extend(instance.children().iter().rev().copied());
        }
    }
    out
}

/// Every property bound to a script's `EditableImage`/`EditableMesh` that
/// changed since `dom`'s last call, as changes: a script painted, so the
/// viewport has to look again, though nothing in the DOM moved. A mesh
/// left alone isn't flattened again (OpenArena rebuilds a few of its many
/// meshes a frame).
pub(in crate::shell) fn editable_bindings(dom: &WeakDom) -> Vec<Change> {
    thread_local! {
        static SHOWN: std::cell::RefCell<HashMap<usize, HashMap<Ref, u64>>> = Default::default();
    }
    SHOWN.with_borrow_mut(|shown| {
        let shown = shown.entry(dom as *const WeakDom as usize).or_default();
        let mut now = HashMap::new();
        let mut out = Vec::new();
        for referent in all_refs(dom) {
            let Some(instance) = dom.get(referent) else {
                continue;
            };
            for (name, value) in instance.properties() {
                let Variant::Content(rbx_dom::Content::Object(object)) = value else {
                    continue;
                };
                let Some(editable) = rbx_dom::editable::get(*object) else {
                    continue;
                };
                let version = editable.version();
                now.insert(*object, version);
                if shown.get(object) != Some(&version) {
                    out.push(Change::Property {
                        referent,
                        name: name.to_string(),
                    });
                }
            }
        }
        *shown = now;
        out
    })
}

/// The changes that turn `from` into `to`, matched by referent: what the
/// viewport needs to go back from the run to the edited place.
pub(super) fn changes_between(from: &WeakDom, to: &WeakDom) -> Vec<Change> {
    let mut changes = Vec::new();
    for referent in all_refs(from) {
        if to.get(referent).is_none() {
            changes.push(Change::Removed(referent));
        }
    }
    for referent in all_refs(to) {
        let Some(after) = to.get(referent) else {
            continue;
        };
        let Some(before) = from.get(referent) else {
            changes.push(Change::Added(referent));
            continue;
        };
        if from.parent(referent) != to.parent(referent) {
            changes.push(Change::Parent {
                referent,
                old: from.parent(referent),
                new: to.parent(referent),
            });
        }
        if before.class() != after.class() {
            changes.push(Change::Class(referent));
        }
        if before.name() != after.name() {
            changes.push(Change::Property {
                referent,
                name: "Name".to_owned(),
            });
        }
        let names: HashSet<&str> = before
            .properties()
            .keys()
            .chain(after.properties().keys())
            .map(|name| name.as_ref())
            .collect();
        for name in names {
            if before.properties().get(name) != after.properties().get(name) {
                changes.push(Change::Property {
                    referent,
                    name: name.to_owned(),
                });
            }
        }
    }
    changes
}

/// `changes` without a repeated write to the same property.
fn dedupe(changes: Vec<Change>) -> Vec<Change> {
    let mut seen: HashSet<(Ref, String)> = HashSet::new();
    changes
        .into_iter()
        .filter(|change| match change {
            Change::Property { referent, name } => seen.insert((*referent, name.clone())),
            _ => true,
        })
        .collect()
}

/// What each side of the run printed, as game rows like real Play's:
/// tagged Server or Client, or Local Run for a run with no players.
fn push_rows(
    log: &mut super::output::OutputLog,
    outputs: Vec<(rbx_sim::Peer, rbx_lua::Output)>,
    playing: bool,
) {
    for (peer, output) in outputs {
        let context = match peer {
            _ if !playing => OutputContext::LocalRun,
            rbx_sim::Peer::Server => OutputContext::Server,
            rbx_sim::Peer::Client(_) => OutputContext::Client,
        };
        for row in rows_of(&output) {
            log.push_game(context, row, Vec::new(), None);
        }
    }
}

/// The name a view goes by: Server, or the player's.
pub(crate) fn view_label(status: &Status, view: rbx_sim::Peer) -> String {
    match view {
        rbx_sim::Peer::Server => t!("localrun-view-server").to_owned(),
        rbx_sim::Peer::Client(i) => status
            .clients
            .get(i)
            .map_or_else(|| format!("Player{}", i + 1), |(_, name)| name.clone()),
    }
}

/// One row of the run's own, tagged "Local Run" like a game row.
/// The test purchase dialog's title and line for `prompt`.
fn purchase_text(
    session: &rbx_sim::Session,
    prompt: &rbx_lua::server::PurchasePrompt,
) -> (String, String) {
    let who = session
        .clients
        .iter()
        .find(|c| c.player == prompt.player)
        .map_or_else(
            || t!("localrun-purchase-someone").to_owned(),
            |c| c.name.clone(),
        );
    let what = match prompt.kind.as_str() {
        "Product" => t!("localrun-purchase-product", id = prompt.id),
        "GamePass" => t!("localrun-purchase-game-pass", id = prompt.id),
        "Bundle" => t!("localrun-purchase-bundle", id = prompt.id),
        "Subscription" => t!("localrun-purchase-subscription", id = prompt.subscription),
        "GroupService.PromptJoinAsync" => {
            return (
                t!("localrun-group-title").to_owned(),
                t!("localrun-group-text", who = who, id = prompt.id),
            )
        }
        "MarketplaceService.PromptBulkPurchase" => {
            tn!(
                prompt.id,
                "localrun-purchase-avatar-items",
                detail = prompt.subscription
            )
        }
        "MarketplaceService.PromptRobloxSubscriptionPurchase" => {
            t!("localrun-purchase-roblox-subscription").to_owned()
        }
        "MarketplaceService.PromptVIPServerPurchase" => {
            t!("localrun-purchase-private-server").to_owned()
        }
        "MarketplaceService.PromptRobuxTransferAsync" => {
            let receiver = prompt.subscription.split(',').nth(1).unwrap_or("?");
            return (
                t!("localrun-transfer-title").to_owned(),
                t!(
                    "localrun-transfer-text",
                    who = who,
                    amount = prompt.id,
                    receiver = receiver
                ),
            );
        }
        "MarketplaceService.PromptCancelSubscription" => {
            return (
                t!("localrun-cancel-title").to_owned(),
                t!("localrun-cancel-text", who = who, id = prompt.subscription),
            );
        }
        kind if kind.starts_with("AvatarEditorService.") => {
            let text = match kind.trim_start_matches("AvatarEditorService.Prompt") {
                "SaveAvatar" => t!("localrun-avatar-save", who = who),
                "CreateOutfit" => t!("localrun-avatar-create-outfit", who = who),
                "DeleteOutfit" => t!("localrun-avatar-delete-outfit", who = who),
                "RenameOutfit" => t!("localrun-avatar-rename-outfit", who = who),
                "UpdateOutfit" => t!("localrun-avatar-update-outfit", who = who),
                "SetFavorite" => t!("localrun-avatar-favorite", who = who),
                _ => t!("localrun-avatar-inventory", who = who),
            };
            return (t!("localrun-avatar-title").to_owned(), text);
        }
        _ => t!("localrun-purchase-item", id = prompt.id),
    };
    (
        t!("localrun-purchase-title").to_owned(),
        t!("localrun-purchase-text", who = who, what = what),
    )
}

pub(in crate::shell) fn push_row(log: &mut super::output::OutputLog, row: Feedback) {
    log.push_game(OutputContext::LocalRun, row, Vec::new(), None);
}

fn rows_of(output: &rbx_lua::Output) -> Vec<Feedback> {
    output
        .lines()
        .iter()
        .zip(output.kinds())
        .map(|(line, kind)| match kind {
            rbx_lua::LineKind::Print => Feedback::Output(line.clone()),
            rbx_lua::LineKind::Warn => Feedback::Warning(line.clone()),
            rbx_lua::LineKind::Error => Feedback::Error(line.clone()),
        })
        .collect()
}

/// The Network Simulator's values as Local Run's link: inbound is what
/// reaches a client, outbound what it sends.
fn local_network(conditions: &rbx_play::netsim::NetConditions) -> rbx_sim::link::Network {
    let way = |w: rbx_play::netsim::OneWay| rbx_sim::link::Way {
        latency: w.latency_ms / 1000.0,
        jitter: w.jitter_ms / 1000.0,
        loss: w.loss_percent / 100.0,
    };
    rbx_sim::link::Network {
        down: way(conditions.inbound),
        up: way(conditions.outbound),
    }
}

impl Shell {
    /// A Local Run or Play (local) is going.
    pub(super) fn local_run_running(&self) -> bool {
        self.play.live.local.running.is_some()
    }

    /// The Network Simulator's applied values reach the running Local Run
    /// at once; false when none is running.
    pub(super) fn local_run_set_network(
        &mut self,
        conditions: &rbx_play::netsim::NetConditions,
    ) -> bool {
        let Some(run) = self.play.live.local.running.as_mut() else {
            return false;
        };
        let network = local_network(conditions);
        run.worker
            .post(move |side| side.session.set_network(network));
        true
    }

    /// This window shows a run: Play (local)'s, or a test window's peer.
    pub(super) fn local_run_shown(&self) -> bool {
        self.play.live.local.shown()
    }

    fn local_run_can_start(&self) -> bool {
        let local = &self.play.live.local;
        !self.local_run_active()
            && !local.starting
            && !local.stopping
            && self.play.phase == Phase::Idle
    }

    pub(crate) fn run_local(&mut self, cx: &mut Context<Self>) {
        if self.local_run_can_start() && !self.live_data_asks(live_prompt::Pending::Run, cx) {
            let cancel = self.local_run_begin_start();
            self.start_local_warm(cancel, None, None, cx);
        }
    }

    /// `RBX_STUDIO_LOCAL_RUN=play` (or `play-here`, `run`, `offline-pack`,
    /// `server-clients:N`, `replay:FILE`) starts Play (or Play Here, Run,
    /// Make available offline, Server & Clients with N players, a replay)
    /// at startup, a screenshot aid for the live checks, as
    /// `RBX_STUDIO_TERRAIN` is for the Terrain Editor.
    pub(super) fn apply_debug_local_run(&mut self, cx: &mut Context<Self>) {
        match std::env::var("RBX_STUDIO_LOCAL_RUN").as_deref() {
            Ok("play") => self.play_local(cx),
            Ok("play-here") => self.play_here(cx),
            Ok("run") => self.run_local(cx),
            Ok("offline-pack") => self.offline_pack(cx),
            Ok(other) => {
                if let Some(count) = other.strip_prefix("server-clients:") {
                    if let Ok(count) = count.parse::<usize>() {
                        self.play.live.local.players = count.clamp(1, MAX_PLAYERS);
                        self.server_and_clients(cx);
                    }
                }
                if let Some(file) = other.strip_prefix("replay:") {
                    if self.local_run_can_start() {
                        self.local_run_replay_file(std::path::Path::new(file), cx);
                    }
                }
            }
            _ => {}
        }
    }

    /// Play on Local Run: works out the player off the UI thread, then
    /// starts.
    pub(crate) fn play_local(&mut self, cx: &mut Context<Self>) {
        if self.local_run_can_start() {
            self.play.live.local.here = None;
        }
        self.play_local_in(None, cx);
    }

    /// Play Here: Play, with your character standing where the editor
    /// camera is (see `rbx_sim::Simulation::spawn_here`).
    pub(crate) fn play_here(&mut self, cx: &mut Context<Self>) {
        if !self.local_run_can_start() {
            return;
        }
        self.play.live.local.here = self.viewport.read(cx).edit_camera();
        self.play_local_in(None, cx);
    }

    /// Play (local), or with `windows` Server & Clients: that many test
    /// players, the server and each player in a window of their own.
    fn play_local_in(&mut self, windows: Option<usize>, cx: &mut Context<Self>) {
        if !self.local_run_can_start()
            || self.live_data_asks(live_prompt::Pending::Play(windows), cx)
        {
            return;
        }
        let cancel = self.local_run_begin_start();
        push_row(
            &mut self.output,
            Feedback::Info(t!("localrun-getting-avatar").to_owned()),
        );
        cx.notify();
        let universe = crate::home::link_of(&self.path).map_or(0, |l| l.universe_id);
        let path = self.path.clone();
        let joints = crate::shell::rig::JointStyle::of_place(&self.dom);
        cx.spawn(async move |this, cx| {
            let (player, badges, card) = cx
                .background_executor()
                .spawn(async move {
                    let player = avatars::resolve(joints);
                    let badges = badges::resolve(universe, player.0.user_id);
                    let verified = badges.verified.contains(&player.0.user_id);
                    let card = experience::resolve(universe, &path, &player.0, verified);
                    (player, badges, card)
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                    return;
                }
                shell.play.live.local.starting = false;
                shell.play.live.local.card = Some(card);
                if shell.local_run_can_start() {
                    shell
                        .viewport
                        .update(cx, |viewport, _| viewport.core_gui.badges = badges);
                    shell.start_local_warm(cancel, Some(player), windows, cx);
                }
            });
        })
        .detach();
    }

    /// Starts the session on its thread, from the warmed place; what the
    /// start keeps for when it's up comes back with the thread.
    fn start_local(
        &mut self,
        player: Option<(avatars::Player, avatars::StudioAvatars)>,
        windows: Option<usize>,
        (place, held): (WeakDom, rbx_sim::replay::Held),
    ) -> (Worker, Pending<Started>, Plan) {
        let arriving = self.play.live.local.arriving.take();
        // This run's recording replaces the last one at Stop; a heavy
        // place's is hundreds of MB, so two don't sit side by side.
        self.play.live.local.recording = None;
        let network = local_network(&self.play.network.applied.conditions);
        measure_text_as_drawn();
        let mode = data::mode(&self.path);
        let mut services = data::services(&self.path, mode);
        let data_line = data::go_live(&self.path, mode, &mut services);
        services.web_session = self
            .roblox_session()
            .is_some()
            .then(|| rbx_lua::server::WebSession(Arc::new(SignedReads)));
        push_row(&mut self.output, Feedback::Info(data_line));
        if let Some(device) = self.device_sim.device() {
            let touch = matches!(
                device.platform,
                crate::device_sim::Platform::Phone | crate::device_sim::Platform::Tablet
            );
            services.device = rbx_lua::server::Device {
                touch,
                keyboard: !touch,
                mouse: !touch,
                gamepad: device.platform == crate::device_sim::Platform::Console,
            };
        }
        let mut carried = Vec::new();
        let mut guis = Vec::new();
        if let Some(arriving) = arriving {
            services.arrivals = arriving.arrivals;
            guis = arriving.guis;
            carried = arriving.carried;
        }
        let user_settings = crate::game_settings::get().user_settings();
        let playing = player.is_some();
        let here = self.play.live.local.here.take();
        let spawn_here = here.filter(|_| playing && windows.is_none());
        let players = self.play.live.local.players;
        let kept = player.as_ref().map(|(p, _)| p.clone());
        let note = player.as_ref().map(|(player, _)| match windows {
            Some(count) => test_players_note(count, &player.name, &player.note),
            None => player.note.clone(),
        });
        let windowed = windows.is_some();
        let rate = self.playtests.rate_hz;
        let edited = (!windowed).then(|| self.dom.clone());
        // Fixed for the run: the editor in front may change while it plays.
        let client = rbx_cloud::Client::signed_in().with_place(self.linked_asset_place());
        let fetcher = Arc::new(Fetcher(client));
        let seed = replay::seed();
        let (player, studio_avatars) = player.unzip();
        let joints = crate::shell::rig::JointStyle::of_place(&self.dom);
        let (worker, started) = Worker::spawn(move || {
            let mut session = rbx_sim::Session::new(place)?;
            // Every run is recorded, for Replay and Save recording.
            session.record_place(seed, held);
            session.warm_storages();
            session.set_network(network);
            // A frame scripts overrun stretches the next one's step, as on
            // a real server.
            session.set_wall_clock(true);
            session.set_fetcher(fetcher);
            for (user, gui) in guis {
                session.set_arriving_gui(user, gui);
            }
            session.set_services(services);
            session.set_join_after(rbx_sim::JOIN_AFTER);
            start_with_avatars(
                &mut session,
                studio_avatars.unwrap_or_else(|| avatars::lookups(joints)),
            );
            // The player's own settings, for every client that joins.
            session.act(
                rbx_sim::Peer::Client(0),
                Action::UserSettings(user_settings),
            );
            if let Some((position, look)) = spawn_here {
                session.act(rbx_sim::Peer::Server, Action::SpawnHere { position, look });
            }
            if let Some(player) = player {
                match windows {
                    // Studio's test players, every one wearing your avatar.
                    Some(count) => {
                        for n in 1..=count {
                            session.join_later(
                                &format!("Player{n}"),
                                -(n as i64),
                                player.character.clone(),
                            );
                        }
                    }
                    None => queue_players(
                        &mut session,
                        &player.name,
                        player.user_id,
                        player.character,
                        players,
                    ),
                }
            }
            session.server.watch_view_changes();
            let output = session.take_output();
            let mut side = worker::Side::new(session);
            side.sampler = playtest::Sampler::new(rate);
            side.carried = carried;
            side.joining = playing;
            // Play (local) shows the server under the loading screen until
            // its players joined; Server & Clients opens its Server tab.
            let slot = match windowed {
                true => Slot::Tab(windows::Home::Server),
                false => Slot::Main,
            };
            side.slots = vec![(slot, rbx_sim::Peer::Server)];
            let shown = side.shown(rbx_sim::Peer::Server);
            // What the run has that the edited place hasn't, its `Terrain`
            // and whatever its scripts did before the first tick, reaches
            // the viewport at once: nothing would report it later.
            let changes = edited.map_or_else(Vec::new, |edited| changes_between(&edited, &shown));
            let snapshots = shown.snapshot(&changes);
            let started = Started {
                status: side.status(),
                shown,
                changes,
                snapshots,
                output,
            };
            Ok((side, started))
        });
        let plan = Plan {
            playing,
            windows,
            note,
            player: kept,
        };
        (worker, started, plan)
    }

    /// The session is up on its thread (or couldn't start): the run shows.
    fn local_run_started(
        &mut self,
        worker: Worker,
        plan: Plan,
        started: Result<Started, String>,
        cx: &mut Context<Self>,
    ) {
        let started = match started {
            Ok(started) => started,
            Err(why) => {
                push_row(
                    &mut self.output,
                    Feedback::Error(t!("localrun-start-failed", why = why)),
                );
                cx.notify();
                return;
            }
        };
        let Plan {
            playing,
            windows,
            note,
            player,
        } = plan;
        crate::activity::info(match (playing, windows) {
            (_, Some(players)) => format!("Local Run started: Server & Clients, {players} players"),
            (true, None) => "Local Run started: Play".to_owned(),
            (false, None) => "Local Run started: Run".to_owned(),
        });
        let windowed = windows.is_some();
        // Every Play records for the Playtests dock, as the legacy one does.
        self.playtests_session_start();
        let Started {
            status,
            shown,
            changes,
            snapshots,
            output,
        } = started;
        // Server & Clients leaves this window on the edited place.
        let (dom, history, selection) = if windowed {
            (WeakDom::default(), History::new(DEFAULT_CAP), Vec::new())
        } else {
            let history = std::mem::replace(&mut self.history, History::new(DEFAULT_CAP));
            let selection = self.selected_all().to_vec();
            self.deselect(cx);
            let edited = stash_edited(&mut self.dom, shown.clone());
            if !changes.is_empty() {
                self.viewport
                    .update(cx, |viewport, _| viewport.apply_changes(snapshots, changes));
            }
            (edited, history, selection)
        };
        let stash = Stash {
            dom,
            history,
            selection,
        };
        let mut run = Running::new(worker, status, rbx_sim::Peer::Server, stash);
        run.task = Some(Self::local_run_loop(&run.worker, cx));
        if !windowed {
            self.local_run_feed(&mut run, playing, cx);
        }
        run.playing = playing;
        run.joining = playing;
        run.player = player;
        run.playtest = self.playtests.rate_hz > 0.0;
        run.windowed = windowed;
        self.play.live.local.running = Some(run);
        if windowed {
            push_row(
                &mut self.output,
                Feedback::Info(t!("localrun-clients-started").to_owned()),
            );
            self.local_run_open_windows(shown, output, cx);
            if let Some(note) = note {
                self.local_run_server_note(note, cx);
            }
            cx.notify();
            return;
        }
        if playing {
            self.show_loading_screen(cx);
        }
        // Play's player screens come once the player joins, none before.
        // Run has no player at all and draws StarterGui's screens, as
        // Studio's Run does.
        self.show_player_gui(playing.then_some(rbx_viewer::NO_PLAYER_GUI), cx);
        self.properties = Properties::new(self.database.clone());
        self.rebuild_explorer(cx);
        let started = if playing {
            t!("localrun-play-started")
        } else {
            t!("localrun-run-started")
        };
        push_row(&mut self.output, Feedback::Info(started.to_owned()));
        if let Some(note) = note {
            push_row(&mut self.output, Feedback::Info(note));
        }
        push_rows(&mut self.output, output, playing);
        cx.notify();
    }

    /// The editor's half of the frame loop. The session steps itself on
    /// its own thread (see `pace`) and sends each step's frame here; this
    /// shows the ones waiting, in order, then looks at what the session
    /// should know (the views shown, the pad), every [`IDLE_TICK`] at least. A
    /// busy window shows frames late and several at once, and the game
    /// neither waits for it nor steps in bursts for it.
    fn local_run_loop(worker: &Worker, cx: &mut Context<Self>) -> Task<()> {
        let (send, mut frames) = futures::channel::mpsc::unbounded();
        let waiting = Arc::new(AtomicUsize::new(0));
        let taken = waiting.clone();
        worker.post(move |side| side.frames = Some(pace::Frames { send, waiting }));
        cx.spawn(async move |this, cx| loop {
            let tick = cx.background_executor().timer(IDLE_TICK);
            let first = match futures::future::select(frames.next(), std::pin::pin!(tick)).await {
                futures::future::Either::Left((frame, _)) => Some(frame),
                futures::future::Either::Right(_) => None,
            };
            let mut ready = Vec::new();
            match first {
                Some(Some(frame)) => ready.push(frame),
                // The thread is gone: its session panicked.
                Some(None) => {
                    let _ = this.update(cx, |shell, cx| shell.local_run_lost(cx));
                    return;
                }
                None => {}
            }
            while let Ok(frame) = frames.try_recv() {
                ready.push(frame);
            }
            taken.fetch_sub(ready.len(), Ordering::Relaxed);
            let shown = this.update(cx, |shell, cx| {
                for frame in ready {
                    shell.local_run_take_frame(frame, cx);
                }
                shell.local_run_tick(cx);
            });
            if shown.is_err() {
                return;
            }
        })
    }

    /// The viewport's direct lines to `run`'s session: its parts and
    /// camera come from the session thread (see `workspace_view`'s feed),
    /// and, `playing`, the keyboard and mouse go to it as they happen.
    fn local_run_feed(&mut self, run: &mut Running, playing: bool, cx: &mut Context<Self>) {
        let feed = (self.viewport).update(cx, |viewport, _| viewport.start_play_feed());
        run.worker.post(move |side| side.feed = Some(feed));
        run.fed = true;
        if playing {
            let jobs = run.worker.another();
            let sink = PlaySink(Rc::new(move |input| {
                jobs.post(move |side| side.input(input));
            }));
            self.viewport
                .update(cx, |viewport, _| viewport.set_play_sink(Some(sink)));
        }
    }

    /// The session's thread died under the run: it stops, saying so.
    fn local_run_lost(&mut self, cx: &mut Context<Self>) {
        push_row(
            &mut self.output,
            Feedback::Error(t!("localrun-session-lost").to_owned()),
        );
        self.local_run_stop(cx);
    }

    /// The view the run shows, while one runs.
    /// The Command Bar while a local run goes on: `source` runs in the
    /// DataModel this window shows, the server's or a player's client (a
    /// Server & Clients tab's own peer), as Studio's bar does during Play.
    /// Whether it went there; a replay and a collaborator's view keep the
    /// edit one.
    pub(super) fn local_run_command(&mut self, source: &str, cx: &mut Context<Self>) -> bool {
        let action = Action::Command(source.to_owned());
        if let Some(link) = &self.play.live.local.peer {
            if link.remote {
                return false;
            }
            let peer = link.view;
            return link
                .host
                .update(cx, |host, _| host.local_run_act(peer, action))
                .unwrap_or(false);
        }
        // Server & Clients leaves the edit place in this window, as Studio
        // does: its bar stays the editor's.
        let running = self.play.live.local.running.as_ref();
        let Some(view) = running.filter(|run| !run.windowed).map(|run| run.view) else {
            return false;
        };
        self.local_run_act(view, action)
    }

    fn local_run_act(&mut self, peer: rbx_sim::Peer, action: Action) -> bool {
        match self.play.live.local.running.as_mut() {
            Some(run) if run.replay.is_none() => {
                run.act(peer, action);
                true
            }
            _ => false,
        }
    }

    pub(crate) fn local_run_view(&self) -> Option<(rbx_sim::Peer, String)> {
        let run = self.play.live.local.running.as_ref()?;
        (!run.windowed && (run.playing || run.replay.is_some()))
            .then(|| (run.view, view_label(&run.status, run.view)))
    }

    /// Test › View during Play (local): the next of the server and each
    /// player's client. The shown tree becomes that peer's.
    pub(crate) fn local_run_next_view(&mut self, cx: &mut Context<Self>) {
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        let count = run.status.clients.len();
        run.view = match run.view {
            rbx_sim::Peer::Server if count > 0 => rbx_sim::Peer::Client(0),
            rbx_sim::Peer::Client(i) if i + 1 < count => rbx_sim::Peer::Client(i + 1),
            _ => rbx_sim::Peer::Server,
        };
        cx.notify();
    }

    /// Play (local)'s players joined (on a frame `local_run_tick` asked
    /// for): the run shows the first one's client, or stops when a join
    /// failed.
    fn local_run_joined(&mut self, failures: Vec<String>, cx: &mut Context<Self>) {
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        if let Some(why) = failures.into_iter().next() {
            push_row(
                &mut self.output,
                Feedback::Error(t!("localrun-play-failed", why = why)),
            );
            self.local_run_stop(cx);
            return;
        }
        if run.windowed {
            self.local_run_open_player_windows(cx);
            return;
        }
        run.view = rbx_sim::Peer::Client(0);
        self.viewport.update(cx, |viewport, _| {
            if let Some(loading) = viewport.core_gui.loading.as_mut() {
                loading.joined(Instant::now());
            }
        });
    }

    /// The shown tree becomes `view`'s whole DataModel, as the session
    /// thread copied it; `changes` turn what showed into it.
    fn local_run_show(&mut self, view: View, cx: &mut Context<Self>) {
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        let Some(shown) = view.reset else {
            return;
        };
        // A replay shows whoever its session has; a run, who was asked for.
        if run.replay.is_some() {
            run.view = view.peer;
        }
        let client = matches!(view.peer, rbx_sim::Peer::Client(_));
        if !client {
            self.show_player_gui(Some(rbx_viewer::NO_PLAYER_GUI), cx);
        }
        self.deselect(cx);
        self.dom = shown;
        self.dom.take_changes();
        let (snapshots, changes) = (view.snapshots, view.changes);
        self.viewport.update(cx, |viewport, _| {
            viewport.apply_changes(snapshots, changes);
            viewport.set_play_local(client);
        });
        self.properties = Properties::new(self.database.clone());
        self.rebuild_explorer(cx);
        cx.notify();
    }

    /// Draws `player_gui`'s screens (a `PlayerGui` in the shown tree)
    /// instead of `StarterGui`'s, or (`None`) the edit view's again; the
    /// viewport re-plans its GUI when that changes. The game's screens stay
    /// up under the Escape menu, dimmed by its backdrop, as in Studio.
    fn show_player_gui(&mut self, player_gui: Option<rbx_dom::Ref>, cx: &mut Context<Self>) {
        if self.play.live.local.shown_gui == player_gui {
            return;
        }
        self.play.live.local.shown_gui = player_gui;
        self.viewport
            .update(cx, |viewport, _| viewport.set_player_gui(player_gui));
        // A reparenting nobody can place re-plans every screen.
        let shown = player_gui.filter(|gui| *gui != rbx_viewer::NO_PLAYER_GUI);
        let Some(any) = shown.or_else(|| self.dom.root_refs().first().copied()) else {
            return;
        };
        let parent = self.dom.parent(any);
        let changes = vec![Change::Parent {
            referent: any,
            old: parent,
            new: parent,
        }];
        let snapshots = self.dom.snapshot(&changes);
        self.viewport
            .update(cx, |viewport, _| viewport.apply_changes(snapshots, changes));
    }

    /// Test › Players during Play (local): the last player leaves (their
    /// `PlayerRemoving` runs), as a player closing the game does.
    pub(crate) fn local_run_remove_player(&mut self, cx: &mut Context<Self>) {
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        let count = run.status.clients.len();
        if count < 2 {
            return;
        }
        let name = run.status.clients[count - 1].1.clone();
        if run.view == rbx_sim::Peer::Client(count - 1) {
            self.local_run_next_view(cx);
        }
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        run.leave(count - 1);
        push_row(
            &mut self.output,
            Feedback::Info(t!("localrun-player-left", name = name)),
        );
        cx.notify();
    }

    /// How many local players the running game has.
    pub(crate) fn local_run_player_count(&self) -> Option<usize> {
        let run = self.play.live.local.running.as_ref()?;
        (run.playing && !run.windowed).then_some(run.status.clients.len())
    }

    /// Test › Players: 1 to [`MAX_PLAYERS`], for the next Play (local).
    pub(crate) fn set_local_run_players(&mut self, players: usize, cx: &mut Context<Self>) {
        self.play.live.local.players = players.clamp(1, MAX_PLAYERS);
        cx.notify();
    }

    pub(crate) fn local_run_active(&self) -> bool {
        self.play.live.local.active()
    }

    pub(crate) fn local_run_paused(&self) -> bool {
        self.play.live.local.paused()
    }

    pub(crate) fn local_run_pause(&mut self, cx: &mut Context<Self>) {
        if self.local_run_forward(cx, |host, cx| host.local_run_pause(cx)) {
            return;
        }
        if let Some(run) = self.play.live.local.running.as_mut() {
            run.pause(!run.paused);
            cx.notify();
        }
    }

    /// Step while paused: one frame of the game, shown as a tick shows it.
    pub(crate) fn local_run_step_frame(&mut self, cx: &mut Context<Self>) {
        if self.local_run_forward(cx, |host, cx| host.local_run_step_frame(cx)) {
            return;
        }
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        if !run.paused {
            return;
        }
        run.worker.post(|side| side.clock.once = true);
        cx.notify();
    }

    /// Play (local) is playing a client in this window's viewport, or
    /// its loading screen is up there while the player joins.
    pub(super) fn local_run_plays_here(&self) -> bool {
        self.play.live.local.running.as_ref().is_some_and(|run| {
            run.playing
                && !run.windowed
                && (run.joining || matches!(run.view, rbx_sim::Peer::Client(_)))
        })
    }

    /// The Settings tab changed something: saved, and handed to the run.
    /// The game hears it through every client's `UserSettings()` (so the
    /// camera and control scripts pick it up); the run's sound takes the
    /// volume and device; the MicroProfiler row opens or shuts its dock.
    /// The view's own (quality, frame cap, fullscreen) apply as it draws.
    pub(super) fn local_run_settings(
        &mut self,
        settings: crate::game_settings::GameSettings,
        cx: &mut Context<Self>,
    ) {
        self.save_settings();
        let profiler = crate::shell::layout::Panel::MicroProfiler;
        if settings.micro_profiler != self.is_panel_showing(profiler) {
            self.set_panel_open(profiler, settings.micro_profiler, cx);
        }
        if let Some(run) = self.play.live.local.running.as_mut() {
            run.sound.apply(&settings);
            if run.replay.is_none() {
                let user = settings.user_settings();
                for i in 0..run.status.clients.len() {
                    run.act(rbx_sim::Peer::Client(i), Action::UserSettings(user.clone()));
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn local_run_stop(&mut self, cx: &mut Context<Self>) {
        if self.local_run_forward(cx, |host, cx| host.local_run_stop(cx)) {
            return;
        }
        // Playing someone else's session: only they end it, this leaves.
        if self.remote_guest_leave(cx) {
            return;
        }
        if self.play.live.local.starting {
            self.local_run_cancel_start(cx);
            return;
        }
        let Some(run) = self.play.live.local.running.take() else {
            return;
        };
        crate::activity::info("Local Run stopped");
        let Running {
            worker,
            stash,
            task,
            playing,
            replay,
            windowed,
            test_window,
            ..
        } = run;
        drop(task);
        let live = replay.is_none();
        let carry = matches!(
            self.play.live.local.after_stop,
            Some(AfterStop::Teleport(..))
        );
        // The session ends on its thread (`BindToClose`, the recording);
        // the editor is back on the edited place meanwhile, and starts
        // nothing new until it has.
        let stopped = worker.ask(move |side| {
            let recording = if live {
                side.session.take_recording()
            } else {
                None
            };
            let carried = if carry {
                side.remote.carry()
            } else {
                Vec::new()
            };
            let ended = side.remote.end();
            let seconds = side.session.time();
            side.clock.halt();
            side.session.shutdown();
            Stopped {
                recording,
                seconds,
                output: side.session.take_output(),
                carried,
                ended,
            }
        });
        drop(worker);
        self.play.live.local.stopping = true;
        cx.spawn(async move |this, cx| {
            let stopped = stopped.await.ok();
            let _ = this.update(cx, |shell, cx| {
                shell.local_run_stopped(stopped, playing, windowed, cx)
            });
        })
        .detach();
        if live {
            self.playtests_session_end(cx);
        }
        if windowed {
            // End Session: the test window closes with it.
            if let Some(test_window) = test_window {
                test_window.close(cx);
            }
            cx.notify();
            return;
        }
        self.viewport.update(cx, |viewport, _| {
            // Before the edit camera and the edited place come back: the
            // render thread puts its parts where this thread has them.
            viewport.end_play_feed();
            viewport.set_play_sink(None);
            viewport.set_play_local(false);
        });
        self.show_player_gui(None, cx);
        self.deselect(cx);
        let back = changes_between(&self.dom, &stash.dom);
        restore_edited(&mut self.dom, stash.dom);
        let snapshots = self.dom.snapshot(&back);
        self.viewport
            .update(cx, |viewport, _| viewport.apply_changes(snapshots, back));
        self.history = stash.history;
        if crate::beta::enabled(crate::camera::ORTHOGRAPHIC_BETA_ID) {
            let span = crate::camera::current_ortho(&self.dom);
            self.viewport.read(cx).set_place_ortho(span);
        }
        self.properties = Properties::new(self.database.clone());
        self.rebuild_explorer(cx);
        self.reselect(stash.selection, cx);
        cx.notify();
    }

    /// The stopped session ended on its thread (`None`: the thread had
    /// died): what it printed last, how long it ran, its recording, then
    /// whatever was to follow the stop.
    fn local_run_stopped(
        &mut self,
        stopped: Option<Stopped>,
        playing: bool,
        windowed: bool,
        cx: &mut Context<Self>,
    ) {
        crate::heap::trim_soon();
        self.play.live.local.stopping = false;
        let after = self.play.live.local.after_stop.take();
        let mut carried = Vec::new();
        if let Some(stopped) = stopped {
            let bye = Down::Ended(t!("localrun-session-ended", name = self.presence_name()));
            for to in stopped.ended {
                self.play.live.local.remote.send_down(to, &bye);
            }
            if let Some(note) = self.play.live.local.remote.hosting_note() {
                push_row(&mut self.output, Feedback::Info(note));
            }
            if stopped.recording.is_some() {
                self.play.live.local.recording = stopped.recording;
            }
            let seconds = format!("{:.1}", stopped.seconds);
            if windowed {
                push_row(
                    &mut self.output,
                    Feedback::Info(t!("localrun-clients-ended", seconds = seconds)),
                );
            } else {
                push_rows(&mut self.output, stopped.output, playing);
                push_row(
                    &mut self.output,
                    Feedback::Info(t!("localrun-run-stopped", seconds = seconds)),
                );
            }
            carried = stopped.carried;
        }
        match after {
            Some(AfterStop::Teleport(player, windows)) => {
                if let Some(arriving) = self.play.live.local.arriving.as_mut() {
                    arriving.carried = carried;
                }
                let joints = crate::shell::rig::JointStyle::of_place(&self.dom);
                let player = player.map(|p| (p, avatars::lookups(joints)));
                let cancel = self.local_run_begin_start();
                self.start_local_warm(cancel, player, windows, cx);
            }
            Some(AfterStop::Replay(recording)) => {
                if let Some(recording) =
                    recording.or_else(|| self.play.live.local.recording.clone())
                {
                    self.local_run_replay_recording(recording, cx);
                }
            }
            None => {}
        }
        cx.notify();
    }

    /// A script teleported players into a place this run can reload into:
    /// the run stops and starts again there, each player (`users`) bringing
    /// their TeleportData and teleport GUI.
    fn local_run_teleport(
        &mut self,
        (teleport, users): (rbx_sim::Teleport, Vec<i64>),
        cx: &mut Context<Self>,
    ) {
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        let place = teleport.request.place;
        let target = match data::teleport_place(&self.path, place) {
            Some(file) => match rbx_sim::load::read_place(&file) {
                Ok(dom) => Some(dom),
                Err(why) => {
                    push_row(
                        &mut self.output,
                        Feedback::Error(t!(
                            "localrun-teleport-failed",
                            file = file.display(),
                            why = why
                        )),
                    );
                    return;
                }
            },
            None => None,
        };
        let mut arrivals = std::collections::HashMap::new();
        let mut guis = Vec::new();
        for user in users {
            arrivals.insert(
                user,
                rbx_lua::server::Arrival {
                    data: teleport.request.data.clone(),
                    source_place: 0,
                    gui: None,
                },
            );
            if let Some(gui) = &teleport.gui {
                guis.push((user, gui.clone()));
            }
        }
        let player = run.player.clone();
        // Collaborators come along as they are, on their own connections;
        // the test players are started again.
        let windows = run.windowed.then_some(
            run.status
                .clients
                .len()
                .saturating_sub(run.status.afar.len()),
        );
        push_row(
            &mut self.output,
            Feedback::Info(t!("localrun-teleporting", place = place)),
        );
        self.play.live.local.arriving = Some(Arriving {
            place: target,
            arrivals,
            guis,
            carried: Vec::new(),
        });
        self.play.live.local.after_stop = Some(AfterStop::Teleport(player, windows));
        self.local_run_stop(cx);
    }

    /// One tick of the frame loop: the input since the last, posted to the
    /// session, then a step job for the frames due on the wall clock (the
    /// loop shows what it hands back). `None` when nothing is due.
    fn local_run_tick(&mut self, cx: &mut Context<Self>) {
        let showing = self.is_panel_showing(crate::shell::layout::Panel::RemoteInspector);
        // The MicroProfiler row says whether its dock shows, shut by hand
        // or not.
        let profiler = self.is_panel_showing(crate::shell::layout::Panel::MicroProfiler);
        let mut settings = crate::game_settings::get();
        if settings.micro_profiler != profiler {
            settings.micro_profiler = profiler;
            crate::game_settings::set(settings);
        }
        let profiler = profiler.then(|| self.profiler_ask());
        let leaks = self.leak_finder_open();
        let slow = self.play.live.local.remote.slow();
        // The trees the tools read are a whole copy of each peer's
        // DataModel a frame, which a big place feels: only while an
        // assistant is connected.
        let mcp = self.mcp.as_ref().is_some_and(|server| server.clients() > 0);
        let low = self.play.live.local.running.as_mut().and_then(|run| {
            (run.memory).check(Instant::now(), rbx_lua::profiler::system_memory_mb)
        });
        if let Some((available, total)) = low {
            let (available, total) = (available.round(), total.round());
            let used = rbx_lua::profiler::resident_mb().round();
            // Into the session log too: if the system kills the editor
            // next, this is the last thing it says.
            eprintln!(
                "memory low during a run: {available} MB available of {total} MB, editor resident {used} MB"
            );
            self.output.push_warning(&t!(
                "localrun-memory-low",
                available = available,
                total = total,
                used = used
            ));
            cx.notify();
        }
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        // Only while a Remote inspector shows does the session log remotes.
        let capture = showing || run.remotes.borrow().watched();
        let seeking = run.replay.as_ref().is_some_and(|r| r.seek.is_some());
        // A paused session keeps the order it has.
        if run.paused && !seeking {
            run.sound.update(Vec::new(), Vec::new(), false);
            return;
        }
        let speed = run.replay.as_ref().map_or(1.0, |r| r.speed);
        let viewing_client = matches!(run.view, rbx_sim::Peer::Client(_));
        let follows = run.playing || run.replay.is_some();
        let mut audible = None;
        let mut input = None;
        let views = if run.windowed {
            if run.replay.is_none() {
                let pad = self.controller_pad.get();
                windows::take_inputs(run, pad, cx);
            }
            audible = (run.audible)
                .and_then(|p| run.status.index_of(p))
                .map(rbx_sim::Peer::Client);
            windows::asks(run, cx)
        } else {
            if run.playing && viewing_client && run.replay.is_none() {
                // The keyboard and mouse went to the session as they
                // happened (see `local_run_feed`); anything still queued
                // is from before that line was up.
                let (inputs, size, safe) = self.viewport.update(cx, |viewport, _| {
                    (
                        viewport.play.as_mut().map(|p| p.take()),
                        viewport.play_viewport_size(),
                        viewport.play_safe_insets(),
                    )
                });
                input = match run.view {
                    rbx_sim::Peer::Client(i) => Some(i),
                    rbx_sim::Peer::Server => None,
                };
                if let rbx_sim::Peer::Client(i) = run.view {
                    run.act(run.view, Action::Viewport(size));
                    run.act(run.view, Action::SafeInsets(safe));
                    for input in inputs.unwrap_or_default() {
                        run.input(i, input);
                    }
                    // The Controller Emulator is the client's gamepad while
                    // its window is open.
                    let pad = self.controller_pad.get();
                    let inputs = pad_inputs(run.pad, pad);
                    let inputs = self.viewport.update(cx, |viewport, cx| {
                        let kept = pad_through_menu(inputs, &mut viewport.core_gui);
                        viewport.repaint(cx);
                        kept
                    });
                    for input in inputs {
                        run.input(i, input);
                    }
                    run.pad = pad;
                }
            }
            let shown = follows && viewing_client;
            if shown {
                audible = Some(run.view);
            }
            let (clear_authority, authority) = match shown {
                true => self
                    .viewport
                    .update(cx, |viewport, _| authority_ask(viewport, run.view)),
                false => (false, false),
            };
            vec![ViewAsk {
                slot: Slot::Main,
                peer: run.view,
                reset: std::mem::take(&mut run.resync),
                input: shown,
                perf: shown && crate::game_settings::get().performance_stats,
                clear_authority,
                authority,
                leaks: false,
            }]
        };
        let mcp = if mcp { mcp_peers(run) } else { Vec::new() };
        let step = Step {
            views,
            mcp,
            capture,
            audible,
            profiler,
            leaks,
            slow,
            ..Step::default()
        };
        let order = pace::Order { step, speed, input };
        run.worker.post(move |side| side.order(order));
    }

    /// The frame a step job handed back, shown.
    fn local_run_take_frame(&mut self, mut frame: Frame, cx: &mut Context<Self>) {
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        // What showing the frame costs the editor, the profiler's render.
        let render_started = Instant::now();
        let viewed = match run.view {
            rbx_sim::Peer::Client(i) => run.status.clients.get(i).map(|(p, _)| *p),
            rbx_sim::Peer::Server => None,
        };
        run.status = std::mem::take(&mut frame.status);
        for (id, answer) in std::mem::take(&mut frame.answers) {
            if let Some(reported) = run.asks.remove(&id) {
                *reported.borrow_mut() = Some(answer);
            }
        }
        run.mcp =
            frame::McpTree::apply(std::mem::take(&mut run.mcp), std::mem::take(&mut frame.mcp));
        if let Some(report) = frame.report.take() {
            self.profiler_report(&report);
        }
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        if run.playtest {
            playtest::feed(
                &mut self.playtests.recorder,
                std::mem::take(&mut frame.uplinks),
            );
        }
        let events = std::mem::take(&mut frame.remotes);
        run.remotes.borrow_mut().take(events, run.status.time);
        // The session's clock paused itself there; a scrub is over once
        // the session says the last one asked for is.
        if frame.ended || frame.divergence.is_some() {
            run.paused = true;
        }
        if frame.sought >= run.seeks {
            if let Some(replay) = run.replay.as_mut() {
                replay.seek = None;
            }
        }
        if let Some(restarted) = frame.restarted.take() {
            match (run.replay.as_mut(), restarted) {
                (Some(replay), Ok(first)) => replay.divergence = first,
                (Some(_), Err(why)) => {
                    push_row(
                        &mut self.output,
                        Feedback::Error(t!("localrun3-replay-restart-failed", why = why)),
                    );
                }
                (None, _) => {}
            }
        }
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        if let Some(divergence) = frame.divergence.take() {
            push_row(
                &mut self.output,
                Feedback::Error(t!("localrun-replay-divergence", divergence = divergence)),
            );
            if let Some(replay) = run.replay.as_mut() {
                replay.divergence = Some(divergence);
            }
        }
        if let Some(failures) = frame.joined.take() {
            if run.joining {
                run.joining = false;
                self.local_run_joined(failures, cx);
            }
        }
        if !frame.arrived.is_empty() {
            self.local_run_arrive_remote(std::mem::take(&mut frame.arrived), cx);
        }
        if let Some(teleport) = frame.teleport.take() {
            self.local_run_teleport(teleport, cx);
            return;
        }
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        for (to, message) in std::mem::take(&mut frame.outgoing) {
            self.play.live.local.remote.send_down(to, &message);
        }
        if run.windowed {
            self.local_run_present_windows(frame, cx);
            return;
        }
        self.local_run_show_main(frame, viewed, cx);
        if let Some(run) = self.play.live.local.running.as_mut() {
            let render = render_started.elapsed();
            run.worker
                .post(move |side| side.session.set_render_time(render));
        }
    }

    /// Play (local)'s, Run's or a replay's frame in this window; `viewed`
    /// is the player shown when it was asked for.
    fn local_run_show_main(
        &mut self,
        mut frame: Frame,
        viewed: Option<Ref>,
        cx: &mut Context<Self>,
    ) {
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        // What the frame's scripts printed goes to the Output first: a
        // frame that shows nothing else (the one the view starts over on
        // when the player joins, a kicked player's) dropped its lines, a
        // LocalScript's first prints among them.
        let output = std::mem::take(&mut frame.output);
        let printed = output.iter().any(|(_, output)| !output.lines().is_empty());
        if run.playtest {
            let logs = playtest::output_logs(run.status.time, &output);
            playtest::feed(&mut self.playtests.recorder, logs);
        }
        push_rows(&mut self.output, output, run.playing);
        let Some(view) = frame.views.pop() else {
            return;
        };
        let follows = run.playing || run.replay.is_some();
        let notices: Vec<(String, String)> = (frame.notices.iter())
            .filter(|n| n.player.is_none() || n.player == viewed)
            .map(|n| (n.title.clone(), n.text.clone()))
            .collect();
        let dialog = frame.dialog.take().map(|(_, text)| text);
        // Someone kicked: the Output says so; the viewed player's own view
        // keeps their last frame under the message, the run goes on.
        for (name, message) in &frame.kicked {
            push_row(
                &mut self.output,
                Feedback::Info(t!("localrun-player-kicked", name = name, message = message)),
            );
        }
        if let Some(player) = viewed {
            match run.status.index_of(player) {
                Some(i) => run.view = rbx_sim::Peer::Client(i),
                None => {
                    let message = frame
                        .kicked
                        .last()
                        .map(|(_, m)| m.clone())
                        .unwrap_or_default();
                    run.view = rbx_sim::Peer::Server;
                    self.viewport.update(cx, |viewport, _| {
                        viewport.play = None;
                        viewport.core_gui.state = None;
                        viewport.core_gui.kicked = Some(message);
                    });
                    cx.notify();
                    return;
                }
            }
        }
        let viewing_client = matches!(view.peer, rbx_sim::Peer::Client(_));
        if view.reset.is_some() {
            self.local_run_show(view, cx);
            return;
        }
        let View {
            mut changes,
            mut snapshots,
            camera,
            mouse,
            player_gui,
            core,
            chat,
            bursts,
            perf,
            authority,
            ..
        } = view;
        let (actions, menu_open) = self.viewport.update(cx, |viewport, _| {
            viewport.particle_bursts(bursts);
            viewport.core_gui.push_chat(chat);
            let actions = viewport.core_gui.take_actions();
            // The prompt just answered stays closed; the next shows next tick.
            if !actions.iter().any(|a| matches!(a, CoreAction::Purchase(_))) {
                viewport.core_gui.purchase = dialog;
            }
            (actions, viewport.core_gui.menu_open())
        });
        // The Settings tab's changes hold in a replay too: they're the
        // viewer's own (what the recorded player had set is in the tape).
        let mut actions = actions;
        actions.retain(|action| match action {
            CoreAction::Settings(settings) => {
                self.local_run_settings(settings.clone(), cx);
                false
            }
            _ => true,
        });
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        // A replay's player acts only as recorded.
        let actions = if run.replay.is_some() {
            Vec::new()
        } else {
            run.act(run.view, Action::MenuOpen(menu_open));
            actions
        };
        for action in actions {
            match action {
                CoreAction::Say(text) => run.act(run.view, Action::Chat(text)),
                CoreAction::Reset => run.act(run.view, Action::Reset),
                CoreAction::EmotesMenu(open) => run.act(run.view, Action::EmotesMenu(open)),
                CoreAction::PlayEmote(slot) => run.act(run.view, Action::PlayEmote(slot)),
                CoreAction::Settings(_) => {}
                CoreAction::Purchase(bought) => run.purchased(bought),
                CoreAction::Leave => {
                    self.local_run_stop(cx);
                    return;
                }
            }
        }
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        let (voices, graph) = frame.sound.take().unwrap_or_default();
        run.sound
            .update(voices, graph, follows && !run.paused && viewing_client);
        self.mirror_run(&changes, &mut snapshots, cx);
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        let generation = rbx_dom::editable::generation();
        if generation != run.editables {
            run.editables = generation;
            let painted = editable_bindings(&self.dom);
            snapshots.extend(self.dom.snapshot(&painted));
            changes = dedupe([changes, painted].concat());
        }
        let fed = run.fed;
        if follows && viewing_client {
            let projection = play_projection(&self.dom);
            self.show_player_gui(player_gui, cx);
            let dom = &self.dom;
            self.viewport.update(cx, |viewport, _| {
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
                // A fed viewport has the camera from the session already.
                if let Some((cframe, fov)) = camera.filter(|_| !fed) {
                    let (eye, target) = eye_and_target(&cframe);
                    viewport.look_at_with(eye, target, fov);
                }
                viewport.set_play_projection(projection);
            });
        } else {
            self.viewport
                .update(cx, |viewport, _| viewport.end_play_projection());
        }
        if !changes.is_empty() {
            let sent = changes.clone();
            self.viewport
                .update(cx, |viewport, _| viewport.apply_changes(snapshots, sent));
            self.properties.dom_changed(&changes);
        }
        // Every dock is a view of the shell (see `part_view`), so notifying
        // it lays them all out again, which cost more than the rest of a
        // small place's frame. So the docks are refreshed at most every
        // `PANEL_REFRESH` (the bars with them every `BARS_REFRESH`, or
        // every time while a replay's bar shows where it has got to), and in
        // between a frame rebuilds only the dock showing what it changed:
        // the Output for one that printed, the Properties for one that
        // wrote to the selection. A game that prints or spawns things
        // every frame rebuilt every dock and bar for every frame otherwise.
        // The Explorer keeps its own time (see `explorer_lag`). The
        // viewport and its game GUI still draw every frame.
        let selected = self.selected_all();
        let wrote_selection = changes.iter().any(
            |change| matches!(change, Change::Property { referent, .. } if selected.contains(referent)),
        );
        let now = Instant::now();
        let Some(run) = self.play.live.local.running.as_mut() else {
            return;
        };
        let panels_due = now >= run.panels_due;
        if panels_due {
            run.panels_due = now + PANEL_REFRESH;
            if run.replay.is_some() || now >= run.bars_due {
                run.bars_due = now + BARS_REFRESH;
                cx.notify();
                return;
            }
        }
        use crate::shell::layout::Panel;
        let changed: Vec<Panel> = [
            (printed, Panel::Output),
            (wrote_selection, Panel::Properties),
        ]
        .into_iter()
        .filter_map(|(changed, panel)| changed.then_some(panel))
        .collect();
        if panels_due {
            self.refresh_docks(cx);
        }
        // On a due frame too: those docks leave these panels to it.
        self.refresh_panels(&changed, cx);
        self.viewport
            .update(cx, |viewport, cx| viewport.repaint(cx));
    }

    /// The running Local Run session as of its last frame, for the
    /// MicroProfiler, Leak Finder and Remote inspector docks.
    pub(crate) fn local_run_status(&self) -> Option<&Status> {
        self.play.live.local.running.as_ref().map(|r| &r.status)
    }

    pub(in crate::shell) fn local_run_status_mut(&mut self) -> Option<&mut Status> {
        self.play.live.local.running.as_mut().map(|r| &mut r.status)
    }

    /// The running session's thread, for a dock's jobs.
    pub(in crate::shell) fn local_run_worker(&self) -> Option<&Worker> {
        self.play.live.local.running.as_ref().map(|r| &r.worker)
    }

    /// The Remote inspector's captures: this window's run's, or in a
    /// Server & Clients tab, the run of the window that started it.
    pub(in crate::shell) fn remote_store(&self) -> Option<crate::shell::remote_inspector::Shared> {
        match (&self.play.live.local.running, &self.play.live.local.peer) {
            (Some(run), _) => Some(run.remotes.clone()),
            (None, Some(peer)) => Some(peer.remotes.clone()),
            (None, None) => None,
        }
    }

    /// The edited place's script a capture's caller names (a client's copy
    /// of a StarterPlayerScripts script maps back to it).
    pub(in crate::shell) fn remote_caller_script(&self, script: &str) -> Option<Ref> {
        let path: Vec<String> = script.split('.').map(str::to_owned).collect();
        let players: Vec<String> = (self.local_run_status()?.clients.iter())
            .map(|(_, name)| name.clone())
            .collect();
        let place = self.edit_dom();
        crate::shell::play::live::place_paths(&path, &players)
            .iter()
            .find_map(|candidate| crate::shell::play::live::find_path(place, candidate))
    }

    /// Edits made to the shown copy during the run: written into the
    /// simulation's DOM on its thread (logged, so it routes them) and shown
    /// right away.
    pub(super) fn local_run_reflect(&mut self, changes: &[Change], cx: &mut Context<Self>) {
        let target = match &self.play.live.local.peer {
            Some(peer) => peer.host().map(|host| (host, peer.view)),
            None => Some((cx.entity(), self.local_run_view_peer())),
        };
        if let Some((host, peer)) = target {
            let from = self.dom.clone();
            let changes = changes.to_vec();
            let post = move |host: &mut Shell| {
                if let Some(run) = host.play.live.local.running.as_ref() {
                    run.worker.post(move |side| {
                        if let Some(sim) = side.session.sim(peer) {
                            mirror(&from, &mut sim.dom_rc().borrow_mut(), &changes);
                        }
                    });
                }
            };
            if host == cx.entity() {
                post(self);
            } else {
                host.update(cx, |host, _| post(host));
            }
        }
        let snapshots = self.dom.snapshot(changes);
        let sent = changes.to_vec();
        self.viewport
            .update(cx, |viewport, _| viewport.apply_changes(snapshots, sent));
        self.properties.dom_changed(changes);
        cx.notify();
    }

    /// The peer this window's run shows.
    fn local_run_view_peer(&self) -> rbx_sim::Peer {
        self.play
            .live
            .local
            .running
            .as_ref()
            .map_or(rbx_sim::Peer::Server, |run| run.view)
    }
}

/// The peers MCP's tree tools read while its server runs, besides the one
/// this window shows: the Server and the Client (the shown player, else
/// the first).
fn mcp_peers(run: &Running) -> Vec<rbx_sim::Peer> {
    let mut peers = vec![rbx_sim::Peer::Server];
    if run.playing && !run.status.clients.is_empty() {
        peers.push(match run.view {
            rbx_sim::Peer::Client(i) if !run.windowed => rbx_sim::Peer::Client(i),
            _ => rbx_sim::Peer::Client(0),
        });
    }
    peers.retain(|p| run.windowed || *p != run.view);
    peers
}

/// The game camera's eye and a point straight ahead of it (its -Z).
/// What a player's view follows of their camera's projection: its
/// orthographic span with the Orthographic Camera beta on. Without it the
/// view stays perspective, as Studio's Play view does.
fn play_projection(dom: &rbx_dom::WeakDom) -> Option<(f32, rbx_viewer::OrthoAxis)> {
    crate::beta::enabled(crate::camera::ORTHOGRAPHIC_BETA_ID)
        .then(|| crate::camera::current_ortho(dom))
        .flatten()
}

fn eye_and_target(camera: &rbx_dom::CFrameData) -> ([f32; 3], [f32; 3]) {
    let p = camera.position;
    let r = camera.rotation;
    let eye = [p.x, p.y, p.z];
    (eye, [p.x - r[2], p.y - r[5], p.z - r[8]])
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use rbx_dom::{CFrameData, Ref, Variant, Vector3Data, WeakDom};

    // Not `super::*`: gpui_kit's glob brings its own `test` attribute.
    use super::{
        changes_between, dedupe, mirror, queue_players, restore_edited, stash_edited,
        test_players_note,
    };

    #[test]
    fn server_and_clients_names_the_test_players() {
        assert_eq!(
            test_players_note(2, "Cheeteau", "Playing as Cheeteau"),
            "Playing as Player1 to Player2, wearing Cheeteau\u{2019}s avatar"
        );
        assert_eq!(
            test_players_note(
                1,
                "Noob",
                "Offline with no cached avatar: playing as the noob"
            ),
            "Playing as Player1. Offline with no cached avatar: playing as the noob"
        );
    }

    /// Every item name in `menus`, submenus included.
    fn menu_names(items: &[gpui_kit::OwnedMenuItem], out: &mut Vec<String>) {
        for item in items {
            match item {
                gpui_kit::OwnedMenuItem::Action { name, .. } => out.push(name.clone()),
                gpui_kit::OwnedMenuItem::Submenu(menu) => menu_names(&menu.items, out),
                _ => {}
            }
        }
    }

    /// Local Run graduated out of Beta Features: with no beta set, every
    /// entry point is present. Its ribbon tiles, the Run (local) menu item,
    /// the MicroProfiler / Remote Inspector / Leak Finder / Load test docks
    /// and the MicroProfiler key are all there without a switch.
    #[test]
    fn local_run_entries_are_present_with_no_beta() {
        use crate::shell::ribbon::{test_tile_order, TestTile};
        assert!(!crate::beta::enabled("local-run"));

        let modes = crate::shell::play_bar::TestMode::ALL;
        assert_eq!(modes.len(), 4, "Play, Play Here, Run, Server & Clients");
        let tiles = test_tile_order();
        for tile in [
            TestTile::Replay,
            TestTile::Players,
            TestTile::Data,
            TestTile::Offline,
        ] {
            assert!(tiles.contains(&tile), "{tile:?} missing");
        }

        let mut names = Vec::new();
        for menu in crate::menu_bar::menus(&[], &[]) {
            menu_names(&menu.items, &mut names);
        }
        // Studio's Test session entries, all Local Run by default.
        let test = ["Play", "Play Here", "Run", "Server & Clients", "Stop"];
        let at = names
            .iter()
            .position(|n| n == "Play Here")
            .expect("{names:?}");
        assert_eq!(names[at - 1..at + 4], test, "{names:?}");
        assert_eq!(
            crate::shell::PlayClient::default(),
            crate::shell::PlayClient::LocalRun
        );
        assert!(crate::shortcuts::Command::MicroProfiler.available());

        // The Tests dock lists the integration specs, always.
        let mut dom = rbx_sim::conformance::bare_place();
        let storage = *dom
            .root_refs()
            .iter()
            .find(|r| dom.get(**r).is_some_and(|i| i.class() == "ServerStorage"))
            .expect("bare_place has ServerStorage");
        for name in ["Unit.spec", "Game.integration.spec"] {
            dom.new_instance("ModuleScript", name, Some(storage));
        }
        let listed = crate::shell::tests_dock::discover_specs(&dom)
            .expect("discovers")
            .into_iter()
            .map(|f| f.name)
            .collect::<Vec<_>>();
        assert_eq!(
            listed,
            [
                "ServerStorage.Unit.spec",
                "ServerStorage.Game.integration.spec"
            ]
        );
    }

    /// The run's server has a `Terrain` the edited place lacks, filled by a
    /// script before the first tick: the start hands the viewport both.
    #[test]
    fn the_runs_terrain_and_an_early_fill_reach_the_viewport_at_start() {
        let mut place = rbx_sim::conformance::bare_place();
        let scripts = *place
            .root_refs()
            .iter()
            .find(|r| {
                place
                    .get(**r)
                    .is_some_and(|i| i.class() == "ServerScriptService")
            })
            .expect("bare_place has ServerScriptService");
        let script = place.new_instance("Script", "Fill", Some(scripts));
        let fill = "workspace.Terrain:FillBlock(CFrame.new(0, -8, 0), Vector3.new(16, 8, 16), \
                    Enum.Material.Water)";
        let _ = place.set_property(script, "Source", Variant::String(fill.into()));
        for saved in super::all_refs(&place) {
            if place.get(saved).is_some_and(|i| i.class() == "Terrain") {
                place.remove(saved);
            }
        }
        place.take_changes();
        let mut session = rbx_sim::Session::new(place.clone()).expect("the place runs");
        session.start();
        let shown = session
            .sim(rbx_sim::Peer::Server)
            .expect("server")
            .dom()
            .clone();
        let terrain = super::all_refs(&shown)
            .into_iter()
            .find(|r| shown.get(*r).is_some_and(|i| i.class() == "Terrain"))
            .expect("the run has a Terrain");
        assert!(place.get(terrain).is_none());
        let grid = match shown.get(terrain).unwrap().properties().get("SmoothGrid") {
            Some(Variant::Unknown { raw, .. }) => raw.clone(),
            Some(Variant::String(text)) => text.clone().into_bytes(),
            _ => Vec::new(),
        };
        let grid = rbx_terrain::smooth_grid::decode(&grid).unwrap_or_default();
        assert!(
            grid.get([0, -2, 0]).water_fraction() > 0.0,
            "filled before the first tick"
        );
        assert!(changes_between(&place, &shown).contains(&rbx_dom::Change::Added(terrain)));
    }

    /// Builds a bare model with a `Humanoid` for any description.
    struct Builder;

    impl rbx_sim::Avatars for Builder {
        fn description(&self, _: i64) -> Result<WeakDom, String> {
            Err("no users here".into())
        }

        fn character(&self, _: &WeakDom, _: bool) -> Result<WeakDom, String> {
            let mut dom = WeakDom::new();
            let model = dom.new_instance("Model", "Built", None);
            dom.new_instance("Humanoid", "Humanoid", Some(model));
            Ok(dom)
        }
    }

    /// A server Script building a character on its first line, as the run
    /// starts, gets one: the avatars are in before its scripts run.
    #[test]
    fn a_server_script_builds_a_character_on_the_first_frame() {
        let mut place = rbx_sim::conformance::bare_place();
        let scripts = *place
            .root_refs()
            .iter()
            .find(|r| {
                place
                    .get(**r)
                    .is_some_and(|i| i.class() == "ServerScriptService")
            })
            .expect("bare_place has ServerScriptService");
        let script = place.new_instance("Script", "Build", Some(scripts));
        let source = "print(\"built\", pcall(function() return game:GetService(\"Players\")\
                      :CreateHumanoidModelFromDescription(Instance.new(\"HumanoidDescription\"), \
                      Enum.HumanoidRigType.R15).Name end))";
        let _ = place.set_property(script, "Source", Variant::String(source.into()));
        place.take_changes();
        let mut session = rbx_sim::Session::new(place).expect("the place runs");
        super::start_with_avatars(&mut session, Builder);
        // Built on a thread of its own, however long this machine takes.
        let mut lines: Vec<String> = Vec::new();
        for _ in 0..1000 {
            if !lines.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
            lines.extend(
                session
                    .take_output()
                    .into_iter()
                    .flat_map(|(_, output)| output.lines().to_vec()),
            );
            session.step();
        }
        assert!(lines.iter().any(|l| l == "built true Built"), "{lines:#?}");
    }

    #[test]
    fn play_local_starts_without_waiting_for_its_players() {
        let mut session =
            rbx_sim::Session::new(rbx_sim::conformance::bare_place()).expect("the place runs");
        session.set_join_after(rbx_sim::JOIN_AFTER);
        session.start();
        queue_players(&mut session, "Player1", 1, None, 2);
        // Not one server frame ran: the editor shows the run at once.
        assert_eq!(session.server.frame(), 0);
        assert!(session.clients.is_empty() && session.joining());
        // The frame loop's ticks join them once the server ran JOIN_AFTER.
        while session.joining() {
            session.step();
        }
        assert!(session.server.time() >= rbx_sim::JOIN_AFTER);
        let names: Vec<_> = session.clients.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Player1", "Player2"]);
    }

    fn cframe(y: f32) -> Variant {
        Variant::CFrame(CFrameData {
            position: Vector3Data { x: 0.0, y, z: 0.0 },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        })
    }

    fn place_with_part() -> (WeakDom, Ref, Ref) {
        let mut dom = WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        let part = dom.new_instance("Part", "Part", Some(workspace));
        let _ = dom.set_property(part, "CFrame", cframe(50.0));
        let _ = dom.set_property(
            part,
            "Size",
            Variant::Vector3(Vector3Data {
                x: 2.0,
                y: 2.0,
                z: 2.0,
            }),
        );
        let _ = dom.set_property(part, "Anchored", Variant::Bool(false));
        dom.take_changes();
        (dom, workspace, part)
    }

    /// The tree as text, in tree order with sorted properties.
    fn fingerprint(dom: &WeakDom) -> String {
        let mut out = String::new();
        let mut stack: Vec<Ref> = dom.root_refs().iter().rev().copied().collect();
        while let Some(at) = stack.pop() {
            let Some(instance) = dom.get(at) else {
                continue;
            };
            stack.extend(instance.children().iter().rev().copied());
            let properties: BTreeMap<String, String> = instance
                .properties()
                .iter()
                .map(|(key, value)| (key.to_string(), format!("{value:?}")))
                .collect();
            out.push_str(&format!(
                "{} {} {} {:?}\n",
                at.value(),
                instance.class(),
                instance.name(),
                properties
            ));
        }
        out
    }

    #[test]
    fn local_run_mirrors_a_property_change() {
        let (mut sim, _, part) = place_with_part();
        let mut shown = sim.clone();
        let _ = sim.set_property(part, "CFrame", cframe(7.0));
        let changes = sim.take_changes();
        mirror(&sim, &mut shown, &changes);
        assert_eq!(
            shown.get(part).and_then(|i| i.properties().get("CFrame")),
            Some(&cframe(7.0))
        );
    }

    #[test]
    fn local_run_mirrors_an_added_part() {
        let (mut sim, workspace, _) = place_with_part();
        let mut shown = sim.clone();
        let added = sim.new_instance("Part", "Spawned", Some(workspace));
        let _ = sim.set_property(added, "CFrame", cframe(3.0));
        let changes = sim.take_changes();
        mirror(&sim, &mut shown, &changes);
        let copy = shown.get(added).expect("the part is shown");
        assert_eq!(copy.name(), "Spawned");
        assert_eq!(shown.parent(added), Some(workspace));
        assert_eq!(copy.properties().get("CFrame"), Some(&cframe(3.0)));
    }

    #[test]
    fn local_run_mirrors_a_removed_part() {
        let (mut sim, workspace, part) = place_with_part();
        let mut shown = sim.clone();
        sim.remove(part);
        let changes = sim.take_changes();
        mirror(&sim, &mut shown, &changes);
        assert!(shown.get(part).is_none());
        assert!(shown
            .get(workspace)
            .is_some_and(|w| !w.children().contains(&part)));
    }

    #[test]
    fn local_run_restores_the_place_exactly() {
        let (place, _, part) = place_with_part();
        let before = fingerprint(&place);
        let mut dom = place;
        let mut sim = rbx_sim::Simulation::new(dom.clone()).expect("the simulation starts");
        sim.watch_view_changes();
        sim.start();
        let mut shown = sim.dom().clone();
        shown.take_changes();
        let edited = stash_edited(&mut dom, shown);
        for _ in 0..10 {
            sim.step();
            let changes = dedupe(sim.take_view_changes());
            mirror(&sim.dom(), &mut dom, &changes);
        }
        assert_ne!(
            dom.get(part).and_then(|i| i.properties().get("CFrame")),
            Some(&cframe(50.0)),
            "the part fell while running"
        );
        // The changes back, mirrored into the run's copy, give the place.
        let mut shown = dom.clone();
        let back = changes_between(&shown, &edited);
        assert!(!back.is_empty());
        mirror(&edited, &mut shown, &back);
        assert_eq!(fingerprint(&shown), before);
        restore_edited(&mut dom, edited);
        assert_eq!(fingerprint(&dom), before);
        assert!(dom.changes().is_empty());
    }
}
