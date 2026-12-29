//! A local game: one server and a client per local player, each its own
//! VM and DataModel in this process, with our own replication between
//! them (not Roblox's protocol; the observable rules are from the
//! ReplicationOrder, RemoteOrder, RemoteArgs and Ownership goldens):
//!
//! - the server's changes reach a client at the end of the server's frame,
//!   in the order they were made, interleaved with its remote events;
//!   several writes to one property in a frame arrive once, where the
//!   first was, with the value at the end of the frame;
//! - a new instance arrives with its properties, then its children one at
//!   a time, each firing its events before the next comes;
//! - `ServerStorage` and `ServerScriptService` never replicate, nor does
//!   another player's `PlayerGui`; an instance moved there leaves the
//!   client as a parent change to nil and comes back as the same object;
//! - nothing a client changes replicates, except the physics of what it
//!   owns, its humanoids' states and its animation tracks; remotes go
//!   both ways, unreliable ones after the frame's reliable traffic;
//! - a client starts with `ReplicatedFirst` alone, its LocalScripts
//!   running before the rest of the place arrives and `game.Loaded` fires;
//! - with `Workspace.StreamingEnabled`, the parts and atomic models in
//!   Workspace stream in and out around the player's focus
//!   (`crate::streaming`), the server deciding and the link delivering;
//! - all of it crosses a simulated link ([`crate::link`]), instant by
//!   default: what a frame sends is snapshotted as it leaves, so a client
//!   behind a slow link sees the server's world as it was.

pub mod snapshot;

/// Where an instance keeps its attributes.
const ATTRIBUTES_SERIALIZE: &str = "AttributesSerialize";

use rbx_dom::{Change, Ref, Variant, WeakDom};
use rbx_lua::server::{Arg, Outgoing, Packet, To, Wire};
use rustc_hash::{FxHashMap as HashMap, FxHashSet, FxHashSet as HashSet};

use crate::animation::TrackOp;
use crate::humanoid::State;
use crate::link::{Meter, Network, Pipe};
use crate::remote_log::{packet_size, Ends, Fate, RemoteLog};
use crate::replay::{Action, Recording, Trace};
use crate::sim::{Placed, Simulation};
use crate::streaming::{self, Integrity, Kind, Settings};
use crate::{AuthorityStats, Input, Output, FRAME_HZ};

/// Frames between two looks at what a streaming client should have: what
/// comes into range lands ~0.1 s later (the streaming goldens).
const STREAM_EVERY: u64 = 6;
/// Frames from the join's first look (the area around the focus, right
/// after `game.Loaded`) to the rest of the target radius (~0.2 s).
const STREAM_FIRST: u64 = 12;
/// Frames an old focus position or a requested area stays streamed in.
const STREAM_KEEP: u64 = 303;

/// Services whose contents a client never gets.
const SERVER_ONLY: &[&str] = &["ServerStorage", "ServerScriptService"];

/// How long a fresh server runs before the first player arrives: a real
/// client joins once the server is up, so the server's first frames (a
/// `task.wait` or two, the attributes it sets) have run by then. Live joins
/// on the sandbox fired `PlayerAdded` 1.63 s and 3.28 s into the server's
/// run (JoinTimeline).
pub const JOIN_AFTER: f64 = 1.6;

/// The origin a client gives the server's own track operations.
const SERVER: Ref = Ref::new(u32::MAX);

/// Who printed a line of output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Peer {
    Server,
    /// Local player number n (0-based).
    Client(usize),
}

pub struct Client {
    pub sim: Simulation,
    pub player: Ref,
    pub name: String,
    /// Everything but `ReplicatedFirst` arrives on the client's first frame.
    loaded: bool,
    /// `CharacterAdded` waiting for its character to arrive: (player, model).
    characters: Vec<(Ref, Ref)>,
    /// Its own character, held out of the join's snapshot for a frame: on
    /// Roblox it lands after ReplicatedFirst has started, so a loader there
    /// waiting on `CharacterAdded` sees it fire.
    deferred: Option<Ref>,
    /// The place's snapshot has left the server (it may still be on the
    /// way).
    sent_place: bool,
    /// Server to client and client to server.
    down: Pipe<Down>,
    up: Pipe<Up>,
    /// Poses a lost physics update carried, for the next one to take.
    carry_down: Vec<Placed>,
    carry_up: Vec<Placed>,
    /// The seat its character drove when it last said so.
    drove: Option<(Ref, [f32; 2])>,
    /// The frame of the newest pose applied per part, at each end: an
    /// older one arriving late is dropped.
    newest_down: HashMap<Ref, u64>,
    newest_up: HashMap<Ref, u64>,
    /// `UnreliableRemoteEvent` packets the server took from this client in
    /// one second of frames: (second, count).
    burst: (u64, u32),
    /// Bytes each way, for `Stats`: data and physics.
    meters: [Meter; 4],
    /// Parts it moved last frame, to say when they stop.
    moving: HashSet<Ref>,
    /// Parts the server simulates that it moved itself: the server's pose
    /// puts them back next frame, asleep or not (Ownership
    /// `client_view_server_owned`).
    overruled: Vec<Ref>,
    /// With `StreamingEnabled`: what of Workspace it has.
    stream: Option<Stream>,
    /// Server Authority: the inputs it sent, at the server, by frame.
    inputs: crate::authority::InputBuffer,
    /// The instances it said it predicts, at the server.
    predicts: Vec<Ref>,
    /// The `AttributesSerialize` the server last sent per instance: what a
    /// newer one changed is all that reaches the client's own (see
    /// [`rbx_dom::attributes::merge_replicated`]).
    server_attributes: HashMap<Ref, Variant>,
}

/// A client's side of instance streaming. The server decides (`have` is
/// what it sent); the link delivers ([`Down::Stream`]).
struct Stream {
    settings: Settings,
    /// The units (`streaming::unit_of`) it has.
    have: HashSet<Ref>,
    /// `RequestStreamAroundAsync` calls for the next look.
    requests: Vec<rbx_lua::server::StreamRequest>,
    /// The frame of the next full look at what to stream.
    due: u64,
    /// Past the join's first look.
    started: bool,
    /// Where the focus was lately and the areas asked for, each kept like
    /// the minimum radius until its frame (Opportunistic streams those
    /// out 5 s after the focus left, the rest beyond the target radius at
    /// once).
    recent: Vec<([f32; 3], u64)>,
    paused: bool,
    /// `Workspace.PersistentLoaded` fired on the client.
    persistent_loaded: bool,
    units: streaming::Units,
}

/// The most frames a Server Authority client runs in one step to get back
/// ahead of the server.
const CATCH_UP_FRAMES: u64 = 3;

/// `meters` indexes.
const DOWN_DATA: usize = 0;
const DOWN_PHYSICS: usize = 1;
const UP_DATA: usize = 2;
const UP_PHYSICS: usize = 3;

/// `UnreliableRemoteEvent` packets a server takes from one client a second
/// (creator-docs: "approximately 500 requests per second, per client");
/// the rest are dropped.
const UNRELIABLE_PER_SECOND: u32 = 500;

/// What crosses the link from the server to one client, each frame in
/// this order.
enum Down {
    /// The place, for a client that just joined.
    Place(Vec<Snap>),
    /// The frame's changes and reliable packets.
    Ops(Vec<Snap>),
    Unreliable(Packet),
    /// Poses from the server's frame `.0`.
    Physics(u64, Vec<Placed>),
    /// Server Authority: what the server had at frame `.0` for what the
    /// client predicts.
    Authority(u64, crate::authority::Snapshot),
    /// One look at what to stream: the integrity pause, the units coming
    /// in (`true` for a persistent model) and those going out.
    Stream {
        paused: bool,
        wanted: Vec<(Snap, bool)>,
        out: Vec<Ref>,
    },
    Rest {
        states: Vec<(Ref, State)>,
        tracks: Vec<TrackOp>,
        forwarded: Vec<(Ref, String, Vec<Arg>)>,
    },
}

/// What crosses the link from a client to the server, each frame in this
/// order.
enum Up {
    Packets(Vec<Packet>),
    /// With the Remote inspector's number for it, while it captures.
    Unreliable(Packet, Option<u64>),
    Physics(u64, Vec<Placed>),
    /// Server Authority: its inputs for frame `.0`, and the instances it
    /// predicts.
    Inputs(u64, crate::authority::Inputs, Vec<Ref>),
    Rest {
        states: Vec<(Ref, State)>,
        tracks: Vec<TrackOp>,
        tools: Vec<crate::tools::ClientOp>,
        /// The VehicleSeat its character drives, with its throttle and
        /// steering, when they changed.
        drive: Option<(Ref, [f32; 2])>,
    },
}

/// One replicated change as it left the server for one client: what the
/// server had then, whatever the server does next.
enum Snap {
    /// `value` `None`: the property was cleared. `character`: a `Player`'s
    /// `Character` changed, to this.
    Property {
        r: Ref,
        name: String,
        value: Option<Variant>,
        character: Option<Option<Ref>>,
    },
    /// Made and destroyed within the frame: it still arrives (by class and
    /// name), for the removal that follows to take away.
    Fleeting {
        r: Ref,
        class: String,
        name: String,
        parent: Ref,
    },
    /// Out of the client's scope now: taken out (to nil).
    Leave(Ref),
    /// In scope under `parent`: moved there if the client has it, else
    /// copied in from `nodes` (when the client lacked it as it left).
    Place {
        r: Ref,
        parent: Option<Ref>,
        nodes: Option<Vec<Node>>,
    },
    Removed(Ref),
    Packet(Packet),
    /// A unit streaming in, with its subtree as the server has it: one
    /// that streamed out earlier takes these values back.
    StreamIn {
        r: Ref,
        parent: Option<Ref>,
        nodes: Vec<Node>,
    },
}

/// An instance being copied in: (referent, class, name, parent,
/// properties).
type Node = (Ref, String, String, Option<Ref>, rbx_dom::Properties);

/// What the server sends its clients after a frame.
enum Op {
    Property(Ref, String),
    /// Added or moved, with the parent it was given.
    Tree(Ref, Option<Ref>),
    Removed(Ref),
    Packet(Outgoing),
}

pub struct Session {
    pub server: Simulation,
    pub clients: Vec<Client>,
    /// Players kicked, with the message their client shows: (name,
    /// message), oldest first.
    pub kicked: Vec<(String, String)>,
    /// What a client printed before it left, not yet taken.
    left: Vec<(Peer, Output)>,
    /// Server parts moved this frame on a client's behalf, for the others.
    relayed: Vec<Placed>,
    /// Parts the server moved last frame, to say when they stop.
    moving: HashSet<Ref>,
    fetcher: Option<std::sync::Arc<dyn rbx_assets::AssetFetcher>>,
    /// Clips scripts registered, for the server and every client.
    clips: Option<std::sync::Arc<crate::animation::Registered>>,
    /// Our own interface over the game, for the clients to come.
    own: Option<crate::own::Own>,
    avatars: Option<std::sync::Arc<dyn crate::players::Avatars>>,
    services: Option<rbx_lua::server::Services>,
    /// Teleport GUIs players bring into this run, by user id, placed in
    /// their client's DataModel as they join.
    arriving: std::collections::HashMap<i64, WeakDom>,
    script_timeout: Option<std::time::Duration>,
    /// See [`Session::warm_storages`].
    warming: Option<crate::physics::Warming>,
    network: Network,
    /// Recording or replaying.
    pub(crate) trace: Option<Trace>,
    pacing: crate::Pacing,
    /// The last frames' costs (see [`Session::frames`]).
    profile: crate::profile::FrameLog,
    frames: u64,
    /// Server seconds a join waits for, see [`Session::set_join_after`].
    join_after: f64,
    /// See [`Session::set_stepped_clock`].
    stepped_clock: Option<u32>,
    /// The Remote inspector's capture, see [`Session::capture_remotes`].
    remote_log: Option<RemoteLog>,
    /// The player's settings a client last had set, for the clients that
    /// join after.
    user: Option<rbx_lua::server::UserSettings>,
    /// Joins [`Session::join_later`] queued, made once `join_after` passed.
    pending: Vec<(String, i64, Option<WeakDom>)>,
    /// Why a queued join failed, not yet taken.
    join_failures: Vec<String>,
    /// Remote traffic at the link, since the session started.
    traffic: Traffic,
    /// The last few argument lists each remote arrived at the server with,
    /// while kept (see [`Session::keep_remote_args`]).
    remote_args: Option<HashMap<Ref, Vec<Vec<Wire>>>>,
    /// The last frame's time: the server's part and the clients'.
    step_times: StepTimes,
    /// How long the last [`Session::step`] took, every peer's step and
    /// what goes between them.
    last_step: std::time::Duration,
}

/// Remote packets (events, invocations and their replies) through the
/// link, counted as they reach the other end's queue: in is client to
/// server, out is server to clients, a packet to every player once per
/// player.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Traffic {
    pub packets_in: u64,
    pub bytes_in: u64,
    pub packets_out: u64,
    pub bytes_out: u64,
}

/// One frame's time split between the server (its step, receiving and
/// replicating) and the clients' own steps, which on Roblox run on the
/// players' machines: CPU time of the session's thread where the platform
/// has it, so a busy machine doesn't inflate it (physics work rapier hands
/// its worker threads isn't counted), else wall time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepTimes {
    pub server: std::time::Duration,
    pub clients: std::time::Duration,
}

/// Argument lists kept per remote.
const KEPT_ARGS: usize = 8;

fn remote_packet(packet: &Packet) -> bool {
    matches!(
        packet,
        Packet::Event { .. } | Packet::Invoke { .. } | Packet::Reply { .. }
    )
}

/// `args` with every datatype a recording can't keep as `nil` (see
/// `Action::Fire`).
fn keepable(args: &[Wire]) -> Vec<Wire> {
    args.iter()
        .map(|arg| match arg {
            Wire::Data(v, _)
                if !matches!(
                    v,
                    Variant::Vector2(_)
                        | Variant::Vector3(_)
                        | Variant::Color3(_)
                        | Variant::CFrame(_)
                ) =>
            {
                Wire::Nil
            }
            Wire::Table(entries) => Wire::Table(
                entries
                    .iter()
                    .map(|(k, v)| {
                        let pair = keepable(&[k.clone(), v.clone()]);
                        (pair[0].clone(), pair[1].clone())
                    })
                    .collect(),
            ),
            other => other.clone(),
        })
        .collect()
}

/// A teleport a peer's script asked for, with the teleport GUI copied out
/// of that peer's DataModel (a lone root).
pub struct Teleport {
    pub request: rbx_lua::server::TeleportRequest,
    pub gui: Option<WeakDom>,
}

/// Copies `root`'s subtree from `from` under `parent` in `into`, with fresh
/// referents (properties pointing at instances are left out); the copy's
/// root.
fn copy_subtree(from: &WeakDom, root: Ref, into: &mut WeakDom, parent: Option<Ref>) -> Option<Ref> {
    let instance = from.get(root)?;
    let made = into.new_instance(instance.class(), instance.name(), parent);
    for (name, value) in instance.properties() {
        if !matches!(value, rbx_dom::Variant::Ref(_)) {
            let _ = into.set_property(made, name, value.clone());
        }
    }
    for child in instance.children().to_vec() {
        copy_subtree(from, child, into, Some(made));
    }
    Some(made)
}

/// Roblox makes `StarterPlayer` with its two script folders in every
/// DataModel, so a place saved without one still plays with its defaults
/// (third person, Classic camera).
fn add_starter_player(dom: &mut WeakDom) {
    let has = dom
        .root_refs()
        .iter()
        .any(|r| dom.get(*r).is_some_and(|i| i.class() == "StarterPlayer"));
    if !has {
        let starter = dom.new_instance("StarterPlayer", "StarterPlayer", None);
        for class in ["StarterPlayerScripts", "StarterCharacterScripts"] {
            dom.new_instance(class, class, Some(starter));
        }
    }
}

impl Session {
    /// A session over `dom`, the place as the server loads it.
    pub fn new(mut dom: WeakDom) -> Result<Session, String> {
        add_starter_player(&mut dom);
        // A live game always has one, even when the file saved none.
        if find_root(&dom, "Players").is_none() {
            dom.new_instance("Players", "Players", None);
        }
        // So is `Workspace.Terrain`, which scripts fill and read.
        if let Some(workspace) = find_root(&dom, "Workspace") {
            if crate::terrain::find(&dom).is_none() {
                dom.new_instance("Terrain", "Terrain", Some(workspace));
            }
        }
        // Every place Studio saves now has this on its Terrain, which no
        // XML holds: a recording's place comes back without it (see
        // `replay::held`), so the run starts without it too. Nothing here
        // reads it.
        if let Some(terrain) = crate::terrain::find(&dom) {
            if let Some(terrain) = dom.get_mut(terrain) {
                terrain.properties_mut().remove("VoxelGridAssetContentMap");
            }
        }
        let mut server = Simulation::new(dom)?;
        server.make_server();
        let clips = std::sync::Arc::default();
        server.set_registered_clips(Some(std::sync::Arc::clone(&clips)));
        // Clients copy the server's `Stats`, so their own items under it
        // never meet a second one replicated later.
        stats_service(&mut server.dom_mut());
        Ok(Session {
            server,
            clients: Vec::new(),
            kicked: Vec::new(),
            left: Vec::new(),
            relayed: Vec::new(),
            moving: HashSet::default(),
            fetcher: None,
            clips: Some(clips),
            own: None,
            avatars: None,
            services: None,
            arriving: std::collections::HashMap::default(),
            script_timeout: None,
            warming: None,
            network: Network::default(),
            trace: None,
            pacing: Default::default(),
            profile: Default::default(),
            frames: 0,
            remote_log: None,
            join_after: 0.0,
            stepped_clock: None,
            user: None,
            pending: Vec::new(),
            join_failures: Vec::new(),
            traffic: Traffic::default(),
            remote_args: None,
            step_times: StepTimes::default(),
            last_step: std::time::Duration::ZERO,
        })
    }

    /// The link every client has to the server, now and for those who join
    /// later; `Player:GetNetworkPing()` and `Stats` report it at once.
    pub fn set_network(&mut self, network: Network) {
        self.act(Peer::Server, Action::Network(network));
    }

    fn network_now(&mut self, network: Network) {
        self.network = network;
        self.server.set_network_ping(network.ping());
        for client in &mut self.clients {
            client.sim.set_network_ping(network.ping());
        }
    }

    pub fn network(&self) -> Network {
        self.network
    }

    /// Players join once the server has run `seconds` ([`JOIN_AFTER`] is
    /// what a live join takes); 0, the default, joins them at once.
    pub fn set_join_after(&mut self, seconds: f64) {
        self.join_after = seconds;
    }

    /// Starts the server's scripts. Players join after.
    pub fn start(&mut self) {
        self.act(Peer::Server, Action::Start);
    }

    /// Records the run from here (call right after [`Session::new`]):
    /// the place as it is, `seed` for every VM's `math.random`, and from
    /// then on what [`replay`] keeps. [`Session::recording`] has it.
    pub fn record(&mut self, seed: u64) {
        // As the session was given it: what `new` added (the Stats
        // service) is added again by the replay's own session.
        let mut place = self.server.dom().clone();
        for change in self.server.dom().changes() {
            if let Change::Added(r) = change {
                if place.get(*r).is_some() {
                    place.remove(*r);
                }
            }
        }
        self.record_place(seed, crate::replay::held(&place));
    }

    /// Works out, while the run goes on, the collision of what the place
    /// keeps outside Workspace for scripts to clone in, until the session
    /// goes. Changes when the work is done, never what it comes to.
    pub fn warm_storages(&mut self) {
        self.warming = Some(crate::physics::warm_storages(&self.server.dom()));
    }

    /// [`Session::record`] with the place as [`crate::replay::held`] gave
    /// it for the one this session was made from: a big place takes a
    /// while to write, which can happen on another thread.
    pub fn record_place(&mut self, seed: u64, place: crate::replay::Held) {
        let trace = Trace::record(seed, place);
        // Assets come through the trace even with no fetcher (cache hits
        // included), so a replay never depends on this machine's cache.
        let fetcher = trace.fetcher(self.fetcher.take());
        self.trace = Some(trace);
        self.tape_server();
        self.install_fetcher(fetcher);
    }

    /// A replay's trace: every VM reads its recorded tape, assets and
    /// avatars come from the recording.
    pub(crate) fn replay_trace(&mut self, trace: Trace) {
        self.trace = Some(trace);
        self.tape_server();
        let trace = self.trace.as_ref().expect("just set");
        let (fetcher, avatars) = (trace.fetcher(None), trace.avatars(None));
        self.set_fetcher(fetcher);
        self.set_avatars(avatars);
    }

    /// From before [`Session::start`]: the clocks scripts read (`os.clock`,
    /// `tick`, `os.time`) move with the frames and not the wall, and random
    /// draws come from `seed`, on the server and every client to come. For a
    /// run stepped faster or slower than real time that has to look the same
    /// each time.
    pub fn set_stepped_clock(&mut self, seed: u32) {
        self.stepped_clock = Some(seed);
        self.server.set_stepped_clock(seed);
    }

    fn tape_server(&mut self) {
        if let Some(trace) = &mut self.trace {
            let (tape, gate) = trace.next_tape();
            self.server.set_tape(tape, gate);
        }
    }

    /// The run so far, while recording.
    pub fn recording(&self) -> Option<Recording> {
        self.trace
            .as_ref()
            .filter(|t| t.recording())
            .map(Trace::finish)
    }

    /// The run's recording once it's over, moved out rather than copied:
    /// what the session records after this is not kept.
    pub fn take_recording(&mut self) -> Option<Recording> {
        let trace = self.trace.as_mut().filter(|t| t.recording())?;
        let recording = trace.take();
        self.trace = None;
        Some(recording)
    }

    /// Puts our own interface over the game (see [`crate::own`]) and gives
    /// its scripts `rbxnative`. Call before [`Session::start`].
    pub fn set_own(&mut self, own: crate::own::Own) {
        self.server.start_own(&own);
        self.own = Some(own);
    }

    /// Does `action` to `peer` (a client's own actions name it), kept
    /// when recording.
    pub fn act(&mut self, peer: Peer, action: Action) {
        let frame = self.server.frame();
        if let Some(trace) = &mut self.trace {
            trace.log(frame, peer, action.clone());
        }
        let client = match peer {
            Peer::Client(i) => Some(i),
            Peer::Server => None,
        };
        match action {
            Action::Start => self.server.start(),
            Action::Join {
                name,
                user_id,
                template,
            } => {
                let template = template.and_then(|b| rbx_binary::deserialize(&b).ok());
                if let Err(err) = self.join_now(&name, user_id, template) {
                    let mut output = Output::default();
                    output.push_text(
                        rbx_lua::LineKind::Error,
                        format!("{name} couldn\u{2019}t join: {err}"),
                    );
                    self.left.push((Peer::Server, output));
                }
            }
            Action::Leave => {
                if let Some(i) = client {
                    self.leave_now(i);
                }
            }
            Action::Network(network) => self.network_now(network),
            Action::SpawnHere { position, look } => self.server.spawn_here(position, look),
            Action::Purchase { nth, bought } => {
                let prompt = self
                    .trace
                    .as_ref()
                    .and_then(|t| t.prompts.get(nth).cloned());
                if let Some(prompt) = prompt {
                    self.purchase_now(&prompt, bought);
                }
            }
            Action::Fire { remote, args } => {
                let Some(sim) = client.and_then(|i| self.clients.get(i)).map(|c| &c.sim) else {
                    return;
                };
                let class = sim.dom().get(remote).map(|i| i.class().to_owned());
                let unreliable = match class.as_deref() {
                    Some("RemoteEvent") => false,
                    Some("UnreliableRemoteEvent") => true,
                    _ => return,
                };
                sim.send_to_server(Packet::Event {
                    remote,
                    args,
                    unreliable,
                });
            }
            action => {
                if let Action::UserSettings(settings) = &action {
                    self.user = Some(settings.clone());
                }
                let Some(sim) = self.sim_mut(peer) else {
                    return;
                };
                match action {
                    Action::Input(input) => sim.input(input),
                    Action::Viewport(size) => sim.set_viewport(size),
                    Action::SafeInsets(insets) => sim.set_safe_insets(insets),
                    // Ours tells the game itself.
                    Action::MenuOpen(open) if !sim.has_own() => sim.set_menu_open(open),
                    Action::Chat(text) => sim.chat_say(&text),
                    Action::Reset => sim.reset_character(),
                    Action::Command(source) => sim.run_command(&source),
                    Action::UserSettings(settings) => sim.set_user_settings(settings),
                    Action::EmotesMenu(open) => sim.set_emotes_open(open),
                    Action::PlayEmote(slot) => sim.play_emote(slot),
                    _ => {}
                }
            }
        }
    }

    /// A local player joins as `name`, wearing `template` or the default
    /// character, once the server has run `join_after` seconds (see
    /// [`Session::set_join_after`]): the server adds
    /// their `Player`, and their client starts
    /// with `ReplicatedFirst` alone, its LocalScripts run; the rest comes
    /// on the session's next frame.
    pub fn join(
        &mut self,
        name: &str,
        user_id: i64,
        mut template: Option<WeakDom>,
    ) -> Result<usize, String> {
        while self.server.time() < self.join_after {
            self.step();
        }
        let frame = self.server.frame();
        if let Some(trace) = self.trace.as_mut().filter(|t| t.recording()) {
            let kept = template
                .as_ref()
                .and_then(|t| rbx_binary::serialize(t).ok());
            // The run wears the character the recording keeps: a binary
            // model writes out, at its default, a property only some
            // instances of a class store, so the replay's had more set.
            if let Some(read) = kept.as_ref().and_then(|b| rbx_binary::deserialize(b).ok()) {
                template = Some(read);
            }
            trace.log(
                frame,
                Peer::Server,
                Action::Join {
                    name: name.into(),
                    user_id,
                    template: kept,
                },
            );
        }
        self.join_now(name, user_id, template)
    }

    /// Studio's Server & Clients test players: `count` more, numbered on
    /// from the highest `PlayerN` here (`Player1` first, UserId -1, then
    /// -2, ...), joining in that order and each wearing `template`. Their
    /// client indices, in order.
    pub fn join_test_players(
        &mut self,
        count: usize,
        template: Option<&WeakDom>,
    ) -> Result<Vec<usize>, String> {
        let last = self
            .clients
            .iter()
            .filter_map(|c| c.name.strip_prefix("Player")?.parse::<usize>().ok())
            .max()
            .unwrap_or(0);
        (last + 1..=last + count)
            .map(|n| self.join(&format!("Player{n}"), -(n as i64), template.cloned()))
            .collect()
    }

    fn join_now(
        &mut self,
        name: &str,
        user_id: i64,
        template: Option<WeakDom>,
    ) -> Result<usize, String> {
        let player = self
            .server
            .join(name, user_id, template)
            .ok_or("the place has no Players service")?;
        let index = self.clients.len();
        let settings = Settings::read(&self.server.dom());
        let mut view = first_view(&self.server.dom(), player);
        // With an integrity mode the client starts paused, until its
        // first look.
        if settings.is_some_and(|s| s.integrity != Integrity::Disabled) {
            let _ = view.set_property(player, "GameplayPaused", Variant::Bool(true));
            view.take_changes();
        }
        let mut sim = Simulation::new(view)?;
        sim.make_client(index, player);
        network_items(&mut sim.dom_mut());
        sim.set_network_ping(self.network.ping());
        sim.set_pacing(self.pacing);
        if let Some(timeout) = self.script_timeout {
            sim.set_script_timeout(timeout);
        }
        sim.set_registered_clips(self.clips.clone());
        if let Some(fetcher) = &self.fetcher {
            sim.set_fetcher(fetcher.clone());
        }
        if let Some(avatars) = &self.avatars {
            sim.set_avatars(avatars.clone());
        }
        let mut services = self.services.clone();
        if let Some(gui) = self.arriving.remove(&user_id) {
            let root = gui.root_refs().first().copied();
            let made = root.and_then(|root| {
                let mut dom = sim.dom_mut();
                let made = copy_subtree(&gui, root, &mut dom, None)?;
                dom.unparent(made);
                dom.take_changes();
                Some(made)
            });
            if let Some(arrival) = services.as_mut().and_then(|s| s.arrivals.get_mut(&user_id)) {
                arrival.gui = made;
            }
        }
        if let Some(services) = services {
            sim.set_services(services);
        }
        if let Some(trace) = &mut self.trace {
            let (tape, gate) = trace.next_tape();
            sim.set_tape(tape, gate);
        } else if let Some(seed) = self.stepped_clock {
            sim.set_stepped_clock(seed.wrapping_add(1));
        }
        if let Some(user) = self.user.clone() {
            sim.set_user_settings(user);
        }
        if let Some(own) = &self.own {
            sim.start_own(own);
        }
        sim.start();
        // Server Authority: the client runs on the server's frames, ahead
        // by what its inputs take to get there.
        let authority = self.server.authority_mode_server();
        self.server.set_server_authority(authority);
        if authority {
            sim.set_server_authority(true);
            sim.jump_to_frame(self.server.frame() + crate::authority::lead(&self.network.up));
        }
        let stream = settings.map(|settings| Stream {
            settings,
            have: HashSet::default(),
            requests: Vec::new(),
            due: 0,
            started: false,
            recent: Vec::new(),
            paused: false,
            persistent_loaded: false,
            units: streaming::Units::default(),
        });
        self.clients.push(Client {
            sim,
            player,
            name: name.into(),
            loaded: false,
            characters: Vec::new(),
            deferred: None,
            sent_place: false,
            down: Pipe::new(2 * index as u64 + 1),
            up: Pipe::new(2 * index as u64 + 2),
            carry_down: Vec::new(),
            carry_up: Vec::new(),
            drove: None,
            newest_down: HashMap::default(),
            newest_up: HashMap::default(),
            burst: (0, 0),
            meters: Default::default(),
            moving: HashSet::default(),
            overruled: Vec::new(),
            stream,
            inputs: Default::default(),
            predicts: Vec::new(),
            server_attributes: HashMap::default(),
        });
        Ok(index)
    }

    /// [`Session::join`] without the wait: the player joins on the first
    /// [`Session::step`] the server starts at or after `join_after`, the
    /// frame `join` would have joined them on, so a caller stepping in real
    /// time (the editor) never runs the server's first seconds at once.
    /// Joins queued together join in order.
    pub fn join_later(&mut self, name: &str, user_id: i64, template: Option<WeakDom>) {
        self.pending.push((name.into(), user_id, template));
    }

    /// Players queued by [`Session::join_later`] are still to join.
    pub fn joining(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Why queued joins failed, oldest first.
    pub fn take_join_failures(&mut self) -> Vec<String> {
        std::mem::take(&mut self.join_failures)
    }

    /// One frame: what the clients sent arrives at the server, the server
    /// steps, then each client gets the server's frame and steps.
    pub fn step(&mut self) {
        if self.joining() && self.server.time() >= self.join_after {
            for (name, user_id, template) in std::mem::take(&mut self.pending) {
                if let Err(why) = self.join(&name, user_id, template) {
                    self.join_failures.push(why);
                }
            }
        }
        if let Some(trace) = &self.trace {
            trace.set_frame(self.server.frame());
        }
        let before = self.server.frame();
        let started = std::time::Instant::now();
        // Under wall clock pacing a frame lasts the whole last step, not a
        // peer's own share of it: each peer is told what the others took,
        // so a busy client slows the frame rate, not the game's clock.
        if self.pacing == crate::Pacing::Wall {
            let last = self.last_step;
            for sim in
                std::iter::once(&mut self.server).chain(self.clients.iter_mut().map(|c| &mut c.sim))
            {
                sim.others = last.saturating_sub(sim.last_wall);
            }
        }
        self.step_peers();
        if let Some(trace) = &mut self.trace {
            let peers = std::iter::once(&mut self.server)
                .chain(self.clients.iter_mut().map(|c| &mut c.sim))
                .map(Simulation::trace_frame)
                .collect();
            // A step after one that overran moves the server several
            // frames on: they all end as it did, so a frame's hash stays
            // at its number.
            let frames = self.server.frame().saturating_sub(before).max(1);
            trace.frame(peers, frames);
            crate::laps::lap("recording");
        }
        self.last_step = started.elapsed();
    }

    fn step_peers(&mut self) {
        let step_started = std::time::Instant::now();
        let cpu_started = thread_cpu();
        self.relayed.clear();
        let now = self.server.frame();
        for client in &mut self.clients {
            let player = client.player;
            for up in client.up.due(now) {
                match up {
                    Up::Packets(packets) => {
                        for packet in packets {
                            note_in(&mut self.traffic, &mut self.remote_args, &packet);
                            self.server.receive(Some(player), packet);
                        }
                    }
                    Up::Unreliable(packet, call) => {
                        note_in(&mut self.traffic, &mut self.remote_args, &packet);
                        let second = now / FRAME_HZ as u64;
                        if client.burst.0 != second {
                            client.burst = (second, 0);
                        }
                        client.burst.1 += 1;
                        if client.burst.1 <= UNRELIABLE_PER_SECOND {
                            self.server.receive(Some(player), packet);
                        } else if let (Some(log), Some(call)) = (self.remote_log.as_mut(), call) {
                            log.fate(call, Fate::RateLimited);
                        }
                    }
                    Up::Physics(frame, parts) => {
                        let owned = self.server.ownership_mut().owned_by(player);
                        let parts: Vec<_> = fresh(&mut client.newest_up, frame, parts)
                            .into_iter()
                            .filter(|placed| owned.contains(&placed.part))
                            .collect();
                        self.server.place_parts(&parts);
                        self.relayed.extend(parts);
                    }
                    Up::Inputs(frame, inputs, predicts) => {
                        client.inputs.arrive(frame, inputs, now);
                        client.predicts = predicts;
                    }
                    Up::Rest {
                        states,
                        tracks,
                        tools,
                        drive,
                    } => {
                        if let Some((seat, controls)) = drive {
                            self.server.drive_seat(player, seat, controls);
                        }
                        for (humanoid, state) in states {
                            self.server
                                .set_humanoid_state(humanoid, state, Some(player));
                        }
                        for op in tracks {
                            self.server.mirror_track(Some(player), op);
                        }
                        self.server.apply_tool_ops(player, tools);
                    }
                }
            }
        }

        if self.server.server_authority() {
            for client in &mut self.clients {
                let inputs = client.inputs.take(now + 1).clone();
                self.server.apply_inputs(client.player, &inputs);
            }
        }
        crate::laps::lap("network in");
        self.server.step();

        let sent = self.server.frame();
        let stream = self.server.take_stream();
        let packets = self.server.take_outgoing();
        for outgoing in packets.iter().filter(|o| remote_packet(&o.packet)) {
            let copies = match outgoing.to {
                To::Server => 0,
                To::Player(_) => 1,
                To::AllPlayers => self.clients.len() as u64,
            };
            self.traffic.packets_out += copies;
            self.traffic.bytes_out += copies * packet_size(&outgoing.packet) as u64;
        }
        let renamed = renamed_stats(&self.server.dom(), &stream);
        let mut moved = self.server.moved_parts_since(&mut self.moving);
        moved.extend(self.relayed.iter().copied());
        {
            let sdom = self.server.dom();
            for stream_state in self.clients.iter_mut().filter_map(|c| c.stream.as_mut()) {
                stream_state
                    .units
                    .note(&sdom, &stream, moved.iter().map(|p| p.part));
            }
        }
        let ops = frame_ops(stream, packets);
        let states: Vec<(Ref, State)> = self
            .server
            .humanoid_states()
            .into_iter()
            .map(|(h, s, _)| (h, s))
            .collect();
        let tracks = self.server.take_track_ops();
        let forwarded = self.server.take_forwarded();
        for request in self.server.take_stream_requests() {
            match self.clients.iter_mut().find(|c| c.player == request.player) {
                Some(Client {
                    stream: Some(stream),
                    ..
                }) => stream.requests.push(request),
                _ => self.server.stream_request_done(request.id),
            }
        }

        let network = self.network;
        let rtt = network.ping();
        let time = sent as f64 / FRAME_HZ;
        let mut clients_time = std::time::Duration::ZERO;
        let mut clients_cpu = std::time::Duration::ZERO;
        let created = self.server.take_created();
        let server = &self.server;
        let log = &mut self.remote_log;
        if let Some(log) = log.as_mut() {
            log_oversized(log, server, &self.clients, None, time);
        }
        for client in &mut self.clients {
            if log.is_some() {
                client.sim.trace_remotes(true);
            }
            client.sim.renamed_stats.extend(renamed.iter().copied());
            let authority = client.sim.server_authority();
            if !authority {
                let owned = server.ownership_mut().owned_by(client.player);
                // Paused, the client stops simulating its character.
                let paused = client.stream.as_ref().is_some_and(|s| s.paused);
                client.sim.ownership_mut().owned = if paused { HashSet::default() } else { owned };
            }
            client.sim.sync_collision_groups(server);
            let mut unreliable = Vec::new();
            let mut calls = Vec::new();
            // A client's first frame is the place, which already holds
            // this frame's tree changes; the packets sent to it (a
            // `FireClient` from `PlayerAdded`) follow it, so its remotes
            // queue them until a script connects, as Roblox's do.
            let joined = !client.sent_place;
            client.sent_place = true;
            let mut snaps = Vec::new();
            if joined {
                snaps = client.snap_place(server);
            } else if let Some(character) = client.deferred.take() {
                let parent = server.dom().parent(character);
                if parent.is_some() {
                    snaps.extend(client.snap(server, &Op::Tree(character, parent)));
                }
            }
            for op in ops
                .iter()
                .filter(|op| !joined || matches!(op, Op::Packet(_)))
            {
                let snap = client.snap(server, op);
                let call = match (log.as_mut(), op, &snap) {
                    (Some(log), Op::Packet(out), Some(Snap::Packet(_))) => {
                        let (sdom, cdom) = (server.dom(), client.sim.dom());
                        let ends = Ends {
                            sender: &sdom,
                            receiver: &cdom,
                            player: Some(client.player),
                            name: &client.name,
                            time,
                        };
                        let latency = network.down.latency;
                        let caller = out.caller.clone();
                        log.sent(&ends, out.to, caller, &out.packet, Fate::Delivered, latency)
                    }
                    _ => None,
                };
                match snap {
                    Some(Snap::Packet(packet)) if unreliable_event(&packet) => {
                        unreliable.push((packet, call));
                    }
                    snap => {
                        calls.extend(call);
                        snaps.extend(snap);
                    }
                }
            }
            let frame = if joined {
                Down::Place(snaps)
            } else {
                Down::Ops(snaps)
            };
            if let Down::Place(snaps) | Down::Ops(snaps) = &frame {
                client.meters[DOWN_DATA].add(sent, snaps.iter().map(snap_size).sum());
            }
            let resent = client.down.reliable(sent, &network.down, rtt, frame);
            if let Some(log) = log.as_mut() {
                log.resent(&calls, resent);
            }
            for (packet, call) in unreliable {
                let bytes = packet_size(&packet);
                let down = Down::Unreliable(packet);
                if client.down.unreliable(sent, &network.down, down).is_ok() {
                    client.meters[DOWN_DATA].add(sent, bytes);
                } else if let (Some(log), Some(call)) = (log.as_mut(), call) {
                    log.fate(call, Fate::Lost);
                }
            }
            if let Some(stream) = client.snap_stream(server) {
                if let Down::Stream { wanted, .. } = &stream {
                    let bytes = wanted.iter().map(|(snap, _)| snap_size(snap)).sum();
                    client.meters[DOWN_DATA].add(sent, bytes);
                }
                client.down.reliable(sent, &network.down, rtt, stream);
            }
            let mut poses = std::mem::take(&mut client.carry_down);
            merge(&mut poses, moved.iter().copied());
            let overruled = server.poses(&std::mem::take(&mut client.overruled));
            merge(&mut poses, overruled);
            client.meters[DOWN_PHYSICS].add(sent, poses.len() * POSE_BYTES);
            let physics = Down::Physics(sent, poses);
            if let Err(Down::Physics(_, lost)) =
                client.down.unreliable(sent, &network.down, physics)
            {
                client.carry_down = lost;
            }
            let rest = Down::Rest {
                states: states.clone(),
                tracks: tracks
                    .iter()
                    .filter(|(origin, _)| *origin != Some(client.player))
                    .map(|(_, op)| op.clone())
                    .collect(),
                forwarded: forwarded.clone(),
            };
            client.down.reliable(sent, &network.down, rtt, rest);
            if authority {
                let mut snapshot = server.authoritative(&client.predicts);
                snapshot.created = created.clone();
                let _ =
                    client
                        .down
                        .unreliable(sent, &network.down, Down::Authority(sent, snapshot));
            }

            let client_started = std::time::Instant::now();
            let client_cpu = thread_cpu();
            crate::laps::lap("replication");
            crate::laps::of_client(true);
            for frame in client.down.due(sent) {
                client.apply(frame);
            }
            crate::laps::lap("replication");
            if authority {
                client.predict_ahead(sent, &network);
            } else {
                client.sim.step();
            }
            client.collect(sent, &network, server, log.as_mut(), time);
            crate::laps::lap("replication");
            crate::laps::of_client(false);
            clients_time += client_started.elapsed();
            if let (Some(after), Some(before)) = (thread_cpu(), client_cpu) {
                clients_cpu += after.saturating_sub(before);
            }
        }
        if let Some(log) = log.as_mut() {
            for index in 0..self.clients.len() {
                log_oversized(log, server, &self.clients, Some(index), time);
            }
        }
        self.meter(sent);

        self.frames += 1;
        let mut peers = vec![(Peer::Server, self.server.take_costs())];
        for (index, client) in self.clients.iter_mut().enumerate() {
            peers.push((Peer::Client(index), client.sim.take_costs()));
        }
        let wall = step_started.elapsed();
        self.step_times = match (thread_cpu(), cpu_started) {
            (Some(after), Some(before)) => StepTimes {
                server: after.saturating_sub(before).saturating_sub(clients_cpu),
                clients: clients_cpu,
            },
            _ => StepTimes {
                server: wall.saturating_sub(clients_time),
                clients: clients_time,
            },
        };
        self.profile.push(crate::profile::frame(
            self.frames,
            step_started,
            wall,
            peers,
        ));

        let mut kicked = self.server.take_kicked();
        for client in &mut self.clients {
            kicked.extend(client.sim.take_kicked());
        }
        for (player, message) in kicked {
            if let Some(index) = self.clients.iter().position(|c| c.player == player) {
                let name = self.clients[index].name.clone();
                self.leave(index);
                self.kicked.push((name, message));
            }
        }
    }

    /// `Stats`' data and physics rates on every peer, over the last second:
    /// a client receives what goes down and sends what goes up, the server
    /// the other way round, for all its clients.
    fn meter(&mut self, now: u64) {
        let mut server = [0.0; 4];
        for client in &mut self.clients {
            let rates = client.meters.each_mut().map(|m| m.kbps(now));
            for (total, rate) in server.iter_mut().zip(rates) {
                *total += rate;
            }
            let [down, down_physics, up, up_physics] = rates;
            write_rates(&client.sim, [down, up, down_physics, up_physics]);
        }
        let [down, down_physics, up, up_physics] = server;
        write_rates(&self.server, [up, down, up_physics, down_physics]);
    }

    /// Starts or stops logging every remote call crossing the link (see
    /// [`crate::remote_log`]); off, remotes cost nothing more.
    pub fn capture_remotes(&mut self, on: bool) {
        if on == self.remote_log.is_some() {
            return;
        }
        self.remote_log = on.then(RemoteLog::default);
        self.server.trace_remotes(on);
        for client in &self.clients {
            client.sim.trace_remotes(on);
        }
    }

    pub fn capturing_remotes(&self) -> bool {
        self.remote_log.is_some()
    }

    /// What the capture logged since the last call.
    pub fn take_remote_events(&mut self) -> Vec<crate::remote_log::Event> {
        self.remote_log
            .as_mut()
            .map(RemoteLog::take)
            .unwrap_or_default()
    }

    /// Remote traffic through the link so far.
    pub fn traffic(&self) -> Traffic {
        self.traffic
    }

    /// The last frame's time, the server's part and the clients'.
    pub fn step_times(&self) -> StepTimes {
        self.step_times
    }

    /// Keeps the last few argument lists each remote reaches the server
    /// with, for [`Session::remote_args`].
    pub fn keep_remote_args(&mut self) {
        self.remote_args.get_or_insert_with(HashMap::default);
    }

    /// What clients fired `remote` with lately, newest last (empty unless
    /// kept), with the datatypes a recording can't keep as `nil`.
    pub fn remote_args(&self, remote: Ref) -> &[Vec<Wire>] {
        self.remote_args
            .as_ref()
            .and_then(|kept| kept.get(&remote))
            .map_or(&[], Vec::as_slice)
    }

    /// The last frames' costs, oldest first (see [`crate::profile`]).
    pub fn frames(&self) -> &std::collections::VecDeque<crate::profile::FrameProfile> {
        self.profile.frames()
    }

    /// The editor's time showing the last frame, the frame's render cost.
    pub fn set_render_time(&mut self, render: std::time::Duration) {
        if let Some(frame) = self.profile.last_mut() {
            frame.render = render;
        }
    }

    /// Local player `index` leaves: the server's `PlayerRemoving`, their
    /// character and player go (the other clients see the same next
    /// frame), and their client stops.
    pub fn leave(&mut self, index: usize) {
        self.act(Peer::Client(index), Action::Leave);
    }

    fn leave_now(&mut self, index: usize) {
        if index >= self.clients.len() {
            return;
        }
        let mut client = self.clients.remove(index);
        self.left
            .push((Peer::Client(index), client.sim.take_output()));
        self.server.remove_player(client.player);
    }

    /// Stop, in the order Studio's Stop ends a test (see
    /// [`Simulation::close_with`]), so what a game saves on the way out
    /// is saved and nothing is destroyed under a script still running.
    pub fn shutdown(&mut self) {
        let players: Vec<Ref> = self.clients.iter().map(|c| c.player).collect();
        for (i, mut client) in std::mem::take(&mut self.clients).into_iter().enumerate() {
            self.left.push((Peer::Client(i), client.sim.take_output()));
        }
        self.server.close_with(&players);
    }

    /// Runs frames until `seconds` of game time have passed.
    pub fn run_for(&mut self, seconds: f64) {
        let frames = (seconds * crate::FRAME_HZ).round() as u64;
        for _ in 0..frames {
            self.step();
        }
    }

    pub fn time(&self) -> f64 {
        self.server.time()
    }

    /// The server's or a client's simulation.
    pub fn sim(&self, peer: Peer) -> Option<&Simulation> {
        match peer {
            Peer::Server => Some(&self.server),
            Peer::Client(i) => self.clients.get(i).map(|c| &c.sim),
        }
    }

    /// The DataStores, purchases and web lookups of every peer, the
    /// clients that join later too. Call before `start`.
    pub fn set_services(&mut self, config: rbx_lua::server::Services) {
        if let Some(trace) = self.trace.as_mut().filter(|t| t.recording()) {
            trace.set_services(&config);
        }
        self.server.set_services(config.clone());
        for client in &mut self.clients {
            client.sim.set_services(config.clone());
        }
        self.services = Some(config);
    }

    /// The teleport GUI player `user_id` brings from the run they left
    /// (with their `arrivals` entry in the services): call before they
    /// join.
    pub fn set_arriving_gui(&mut self, user_id: i64, gui: WeakDom) {
        self.arriving.insert(user_id, gui);
    }

    /// Every teleport a script asked for since the last call, the
    /// server's and the clients'.
    pub fn take_teleports(&mut self) -> Vec<Teleport> {
        let peers = std::iter::once(&self.server).chain(self.clients.iter().map(|c| &c.sim));
        let mut out = Vec::new();
        for sim in peers {
            for request in sim.take_teleports() {
                let gui = request.gui.and_then(|gui| {
                    let mut copy = WeakDom::new();
                    copy_subtree(&sim.dom(), gui, &mut copy, None)?;
                    Some(copy)
                });
                out.push(Teleport { request, gui });
            }
        }
        out
    }

    /// Every toast a script asked the core GUI for since the last call.
    pub fn take_notices(&mut self) -> Vec<rbx_lua::server::Notice> {
        let mut out = self.server.take_notices();
        for client in &self.clients {
            out.extend(client.sim.take_notices());
        }
        out
    }

    /// Every purchase prompt a script asked for since the last call, the
    /// server's and the clients'.
    pub fn take_prompts(&mut self) -> Vec<rbx_lua::server::PurchasePrompt> {
        let mut out = self.server.take_prompts();
        for client in &self.clients {
            out.extend(client.sim.take_prompts());
        }
        if let Some(trace) = &mut self.trace {
            trace.prompts.extend(out.iter().cloned());
        }
        out
    }

    /// The test purchase dialog for `prompt` closed: the server (ownership,
    /// `ProcessReceipt`) and the buyer's client hear it.
    pub fn purchase_finished(&mut self, prompt: &rbx_lua::server::PurchasePrompt, bought: bool) {
        let nth = self
            .trace
            .as_ref()
            .and_then(|t| t.prompts.iter().rposition(|p| p == prompt));
        match nth {
            Some(nth) => self.act(Peer::Server, Action::Purchase { nth, bought }),
            None => self.purchase_now(prompt, bought),
        }
    }

    fn purchase_now(&mut self, prompt: &rbx_lua::server::PurchasePrompt, bought: bool) {
        self.server.purchase_finished(prompt, bought);
        if let Some(client) = self.clients.iter_mut().find(|c| c.player == prompt.player) {
            client.sim.purchase_finished(prompt, bought);
        }
    }

    /// Server Authority's numbers for local player `index`'s client, as
    /// the editor's visualizer shows them; none unless it runs it.
    pub fn authority_stats(&self, index: usize) -> Option<AuthorityStats> {
        let client = self.clients.get(index)?;
        let mut stats = client.sim.authority_stats()?;
        stats.input_accept = client.inputs.accept_rate();
        stats.drops = client.inputs.drops;
        stats.step_offset = client.sim.frame() as i64 - self.server.frame() as i64;
        stats.input_latency = (self.network.up.latency * FRAME_HZ).round().max(0.0) as u64;
        Some(stats)
    }

    /// The visualizer's Clear for local player `index`'s client.
    pub fn clear_authority_stats(&mut self, index: usize) {
        if let Some(client) = self.clients.get_mut(index) {
            client.sim.clear_authority_stats();
            client.inputs.clear_tallies();
        }
    }

    pub fn sim_mut(&mut self, peer: Peer) -> Option<&mut Simulation> {
        match peer {
            Peer::Server => Some(&mut self.server),
            Peer::Client(i) => self.clients.get_mut(i).map(|c| &mut c.sim),
        }
    }

    /// Queues what local player `index` did, for their client's next frame.
    pub fn input(&mut self, index: usize, input: Input) {
        self.act(Peer::Client(index), Action::Input(input));
    }

    /// What every peer printed since the last call, server first.
    pub fn take_output(&mut self) -> Vec<(Peer, Output)> {
        let mut out = vec![(Peer::Server, self.server.take_output())];
        out.append(&mut self.left);
        for (i, client) in self.clients.iter_mut().enumerate() {
            out.push((Peer::Client(i), client.sim.take_output()));
        }
        out
    }

    /// The script timeout on the server and every client, those to come
    /// too (see [`Simulation::set_script_timeout`]).
    pub fn set_script_timeout(&mut self, timeout: std::time::Duration) {
        self.server.set_script_timeout(timeout);
        for client in &mut self.clients {
            client.sim.set_script_timeout(timeout);
        }
        self.script_timeout = Some(timeout);
    }

    /// Wall clock pacing on the server and every client, those to come too
    /// (see [`Simulation::set_wall_clock`]).
    pub fn set_wall_clock(&mut self, on: bool) {
        self.set_pacing(if on {
            crate::Pacing::Wall
        } else {
            crate::Pacing::Fixed
        });
    }

    /// The frame pacing of the server and every client, those to come too
    /// (see [`crate::Pacing`]).
    pub fn set_pacing(&mut self, pacing: crate::Pacing) {
        self.server.set_pacing(pacing);
        for client in &mut self.clients {
            client.sim.set_pacing(pacing);
        }
        self.pacing = pacing;
    }

    /// Refuses what only works in Studio's Play, as a published game's
    /// server does. Before anybody joins.
    pub fn outside_studio(&mut self) {
        self.server.set_registered_clips(None);
        self.clips = None;
    }

    pub fn set_fetcher(&mut self, fetcher: std::sync::Arc<dyn rbx_assets::AssetFetcher>) {
        let fetcher = match &self.trace {
            Some(trace) => trace.fetcher(Some(fetcher)),
            None => fetcher,
        };
        self.install_fetcher(fetcher);
    }

    fn install_fetcher(&mut self, fetcher: std::sync::Arc<dyn rbx_assets::AssetFetcher>) {
        self.server.set_fetcher(fetcher.clone());
        for client in &mut self.clients {
            client.sim.set_fetcher(fetcher.clone());
        }
        self.fetcher = Some(fetcher);
    }

    /// Where avatars come from, on the server and every client (a
    /// LocalScript may ask for a description and dress its own dummy).
    pub fn set_avatars(&mut self, avatars: std::sync::Arc<dyn crate::players::Avatars>) {
        let avatars = match &self.trace {
            Some(trace) => trace.avatars(Some(avatars)),
            None => avatars,
        };
        self.server.set_avatars(avatars.clone());
        for client in &mut self.clients {
            client.sim.set_avatars(avatars.clone());
        }
        self.avatars = Some(avatars);
    }
}

impl Client {
    /// The place as it reaches a new client: every replicated service's
    /// contents (its own character a frame later).
    fn snap_place(&mut self, server: &Simulation) -> Vec<Snap> {
        let roots: Vec<Ref> = {
            let dom = server.dom();
            dom.root_refs()
                .iter()
                .copied()
                .filter(|r| {
                    dom.get(*r).is_some_and(|i| {
                        !SERVER_ONLY.contains(&i.class()) && i.class() != "ReplicatedFirst"
                    })
                })
                .flat_map(|r| {
                    dom.get(r)
                        .map(|i| i.children().to_vec())
                        .unwrap_or_default()
                })
                .collect()
        };
        let own = match server
            .dom()
            .get(self.player)
            .map(|p| p.properties().get("Character"))
        {
            Some(Some(Variant::Ref(c))) if server.dom().in_tree(*c) => Some(*c),
            _ => None,
        };
        self.deferred = own;
        roots
            .into_iter()
            .filter(|r| Some(*r) != own)
            .filter_map(|root| self.snap(server, &Op::Tree(root, None)))
            .collect()
    }

    /// `op` as it leaves the server for this client; `None` when it has
    /// nothing for it.
    fn snap(&self, server: &Simulation, op: &Op) -> Option<Snap> {
        match op {
            Op::Property(r, name) => self.snap_property(server, *r, name),
            Op::Tree(r, given) => self.snap_tree(server, *r, *given),
            Op::Removed(r) => Some(Snap::Removed(*r)),
            Op::Packet(out) => {
                let mine = match out.to {
                    To::Player(p) => p == self.player,
                    To::AllPlayers => true,
                    To::Server => false,
                };
                mine.then(|| Snap::Packet(out.packet.clone()))
            }
        }
    }

    fn snap_property(&self, server: &Simulation, r: Ref, name: &str) -> Option<Snap> {
        let sdom = server.dom();
        if !in_scope(&sdom, r, self.player) {
            return None;
        }
        let source = sdom.get(r)?;
        if face_channel(source.class(), name) {
            return None;
        }
        // Its driver set these, and would hear them again a trip later.
        if source.class() == "VehicleSeat"
            && matches!(name, "Throttle" | "ThrottleFloat" | "Steer" | "SteerFloat")
            && server.drives(self.player, r)
        {
            return None;
        }
        // Each peer reads a humanoid's floor off its own world.
        if source.class() == "Humanoid" && name == "FloorMaterial" {
            return None;
        }
        let value = if name == "Name" {
            Some(Variant::String(source.name().to_owned()))
        } else {
            source.properties().get(name).cloned()
        };
        let character = (source.class() == "Player" && name == "Character").then(|| {
            match source.properties().get("Character") {
                Some(Variant::Ref(c)) if sdom.get(*c).is_some() => Some(*c),
                _ => None,
            }
        });
        Some(Snap::Property {
            r,
            name: name.to_owned(),
            value,
            character,
        })
    }

    /// An instance added or moved on the server, with its subtree copied
    /// out when the client doesn't have it yet.
    fn snap_tree(&self, server: &Simulation, r: Ref, given: Option<Ref>) -> Option<Snap> {
        let sdom = server.dom();
        if sdom.get(r).is_none() {
            let ((class, name), parent) = server
                .tombstone(r)
                .zip(given)
                .filter(|(_, p)| in_scope(&sdom, *p, self.player))?;
            return Some(Snap::Fleeting {
                r,
                class,
                name,
                parent,
            });
        }
        if !in_scope(&sdom, r, self.player) {
            return Some(Snap::Leave(r));
        }
        // The client's own Player was there from the start (`first_view`):
        // its contents still arrive with the place.
        let nodes = (r == self.player || self.sim.dom().get(r).is_none())
            .then(|| self.nodes(server, &sdom, r));
        Some(Snap::Place {
            r,
            parent: sdom.parent(r),
            nodes,
        })
    }

    /// `r`'s subtree as this client gets it, one instance at a time, depth
    /// first: what is out of scope or streamed out left out.
    fn nodes(&self, server: &Simulation, sdom: &WeakDom, r: Ref) -> Vec<Node> {
        let characters = if self.stream.is_some() {
            streaming::characters(sdom)
        } else {
            HashSet::default()
        };
        let mut order = Vec::new();
        if !in_scope(sdom, r, self.player) {
            return order;
        }
        let mut stack = vec![r];
        while let Some(at) = stack.pop() {
            let Some(source) = sdom.get(at) else {
                continue;
            };
            // What holds it is in scope, or it wouldn't be here: only the
            // instance itself is left to ask about, not the way up from
            // each of a whole place's.
            if !in_scope_under(source, sdom.parent(at), self.player)
                || replicates_not(sdom, at)
                || self.streamed_out(sdom, server.db(), at, &characters)
            {
                continue;
            }
            let mut properties = source.properties().clone();
            if source.class() == "FaceControls" {
                properties.retain(|name, _| !face_channel(source.class(), name));
            }
            order.push((
                at,
                source.class().to_owned(),
                source.name().to_owned(),
                sdom.parent(at),
                properties,
            ));
            stack.extend(source.children().iter().rev().copied());
        }
        order
    }

    /// Whether streaming keeps `r` from this client for now.
    fn streamed_out(
        &self,
        sdom: &WeakDom,
        db: &rbx_reflection::ReflectionDatabase,
        r: Ref,
        characters: &HashSet<Ref>,
    ) -> bool {
        self.stream.as_ref().is_some_and(|s| {
            streaming::unit_of(sdom, db, r, characters).is_some_and(|u| !s.have.contains(&u))
        })
    }

    /// Works out what of Workspace the client should have now: what to
    /// stream in (parents before children, persistent models first, then
    /// nearest first; `true` for a persistent one) and out. Answers the
    /// `RequestStreamAroundAsync` calls that came in.
    fn plan_stream(&mut self, server: &Simulation) -> (Vec<(Ref, bool)>, Vec<Ref>) {
        let Some(stream) = self.stream.as_mut() else {
            return Default::default();
        };
        let frame = server.frame();
        let requests = std::mem::take(&mut stream.requests);
        let full = frame >= stream.due;
        if !full && requests.is_empty() {
            return Default::default();
        }
        let first = !stream.started;
        let sdom = server.dom();
        let characters = streaming::characters(&sdom);
        let own = match sdom
            .get(self.player)
            .map(|p| p.properties().get("Character"))
        {
            Some(Some(Variant::Ref(c))) => Some(*c),
            _ => None,
        };
        let mut kept = std::mem::take(&mut stream.units);
        let streaming::Look {
            units,
            index: unit_set,
            grid,
            persistent,
        } = kept.get(&sdom, server.db(), self.player, &characters, &|model| {
            server.persistent_players(model)
        });
        let settings = stream.settings;
        let foci = streaming::foci(&sdom, self.player, &server.replication_foci(self.player));
        if full {
            // Right after the join only the minimum radius comes; the rest
            // of the target radius a moment later.
            stream.due = frame + if first { STREAM_FIRST } else { STREAM_EVERY };
            stream.started = true;
            // The integrity pause: the minimum radius around the character
            // isn't all here (what this look streams in lands for the next
            // one).
            stream.paused = !first
                && settings.integrity != Integrity::Disabled
                && streaming::character_root(&sdom, self.player).is_some_and(|f| {
                    let missing = grid.near(&[(f, settings.min)], |at| {
                        let u = &units[at];
                        u.kind == Kind::Spatial
                            && !stream.have.contains(&u.root)
                            && u.reach(f) <= settings.min
                    });
                    !missing.is_empty()
                });
            stream.recent.retain(|(_, until)| *until > frame);
            for focus in &foci {
                keep_area(&mut stream.recent, *focus, frame + STREAM_KEEP);
            }
        }
        // An area asked for comes in at once and is kept like the focus's
        // minimum radius for a while.
        for request in &requests {
            keep_area(&mut stream.recent, request.position, frame + STREAM_KEEP);
        }
        let mut areas: Vec<([f32; 3], f32)> = stream
            .recent
            .iter()
            .map(|(p, _)| (*p, settings.min))
            .collect();
        if full {
            let radius = if first { settings.min } else { settings.target };
            areas.extend(foci.iter().map(|f| (*f, radius)));
        }
        // A unit's ancestors that are units themselves (parts holding
        // parts): they come before it and stay while it does.
        let chain = |r: Ref| {
            let mut up = Vec::new();
            let mut at = sdom.parent(r);
            while let Some(p) = at {
                if unit_set.contains_key(&p) {
                    up.push(p);
                }
                at = sdom.parent(p);
            }
            up.reverse();
            up
        };
        // What the client has only goes when a look finds it beyond the
        // target radius with Opportunistic stream-out: otherwise it all
        // stays, and only what it hasn't got is measured.
        let keep_all = !full || !settings.opportunistic || foci.is_empty();
        // Only the units near an area, the persistent ones, its own
        // character and (unless it keeps them all) the ones it has can come
        // out of the walk below as wanted or going: the rest are left
        // alone, in the same order (a city's 100k units were measured on
        // every look).
        let mut measured = grid.near(&areas, |at| {
            !keep_all || !stream.have.contains(&units[at].root)
        });
        if !keep_all {
            measured.extend(stream.have.iter().filter_map(|r| unit_set.get(r)));
        }
        measured.extend(own.and_then(|r| unit_set.get(&r)));
        if full {
            measured.extend(persistent);
        }
        measured.sort_unstable();
        measured.dedup();
        let mut wanted: Vec<(f32, Ref, bool)> = Vec::new();
        let mut staying = FxHashSet::default();
        for unit in measured.into_iter().map(|at| &units[at]) {
            let has = stream.have.contains(&unit.root);
            if has && keep_all {
                continue;
            }
            let persistent = unit.kind == Kind::Persistent;
            let reach = areas
                .iter()
                .map(|(c, radius)| (unit.reach(*c), *radius))
                .filter(|(d, radius)| d <= radius)
                .map(|(d, _)| d)
                .fold(f32::INFINITY, f32::min);
            if Some(unit.root) == own {
                // Its own character always; on the join it lands by itself.
                if !has && first {
                    stream.have.insert(unit.root);
                } else if !has {
                    wanted.push((-1.0, unit.root, false));
                }
                staying.insert(unit.root);
            } else if (persistent && full) || reach.is_finite() {
                if !has {
                    wanted.push((if persistent { -2.0 } else { reach }, unit.root, persistent));
                }
                staying.insert(unit.root);
            } else if has && (persistent || foci.iter().any(|f| unit.reach(*f) <= settings.target))
            {
                staying.insert(unit.root);
            }
        }
        // What the server took away goes by the server's own changes.
        stream.have.retain(|r| unit_set.contains_key(r));
        wanted.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut order = Vec::new();
        for (_, root, persistent) in wanted {
            for r in chain(root) {
                if stream.have.insert(r) {
                    order.push((r, persistent));
                }
            }
            if stream.have.insert(root) {
                order.push((root, persistent));
            }
        }
        // Only a look streams anything out: between looks all it has stays.
        let out: Vec<Ref> = if !keep_all {
            let pinned: FxHashSet<Ref> = staying.iter().flat_map(|r| chain(*r)).collect();
            stream
                .have
                .iter()
                .copied()
                .filter(|r| !staying.contains(r) && !pinned.contains(r))
                .collect()
        } else {
            Vec::new()
        };
        for r in &out {
            stream.have.remove(r);
        }
        for request in requests {
            server.stream_request_done(request.id);
        }
        stream.units = kept;
        (order, out)
    }

    /// One look at what to stream after the server's frame, as it leaves
    /// for this client; `None` without streaming.
    fn snap_stream(&mut self, server: &Simulation) -> Option<Down> {
        self.stream.as_ref()?;
        let (order, out) = self.plan_stream(server);
        let paused = self.stream.as_ref()?.paused;
        let sdom = server.dom();
        let wanted = order
            .into_iter()
            .map(|(r, persistent)| {
                let snap = Snap::StreamIn {
                    r,
                    parent: sdom.parent(r),
                    nodes: self.nodes(server, &sdom, r),
                };
                (snap, persistent)
            })
            .collect();
        Some(Down::Stream {
            paused,
            wanted,
            out,
        })
    }

    /// One frame's worth of what the server sent, arriving.
    /// A Server Authority client's frames up to the server's frame `sent`
    /// plus its lead (none when it is past that already, a few to catch
    /// up): each predicted, kept, and its next inputs sent.
    fn predict_ahead(&mut self, sent: u64, network: &Network) {
        let target = sent + crate::authority::lead(&network.up);
        let behind = target.saturating_sub(self.sim.frame());
        for _ in 0..behind.min(CATCH_UP_FRAMES) {
            let predicts = self.sim.predict();
            self.sim.step();
            let inputs = self.sim.take_ran();
            self.sim.keep_frame(inputs.clone());
            let frame = self.sim.frame();
            let _ = self
                .up
                .unreliable(sent, &network.up, Up::Inputs(frame, inputs, predicts));
        }
    }

    fn apply(&mut self, frame: Down) {
        match frame {
            Down::Authority(frame, snapshot) => self.sim.reconcile(frame, &snapshot),
            Down::Place(snaps) => self.arrive(snaps),
            Down::Ops(snaps) => {
                for snap in snaps {
                    self.deliver(snap);
                }
                self.sim.stitch_arrived();
            }
            Down::Unreliable(packet) => self.deliver(Snap::Packet(packet)),
            Down::Physics(frame, poses) => {
                let poses = fresh(&mut self.newest_down, frame, poses);
                self.sim.place_parts(&poses);
            }
            Down::Stream {
                paused,
                wanted,
                out,
            } => self.streamed(paused, wanted, out),
            Down::Rest {
                states,
                tracks,
                forwarded,
            } => {
                for (humanoid, state) in states {
                    self.sim.set_humanoid_state(humanoid, state, None);
                }
                for op in tracks {
                    self.sim.mirror_track(Some(SERVER), op);
                }
                for (target, method, args) in forwarded {
                    if let ("ApplyImpulse" | "ApplyAngularImpulse", [Arg::Vector3(v)]) =
                        (method.as_str(), args.as_slice())
                    {
                        if self.sim.simulates(target) {
                            let angular = method == "ApplyAngularImpulse";
                            self.sim.apply_impulse(target, v.map(f64::from), angular);
                        }
                    } else if self
                        .sim
                        .humanoid_root(target)
                        .is_some_and(|r| self.sim.simulates(r))
                    {
                        self.sim.humanoid_call(target, &method, &args);
                    }
                }
            }
        }
    }

    /// The place reaches a new client: every replicated service's
    /// contents, then `game.Loaded`, then its `PlayerScripts`.
    fn arrive(&mut self, snaps: Vec<Snap>) {
        self.sim.set_remote(true);
        // The whole snapshot lands before its LocalScripts start: one in
        // PlayerGui finds ReplicatedStorage's contents.
        self.sim.hold_scripts();
        for snap in snaps {
            self.deliver(snap);
        }
        self.loaded = true;
        self.sim.set_loaded();
        self.sim.release_scripts();
        if self.sim.dom().get(self.player).is_some() {
            let db = self.sim.db();
            crate::players::player_scripts(&mut self.sim.dom_mut(), db, self.player);
            self.sim.flush();
        }
        self.sim.set_remote(false);
    }

    /// A look at what to stream arriving: the integrity pause, then what
    /// streams in, then what streams out.
    fn streamed(&mut self, paused: bool, wanted: Vec<(Snap, bool)>, out: Vec<Ref>) {
        let was = matches!(
            self.sim
                .dom()
                .get(self.player)
                .and_then(|p| p.properties().get("GameplayPaused")),
            Some(Variant::Bool(true))
        );
        if was != paused {
            let _ = self.sim.dom_mut().set_property(
                self.player,
                "GameplayPaused",
                Variant::Bool(paused),
            );
            self.sim.flush();
        }
        for (snap, persistent) in wanted {
            if !persistent {
                self.persistent_loaded();
            }
            self.deliver(snap);
        }
        self.persistent_loaded();
        for root in out {
            // Streamed out: parented to nil, not destroyed.
            if self.sim.dom().in_tree(root) {
                self.sim.dom_mut().unparent(root);
                self.sim.flush();
            }
        }
    }

    /// `Workspace.PersistentLoaded`, once, after the persistent models
    /// arrived on the join.
    fn persistent_loaded(&mut self) {
        let Some(stream) = self.stream.as_mut().filter(|s| !s.persistent_loaded) else {
            return;
        };
        stream.persistent_loaded = true;
        let workspace = find_root(&self.sim.dom(), "Workspace");
        if let Some(workspace) = workspace {
            self.sim.fire_signal(
                workspace,
                "PersistentLoaded",
                vec![Arg::Instance(self.player)],
            );
        }
    }

    /// Unit `r` streams in. One that streamed out earlier is still the
    /// same object (held references see it come back) with the server's
    /// values again: what this client changed on it is lost.
    fn stream_in(&mut self, r: Ref, parent: Option<Ref>, nodes: Vec<Node>) {
        let back = self.sim.dom().get(r).is_some() && !self.sim.dom().in_tree(r);
        if back {
            self.note_attributes(&nodes);
        }
        if !back {
            self.place(r, parent, Some(nodes));
            return;
        }
        {
            let mut dom = self.sim.dom_mut();
            for (at, _, name, _, properties) in &nodes {
                let _ = dom.set_name(*at, name);
                let Some(target) = dom.get(*at) else {
                    continue;
                };
                let changed: Vec<(String, Variant)> = properties
                    .iter()
                    .filter(|(k, v)| target.properties().get(k.as_str()) != Some(*v))
                    .map(|(k, v)| (k.to_string(), v.clone()))
                    .collect();
                let dropped: Vec<String> = target
                    .properties()
                    .keys()
                    .filter(|k| !properties.contains_key(k.as_str()))
                    .map(|k| k.to_string())
                    .collect();
                for (key, value) in changed {
                    let _ = dom.set_property(*at, &key, value);
                }
                for key in dropped {
                    let _ = dom.remove_property(*at, &key);
                }
            }
        }
        self.place(r, parent, None);
        // What was added under it on the server meanwhile: depth first,
        // each child's subtree follows it.
        let mut added: Vec<(Ref, Vec<Node>)> = Vec::new();
        for node in nodes.into_iter().filter(|n| n.0 != r) {
            if node.3 == Some(r) {
                added.push((node.0, Vec::new()));
            }
            if let Some((_, subtree)) = added.last_mut() {
                subtree.push(node);
            }
        }
        for (child, subtree) in added {
            if self.sim.dom().get(child).is_none() {
                self.place(child, Some(r), Some(subtree));
            }
        }
    }

    /// One replicated change or packet.
    fn deliver(&mut self, snap: Snap) {
        // What the server's frame moves is the server's doing; a remote's
        // handler moving a tool is the player's.
        self.sim.set_remote(!matches!(snap, Snap::Packet(_)));
        self.deliver_snap(snap);
        self.sim.set_remote(false);
    }

    fn deliver_snap(&mut self, snap: Snap) {
        match snap {
            Snap::Property {
                r,
                name,
                value,
                character,
            } => self.property(r, &name, value, character),
            Snap::Fleeting {
                r,
                class,
                name,
                parent,
            } => {
                if self.sim.dom().get(parent).is_some() {
                    if self.sim.dom().get(r).is_none() {
                        let mut dom = self.sim.dom_mut();
                        dom.insert(rbx_dom::Instance::new(r, class, name));
                        dom.set_parent(r, Some(parent));
                    }
                    self.sim.flush();
                }
            }
            Snap::Leave(r) => {
                if self.sim.dom().in_tree(r) {
                    self.sim.dom_mut().unparent(r);
                    self.sim.flush();
                }
            }
            Snap::Place { r, parent, nodes } => self.place(r, parent, nodes),
            // Destroyed: it leaves its parent (`ChildRemoved`), then goes.
            // A player leaving is `PlayerRemoving` first.
            Snap::Removed(r) => {
                let players = {
                    let dom = self.sim.dom();
                    dom.get(r)
                        .filter(|i| i.class() == "Player")
                        .and_then(|_| dom.parent(r))
                };
                if let Some(players) = players {
                    self.sim
                        .fire_signal(players, "PlayerRemoving", vec![Arg::Instance(r)]);
                }
                if self.sim.dom().in_tree(r) {
                    self.sim.dom_mut().unparent(r);
                    self.sim.flush();
                }
                if self.sim.dom().get(r).is_some() {
                    self.sim.destroy(r);
                }
            }
            Snap::Packet(packet) => self.sim.receive(None, packet),
            Snap::StreamIn { r, parent, nodes } => self.stream_in(r, parent, nodes),
        }
        self.characters_arrived();
    }

    fn property(
        &mut self,
        r: Ref,
        name: &str,
        value: Option<Variant>,
        character: Option<Option<Ref>>,
    ) {
        // What physics moves arrives unlogged (`place_parts`); a logged
        // move of a part this client simulates is the server's script
        // teleporting it (`PivotTo` on the player's character), which the
        // owner takes.
        let old = character.and_then(|_| {
            match self
                .sim
                .dom()
                .get(r)
                .map(|i| i.properties().get("Character"))
            {
                Some(Some(Variant::Ref(c))) => Some(*c),
                _ => None,
            }
        });
        {
            let mut dom = self.sim.dom_mut();
            let Some(target) = dom.get(r) else {
                return;
            };
            if name == "Name" {
                if let Some(Variant::String(new)) = &value {
                    if target.name() != new {
                        let _ = dom.set_name(r, new);
                    }
                }
            } else {
                // Attributes replicate one at a time: a client script's own
                // stay when the server changes another one.
                let value = if name == ATTRIBUTES_SERIALIZE {
                    let old = match &value {
                        Some(v) => self.server_attributes.insert(r, v.clone()),
                        None => self.server_attributes.remove(&r),
                    };
                    rbx_dom::attributes::merge_replicated(
                        target.properties().get(name),
                        old.as_ref(),
                        value.as_ref(),
                    )
                    .or(value)
                } else {
                    value
                };
                match value {
                    Some(value) if target.properties().get(name) != Some(&value) => {
                        let _ = dom.set_property(r, name, value);
                    }
                    None if target.properties().contains_key(name) => {
                        let _ = dom.remove_property(r, name);
                    }
                    _ => return,
                }
            }
        }
        if let Some(new) = character {
            if let Some(old) = old.filter(|o| Some(*o) != new) {
                if self.sim.dom().get(old).is_some() {
                    self.sim
                        .fire_signal(r, "CharacterRemoving", vec![Arg::Instance(old)]);
                }
            }
            if let Some(new) = new {
                self.characters.push((r, new));
            }
        }
        self.sim.flush();
    }

    /// An instance added or moved on the server: moved if the client has
    /// it, else copied in.
    /// The attributes the server sent `nodes` with, so a later change can
    /// tell which the server removed (see `property`) from the ones this
    /// client set itself.
    fn note_attributes(&mut self, nodes: &[Node]) {
        for (at, _, _, _, properties) in nodes {
            match properties.get(ATTRIBUTES_SERIALIZE) {
                Some(value) => {
                    self.server_attributes.insert(*at, value.clone());
                }
                None => {
                    self.server_attributes.remove(at);
                }
            }
        }
    }

    fn place(&mut self, r: Ref, parent: Option<Ref>, nodes: Option<Vec<Node>>) {
        if let Some(nodes) = &nodes {
            self.note_attributes(nodes);
        }
        let present = self.sim.dom().get(r).is_some();
        let own_player = r == self.player && !self.loaded;
        if present && !own_player {
            let here = self.sim.dom().parent(r);
            if here != parent && parent.is_some_and(|p| self.sim.dom().get(p).is_some()) {
                self.sim.dom_mut().set_parent(r, parent);
                self.sim.flush();
            }
            return;
        }
        if parent.is_some_and(|p| self.sim.dom().get(p).is_none()) {
            return;
        }
        let Some(order) = nodes else {
            return;
        };
        // The join's snapshot lands whole before any of its events run, so
        // a ReplicatedFirst script waiting on a module finds the module's
        // children there too. Later additions arrive one instance at a
        // time (the ReplicationOrder golden), each firing its events
        // before the next arrives.
        let whole = !self.loaded;
        // A character the client waits for lands as its model first, so
        // its `CharacterAdded` runs before its Humanoid and parts are
        // there, as in Roblox, where a client handler must `WaitForChild`
        // them; they then land together, so a `WaitForChild` one of them
        // wakes finds the rest.
        let character = !whole && self.characters.iter().any(|(_, c)| *c == r);
        let mut players = Vec::new();
        let outer = self.sim.holding_scripts();
        self.sim.hold_scripts();
        for (at, class, name, parent, properties) in order {
            if self.sim.dom().get(at).is_some() {
                if at == self.player && own_player {
                    // What the server set on it since the join (its
                    // `Character`) comes with it.
                    let mut dom = self.sim.dom_mut();
                    for (key, value) in properties {
                        let _ = dom.set_property(at, &key, value);
                    }
                    drop(dom);
                    players.push(at);
                }
                continue;
            }
            {
                let mut dom = self.sim.dom_mut();
                let mut copy = rbx_dom::Instance::new(at, class.as_str(), name.as_str());
                *copy.properties_mut() = properties;
                dom.insert(copy);
                if let Some(parent) = parent.filter(|p| dom.get(*p).is_some()) {
                    dom.set_parent(at, Some(parent));
                }
            }
            if class == "Player" {
                players.push(at);
            }
            if !whole && (!character || at == r) {
                self.sim.flush();
                for player in players.drain(..) {
                    self.player_arrived(player);
                }
                if character {
                    self.characters_arrived();
                }
            }
        }
        if whole || character {
            self.sim.flush();
            for player in players {
                self.player_arrived(player);
            }
        }
        if !outer {
            self.sim.release_scripts();
        }
    }

    fn player_arrived(&mut self, at: Ref) {
        let players = self.sim.dom().parent(at);
        if let Some(players) = players {
            self.sim
                .fire_signal(players, "PlayerAdded", vec![Arg::Instance(at)]);
        }
        let character = match self
            .sim
            .dom()
            .get(at)
            .map(|i| i.properties().get("Character"))
        {
            Some(Some(Variant::Ref(c))) => Some(*c),
            _ => None,
        };
        if let Some(character) = character {
            self.characters.push((at, character));
        }
    }

    /// `CharacterAdded` (and `CharacterAppearanceLoaded`) for characters
    /// that are here now.
    fn characters_arrived(&mut self) {
        let ready: Vec<(Ref, Ref)> = {
            let dom = self.sim.dom();
            self.characters
                .iter()
                .copied()
                .filter(|(_, c)| dom.in_tree(*c))
                .collect()
        };
        if ready.is_empty() {
            return;
        }
        self.characters.retain(|x| !ready.contains(x));
        let dressed = crate::players::dresses(&self.sim.dom(), self.sim.db());
        for (player, character) in ready {
            self.sim
                .fire_signal(player, "CharacterAdded", vec![Arg::Instance(character)]);
            if dressed {
                self.sim.fire_signal(
                    player,
                    "CharacterAppearanceLoaded",
                    vec![Arg::Instance(character)],
                );
            }
        }
    }

    /// What the client sends the server after its frame `sent`; `log`
    /// notes the remote calls among it.
    fn collect(
        &mut self,
        sent: u64,
        network: &Network,
        server: &Simulation,
        mut log: Option<&mut RemoteLog>,
        time: f64,
    ) {
        let rtt = network.ping();
        let (unreliable, reliable): (Vec<_>, Vec<_>) = self
            .sim
            .take_outgoing()
            .into_iter()
            .filter(|o| matches!(o.to, To::Server))
            .map(|o| {
                let call = log.as_mut().and_then(|log| {
                    let (cdom, sdom) = (self.sim.dom(), server.dom());
                    let ends = Ends {
                        sender: &cdom,
                        receiver: &sdom,
                        player: Some(self.player),
                        name: &self.name,
                        time,
                    };
                    let latency = network.up.latency;
                    log.sent(&ends, o.to, o.caller, &o.packet, Fate::Delivered, latency)
                });
                (o.packet, call)
            })
            .partition(|(packet, _)| unreliable_event(packet));
        let calls: Vec<u64> = reliable.iter().filter_map(|(_, call)| *call).collect();
        let reliable: Vec<Packet> = reliable.into_iter().map(|(packet, _)| packet).collect();
        let parts: Vec<_> = {
            let owned = self.sim.ownership_mut().owned.clone();
            self.sim
                .moved_parts_since(&mut self.moving)
                .into_iter()
                .filter(|placed| owned.contains(&placed.part))
                .collect()
        };
        self.overruled = self.sim.take_overruled();
        // Its own character too on an anchored seat, which nobody simulates.
        let own = self.sim.humanoid_of(self.player);
        let states = self
            .sim
            .humanoid_states()
            .into_iter()
            .filter(|(h, _, mine)| *mine || Some(*h) == own)
            .map(|(h, s, _)| (h, s))
            .collect();
        let tracks = self
            .sim
            .take_track_ops()
            .into_iter()
            .filter(|(origin, _)| origin.is_none())
            .map(|(_, op)| op)
            .collect();
        let tools = self.sim.take_tool_ops();

        let bytes = reliable.iter().map(packet_size).sum();
        self.meters[UP_DATA].add(sent, bytes);
        let resent = self
            .up
            .reliable(sent, &network.up, rtt, Up::Packets(reliable));
        if let Some(log) = log.as_mut() {
            log.resent(&calls, resent);
        }
        for (packet, call) in unreliable {
            let bytes = packet_size(&packet);
            if self
                .up
                .unreliable(sent, &network.up, Up::Unreliable(packet, call))
                .is_ok()
            {
                self.meters[UP_DATA].add(sent, bytes);
            } else if let (Some(log), Some(call)) = (log.as_mut(), call) {
                log.fate(call, Fate::Lost);
            }
        }
        let mut poses = std::mem::take(&mut self.carry_up);
        merge(&mut poses, parts);
        self.meters[UP_PHYSICS].add(sent, poses.len() * POSE_BYTES);
        if let Err(Up::Physics(_, lost)) =
            self.up
                .unreliable(sent, &network.up, Up::Physics(sent, poses))
        {
            self.carry_up = lost;
        }
        let driven = self.sim.driven_seat(self.player);
        let drive = driven.filter(|_| driven != self.drove);
        self.drove = driven;
        let rest = Up::Rest {
            states,
            tracks,
            tools,
            drive,
        };
        self.up.reliable(sent, &network.up, rtt, rest);
    }
}

/// The `UnreliableRemoteEvent` calls a peer dropped for their size this
/// frame: the server's (`client` `None`) or a client's.
fn log_oversized(
    log: &mut RemoteLog,
    server: &Simulation,
    clients: &[Client],
    client: Option<usize>,
    time: f64,
) {
    let sim = client
        .and_then(|i| clients.get(i))
        .map_or(server, |c| &c.sim);
    for out in sim.take_oversized() {
        let other = match (client, out.to) {
            (Some(i), _) => clients.get(i),
            (None, To::Player(p)) => clients.iter().find(|c| c.player == p),
            _ => None,
        };
        let dom = sim.dom();
        let ends = Ends {
            sender: &dom,
            receiver: &dom,
            player: other.map(|c| c.player),
            name: other.map_or("all", |c| c.name.as_str()),
            time,
        };
        log.sent(&ends, out.to, out.caller, &out.packet, Fate::OverLimit, 0.0);
    }
}

/// The CPU time the calling thread has used.
#[cfg(unix)]
fn thread_cpu() -> Option<std::time::Duration> {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: clock_gettime writes the timespec it's given.
    let ok = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut now) } == 0;
    ok.then(|| std::time::Duration::new(now.tv_sec as u64, now.tv_nsec as u32))
}

#[cfg(not(unix))]
fn thread_cpu() -> Option<std::time::Duration> {
    None
}

/// Counts a packet arriving at the server and keeps a remote event's
/// arguments when asked to.
fn note_in(
    traffic: &mut Traffic,
    kept: &mut Option<HashMap<Ref, Vec<Vec<Wire>>>>,
    packet: &Packet,
) {
    if !remote_packet(packet) {
        return;
    }
    traffic.packets_in += 1;
    traffic.bytes_in += packet_size(packet) as u64;
    if let (Some(kept), Packet::Event { remote, args, .. }) = (kept, packet) {
        let list = kept.entry(*remote).or_default();
        if list.len() == KEPT_ARGS {
            list.remove(0);
        }
        list.push(keepable(args));
    }
}

fn unreliable_event(packet: &Packet) -> bool {
    matches!(
        packet,
        Packet::Event {
            unreliable: true,
            ..
        }
    )
}

/// Adds `newer` poses to `poses`, each replacing an older one of its part.
fn merge(poses: &mut Vec<Placed>, newer: impl IntoIterator<Item = Placed>) {
    for placed in newer {
        match poses.iter_mut().find(|p| p.part == placed.part) {
            Some(old) => *old = placed,
            None => poses.push(placed),
        }
    }
}

/// The poses from frame `frame` that are newer than what was applied.
fn fresh(newest: &mut HashMap<Ref, u64>, frame: u64, poses: Vec<Placed>) -> Vec<Placed> {
    poses
        .into_iter()
        .filter(|placed| {
            let seen = newest.entry(placed.part).or_insert(frame);
            let keep = *seen <= frame;
            *seen = (*seen).max(frame);
            keep
        })
        .collect()
}

/// About what a pose takes on the wire (a CFrame and two velocities).
const POSE_BYTES: usize = 48;

/// About what a replicated change takes on the wire, for `Stats`.
fn snap_size(snap: &Snap) -> usize {
    match snap {
        Snap::Property { name, value, .. } => {
            8 + name.len() + value.as_ref().map_or(0, crate::link::variant_size)
        }
        Snap::Fleeting { class, name, .. } => 16 + class.len() + name.len(),
        Snap::Place { nodes, .. } => 8 + nodes.iter().flatten().map(node_size).sum::<usize>(),
        Snap::StreamIn { nodes, .. } => 8 + nodes.iter().map(node_size).sum::<usize>(),
        Snap::Leave(_) | Snap::Removed(_) => 8,
        Snap::Packet(packet) => packet_size(packet),
    }
}

fn node_size((_, class, name, _, properties): &Node) -> usize {
    16 + class.len()
        + name.len()
        + properties
            .iter()
            .map(|(k, v)| k.len() + crate::link::variant_size(v))
            .sum::<usize>()
}

/// `Stats`' rates on `sim` (kilobytes a second): data received and sent,
/// physics received and sent. Engine readings: not logged, never
/// replicated.
fn write_rates(sim: &Simulation, rates: [f64; 4]) {
    let mut dom = sim.dom_mut();
    let Some(stats) = find_root(&dom, "Stats") else {
        return;
    };
    let Some(instance) = dom.get_mut(stats) else {
        return;
    };
    let properties = instance.properties_mut();
    let names = [
        "DataReceiveKbps",
        "DataSendKbps",
        "PhysicsReceiveKbps",
        "PhysicsSendKbps",
    ];
    for (name, rate) in names.into_iter().zip(rates) {
        properties.insert(name.into(), Variant::Float32(rate as f32));
    }
}

fn find_root(dom: &WeakDom, class: &str) -> Option<Ref> {
    dom.root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == class))
}

/// The `Stats` service, made if the place has none.
fn stats_service(dom: &mut WeakDom) -> Ref {
    find_root(dom, "Stats").unwrap_or_else(|| dom.new_instance("Stats", "Stats", None))
}

/// A client's `Stats.Network.ServerStatsItem["Data Ping"]`, the round trip
/// in milliseconds that scripts read with `GetValue()`
/// ([`Simulation::set_network_ping`] keeps it current).
fn network_items(dom: &mut WeakDom) {
    let stats = stats_service(dom);
    let network = dom.new_instance("StatsItem", "Network", Some(stats));
    let server = dom.new_instance("StatsItem", "ServerStatsItem", Some(network));
    dom.new_instance("StatsItem", "Data Ping", Some(server));
}

/// `leaderstats` values the server renamed once they were in their folder
/// this frame (`Instance.new(class, folder)` then `.Name =`): a live client
/// sees the rename arrive after the value, and its player list sorts those
/// by name.
fn renamed_stats(dom: &WeakDom, stream: &[(u64, Change)]) -> Vec<Ref> {
    let mut parented: HashSet<Ref> = HashSet::default();
    let mut renamed = Vec::new();
    for (_, change) in stream {
        match change {
            Change::Parent {
                referent: r,
                new: Some(_),
                ..
            } => {
                parented.insert(*r);
            }
            Change::Property { referent, name } if name == "Name" => {
                let in_stats = dom
                    .parent(*referent)
                    .and_then(|p| dom.get(p))
                    .is_some_and(|p| p.name() == "leaderstats");
                // Named before it went in (a later move this frame): not
                // a rename the client sees.
                let moved_later = || {
                    !parented.contains(referent)
                        && stream.iter().any(|(_, c)| {
                            matches!(c, Change::Parent { referent: r, new: Some(_), .. } if r == referent)
                        })
                };
                if in_stats && !moved_later() {
                    renamed.push(*referent);
                }
            }
            _ => {}
        }
    }
    renamed
}

/// The server's frame as one ordered list: its changes (each property once,
/// where it first changed) with its reliable packets where they were sent,
/// then the unreliable ones.
fn frame_ops(stream: Vec<(u64, Change)>, packets: Vec<Outgoing>) -> Vec<Op> {
    let mut ops = Vec::new();
    let mut seen: HashSet<(Ref, String)> = HashSet::default();
    let (reliable, unreliable): (Vec<_>, Vec<_>) = packets.into_iter().partition(|o| {
        !matches!(
            o.packet,
            Packet::Event {
                unreliable: true,
                ..
            }
        )
    });
    let mut reliable = reliable.into_iter().peekable();
    for (at, change) in stream {
        while reliable.peek().is_some_and(|o| o.at < at) {
            ops.extend(reliable.next().map(Op::Packet));
        }
        match change {
            Change::Property { referent, name } => {
                if seen.insert((referent, name.clone())) {
                    ops.push(Op::Property(referent, name));
                }
            }
            Change::Added(r) => ops.push(Op::Tree(r, None)),
            Change::Parent { referent, new, .. } => ops.push(Op::Tree(referent, new)),
            Change::Removed(r) => ops.push(Op::Removed(r)),
            Change::Class(_) => {}
        }
    }
    ops.extend(reliable.map(Op::Packet));
    ops.extend(unreliable.into_iter().map(Op::Packet));
    ops
}

/// Whether `r` replicates to `player`'s client where it stands: in the
/// tree, in no server-only service, in no other player's `PlayerGui`.
fn in_scope(dom: &WeakDom, r: Ref, player: Ref) -> bool {
    if !dom.in_tree(r) {
        return false;
    }
    let mut at = r;
    loop {
        let Some(instance) = dom.get(at) else {
            return false;
        };
        let parent = dom.parent(at);
        if !in_scope_under(instance, parent, player) {
            return false;
        }
        match parent {
            Some(parent) => at = parent,
            None => return true,
        }
    }
}

/// [`in_scope`] for an instance whose `parent`, when it has one, is.
fn in_scope_under(instance: &rbx_dom::Instance, parent: Option<Ref>, player: Ref) -> bool {
    match parent {
        None => !SERVER_ONLY.contains(&instance.class()),
        Some(parent) => instance.class() != "PlayerGui" || parent == player,
    }
}

/// Whether `name` is a `FaceControls` channel, which never replicates
/// (<https://create.roblox.com/docs/reference/engine/classes/FaceControls>
/// tags each `NotReplicated`; Studio 0.751: a client reads 0 where the
/// server wrote `JawDrop`): a face is posed where it is seen.
fn face_channel(class: &str, name: &str) -> bool {
    class == "FaceControls"
        && rbx_animation::facs::REGIONS
            .iter()
            .any(|(_, channels)| channels.contains(&name))
}

/// Instances a client keeps its own of: the server's cameras.
fn replicates_not(dom: &WeakDom, r: Ref) -> bool {
    dom.get(r).is_some_and(|i| i.class() == "Camera")
}

/// What a client has before the place arrives: the services with their
/// properties, `ReplicatedFirst`'s contents, and its own `Player` (bare
/// but for its `PlayerGui`): a ReplicatedFirst script finds `LocalPlayer`
/// there.
fn first_view(server: &WeakDom, player: Ref) -> WeakDom {
    let mut dom = server.clone();
    let unparented: Vec<Ref> = dom.unparented_refs().collect();
    for r in unparented {
        dom.remove(r);
    }
    for root in dom.root_refs().to_vec() {
        let keep = dom
            .get(root)
            .is_some_and(|i| i.class() == "ReplicatedFirst");
        if keep {
            continue;
        }
        for child in dom
            .get(root)
            .map(|i| i.children().to_vec())
            .unwrap_or_default()
        {
            if child != player {
                dom.remove(child);
            }
        }
    }
    // Its `PlayerGui` is there too, empty (Studio 0.751: a ReplicatedFirst
    // script's first line finds it, for its loading screen).
    for child in dom
        .get(player)
        .map(|i| i.children().to_vec())
        .unwrap_or_default()
    {
        let gui = dom.get(child).is_some_and(|i| i.class() == "PlayerGui");
        let under = match gui {
            true => dom.get(child).map(|i| i.children().to_vec()),
            false => Some(vec![child]),
        };
        for r in under.unwrap_or_default() {
            dom.remove(r);
        }
    }
    dom.take_changes();
    dom
}

/// Keeps the area around `at` until `until`: a focus that stands still
/// is one area, not one more every look (each area is measured against
/// every unit of the place).
fn keep_area(recent: &mut Vec<([f32; 3], u64)>, at: [f32; 3], until: u64) {
    match recent.iter_mut().find(|(p, _)| *p == at) {
        Some((_, kept)) => *kept = (*kept).max(until),
        None => recent.push((at, until)),
    }
}

#[cfg(test)]
mod scope_tests {
    use super::*;

    /// A join asks this of a whole place, going down it.
    #[test]
    fn what_a_client_gets_is_the_same_asked_from_the_top_or_from_each() {
        let mut dom = WeakDom::new();
        let players = dom.new_instance("Players", "Players", None);
        let me = dom.new_instance("Player", "Me", Some(players));
        let other = dom.new_instance("Player", "Other", Some(players));
        let mut tops = vec![players];
        for class in ["Workspace", "ServerStorage", "ServerScriptService"] {
            tops.push(dom.new_instance(class, class, None));
        }
        for under in [me, other, tops[1], tops[2], tops[3]] {
            let gui = dom.new_instance("PlayerGui", "PlayerGui", Some(under));
            let folder = dom.new_instance("Folder", "Folder", Some(gui));
            dom.new_instance("Part", "Part", Some(folder));
        }
        let mut all = tops.clone();
        let mut down = HashSet::default();
        let mut at = 0;
        while let Some(&r) = all.get(at) {
            let instance = dom.get(r).unwrap();
            let parent = dom.parent(r);
            if parent.is_none_or(|p| down.contains(&p)) && in_scope_under(instance, parent, me) {
                down.insert(r);
            }
            all.extend(instance.children());
            at += 1;
        }
        for r in all {
            assert_eq!(in_scope(&dom, r, me), down.contains(&r), "{r:?}");
        }
    }
}
