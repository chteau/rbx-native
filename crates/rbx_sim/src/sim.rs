//! The frame loop: scripts and physics stepped together.

use std::cell::{Ref as CellRef, RefCell};
use std::rc::Rc;

use rbx_dom::{Change, Ref, Variant, WeakDom};
use rbx_lua::server::{Event, Physics, ServerVm};
use rbx_lua::Output;
use rbx_reflection::ReflectionDatabase;
use rustc_hash::FxHashSet as HashSet;

use crate::animation::TrackOp;
use crate::humanoid::State;
use crate::input::{Input, Inputs, MouseBehavior};
use crate::physics::{Bridge, Drive, Shared, Touch, World, PHYSICS_HZ};

/// A part as the peer simulating it left it this frame.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Placed {
    pub part: Ref,
    pub cframe: rbx_dom::CFrameData,
    pub linear: rbx_dom::Vector3Data,
    pub angular: rbx_dom::Vector3Data,
}
use crate::players::{Avatars, Due};
use crate::scripts;
use crate::snap;

mod authority;
mod selling;

/// Which side of the game a simulation plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// The server: server scripts, every player's character.
    Server,
    /// Server and client in one VM (both kinds of script run), with no
    /// replication: what the coverage probe uses.
    Solo,
    /// One player's client, fed by a [`crate::Session`]'s server.
    Client,
}

/// Frames a second, Roblox's server rate.
pub const FRAME_HZ: f64 = 60.0;

const DEFAULT_GRAVITY: f64 = 196.2;
const DEFAULT_FALLEN_HEIGHT: f64 = -500.0;

/// The joints the world has yet to build, for [`Simulation::late_along`].
#[derive(Default)]
struct Late {
    /// How much was new when these were looked for.
    new: (usize, usize),
    joints: Vec<Ref>,
    /// The built assemblies they join something to.
    on: HashSet<usize>,
}

/// Property writes that change what physics is built from.
const STRUCTURAL: &[&str] = &[
    "Size",
    "size",
    "Shape",
    "shape",
    "Anchored",
    "CanCollide",
    "CanTouch",
    "Massless",
    "Material",
    "MaterialVariant",
    "MaterialVariantSerialized",
    "CustomPhysicalProperties",
    "CollisionGroup",
    "CollisionGroupId",
    "Part0",
    "Part1",
    "Part0Internal",
    "Part1Internal",
    "Attachment0",
    "Attachment1",
    "Enabled",
    // `WeldConstraint.Enabled`, as files and scripts save it.
    "State",
];

/// A place running headless.
pub struct Simulation {
    dom: Rc<RefCell<WeakDom>>,
    db: &'static ReflectionDatabase,
    vm: ServerVm,
    world: World,
    shared: Rc<RefCell<Shared>>,
    frame: u64,
    dirty: bool,
    /// The collision groups the world was last built with: a script
    /// changing which groups collide rebuilds it.
    built_groups: rbx_lua::server::CollisionGroups,
    /// Roots added under Workspace, and parts and joints taken out of it,
    /// since the last build: unless `dirty`, the world takes just those.
    added: Vec<Ref>,
    removed: Vec<Ref>,
    /// Built parts whose shape or surface changed: their assemblies are
    /// built again.
    refit: Vec<Ref>,
    /// Joints whose parts changed: only the assemblies they join or
    /// joined are built again.
    rejoined: Vec<Ref>,
    /// Joints that came or hold their parts another way since the last
    /// changes were applied: they pull them together (`snap.rs`).
    pulling: Vec<Ref>,
    /// Parts of assemblies placed since the last step where another peer has
    /// a say (see [`Self::follows`]).
    placed: HashSet<Ref>,
    /// The assemblies that lost a joint or a part the world still has them
    /// with, until it is built again.
    parting: HashSet<usize>,
    /// Where the parts moved in those went.
    parted: rustc_hash::FxHashMap<Ref, rbx_dom::CFrameData>,
    /// Those the world hasn't built yet: a part moved until then left
    /// behind what they hold.
    unbuilt_joints: Vec<Ref>,
    late: Late,
    /// Constraints whose attachments or switches changed: built again
    /// on their own.
    rerig: Vec<Ref>,
    /// How many times the whole world was built again.
    full_rebuilds: u64,
    output: Output,
    /// Our own interface, on a client that has it.
    own: Option<crate::own::Running>,
    /// Changes kept for [`Simulation::take_view_changes`], once watched.
    view_changes: Option<Vec<Change>>,
    /// The same, kept for a recording's frame hashes.
    traced: Option<Vec<Change>>,
    paths: crate::replay::PathBook,
    /// While a replicated tree arrives: the roots whose scripts start once
    /// all of it is here (see [`Simulation::hold_scripts`]).
    held_scripts: Option<Vec<Ref>>,
    /// Play (local): the local client's input, `None` for a server-only run.
    inputs: Option<Inputs>,
    role: Role,
    /// Logged changes with their DOM mutation number, for a session to
    /// replicate; `None` outside one.
    stream: Option<Vec<(u64, Change)>>,
    /// Parts another peer simulates that a script here moved.
    overruled: Vec<Ref>,
    /// What the last step cost (see [`Simulation::take_costs`]).
    costs: crate::profile::Costs,
    /// See [`Simulation::set_pacing`].
    pacing: Pacing,
    /// The tape of a run whose clocks move with its frames, see
    /// [`Simulation::set_stepped_clock`].
    stepped: Option<rbx_lua::tape::Tape>,
    /// How long the last frame lasted, when it overran.
    overran: Option<f64>,
    /// What the session's other peers took between this one's last step
    /// and this one, under wall clock pacing: a frame lasts the whole
    /// session's step, not this peer's share of it (see
    /// [`crate::Session::step`]).
    pub(crate) others: std::time::Duration,
    /// How long this peer's own last step took.
    pub(crate) last_wall: std::time::Duration,
    /// The fraction of a frame an overrun left over, so frames of 25 ms
    /// move the world 25 ms each on average, not 1/60 s or 2/60 s.
    owed: f64,
    /// `leaderstats` values renamed after they arrived (a server script's
    /// `Instance.new(class, folder)` then `.Name =`): the player list sorts
    /// those by name (live probe: Delta, Bravo, Charlie, Alpha made that
    /// way show Alpha, Bravo, Charlie, Delta).
    pub(crate) renamed_stats: HashSet<Ref>,
    /// The locales the place's tables translate to, and the frame they
    /// were last read (once a second: they rarely change, and reading
    /// them parses every table).
    locales: (Option<u64>, Vec<String>),
    /// Server Authority: the camera yaws players' inputs turn their
    /// characters to this frame (see [`crate::authority::Steer`]).
    facing: Vec<(Ref, f64)>,
    /// Replaying a frame after a misprediction: no joins, respawns or
    /// touches, only physics.
    resimulating: bool,
    /// A Server Authority client's recent frames.
    predictor: crate::authority::Predictor,
    /// A Server Authority client's inputs as its simulation phase left
    /// them this frame: what the server runs the frame with.
    ran: crate::authority::Inputs,
    /// What a Server Authority server's bound functions made, by stitch
    /// id, not yet sent to its clients.
    created: Vec<(u64, Ref)>,
    /// How far a Server Authority client predicts around its character.
    radius: crate::authority::Radius,
}

/// The most frames the world catches up after a frame that overran.
const CATCH_UP: u64 = 3;

/// How long a frame is, which the step after it reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pacing {
    /// Every frame is 1/60 s: headless runs.
    #[default]
    Fixed,
    /// A frame lasts as long as it took, as in the editor.
    Wall,
    /// A frame lasts as long as its Luau ran, at least 1/60 s: a script
    /// that overruns stretches it as on a real server, while the engine's
    /// own cost (a loaded machine) doesn't, so a test's verdict can't
    /// depend on what else the machine is doing.
    Scripts,
}

impl Simulation {
    pub fn new(dom: WeakDom) -> Result<Self, String> {
        let db = ReflectionDatabase::shared();
        let dom = Rc::new(RefCell::new(dom));
        dom.borrow_mut().take_changes();
        let shared = Rc::new(RefCell::new(Shared::default()));
        let vm = ServerVm::new(dom.clone(), db.clone(), Rc::new(Bridge(shared.clone())))
            .map_err(|err| err.to_string())?;
        shared
            .borrow_mut()
            .connect(dom.clone(), db, vm.collision_groups());
        Ok(Simulation {
            dom,
            db,
            vm,
            world: World::new(shared.clone()),
            shared,
            frame: 0,
            dirty: true,
            built_groups: Default::default(),
            added: Vec::new(),
            removed: Vec::new(),
            refit: Vec::new(),
            rejoined: Vec::new(),
            pulling: Vec::new(),
            placed: HashSet::default(),
            parting: HashSet::default(),
            parted: rustc_hash::FxHashMap::default(),
            unbuilt_joints: Vec::new(),
            late: Late::default(),
            rerig: Vec::new(),
            full_rebuilds: 0,
            output: Output::default(),
            own: None,
            view_changes: None,
            traced: None,
            paths: Default::default(),
            held_scripts: None,
            inputs: None,
            role: Role::Server,
            stream: None,
            overruled: Vec::new(),
            costs: Default::default(),
            pacing: Pacing::Fixed,
            stepped: None,
            overran: None,
            others: std::time::Duration::ZERO,
            last_wall: std::time::Duration::ZERO,
            owed: 0.0,
            renamed_stats: HashSet::default(),
            locales: (None, Vec::new()),
            facing: Vec::new(),
            resimulating: false,
            predictor: Default::default(),
            ran: Default::default(),
            created: Vec::new(),
            radius: Default::default(),
        })
    }

    /// What the steps since the last call cost: time in Luau and physics,
    /// the whole steps, and the `debug.profilebegin` scopes that closed.
    pub fn take_costs(&mut self) -> crate::profile::Costs {
        let mut costs = std::mem::take(&mut self.costs);
        let profiler = self.vm.profiler();
        let mut profiler = profiler.borrow_mut();
        costs.script = profiler.take_script_time();
        costs.labels = profiler.take_labels();
        costs
    }

    /// This peer's ScriptProfiler and memory categories.
    pub fn profiler(&self) -> std::rc::Rc<std::cell::RefCell<rbx_lua::profiler::Profiler>> {
        self.vm.profiler()
    }

    /// The Lua heap of this peer's scripts, in bytes.
    pub fn heap_bytes(&self) -> usize {
        self.vm.heap_bytes()
    }

    /// Keeps the leak finder tracking this peer for another second.
    pub fn keep_leak_tracking(&self) {
        self.vm.leak_keep_alive();
    }

    /// A leak finder sample of this peer, taken now.
    pub fn leak_sample(&self) -> rbx_lua::leaks::Sample {
        self.vm.leak_sample()
    }

    /// This peer's leak finder samples, once it was ever tracked.
    pub fn leak_tracker(&self) -> Option<std::rc::Rc<std::cell::RefCell<rbx_lua::leaks::Tracker>>> {
        self.vm.leak_tracker()
    }

    pub fn role(&self) -> Role {
        self.role
    }

    /// See [`rbx_lua::server::ServerVm::set_script_timeout`].
    pub fn set_script_timeout(&mut self, timeout: std::time::Duration) {
        self.vm.set_script_timeout(timeout);
    }

    /// Server and client in one VM, with no replication: both kinds of
    /// script run and the client services exist. Call before
    /// [`Simulation::start`].
    pub fn set_client(&mut self) {
        self.role = Role::Solo;
        self.client_services();
    }

    /// Makes this the client of local player number `index`: client
    /// scripts only, its own camera and input, `game:IsLoaded()` false
    /// until [`Simulation::set_loaded`], and instances it makes numbered
    /// apart from the server's.
    pub(crate) fn make_client(&mut self, index: usize, player: Ref) {
        self.role = Role::Client;
        {
            let mut shared = self.shared.borrow_mut();
            shared.players.client = true;
            shared.players.local = Some(player);
            shared.ownership.client = true;
            shared.animations.record = true;
        }
        self.dom
            .borrow_mut()
            .raise_next_ref(crate::ownership::client_refs(index));
        self.vm.set_loaded(false);
        self.client_services();
    }

    /// The server of a session: changes and track operations are kept
    /// for replication.
    pub(crate) fn make_server(&mut self) {
        self.stream = Some(Vec::new());
        self.shared.borrow_mut().animations.record = true;
    }

    fn client_services(&mut self) {
        self.vm.set_client(true);
        {
            let mut dom = self.dom.borrow_mut();
            crate::input::client_camera(&mut dom, self.db);
            let uis = crate::input::service(&mut dom, "UserInputService");
            // The docs' defaults, which the reflection database lacks.
            for (key, value) in [
                ("MouseDeltaSensitivity", Variant::Float32(1.0)),
                ("MouseIconEnabled", Variant::Bool(true)),
            ] {
                if dom
                    .get(uis)
                    .is_some_and(|i| !i.properties().contains_key(key))
                {
                    let _ = dom.set_property(uis, key, value);
                }
            }
            crate::input::service(&mut dom, "ContextActionService");
        }
        self.inputs = Some(Inputs::default());
        let edits = self.dom.borrow_mut().take_changes();
        self.apply(edits);
    }

    /// Queues what the player did, for the next frame.
    pub fn input(&mut self, input: Input) {
        if let Some(inputs) = &mut self.inputs {
            inputs.pending.push(input);
        }
    }

    /// What `UserInputService.MouseBehavior` asks of the mouse.
    pub fn mouse_behavior(&self) -> MouseBehavior {
        crate::input::mouse_behavior(&self.dom.borrow())
    }

    /// Where the client's camera is (`Workspace.CurrentCamera`'s `CFrame`)
    /// and its field of view in degrees.
    pub fn camera(&self) -> Option<(rbx_dom::CFrameData, f32)> {
        crate::input::camera(&self.dom.borrow())
    }

    /// The client's part of a frame, after the server's: the frame's input
    /// to the game, then the render step (where the camera scripts move
    /// the camera). Roblox runs it ahead of the next frame's simulation;
    /// the order is the same.
    fn client_frame(&mut self, dt: f64) {
        let Some(mut inputs) = self.inputs.take() else {
            return;
        };
        let changes = self.vm.input_frame();
        self.apply(changes);
        let uis = crate::input::service(&mut self.dom.borrow_mut(), "UserInputService");
        let now = self.time();
        let sent = self.vm.take_virtual_input();
        inputs.pending.extend(crate::input::from_virtual(sent));
        for input in inputs.take_pending() {
            if let Input::Gamepad { pad, connected } = input {
                let changes = self.vm.gamepad(uis, pad, connected);
                self.apply(changes);
                continue;
            }
            if let Input::Text { .. } = input {
                // Only a focused TextBox reads it, and Roblox has no
                // `InputObject` for it.
                let handled = {
                    let dom = self.dom.borrow();
                    let mut shared = self.shared.borrow_mut();
                    shared.gui.input(&dom, self.db, &input, uis, uis)
                };
                self.gui_steps(handled.after);
                continue;
            }
            let written = inputs.write(&mut self.dom.borrow_mut(), self.db, &input);
            let Some(written) = written else {
                continue;
            };
            let object = written.object;
            let handled = {
                let dom = self.dom.borrow();
                self.shared
                    .borrow_mut()
                    .gui
                    .input(&dom, self.db, &input, object, uis)
            };
            self.gui_steps(handled.before);
            let changes =
                self.vm
                    .input_with(object, uis, written.signal, written.also, handled.processed);
            self.apply(changes);
            self.gui_steps(handled.after);
            if let Input::Wheel { notches } = input {
                use rbx_lua::server::Arg;
                let args = vec![
                    Arg::Number(f64::from(notches)),
                    Arg::Vector2([0.0, 0.0]),
                    Arg::Number(0.0),
                    Arg::Bool(handled.processed),
                ];
                self.fire_signal(uis, "PointerAction", args);
            }
            if let Input::Touch {
                id,
                position,
                phase,
            } = input
            {
                let target = self.shared.borrow().gui.touch_target(position);
                let at = [position[0], position[1] - crate::gui::TOPBAR_INSET];
                let gestures = inputs
                    .touches
                    .touch(id, phase, at, now, target, handled.processed);
                self.fire_gestures(uis, gestures);
            }
            if handled.processed {
                continue;
            }
            self.tool_input(&input);
            if matches!(&input, Input::Key { code, down: true } if code == "Space") {
                let changes = self.vm.fire(Event::Signal {
                    owner: uis,
                    name: "JumpRequest".into(),
                    args: Vec::new(),
                });
                self.apply(changes);
            }
        }
        let gestures = inputs.touches.tick(now);
        self.fire_gestures(uis, gestures);
        self.inputs = Some(inputs);
        // The hotbar keeps each tool's slot from when it first came.
        let player = self.shared.borrow().players.local;
        if let Some(player) = player {
            let dom = self.dom.borrow();
            self.shared.borrow_mut().tools.hotbar(&dom, player);
        }
        self.own_frame();
        let changes = self.vm.render_step(dt);
        self.apply(changes);
        // Roblox animates after the render step, then draws: the joints'
        // `C0`/`C1` scripts set there hold, their `Transform` gives way to
        // the animators', or to what `PreSimulation` laid over it. The view
        // poses from the `Transform`s it has, so those scripts wrote follow
        // there too.
        let own = self.played();
        let scripted: Vec<Ref> = {
            let mut dom = self.dom.borrow_mut();
            let shared = self.shared.borrow();
            shared.animations.repose(&mut dom, own);
            let scripted = shared.animations.scripted.iter().copied();
            scripted.filter(|r| dom.get(*r).is_some()).collect()
        };
        if let Some(kept) = self.view_changes.as_mut() {
            kept.extend(scripted.into_iter().map(|referent| Change::Property {
                referent,
                name: "Transform".to_string(),
            }));
        }
        self.lay_out_rigs(false);
        self.collect_output();
    }

    /// Lays animated rigs out through their joints (see
    /// [`crate::animation::lay_out`]): limbs and what they wear. The view's
    /// copy follows them; the replay trace leaves them out, it hashes what
    /// physics moved. `stepped`: right after a step, so bodies and DOM agree.
    fn lay_out_rigs(&mut self, stepped: bool) {
        let laid = stepped.then(|| self.world.lay_anew());
        let posed = crate::animation::lay_out(
            &mut self.dom.borrow_mut(),
            &self.shared.borrow().animations,
            laid,
        );
        self.shared.borrow_mut().moved.extend(posed.iter().copied());
        if let Some(kept) = self.view_changes.as_mut() {
            kept.extend(posed.into_iter().map(|referent| Change::Property {
                referent,
                name: "CFrame".to_string(),
            }));
        }
    }

    /// Lays out the local player's `PlayerGui` (its objects'
    /// `AbsolutePosition` and `AbsoluteSize`, the camera's `ViewportSize`)
    /// and fires what changed.
    fn gui_layout(&mut self) {
        let player = self.shared.borrow().players.local;
        {
            let mut dom = self.dom.borrow_mut();
            let mut shared = self.shared.borrow_mut();
            let viewport = shared.gui.viewport;
            crate::input::set_viewport(&mut dom, viewport);
            let root = player.and_then(|p| {
                dom.get(p)?
                    .children()
                    .iter()
                    .copied()
                    .find(|c| dom.get(*c).is_some_and(|i| i.class() == "PlayerGui"))
            });
            if let Some(root) = root {
                shared.gui.add_core_screens(&mut dom, root);
                shared.gui.relayout(&mut dom, self.db, root);
            }
            let core = self.own.is_some().then(|| {
                let mut roots = dom.root_refs().iter().copied();
                roots.find(|r| dom.get(*r).is_some_and(|i| i.class() == "CoreGui"))
            });
            if let Some(core) = core.flatten() {
                shared.gui.relayout_core(&mut dom, self.db, core);
            }
        }
        self.flush();
    }

    /// A key or click the game left: the hotbar's number keys, Backspace,
    /// a tool's activation.
    fn tool_input(&mut self, input: &Input) {
        let Some(player) = self.shared.borrow().players.local else {
            return;
        };
        let fire = {
            let mut dom = self.dom.borrow_mut();
            let mut shared = self.shared.borrow_mut();
            let shown = shared.gui.core_enabled("Backpack");
            shared.tools.input(&mut dom, self.db, player, input, shown)
        };
        self.flush();
        for (owner, name, args) in fire {
            self.fire_signal(owner, &name, args);
        }
    }

    /// Parts another peer simulates that a script here moved since the
    /// last call.
    pub(crate) fn take_overruled(&mut self) -> Vec<Ref> {
        std::mem::take(&mut self.overruled)
    }

    /// Players a script kicked since the last call, with the message.
    pub(crate) fn take_kicked(&mut self) -> Vec<(Ref, String)> {
        std::mem::take(&mut self.shared.borrow_mut().players.kicked)
    }

    /// A player leaves the server: `PlayerRemoving`, then their character
    /// and the player go.
    pub(crate) fn remove_player(&mut self, player: Ref) {
        self.player_removing(player);
        let character = crate::humanoid::reference(&self.dom.borrow(), player, "Character");
        if let Some(character) = character {
            self.destroy(character);
        }
        self.drop_player(player);
    }

    /// The server's half of Studio's Stop, as measured there:
    /// `PlayerRemoving` for each of `players` with their characters still
    /// in Workspace, then `BindToClose` starting with them still in
    /// `Players`; then the clients go, each character taken out of the
    /// world (parented to nil, not destroyed: a script still holding it
    /// finds its parts), while the callbacks run on to the end.
    pub fn close_with(&mut self, players: &[Ref]) {
        for &player in players {
            self.player_removing(player);
        }
        let changes = self.vm.close();
        self.apply(changes);
        for &player in players {
            let character = crate::humanoid::reference(&self.dom.borrow(), player, "Character");
            if let Some(character) = character {
                let changes = self.vm.unparent(character);
                self.apply(changes);
            }
            self.drop_player(player);
        }
        self.finish_close();
    }

    /// The player's chat sources and the `Player` itself, gone.
    fn drop_player(&mut self, player: Ref) {
        let user_id = match self
            .dom
            .borrow()
            .get(player)
            .and_then(|i| i.properties().get("UserId"))
        {
            Some(Variant::Int64(id)) => Some(*id),
            _ => None,
        };
        let sources =
            user_id.map_or_else(Vec::new, |id| crate::chat::sources(&self.dom.borrow(), id));
        for source in sources {
            self.destroy(source);
        }
        if self.dom.borrow().get(player).is_some() {
            self.destroy(player);
        }
        self.shared
            .borrow_mut()
            .players
            .members
            .retain(|m| m.player != player);
    }

    /// `Players.PlayerRemoving` for `player`, who stays, character and all,
    /// until removed.
    pub(crate) fn player_removing(&mut self, player: Ref) {
        let players = self.dom.borrow().parent(player);
        if let Some(players) = players {
            self.fire_signal(
                players,
                "PlayerRemoving",
                vec![rbx_lua::server::Arg::Instance(player)],
            );
        }
    }

    /// A client's tool moves and activations since the last call, for the
    /// server.
    pub(crate) fn take_tool_ops(&mut self) -> Vec<crate::tools::ClientOp> {
        std::mem::take(&mut self.shared.borrow_mut().tools.ops)
    }

    /// Marks a client applying the server's frame (its tool moves are the
    /// server's, not the player's).
    pub(crate) fn set_remote(&mut self, remote: bool) {
        self.shared.borrow_mut().tools.remote = remote;
    }

    /// What `player`'s client did with its tools, on the server.
    pub(crate) fn apply_tool_ops(&mut self, player: Ref, ops: Vec<crate::tools::ClientOp>) {
        for op in ops {
            match op {
                crate::tools::ClientOp::Move(tool, parent) => {
                    let allowed = {
                        let dom = self.dom.borrow();
                        crate::tools::allowed(&dom, self.db, player, tool, parent)
                    };
                    if allowed {
                        self.dom.borrow_mut().set_parent(tool, parent);
                        self.flush();
                    }
                }
                crate::tools::ClientOp::Activate(tool, on) => {
                    let name = if on { "Activated" } else { "Deactivated" };
                    self.fire_signal(tool, name, Vec::new());
                }
                crate::tools::ClientOp::Reset(humanoid) => {
                    let mine = {
                        let dom = self.dom.borrow();
                        let character = crate::humanoid::reference(&dom, player, "Character");
                        character.is_some() && dom.parent(humanoid) == character
                    };
                    if mine {
                        crate::humanoid::set(
                            &mut self.dom.borrow_mut(),
                            self.db,
                            humanoid,
                            "Health",
                            Variant::Float32(0.0),
                        );
                        self.flush();
                    }
                }
                crate::tools::ClientOp::MoveToFinished(humanoid, reached) => {
                    let owned = self
                        .dom
                        .borrow()
                        .get(humanoid)
                        .is_some_and(|i| i.class() == "Humanoid");
                    if owned {
                        self.fire_signal(
                            humanoid,
                            "MoveToFinished",
                            vec![rbx_lua::server::Arg::Bool(reached)],
                        );
                    }
                }
                crate::tools::ClientOp::Sound(sound, playing) => {
                    let replicates = {
                        let dom = self.dom.borrow();
                        dom.get(sound).is_some_and(|i| i.class() == "Sound")
                            && crate::sound::replicates(&dom, self.db)
                    };
                    if replicates {
                        self.shared.borrow_mut().sounds.client_played(
                            &mut self.dom.borrow_mut(),
                            sound,
                            playing,
                        );
                        self.flush();
                    }
                }
            }
        }
    }

    /// What the default core GUI shows now (see [`crate::gui::CoreGui`]);
    /// the notifications are handed over once.
    pub fn core_gui(&mut self) -> crate::gui::CoreGui {
        let mut core = self.core_parts(true);
        if self.own.is_some() {
            // Ours shows these itself.
            core.topbar = false;
            core.health = None;
            core.hotbar = None;
            core.players = None;
            core.emotes = None;
            core.own = true;
            core.asked = self.take_own_requests();
        }
        core
    }

    /// Gives this peer's scripts `rbxnative`, and a client our interface.
    pub(crate) fn start_own(&mut self, own: &crate::own::Own) {
        let client = self.role == Role::Client;
        if client {
            self.own = Some(Default::default());
        }
        let entry = if client { "Client" } else { "Server" };
        let changes = self.vm.start_own(crate::own::SOURCES, entry, &own.setup());
        self.apply(changes);
    }

    /// Whether our interface is over this client's game.
    pub(crate) fn has_own(&self) -> bool {
        self.own.is_some()
    }

    /// What the player asked of the host through our interface since the
    /// last call.
    pub fn take_own_requests(&mut self) -> Vec<crate::own::HostRequest> {
        let own = self.own.as_mut();
        own.map(|own| std::mem::take(&mut own.asked))
            .unwrap_or_default()
    }

    /// What `rbxnative` asks of the program the server runs in
    /// (`own/Doorman.luau`), since the last call.
    pub(crate) fn take_server_requests(&mut self) -> Vec<rbx_lua::server::CoreRequest> {
        self.vm.take_core_requests()
    }

    /// Hands the server's `rbxnative` what its program has to say.
    pub(crate) fn tell_server(&mut self, said: &serde_json::Value) {
        let changes = self.vm.core_state(said);
        self.apply(changes);
    }

    /// Where the game stands with others, for our interface: what
    /// `own/Multiplayer.luau` reads.
    pub fn set_together(&mut self, together: serde_json::Value) {
        if let Some(own) = &mut self.own {
            own.together = together;
        }
    }

    /// Our interface's part of a frame: what it asked for is done, then it
    /// hears what is new.
    fn own_frame(&mut self) {
        use crate::own::Do;
        let Some(mut own) = self.own.take() else {
            return;
        };
        for request in self.vm.take_core_requests() {
            let settings = self.vm.user_settings();
            match crate::own::sort(&request, &settings, &mut own.asked) {
                Do::Nothing => {}
                Do::Menu(open) => {
                    self.shared.borrow_mut().gui.modal = open;
                    self.set_menu_open(open);
                }
                Do::Reset => self.reset_character(),
                Do::Equip(slot) => {
                    if let Some(code) = crate::tools::NUMBER_KEYS.get(slot) {
                        self.tool_input(&Input::Key {
                            code: (*code).into(),
                            down: true,
                        });
                    }
                }
                Do::Emote(slot) => self.play_emote(slot),
                Do::Settings(settings) => self.set_user_settings(settings),
            }
        }
        let core = self.core_parts(false);
        let mut state = crate::own::state(&core, &self.vm.user_settings());
        if !own.together.is_null() {
            state["together"] = own.together.clone();
        }
        if !own.selling.is_null() {
            state["selling"] = own.selling.clone();
        }
        let news = own.tell(&state);
        let notices: Vec<_> = core
            .notifications
            .iter()
            .map(|(title, text)| serde_json::json!({ "title": title, "text": text }))
            .collect();
        if news || !notices.is_empty() {
            state["notices"] = notices.into();
            let changes = self.vm.core_state(&state);
            self.apply(changes);
        }
        self.own = Some(own);
    }

    /// `scene`: with what stands in the world too, the heads and the labels.
    fn core_parts(&mut self, scene: bool) -> crate::gui::CoreGui {
        let local = self.shared.borrow().players.local;
        let mut core = {
            let gui = &mut self.shared.borrow_mut().gui;
            crate::gui::CoreGui {
                notifications: std::mem::take(&mut gui.notifications),
                loading_screen_removed: gui.loading_screen_removed,
                ..Default::default()
            }
        };
        let Some(player) = local else {
            return core;
        };
        let (health, backpack, list) = {
            let mut shared = self.shared.borrow_mut();
            let shared = &mut *shared;
            if let Some(id) = shared.gui.emote_loading {
                match shared.animations.loaded(id) {
                    Some(true) => shared.gui.emote_loading = None,
                    Some(false) => {
                        shared.gui.emote_loading = None;
                        shared
                            .gui
                            .emote_failures
                            .push(crate::emotes::EmoteFailure::Unavailable);
                    }
                    None => {}
                }
            }
            let gui = &mut shared.gui;
            core.emote_failures = std::mem::take(&mut gui.emote_failures);
            core.typing = gui.focus.is_some();
            core.topbar = !gui.core_flag("TopbarEnabled", false);
            core.chat =
                core.topbar && gui.core_enabled("Chat") && !gui.core_flag("ChatActive", false);
            core.chat_bar = core.chat && !gui.core_flag("ChatBarDisabled", true);
            (
                core.topbar && gui.core_enabled("Health"),
                core.topbar && gui.core_enabled("Backpack"),
                core.topbar && gui.core_enabled("PlayerList"),
            )
        };
        if backpack {
            core.hotbar = Some(self.hotbar());
        }
        let dom = self.dom.borrow();
        if let Some(p) = dom.get(player) {
            let read = |name: &str| self.db.stored_or_default(p, name).map(|(_, v)| v.clone());
            core.dev_camera_mode = match read("DevComputerCameraMode") {
                Some(Variant::Enum(v)) => v,
                _ => 0,
            };
            core.dev_movement_mode = match read("DevComputerMovementMode") {
                Some(Variant::Enum(v)) => v,
                _ => 0,
            };
            core.mouse_lock_off = matches!(read("DevEnableMouseLock"), Some(Variant::Bool(false)));
        }
        if self.locales.0.is_none_or(|at| self.frame >= at + 60) {
            self.locales = (Some(self.frame), crate::gui::locales(&dom));
        }
        core.locales.clone_from(&self.locales.1);
        let humanoid = crate::humanoid::reference(&dom, player, "Character").and_then(|c| {
            dom.get(c)?
                .children()
                .iter()
                .copied()
                .find(|h| dom.get(*h).is_some_and(|i| i.class() == "Humanoid"))
        });
        let (emotes_on, emotes_open) = {
            let gui = &self.shared.borrow().gui;
            (gui.core_enabled("EmotesMenu"), gui.emotes_open)
        };
        if core.topbar && emotes_on {
            let description = humanoid.and_then(|h| {
                dom.get(h)?.children().iter().copied().find(|d| {
                    dom.get(*d)
                        .is_some_and(|i| i.class() == "HumanoidDescription")
                })
            });
            core.emotes = Some(crate::emotes::EmotesMenu {
                open: emotes_open,
                slots: description
                    .map(|d| crate::emotes::slots(&dom, d))
                    .unwrap_or_default(),
            });
        }
        if health {
            core.health = humanoid.map(|h| {
                (
                    crate::humanoid::number(&dom, self.db, h, "Health"),
                    crate::humanoid::number(&dom, self.db, h, "MaxHealth"),
                )
            });
        }
        if let Some((camera, _)) = crate::input::camera(&dom).filter(|_| scene) {
            use rbx_lua::server::Physics as _;
            let bridge = Bridge(self.shared.clone());
            let eye = [camera.position.x, camera.position.y, camera.position.z];
            let humanoids: Vec<Ref> = self
                .shared
                .borrow()
                .humanoids
                .found()
                .iter()
                .copied()
                .collect();
            core.labels = crate::gui::name_labels(
                &dom,
                self.db,
                humanoids,
                player,
                eye,
                &|from, to, parts| {
                    let filter = rbx_lua::server::QueryFilter {
                        parts,
                        under: Default::default(),
                        include: false,
                        respect_can_collide: false,
                        collision_group: "Default".into(),
                        max_parts: 0,
                        ignore_water: true,
                    };
                    let direction = [0, 1, 2].map(|i| f64::from(to[i] - from[i]));
                    bridge
                        .raycast(from.map(f64::from), direction, &filter)
                        .is_some()
                },
            );
        }
        core.can_reset = !matches!(
            self.shared.borrow().gui.reset_callback(),
            Some(rbx_lua::server::Arg::Bool(false))
        );
        let heads = if scene {
            crate::players::players_of(&dom)
        } else {
            Vec::new()
        };
        for p in heads {
            let head = crate::humanoid::reference(&dom, p, "Character").and_then(|c| {
                let head = dom
                    .get(c)?
                    .children()
                    .iter()
                    .copied()
                    .find(|h| dom.get(*h).is_some_and(|i| i.name() == "Head"))?;
                match dom.get(head)?.properties().get("CFrame") {
                    Some(Variant::CFrame(cf)) => {
                        Some([cf.position.x, cf.position.y, cf.position.z])
                    }
                    _ => None,
                }
            });
            let user_id = match dom.get(p).and_then(|i| i.properties().get("UserId")) {
                Some(Variant::Int64(id)) => *id,
                _ => 0,
            };
            if let Some(head) = head {
                core.heads.push((user_id, head));
            }
        }
        if list {
            let stats = |p: Ref| -> Vec<(String, String)> {
                let Some(folder) = dom.get(p).and_then(|i| {
                    i.children()
                        .iter()
                        .copied()
                        .find(|c| dom.get(*c).is_some_and(|f| f.name() == "leaderstats"))
                }) else {
                    return Vec::new();
                };
                // Added order, except that values renamed after they
                // arrived take their slots in name order; then a child
                // `Priority` NumberValue (higher first), an `IsPrimary`
                // BoolValue before all (leaderboard docs, M18 and leftovers
                // probes on a live server).
                let mut ranked: Vec<(bool, f64, String, String, bool)> = dom
                    .get(folder)
                    .map(|f| f.children().to_vec())
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|c| {
                        let i = dom.get(c)?;
                        // A value never written (or written back to its
                        // default) still shows its default: an IntValue's 0.
                        let value = self.db.stored_or_default(i, "Value").map(|(_, v)| v);
                        let text = stat_text(value)?;
                        let marker = |name: &str| {
                            i.children()
                                .iter()
                                .filter_map(|m| dom.get(*m))
                                .find(|m| m.name() == name)
                                .and_then(|m| m.properties().get("Value").cloned())
                        };
                        let primary = matches!(marker("IsPrimary"), Some(Variant::Bool(true)));
                        let priority = match marker("Priority") {
                            Some(Variant::Float64(v)) => v,
                            Some(Variant::Float32(v)) => f64::from(v),
                            _ => 0.0,
                        };
                        let renamed = self.renamed_stats.contains(&c);
                        Some((primary, priority, i.name().to_owned(), text, renamed))
                    })
                    .collect();
                let slots: Vec<usize> = (0..ranked.len()).filter(|&n| ranked[n].4).collect();
                let mut by_name: Vec<_> = slots.iter().map(|&n| ranked[n].clone()).collect();
                by_name.sort_by(|a, b| a.2.cmp(&b.2));
                for (slot, stat) in slots.into_iter().zip(by_name) {
                    ranked[slot] = stat;
                }
                ranked.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)));
                // The real list shows four stats at most (a six-stat probe).
                ranked.truncate(4);
                ranked
                    .into_iter()
                    .map(|(_, _, name, text, _)| (name, text))
                    .collect()
            };
            let all = crate::players::players_of(&dom);
            for p in &all {
                for (name, _) in stats(*p) {
                    if !core.stats.contains(&name) {
                        core.stats.push(name);
                    }
                }
            }
            let players =
                all.into_iter()
                    .filter_map(|p| {
                        let i = dom.get(p)?;
                        let mine = stats(p);
                        let values = core
                            .stats
                            .iter()
                            .map(|column| {
                                mine.iter()
                                    .find(|(n, _)| n == column)
                                    .map(|(_, v)| v.clone())
                                    .unwrap_or_default()
                            })
                            .collect();
                        let team = crate::humanoid::reference(&dom, p, "Team").and_then(|t| {
                            match dom.get(t)?.properties().get("TeamColor") {
                                Some(Variant::BrickColor(c)) => {
                                    rbx_dom::BrickColor::from_number(*c).map(|b| b.rgb)
                                }
                                _ => None,
                            }
                        });
                        let display_name = match i.properties().get("DisplayName") {
                            Some(Variant::String(d)) if !d.is_empty() => d.clone(),
                            _ => i.name().to_owned(),
                        };
                        Some(crate::gui::PlayerRow {
                            user_id: match i.properties().get("UserId") {
                                Some(Variant::Int64(id)) => *id,
                                _ => 0,
                            },
                            name: i.name().to_owned(),
                            display_name,
                            team,
                            stats: values,
                        })
                    })
                    .collect();
            core.players = Some(players);
        }
        core
    }

    /// Whether the Escape menu is up: `GuiService.MenuIsOpen`, which our
    /// camera reads to let the mouse go and stop turning while the player
    /// is busy with the menu, as Roblox's does.
    pub fn set_menu_open(&mut self, open: bool) {
        let mut dom = self.dom.borrow_mut();
        let gui = crate::input::service(&mut dom, "GuiService");
        let Some(instance) = dom.get(gui) else {
            return;
        };
        if instance.properties().get("MenuIsOpen") == Some(&rbx_dom::Variant::Bool(open)) {
            return;
        }
        let _ = dom.set_property(gui, "MenuIsOpen", rbx_dom::Variant::Bool(open));
        drop(dom);
        self.fire(Event::Signal {
            owner: gui,
            name: if open { "MenuOpened" } else { "MenuClosed" }.into(),
            args: Vec::new(),
        });
    }

    /// The emotes menu opened or closed on screen:
    /// `GuiService:GetEmotesMenuOpen()` follows.
    pub fn set_emotes_open(&mut self, open: bool) {
        self.shared.borrow_mut().gui.emotes_open = open;
    }

    /// The emotes menu's pick: the local character plays the emote in
    /// `slot`. An R6 character, or an emote that can't load, gets the
    /// menu's notice instead; a moving one just doesn't play it (all as the
    /// real client does).
    pub fn play_emote(&mut self, slot: u8) {
        let Some((_, Some(character))) = self.local_player() else {
            return;
        };
        let picked = {
            let dom = self.dom.borrow();
            let humanoid = dom.get(character).and_then(|c| {
                c.children()
                    .iter()
                    .copied()
                    .find(|h| dom.get(*h).is_some_and(|i| i.class() == "Humanoid"))
            });
            humanoid.and_then(|h| {
                let r15 = matches!(
                    self.db.stored_or_default(dom.get(h)?, "RigType"),
                    Some((_, Variant::Enum(1)))
                );
                let moving = crate::humanoid::vector(&dom, self.db, h, "MoveDirection")
                    .iter()
                    .any(|v| v.abs() > 1e-3);
                let description = dom.get(h)?.children().iter().copied().find(|d| {
                    dom.get(*d)
                        .is_some_and(|i| i.class() == "HumanoidDescription")
                })?;
                let emote = crate::emotes::slots(&dom, description)
                    .into_iter()
                    .find(|s| s.slot == slot)?;
                Some((h, r15, moving, emote))
            })
        };
        let Some((humanoid, r15, moving, emote)) = picked else {
            return;
        };
        if !r15 {
            let failure = crate::emotes::EmoteFailure::NotR15;
            self.shared.borrow_mut().gui.emote_failures.push(failure);
            return;
        }
        if moving {
            return;
        }
        self.shared.borrow_mut().gui.emote_loading = Some(emote.asset_id);
        let changes = self.vm.play_emote(humanoid, &emote.name);
        self.apply(changes);
        self.collect_output();
    }

    /// Play Here (see `Action::SpawnHere`): the next character spawned
    /// stands at `position` facing `look`, as Studio's Test Here puts it at
    /// its camera (measured: feet at the camera's position, facing its look
    /// turned flat; later respawns use the spawns again).
    pub fn spawn_here(&mut self, position: [f32; 3], look: [f32; 3]) {
        let [x, y, z] = position;
        // `players::put_on` only reads the back axis; a flat frame here.
        let len = (look[0] * look[0] + look[2] * look[2]).sqrt().max(1e-6);
        let (bx, bz) = (-look[0] / len, -look[2] / len);
        self.shared.borrow_mut().players.here = Some(rbx_dom::CFrameData {
            position: rbx_dom::Vector3Data { x, y, z },
            rotation: [bz, 0.0, bx, 0.0, 1.0, 0.0, -bx, 0.0, bz],
        });
    }

    /// The menu's Reset button: what `ResetButtonCallback` asks for, a
    /// `BindableEvent` fired, nothing when it's `false`, or by default the
    /// character's death (on the server, where health is kept).
    pub fn reset_character(&mut self) {
        let callback = self.shared.borrow().gui.reset_callback().cloned();
        match callback {
            Some(rbx_lua::server::Arg::Bool(false)) => {}
            Some(rbx_lua::server::Arg::Instance(event)) => {
                self.fire_signal(event, "Event", Vec::new());
            }
            _ => {
                let Some((_, Some(character))) = self.local_player() else {
                    return;
                };
                let humanoid = {
                    let dom = self.dom.borrow();
                    dom.get(character).and_then(|c| {
                        c.children()
                            .iter()
                            .copied()
                            .find(|h| dom.get(*h).is_some_and(|i| i.class() == "Humanoid"))
                    })
                };
                if let Some(humanoid) = humanoid {
                    self.shared
                        .borrow_mut()
                        .tools
                        .ops
                        .push(crate::tools::ClientOp::Reset(humanoid));
                }
            }
        }
    }

    /// The local player's hotbar: each tool's name, icon and whether it's
    /// held.
    pub fn hotbar(&self) -> Vec<crate::gui::HotbarSlot> {
        let Some(player) = self.shared.borrow().players.local else {
            return Vec::new();
        };
        let dom = self.dom.borrow();
        let tools = self.shared.borrow_mut().tools.hotbar(&dom, player);
        let character = crate::humanoid::reference(&dom, player, "Character");
        tools
            .into_iter()
            .filter_map(|t| {
                let i = dom.get(t)?;
                let icon = match i.properties().get("TextureId") {
                    Some(Variant::Content(rbx_dom::Content::Uri(id)) | Variant::String(id)) => {
                        id.clone()
                    }
                    _ => String::new(),
                };
                Some(crate::gui::HotbarSlot {
                    name: i.name().to_owned(),
                    icon,
                    held: character.is_some() && dom.parent(t) == character,
                })
            })
            .collect()
    }

    /// Runs what the GUI does for an input: its signals, and its text
    /// edits with their change events.
    fn gui_steps(&mut self, steps: Vec<crate::gui::Step>) {
        for step in steps {
            match step {
                crate::gui::Step::Fire(event) => self.fire(event),
                crate::gui::Step::Text(r, text) => {
                    let _ = self
                        .dom
                        .borrow_mut()
                        .set_property(r, "Text", Variant::String(text));
                    self.flush();
                }
            }
        }
    }

    /// The window the client draws in, pixels (`Camera.ViewportSize`, what
    /// `ScreenGui`s lay out in).
    pub fn set_viewport(&mut self, size: [f32; 2]) {
        self.shared.borrow_mut().gui.viewport = size;
    }

    /// The player's own settings, the Escape menu's (see
    /// [`rbx_lua::server::UserSettings`]).
    pub fn set_user_settings(&mut self, settings: rbx_lua::server::UserSettings) {
        let changes = self.vm.set_user_settings(settings);
        self.apply(changes);
    }

    /// The player's own settings, as last set.
    pub fn user_settings(&self) -> rbx_lua::server::UserSettings {
        self.vm.user_settings()
    }

    /// The device's safe-area insets (left, top, right, bottom).
    pub fn set_safe_insets(&mut self, insets: [f32; 4]) {
        self.shared.borrow_mut().gui.safe_insets = insets;
    }

    /// The client's GUI state: focus, the core GUI switches, notifications.
    pub fn gui(&self) -> std::cell::Ref<'_, crate::gui::Gui> {
        std::cell::Ref::map(self.shared.borrow(), |s| &s.gui)
    }

    /// Puts a player in the game as `name`, wearing `template` (a DOM
    /// whose one root is the model) or the default character:
    /// `PlayerAdded` and (with `CharacterAutoLoads`) its first character
    /// on the next frame.
    pub fn join(&mut self, name: &str, user_id: i64, template: Option<WeakDom>) -> Option<Ref> {
        let player = {
            let mut dom = self.dom.borrow_mut();
            self.shared
                .borrow_mut()
                .players
                .join(&mut dom, self.db, name, user_id, template)
        };
        if let Some(player) = player {
            let mut dom = self.dom.borrow_mut();
            self.shared
                .borrow_mut()
                .teams
                .assign(&mut dom, self.db, player);
            crate::chat::add_source(&mut dom, name, user_id);
        }
        // `Players.ChildAdded` (and `DescendantAdded` up the tree) fire for
        // the new player, as for any child.
        let edits = self.vm.flush_changes();
        self.apply(edits);
        player
    }

    /// The character for players who bring none, a DOM whose one root is
    /// the model (feet at the origin, facing -Z); the noob when never set.
    pub fn set_character(&mut self, template: WeakDom) {
        self.shared.borrow_mut().players.template = Some(template);
    }

    /// Where avatars come from (`GetHumanoidDescriptionFromUserId`,
    /// `ApplyDescription`).
    pub fn set_avatars(&mut self, avatars: std::sync::Arc<dyn Avatars>) {
        self.shared.borrow_mut().players.avatars = Some(avatars);
    }

    /// A client's player and its character; on a server or solo run, the
    /// first player to join.
    pub fn local_player(&self) -> Option<(Ref, Option<Ref>)> {
        let shared = self.shared.borrow();
        let player = shared
            .players
            .local
            .or_else(|| shared.players.members.first().map(|m| m.player))?;
        let dom = self.dom.borrow();
        dom.get(player)?;
        Some((
            player,
            crate::humanoid::reference(&dom, player, "Character"),
        ))
    }

    /// The character this client plays.
    fn played(&self) -> Option<Ref> {
        let client = self.role == Role::Client;
        client.then(|| self.local_player())?.and_then(|(_, c)| c)
    }

    /// Starts every script the server would run, in tree order, and runs
    /// their bodies up to their first yield, at time zero.
    pub fn start(&mut self) {
        if self.role != Role::Client {
            crate::chat::setup(&mut self.dom.borrow_mut(), self.db);
            crate::input::server_camera(&mut self.dom.borrow_mut());
        }
        if self.role != Role::Client {
            self.pulling = self.dom.borrow().joints().collect();
            self.pulling.sort_unstable();
            self.pull_together();
        }
        let roots = self.dom.borrow().root_refs().to_vec();
        for root in roots {
            self.watch_sounds_under(root);
            self.start_scripts_under(root);
        }
        self.rebuild();
        let changes = self.vm.resume();
        self.apply(changes);
        self.collect_output();
    }

    pub fn dom(&self) -> CellRef<'_, WeakDom> {
        self.dom.borrow()
    }

    /// Game time, seconds since the Run started.
    pub fn time(&self) -> f64 {
        self.frame as f64 / FRAME_HZ
    }

    pub fn frame(&self) -> u64 {
        self.frame
    }

    pub fn world(&self) -> &World {
        &self.world
    }

    /// The scripts' VM, for a host running its own code in it (the
    /// integration specs, [`crate::integration`]).
    pub fn vm(&self) -> &ServerVm {
        &self.vm
    }

    /// The simulation's DOM, shared: an editor writes edits made during the
    /// run into it as logged changes, which the next [`Simulation::step`]
    /// routes.
    pub fn dom_rc(&self) -> Rc<RefCell<WeakDom>> {
        self.dom.clone()
    }

    /// Every change the simulation made to its DOM since the last call, in
    /// order: what scripts and edits logged, plus a `CFrame` write for each
    /// part physics moved (physics writes it unlogged). Empty until
    /// [`Simulation::watch_view_changes`].
    pub fn take_view_changes(&mut self) -> Vec<Change> {
        self.view_changes
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    }

    /// Starts keeping changes for [`Simulation::take_view_changes`]
    /// (headless runs don't, so nothing piles up).
    pub fn watch_view_changes(&mut self) {
        self.view_changes.get_or_insert_with(Vec::new);
    }

    /// Keeps `changes` for the view and the replay trace, whichever watch.
    fn seen(&mut self, changes: &[Change]) {
        for kept in [&mut self.view_changes, &mut self.traced]
            .into_iter()
            .flatten()
        {
            kept.extend_from_slice(changes);
        }
    }

    /// What this frame did, for a recording's hash of it: the changes since
    /// the last call, as [`Simulation::take_view_changes`] has them, and
    /// where physics left the moving parts.
    pub(crate) fn trace_frame(&mut self) -> crate::replay::Traced {
        let changes = self.traced.as_mut().map(std::mem::take);
        crate::replay::Traced::read(
            &self.dom.borrow(),
            &mut self.paths,
            changes.unwrap_or_default(),
            self.world.moving_parts(),
        )
    }

    /// Every clock scripts can read (`os.clock`, `tick`, `os.time`) moves
    /// with the frames, 1/60 s each, and `math.random` draws from `seed`.
    pub(crate) fn set_stepped_clock(&mut self, seed: u32) {
        let tape = rbx_lua::tape::Tape::stepped(seed);
        match self.vm.set_tape(tape.clone()) {
            Ok(()) => self.stepped = Some(tape),
            Err(err) => self
                .output
                .push_text(rbx_lua::LineKind::Error, err.to_string()),
        }
    }

    /// Record or replay: the clock, randomness and the web's answers go
    /// through `tape`, background asset loads land when `gate` says, and
    /// the changes made are kept for the frame hashes.
    pub(crate) fn set_tape(&mut self, tape: rbx_lua::tape::Tape, gate: crate::replay::Gate) {
        if let Err(err) = self.vm.set_tape(tape.clone()) {
            self.output
                .push_text(rbx_lua::LineKind::Error, err.to_string());
        }
        let mut shared = self.shared.borrow_mut();
        shared.players.tape = Some(tape);
        shared.sounds.gate = Some(gate.clone());
        shared.players.jobs.gate = Some(gate.clone());
        shared.fetches.gate = Some(gate.clone());
        shared.animations.gate = Some(gate.clone());
        shared.images.gate = Some(gate.clone());
        shared.videos.gate = Some(gate);
        drop(shared);
        self.traced.get_or_insert_with(Vec::new);
    }

    /// What scripts printed since the last call.
    pub fn take_output(&mut self) -> Output {
        std::mem::take(&mut self.output)
    }

    /// The server shuts down as Roblox's does: its `BindToClose` functions
    /// run, frame after frame, until they have all returned or 30 seconds
    /// of game time have passed.
    pub fn close(&mut self) {
        let changes = self.vm.close();
        self.apply(changes);
        self.finish_close();
    }

    /// At least one frame, so deferred handlers (`PlayerRemoving`) run and
    /// what a callback that never yielded printed is collected.
    fn finish_close(&mut self) {
        let deadline = self.frame + (30.0 * FRAME_HZ) as u64;
        loop {
            self.step();
            if self.vm.closed() || self.frame >= deadline {
                break;
            }
        }
    }

    /// Runs frames until `seconds` of game time have passed.
    pub fn run_for(&mut self, seconds: f64) {
        let frames = (seconds * FRAME_HZ).round() as u64;
        for _ in 0..frames {
            self.step();
        }
    }

    /// One frame, in the order a real server runs it (the RunServiceOrder
    /// golden): `PreAnimation`, `Stepped`, `PreSimulation`, physics,
    /// `PostSimulation`, the threads whose wait is over (`task.wait`,
    /// `task.delay`), `Heartbeat`, the step's `Touched`/`TouchEnded`
    /// (after `Heartbeat`: the TouchedOrder golden), the deferred queue.
    pub fn step(&mut self) {
        let step_started = std::time::Instant::now();
        if let Some(tape) = &self.stepped {
            tape.advance(1.0 / FRAME_HZ);
        }
        let script_before = self.vm.profiler().borrow().script_time();
        let edits = self.dom.borrow_mut().take_changes();
        self.apply(edits);
        // A client lays its GUI out once what replication brought is in,
        // before any script of the frame reads it.
        if self.inputs.is_some() {
            self.gui_layout();
        }
        crate::laps::lap("edits and gui");
        // After a frame that overran (wall clock pacing only), the step
        // the events report is the frame's real length, while the world
        // moves on at most `CATCH_UP` frames: the rest is skipped (the
        // FrameOverrun golden: a 2 s stall reports dt 2.0, time() and
        // physics move 0.05 s).
        let (dt, frames) = match self.overran.take() {
            Some(wall) => {
                let owed = wall * FRAME_HZ + self.owed;
                let frames = (owed as u64).clamp(1, CATCH_UP);
                // Past the catch-up cap the rest is skipped, not owed.
                self.owed = if owed < (CATCH_UP + 1) as f64 {
                    owed - frames as f64
                } else {
                    0.0
                };
                (wall, frames)
            }
            None => (1.0 / FRAME_HZ, 1),
        };
        let world_dt = frames as f64 / FRAME_HZ;
        let started = self.time();
        self.frame += frames;
        let now = self.time();
        self.vm.set_time(now);
        // `Workspace.DistributedGameTime`: the server's game time, which
        // its clients get with the rest of the frame.
        if self.role != Role::Client {
            let mut dom = self.dom.borrow_mut();
            let workspace = dom
                .root_refs()
                .iter()
                .copied()
                .find(|r| dom.get(*r).is_some_and(|i| i.class() == "Workspace"));
            if let Some(workspace) = workspace {
                let _ = dom.set_property(workspace, "DistributedGameTime", Variant::Float64(now));
            }
        }

        // Tweens step first (TweenRuntime `phase`: a tween played after
        // Heartbeat has moved by PreAnimation, on a client by
        // PreSimulation after its render step).
        let changes = self.vm.tween_step(world_dt);
        self.apply(changes);
        self.sound_step(world_dt);
        crate::laps::lap("tweens and sound");
        self.fire(Event::RunService("PreAnimation", vec![dt]));
        crate::laps::lap("scripts");
        self.animate(world_dt);
        crate::laps::lap("animations");
        self.shared.borrow_mut().humanoids.read_moves();
        self.fire(Event::RunService("Stepped", vec![started, dt]));
        self.fire(Event::RunService("PreSimulation", vec![dt]));
        if self.inputs.is_some() {
            self.shared.borrow_mut().animations.hold(&self.dom.borrow());
        }
        // CPU time, not wall: the radius follows what the step costs, not
        // how busy the rest of the machine is.
        let simulation_started = rbx_lua::profiler::thread_cpu();
        self.simulation_phase(started, dt);
        crate::laps::lap("scripts");

        let physics_started = std::time::Instant::now();
        let mut touches = Vec::new();
        for _ in 0..frames {
            touches.extend(self.physics_step());
        }
        self.costs.physics += physics_started.elapsed();
        let spent = (rbx_lua::profiler::thread_cpu() - simulation_started)
            .saturating_sub(self.world.take_solver_cpu());
        self.radius.step(spent.as_secs_f64());

        self.fire(Event::RunService("PostSimulation", vec![dt]));
        self.resume();
        self.fire(Event::RunService("Heartbeat", vec![dt]));
        crate::laps::lap("scripts");
        self.fire_touches(touches);
        crate::laps::lap("touched");
        self.resume();
        crate::laps::lap("scripts");
        self.collect_output();
        self.client_frame(dt);
        self.vm.leak_tick();
        crate::laps::lap("client frame");
        let wall = step_started.elapsed();
        self.costs.total += wall;
        self.last_wall = wall;
        let length = match self.pacing {
            Pacing::Fixed => None,
            Pacing::Wall => Some(wall + std::mem::take(&mut self.others)),
            Pacing::Scripts => Some(
                self.vm
                    .profiler()
                    .borrow()
                    .script_time()
                    .saturating_sub(script_before),
            ),
        };
        self.overran = length
            .map(|l| l.as_secs_f64())
            .filter(|l| *l > 1.0 / FRAME_HZ);
        // A replay's frames last what the recorded ones did.
        if let Some(tape) = &self.shared.borrow().players.tape {
            self.overran = tape.overran(self.overran);
        }
    }

    /// Frames paced by the wall clock, as in the editor: a frame scripts
    /// make overrun stretches the next one's step (see [`Self::step`]).
    /// Off for headless runs, whose frames are all 1/60 s.
    pub fn set_wall_clock(&mut self, on: bool) {
        self.set_pacing(if on { Pacing::Wall } else { Pacing::Fixed });
    }

    pub fn set_pacing(&mut self, pacing: Pacing) {
        self.pacing = pacing;
        let _ = self.vm.set_cpu_clock(pacing == Pacing::Scripts);
        self.overran = None;
        self.others = std::time::Duration::ZERO;
        self.owed = 0.0;
    }

    /// `game:IsLoaded()`; turning it on fires `game.Loaded`.
    pub(crate) fn set_loaded(&mut self) {
        let changes = self.vm.set_loaded(true);
        self.apply(changes);
        // The local player is in by now: its `LocaleId` takes the menu's
        // Game Language.
        let user = self.vm.user_settings();
        self.set_user_settings(user);
        self.collect_output();
    }

    /// Fires the instance events of DOM changes made from outside (by
    /// replication) and feeds them to physics.
    pub(crate) fn flush(&mut self) {
        let changes = self.vm.flush_changes();
        self.apply(changes);
    }

    /// Touch gestures, on `uis` or their GuiObject.
    fn fire_gestures(&mut self, uis: Ref, gestures: Vec<crate::touch::Gesture>) {
        for (owner, name, args) in gestures {
            self.fire_signal(owner.unwrap_or(uis), name, args);
        }
    }

    pub(crate) fn fire_signal(&mut self, owner: Ref, name: &str, args: Vec<rbx_lua::server::Arg>) {
        self.fire(Event::Signal {
            owner,
            name: name.into(),
            args,
        });
    }

    pub(crate) fn destroy(&mut self, referent: Ref) {
        let changes = self.vm.destroy(referent);
        self.apply(changes);
    }

    pub(crate) fn dom_mut(&self) -> std::cell::RefMut<'_, WeakDom> {
        self.dom.borrow_mut()
    }

    pub(crate) fn db(&self) -> &'static ReflectionDatabase {
        self.db
    }

    /// The changes kept for replication since the last call.
    pub(crate) fn take_stream(&mut self) -> Vec<(u64, Change)> {
        self.stream.as_mut().map(std::mem::take).unwrap_or_default()
    }

    pub(crate) fn tombstone(&self, referent: Ref) -> Option<(String, String)> {
        self.vm.tombstone(referent)
    }

    pub(crate) fn take_outgoing(&mut self) -> Vec<rbx_lua::server::Outgoing> {
        self.vm.take_outgoing()
    }

    pub(crate) fn trace_remotes(&self, on: bool) {
        self.vm.trace_remotes(on);
    }

    pub(crate) fn take_oversized(&self) -> Vec<rbx_lua::server::Outgoing> {
        self.vm.take_oversized()
    }

    /// The round trip to the server, seconds: what `Player:GetNetworkPing()`
    /// returns and, on a client, `Stats.Network.ServerStatsItem["Data
    /// Ping"]` reads (in milliseconds).
    pub fn network_ping(&self) -> f64 {
        self.vm.network_ping()
    }

    pub(crate) fn set_network_ping(&mut self, seconds: f64) {
        self.vm.set_network_ping(seconds);
        let mut dom = self.dom_mut();
        let child = |dom: &WeakDom, parent: Ref, name: &str| {
            dom.get(parent)?
                .children()
                .iter()
                .copied()
                .find(|c| dom.get(*c).is_some_and(|i| i.name() == name))
        };
        let stats = dom
            .root_refs()
            .iter()
            .copied()
            .find(|r| dom.get(*r).is_some_and(|i| i.class() == "Stats"));
        let item = stats
            .and_then(|s| child(&dom, s, "Network"))
            .and_then(|n| child(&dom, n, "ServerStatsItem"))
            .and_then(|s| child(&dom, s, "Data Ping"));
        if let Some(instance) = item.and_then(|i| dom.get_mut(i)) {
            instance
                .properties_mut()
                .insert("Value".into(), Variant::Float64(seconds * 1000.0));
        }
    }

    /// A remote packet from `from` (`None`: the server).
    pub(crate) fn receive(&mut self, from: Option<Ref>, packet: rbx_lua::server::Packet) {
        let changes = self.vm.receive(from, packet);
        self.apply(changes);
        self.collect_output();
    }

    pub(crate) fn ownership_mut(&self) -> std::cell::RefMut<'_, crate::ownership::Ownership> {
        std::cell::RefMut::map(self.shared.borrow_mut(), |s| &mut s.ownership)
    }

    /// Whether this peer moves `part` itself (the others are moved by
    /// replication).
    pub(crate) fn simulates(&self, part: Ref) -> bool {
        self.world.is_part(part) && !self.world.is_remote(part)
    }

    /// Where the unanchored parts this peer simulates are.
    /// [`Self::moved_parts`], plus the parts that moved last time and came
    /// to rest since (`last`), at rest: the others' copies stop too. One
    /// handed to another peer meanwhile didn't stop: its new owner carries
    /// on from the velocities already sent.
    pub(crate) fn moved_parts_since(&self, last: &mut HashSet<Ref>) -> Vec<Placed> {
        let mut moved = self.moved_parts();
        let now: HashSet<Ref> = moved.iter().map(|p| p.part).collect();
        let stopped: Vec<Ref> = last
            .difference(&now)
            .copied()
            .filter(|&part| !self.world.is_remote(part))
            .collect();
        moved.extend(self.poses(&stopped));
        *last = now;
        moved
    }

    /// `parts`' poses here, at rest.
    pub(crate) fn poses(&self, parts: &[Ref]) -> Vec<Placed> {
        let dom = self.dom.borrow();
        let zero = rbx_dom::Vector3Data {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        };
        parts
            .iter()
            .filter_map(|&part| match dom.get(part)?.properties().get("CFrame") {
                Some(Variant::CFrame(cframe)) => Some(Placed {
                    part,
                    cframe: *cframe,
                    linear: zero,
                    angular: zero,
                }),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn moved_parts(&self) -> Vec<Placed> {
        let dom = self.dom.borrow();
        self.world
            .moving_parts()
            .filter_map(|part| {
                let instance = dom.get(part)?;
                let cframe = match instance.properties().get("CFrame") {
                    Some(Variant::CFrame(cf)) => *cf,
                    _ => return None,
                };
                // Where physics wrote them (`set_motion`), else as a
                // property read finds them.
                let keys = (self.shared.borrow_mut().motion_keys).of(self.db, instance.class());
                let v = |key, name| match instance.properties().get(key) {
                    Some(Variant::Vector3(v)) => *v,
                    _ => {
                        let [x, y, z] =
                            crate::humanoid::vector(&dom, self.db, part, name).map(|c| c as f32);
                        rbx_dom::Vector3Data { x, y, z }
                    }
                };
                Some(Placed {
                    part,
                    cframe,
                    linear: v(keys[0], "AssemblyLinearVelocity"),
                    angular: v(keys[1], "AssemblyAngularVelocity"),
                })
            })
            .collect()
    }

    /// Moves parts another peer simulates to where it put them, unlogged
    /// as physics moves are.
    pub(crate) fn place_parts(&mut self, parts: &[Placed]) {
        for placed in parts {
            if self.simulates(placed.part) {
                continue;
            }
            // Anchored here since the peer moved it (a server script
            // anchoring a character it then teleports): this side's pose
            // stands.
            let anchored = self.dom.borrow().get(placed.part).is_some_and(|i| {
                matches!(i.properties().get("Anchored"), Some(Variant::Bool(true)))
            });
            if !anchored {
                self.put_part(placed);
            }
        }
    }

    /// Puts `placed`'s part where it says, velocities too, unlogged as
    /// physics moves are.
    pub(crate) fn put_part(&mut self, placed: &Placed) {
        let (part, cf) = (&placed.part, &placed.cframe);
        {
            {
                let mut dom = self.dom.borrow_mut();
                let Some(instance) = dom.get_mut(*part) else {
                    return;
                };
                // The owner's velocity comes along: the part reads it, and
                // it carries the part on between two updates.
                let keys = (self.shared.borrow_mut().motion_keys).of(self.db, instance.class());
                crate::physics::set_motion(instance, keys, *cf, placed.linear, placed.angular);
            }
            self.world.teleport(*part, cf);
            self.shared.borrow_mut().moved.insert(*part);
            if self.view_changes.is_some() || self.traced.is_some() {
                self.seen(&[Change::Property {
                    referent: *part,
                    name: "CFrame".into(),
                }]);
            }
        }
    }

    /// The Humanoid of `player`'s character.
    pub(crate) fn humanoid_of(&self, player: Ref) -> Option<Ref> {
        let dom = self.dom.borrow();
        let character = crate::humanoid::reference(&dom, player, "Character")?;
        let mut children = dom.get(character)?.children().iter().copied();
        children.find(|r| dom.get(*r).is_some_and(|i| i.class() == "Humanoid"))
    }

    /// The VehicleSeat `player`'s character sits in.
    fn vehicle_seat(&self, player: Ref) -> Option<Ref> {
        let humanoid = self.humanoid_of(player)?;
        let dom = self.dom.borrow();
        crate::humanoid::reference(&dom, humanoid, "SeatPart")
            .filter(|seat| dom.get(*seat).is_some_and(|i| i.class() == "VehicleSeat"))
    }

    /// Whether `player`'s character is what sits in `seat`.
    pub(crate) fn drives(&self, player: Ref, seat: Ref) -> bool {
        self.vehicle_seat(player) == Some(seat)
    }

    /// The VehicleSeat `player` drives here, with its throttle and steering.
    pub(crate) fn driven_seat(&self, player: Ref) -> Option<(Ref, [f32; 2])> {
        let seat = self.vehicle_seat(player)?;
        let dom = self.dom.borrow();
        let read = |name| crate::humanoid::number(&dom, self.db, seat, name) as f32;
        Some((seat, [read("ThrottleFloat"), read("SteerFloat")]))
    }

    /// `player`'s client says how it drives `seat`; only its driver may.
    pub(crate) fn drive_seat(&mut self, player: Ref, seat: Ref, controls: [f32; 2]) {
        if !self.drives(player, seat) || controls.iter().any(|v| !v.is_finite()) {
            return;
        }
        let mut dom = self.dom.borrow_mut();
        for (name, value) in ["Throttle", "Steer"].into_iter().zip(controls) {
            let value = value.clamp(-1.0, 1.0);
            let float = format!("{name}Float");
            if crate::humanoid::number(&dom, self.db, seat, &float) as f32 == value {
                continue;
            }
            let whole = if value == 0.0 {
                0
            } else {
                value.signum() as i32
            };
            crate::humanoid::set(&mut dom, self.db, seat, &float, Variant::Float32(value));
            crate::humanoid::set(&mut dom, self.db, seat, name, Variant::Int32(whole));
        }
    }

    /// Every humanoid's state, and whether this peer decides it.
    pub(crate) fn humanoid_states(&self) -> Vec<(Ref, State, bool)> {
        let shared = self.shared.borrow();
        shared
            .humanoids
            .characters
            .values()
            .map(|c| (c.humanoid, c.state, !self.world.is_remote(c.root)))
            .collect()
    }

    /// A state another peer's humanoid went into, `driver` the player that
    /// says so about a character.
    pub(crate) fn set_humanoid_state(&mut self, humanoid: Ref, state: State, driver: Option<Ref>) {
        let own = driver.and_then(|player| self.humanoid_of(player));
        let unsat = {
            let mut shared = self.shared.borrow_mut();
            let Some(c) = shared.humanoids.characters.get_mut(&humanoid) else {
                return;
            };
            if state == State::Seated {
                c.seated_here = false;
            }
            // Seated here, the owner still reporting what it was doing
            // before `Sit` reached it: Roblox's client takes the seat too.
            let stale = c.seated_here && c.state == State::Seated && state != State::Dead;
            // On an anchored seat it is nobody's to move here, but still its
            // player's to jump off.
            let rises = c.state == State::Seated && Some(humanoid) == own;
            if c.state == state || !(self.world.is_remote(c.root) || rises) || stale {
                return;
            }
            // Its owner jumped it out of a seat: the server's seat lets go
            // too, weld, `Occupant` and all.
            let unsat = c.state == State::Seated && self.role == Role::Server;
            shared
                .humanoids
                .replicate_state(&mut self.dom.borrow_mut(), self.db, humanoid, state);
            if unsat {
                shared
                    .humanoids
                    .unsit(&mut self.dom.borrow_mut(), self.db, humanoid);
            }
            unsat
        };
        // `Occupant`, `SeatPart` and `Sit` fire before the weld's destruction
        // takes the change log with it.
        if unsat {
            self.flush();
        }
        self.humanoid_events();
    }

    pub(crate) fn take_track_ops(&mut self) -> Vec<(Option<Ref>, TrackOp)> {
        std::mem::take(&mut self.shared.borrow_mut().animations.ops)
    }

    /// Plays here what another peer did to one of its tracks.
    pub(crate) fn mirror_track(&mut self, from: Option<Ref>, op: TrackOp) {
        let events = {
            let mut dom = self.dom.borrow_mut();
            let mut shared = self.shared.borrow_mut();
            shared.animations.mirror(&mut dom, self.db, from, op);
            std::mem::take(&mut shared.animations.events)
        };
        for event in events {
            self.fire(event);
        }
    }

    pub(crate) fn humanoid_root(&self, humanoid: Ref) -> Option<Ref> {
        self.shared
            .borrow()
            .humanoids
            .characters
            .get(&humanoid)
            .map(|c| c.root)
    }

    /// An impulse on `part`'s assembly at the next step, as a script's
    /// `ApplyImpulse` / `ApplyAngularImpulse` would.
    pub(crate) fn apply_impulse(&self, part: Ref, impulse: [f64; 3], angular: bool) {
        crate::physics::Bridge(self.shared.clone()).apply_impulse(part, impulse, angular);
    }

    pub(crate) fn take_forwarded(&mut self) -> Vec<(Ref, String, Vec<rbx_lua::server::Arg>)> {
        std::mem::take(&mut self.shared.borrow_mut().forwarded)
    }

    /// A humanoid call the server handed to this peer, its owner.
    pub(crate) fn humanoid_call(
        &mut self,
        humanoid: Ref,
        method: &str,
        args: &[rbx_lua::server::Arg],
    ) {
        let mut dom = self.dom.borrow_mut();
        let _ = self
            .shared
            .borrow_mut()
            .humanoids
            .call(&mut dom, self.db, humanoid, method, args);
    }

    /// The server's auto ownership for the frame, then each assembly's
    /// body made dynamic or kinematic as its owner says.
    fn sync_ownership(&mut self) {
        if self.role == Role::Server && !self.server_authority() {
            let characters: Vec<(Ref, HashSet<Ref>, [f64; 3])> = {
                let dom = self.dom.borrow();
                let shared = self.shared.borrow();
                shared
                    .players
                    .members
                    .iter()
                    .filter_map(|m| {
                        let model = crate::humanoid::reference(&dom, m.player, "Character")?;
                        let root = shared
                            .humanoids
                            .characters
                            .values()
                            .find(|c| c.model == model)
                            .map(|c| c.root)?;
                        let at = match dom.get(root)?.properties().get("CFrame") {
                            Some(Variant::CFrame(cf)) => {
                                [cf.position.x, cf.position.y, cf.position.z].map(f64::from)
                            }
                            _ => return None,
                        };
                        Some((
                            m.player,
                            scripts::subtree(&dom, model).into_iter().collect(),
                            at,
                        ))
                    })
                    .collect()
            };
            let assemblies = self.world.unanchored();
            let dom = self.dom.borrow();
            let mut shared = self.shared.borrow_mut();
            shared.ownership.retain(&dom);
            let number = |player: Ref, name: &str| match dom
                .get(player)
                .and_then(|i| i.properties().get(name))
            {
                Some(Variant::Float32(v)) => Some(f64::from(*v)),
                Some(Variant::Float64(v)) => Some(*v),
                _ => None,
            };
            // Asked once per assembly a player could own: read once here.
            let reaches: Vec<(Ref, f64)> = (characters.iter())
                .map(|(player, _, _)| {
                    let max = number(*player, "MaximumSimulationRadius")
                        .unwrap_or(crate::ownership::REACH);
                    let reach = number(*player, "SimulationRadius").unwrap_or(max).min(max);
                    (*player, reach)
                })
                .collect();
            let reach = |player: Ref| {
                (reaches.iter())
                    .find(|(known, _)| *known == player)
                    .map_or(crate::ownership::REACH, |(_, reach)| *reach)
            };
            shared.ownership.assign(
                self.frame,
                &assemblies,
                &characters,
                |part| match dom.get(part)?.properties().get("CFrame") {
                    Some(Variant::CFrame(cf)) => {
                        Some([cf.position.x, cf.position.y, cf.position.z].map(f64::from))
                    }
                    _ => None,
                },
                reach,
            );
        }
        self.world.sync_ownership(&self.dom.borrow(), self.db);
    }

    fn resume(&mut self) {
        let changes = self.vm.resume();
        self.apply(changes);
    }

    fn physics_step(&mut self) -> Vec<Touch> {
        let (gravity, fallen_height) = self.workspace_numbers();
        if !self.resimulating {
            self.players_step();
            self.explode();
        }
        {
            let mut dom = self.dom.borrow_mut();
            let mut shared = self.shared.borrow_mut();
            shared.humanoids.frame = self.frame;
            shared.humanoids.sync(&mut dom, self.db);
            shared.humanoids.camera_relative = match (self.role, shared.players.local) {
                (Role::Client, Some(player)) if shared.humanoids.rotation_camera_relative => {
                    crate::input::camera_facing(&dom, player)
                        .into_iter()
                        .collect()
                }
                _ => std::mem::take(&mut self.facing),
            };
        }
        crate::laps::lap("humanoids");
        let edits = self.dom.borrow_mut().take_changes();
        self.apply(edits);
        self.rebuild_if_changed();
        crate::laps::lap("rebuild");
        let sight = self.shared.borrow().humanoids.sight();
        self.world.ready_terrain(sight);
        let mut drives: Vec<Drive> = {
            let mut dom = self.dom.borrow_mut();
            let mut shared = self.shared.borrow_mut();
            let shared = &mut *shared;
            shared.humanoids.before_physics(
                &mut dom,
                self.db,
                &self.world,
                &shared.terrain,
                gravity,
            )
        };
        self.humanoid_events();
        crate::laps::lap("humanoids");
        // Deaths and seats can break or make joints: rebuild now.
        let edits = self.dom.borrow_mut().take_changes();
        self.apply(edits);
        self.rebuild_if_changed();
        crate::laps::lap("rebuild");
        self.sync_ownership();
        crate::laps::lap("ownership");
        let steps = (PHYSICS_HZ / FRAME_HZ).round() as u32;
        self.world.refresh_constraints(&self.dom.borrow(), self.db);
        if self.role == Role::Client {
            self.world.set_listened(self.vm.touch_listeners());
        }
        let touches = self
            .world
            .step(gravity, steps, self.adaptive_stepping(), &mut drives);
        self.placed.clear();
        self.world.write_back(&mut self.dom.borrow_mut(), self.db);
        self.world.write_constraints(&mut self.dom.borrow_mut());
        crate::laps::lap("physics");
        let reached = std::mem::take(&mut self.shared.borrow_mut().reached);
        for owner in reached {
            self.fire(Event::Signal {
                owner,
                name: "ReachedTarget".into(),
                args: Vec::new(),
            });
        }
        self.lay_out_rigs(true);
        crate::laps::lap("limbs");
        self.shared
            .borrow_mut()
            .humanoids
            .after_physics(&self.world, &drives);
        self.humanoid_events();
        if self.view_changes.is_some() || self.traced.is_some() {
            let moved: Vec<Change> = {
                let dom = self.dom.borrow();
                self.world
                    .moving_parts()
                    .filter(|part| dom.get(*part).is_some())
                    .map(|referent| Change::Property {
                        referent,
                        name: "CFrame".to_string(),
                    })
                    .collect()
            };
            self.seen(&moved);
        }
        let fallen = if self.resimulating {
            Vec::new()
        } else {
            self.world.fallen(fallen_height, self.role != Role::Client)
        };
        for part in fallen {
            // A client destroys only what it made; the server the rest.
            if self.role == Role::Client && !crate::ownership::client_made(part) {
                continue;
            }
            let changes = self.vm.destroy(part);
            self.apply(changes);
        }
        crate::laps::lap("humanoids");
        touches
    }

    /// Joining, characters loading and respawning, appearance events, old
    /// characters destroyed.
    fn players_step(&mut self) {
        let due = {
            let dom = self.dom.borrow();
            let mut shared = self.shared.borrow_mut();
            shared.players.frame = self.frame;
            let Shared {
                players, humanoids, ..
            } = &mut *shared;
            players.due(&dom, self.db, humanoids)
        };
        for due in due {
            match due {
                Due::Fire(event) => self.fire(event),
                Due::Load(player) => self.load_character(player),
            }
        }
        let old = std::mem::take(&mut self.shared.borrow_mut().players.old);
        for character in old {
            let changes = self.vm.destroy(character);
            self.apply(changes);
        }
    }

    /// `LoadCharacter` from the engine (auto-load, respawn): the same three
    /// steps a script's call takes, scripts running between them.
    fn load_character(&mut self, player: Ref) {
        let removing = self
            .shared
            .borrow()
            .players
            .removing(&self.dom.borrow(), player);
        // Deferred signals see the character already on its spawn, and the
        // old one already out (Studio 0.751: `CharacterRemoving` finds its
        // Parent nil and `Player.Character` the new one).
        let deferred = crate::players::signals_deferred(&self.dom.borrow());
        let fire_removing = |sim: &mut Self| {
            if let Some((owner, name, args)) = removing.clone() {
                sim.fire(Event::Signal { owner, name, args });
            }
        };
        if !deferred {
            fire_removing(self);
        }
        let added = {
            let mut dom = self.dom.borrow_mut();
            self.shared
                .borrow_mut()
                .players
                .build(&mut dom, self.db, player)
        };
        if deferred {
            fire_removing(self);
        }
        if !deferred {
            if let Some((owner, name, args)) = added.clone() {
                self.fire(Event::Signal { owner, name, args });
            }
        }
        {
            let mut dom = self.dom.borrow_mut();
            self.shared
                .borrow_mut()
                .players
                .place(&mut dom, self.db, player);
        }
        if deferred {
            if let Some((owner, name, args)) = added {
                self.fire(Event::Signal { owner, name, args });
            }
        }
        // Placing fires its own events (the character's Workspace.ChildAdded,
        // the PlayerGui's copies arriving), so a script waiting on them goes on.
        let edits = self.vm.flush_changes();
        self.apply(edits);
    }

    /// `ParticleEmitter:Emit`/`Clear` calls since the last call.
    pub fn take_bursts(&mut self) -> Vec<(Ref, crate::Burst)> {
        std::mem::take(&mut self.shared.borrow_mut().bursts)
    }

    /// The `ParticleEmitter2D:Emit(count)`/`Clear()` calls scripts made
    /// since the last call, for the GUI renderer.
    pub fn take_gui_bursts(&mut self) -> Vec<(Ref, crate::Burst)> {
        std::mem::take(&mut self.shared.borrow_mut().gui_bursts)
    }

    /// The chat messages this client showed since the last call.
    pub fn take_chat(&mut self) -> Vec<rbx_lua::server::ChatLine> {
        let mut lines = self.vm.take_chat();
        let system = std::mem::take(&mut self.shared.borrow_mut().gui.system_messages);
        lines.extend(system.into_iter().map(|text| rbx_lua::server::ChatLine {
            prefix: String::new(),
            text,
            channel: "RBXSystem".into(),
            user_id: 0,
        }));
        lines
    }

    /// The editor's Command Bar line, run here on the next frame (see
    /// [`ServerVm::run_command`]).
    pub fn run_command(&mut self, source: &str) {
        self.vm.run_command(source);
    }

    /// The local player says `text` in the general channel (the editor's
    /// chat bar).
    pub fn chat_say(&mut self, text: &str) {
        let changes = self.vm.chat_say(text);
        self.apply(changes);
        self.collect_output();
    }

    /// Moves every playing sound's and audio player's clock `dt` and fires
    /// what that did (and what the audio wiring did); a sound that ended
    /// stops once its `Ended` handlers have run. A client renders its audio
    /// graph here too.
    fn sound_step(&mut self, dt: f64) {
        let (mut events, ended) = {
            let dom = self.dom.borrow();
            self.shared.borrow_mut().sounds.step(&dom, self.db, dt)
        };
        {
            let mut dom = self.dom.borrow_mut();
            let mut shared = self.shared.borrow_mut();
            let Shared {
                audio,
                sounds,
                videos,
                players,
                ..
            } = &mut *shared;
            let (client, local) = (players.client, players.local);
            events.extend(audio.step(sounds, videos, &mut dom, self.db, dt, client, local));
            let displays = audio.displays(&dom);
            events.extend(videos.step(&mut dom, self.db, dt, client, &displays));
        }
        for event in events {
            self.fire(event);
        }
        {
            let mut dom = self.dom.borrow_mut();
            for sound in ended {
                crate::sound::set(&mut dom, sound, false, false);
            }
        }
        let edits = self.dom.borrow_mut().take_changes();
        self.apply(edits);
    }

    /// The sounds playing now as the camera hears them, for the editor's
    /// audio output.
    pub fn voices(&self) -> Vec<crate::audio::Voice> {
        let camera = self.camera().map(|(cf, _)| cf);
        let dom = self.dom.borrow();
        let listener = crate::sound::listener(&dom, self.db, camera);
        let mut shared = self.shared.borrow_mut();
        let mut voices = shared.sounds.voices(&dom, self.db, listener.as_ref());
        voices.extend(shared.videos.voices(&dom, self.db));
        voices
    }

    /// The sounds playing now and each one's clock, in seconds: what a
    /// remote player's editor needs to play them from the same assets.
    pub fn sound_clocks(&self) -> Vec<(Ref, f64)> {
        let dom = self.dom.borrow();
        self.shared.borrow().sounds.clocks(&dom, self.db)
    }

    /// What this client's audio graph played since the last call, stereo
    /// frames at [`crate::audio_graph::RATE`].
    pub fn take_audio(&self) -> Vec<crate::audio_graph::Frame> {
        std::mem::take(&mut self.shared.borrow_mut().audio.out)
    }

    /// Steps every Animator `dt` and fires what its tracks did.
    fn animate(&mut self, dt: f64) {
        let own = self.played();
        let events = {
            let mut dom = self.dom.borrow_mut();
            let mut shared = self.shared.borrow_mut();
            shared
                .animations
                .step(&mut dom, dt, self.role != Role::Server, own);
            let faced = std::mem::take(&mut shared.animations.faced);
            if let Some(kept) = self.view_changes.as_mut() {
                kept.extend(
                    faced
                        .into_iter()
                        .map(|(referent, name)| Change::Property { referent, name }),
                );
            }
            std::mem::take(&mut shared.animations.events)
        };
        for event in events {
            self.fire(event);
        }
    }

    /// The DataStores, purchases and web lookups this peer's scripts use;
    /// models load through the fetcher sounds use, unless they say.
    pub fn set_services(&mut self, mut config: rbx_lua::server::Services) {
        if config.assets.is_none() {
            config.assets = self
                .shared
                .borrow()
                .sounds
                .fetcher
                .clone()
                .map(|f| std::sync::Arc::new(Models(f)) as _);
        }
        if let Some(inputs) = &mut self.inputs {
            inputs.emulate_touch = config.device.touch;
            self.shared.borrow_mut().gui.touch = config.device.touch;
            // A console comes with its gamepad.
            if config.device.gamepad {
                inputs.pending.push(Input::Gamepad {
                    pad: 1,
                    connected: true,
                });
            }
        }
        self.vm.set_services(config);
    }

    /// The web service requests this peer's scripts made so far, by kind:
    /// a DataStore call by its request type's budget (`GetAsync`, ...),
    /// every MemoryStoreService call as `MemoryStore`.
    pub fn web_requests(&self) -> std::collections::BTreeMap<String, u64> {
        self.vm.web_requests()
    }

    /// A path over this peer's world, as `PathfindingService` finds one.
    pub fn find_path(
        &self,
        request: &rbx_lua::server::PathRequest,
    ) -> Option<Vec<rbx_lua::server::Waypoint>> {
        self.vm.find_path(request)
    }

    pub(crate) fn send_to_server(&self, packet: rbx_lua::server::Packet) {
        self.vm.send_to_server(packet);
    }

    /// The purchase prompts scripts asked for since the last call.
    pub fn take_prompts(&self) -> Vec<rbx_lua::server::PurchasePrompt> {
        self.vm.take_prompts()
    }

    /// The teleports into reloadable places scripts asked for since the
    /// last call.
    pub fn take_teleports(&self) -> Vec<rbx_lua::server::TeleportRequest> {
        self.vm.take_teleports()
    }

    /// The `RequestStreamAroundAsync` calls scripts made since the last
    /// call.
    pub(crate) fn take_stream_requests(&self) -> Vec<rbx_lua::server::StreamRequest> {
        self.vm.take_stream_requests()
    }

    pub(crate) fn stream_request_done(&self, id: u64) {
        self.vm.stream_request_done(id)
    }

    pub(crate) fn replication_foci(&self, player: Ref) -> Vec<Ref> {
        self.vm.replication_foci(player)
    }

    pub(crate) fn persistent_players(&self, model: Ref) -> Vec<Ref> {
        self.vm.persistent_players(model)
    }

    /// The toasts scripts asked the core GUI for since the last call.
    pub fn take_notices(&self) -> Vec<rbx_lua::server::Notice> {
        self.vm.take_notices()
    }

    /// The test purchase dialog for `prompt` closed.
    pub fn purchase_finished(&mut self, prompt: &rbx_lua::server::PurchasePrompt, bought: bool) {
        let changes = self.vm.purchase_finished(prompt, bought);
        self.apply(changes);
        self.collect_output();
    }

    /// The session's registered clips, `None` to refuse registering.
    pub(crate) fn set_registered_clips(
        &mut self,
        clips: Option<std::sync::Arc<crate::animation::Registered>>,
    ) {
        self.shared.borrow_mut().animations.registered = clips;
    }

    /// Where animations not in the asset cache are downloaded from.
    pub fn set_fetcher(&mut self, fetcher: std::sync::Arc<dyn rbx_assets::AssetFetcher>) {
        let mut shared = self.shared.borrow_mut();
        shared.animations.fetcher = Some(fetcher.clone());
        shared.videos.fetcher = Some(fetcher.clone());
        shared.images.fetcher = Some(fetcher.clone());
        shared.sounds.fetcher = Some(fetcher);
    }

    /// Fires what the humanoids queued and destroys the joints they broke.
    fn humanoid_events(&mut self) {
        let (events, destroy) = {
            let mut shared = self.shared.borrow_mut();
            (
                std::mem::take(&mut shared.humanoids.events),
                std::mem::take(&mut shared.humanoids.destroy),
            )
        };
        for event in events {
            if self.role == Role::Client {
                if let rbx_lua::server::Event::Signal { owner, name, args } = &event {
                    if name == "MoveToFinished" {
                        let reached =
                            matches!(args.first(), Some(rbx_lua::server::Arg::Bool(true)));
                        self.shared
                            .borrow_mut()
                            .tools
                            .ops
                            .push(crate::tools::ClientOp::MoveToFinished(*owner, reached));
                    }
                }
            }
            self.fire(event);
        }
        for joint in destroy {
            let changes = self.vm.destroy(joint);
            self.apply(changes);
        }
    }

    /// `Touched`/`TouchEnded` for both parts of each touch.
    fn fire_touches(&mut self, touches: Vec<Touch>) {
        for touch in &touches {
            if touch.began {
                let mut dom = self.dom.borrow_mut();
                self.shared
                    .borrow_mut()
                    .humanoids
                    .touched(&mut dom, self.db, touch.a, touch.b);
            }
        }
        self.humanoid_events();
        for touch in touches {
            for (part, other) in [(touch.a, touch.b), (touch.b, touch.a)] {
                self.fire(if touch.began {
                    Event::Touched { part, other }
                } else {
                    Event::TouchEnded { part, other }
                });
            }
        }
    }

    fn fire(&mut self, event: Event) {
        let changes = self.vm.fire(event);
        self.apply(changes);
    }

    /// Takes `server`'s collision groups: the server registers them and
    /// they replicate, so a client's `SetPartCollisionGroup`, `CollisionGroup`
    /// writes and queries know the server's groups.
    pub fn sync_collision_groups(&mut self, server: &Simulation) {
        let theirs = server.vm.collision_groups();
        self.set_collision_groups(&theirs.borrow());
    }

    /// The server's collision groups, here too.
    pub(crate) fn set_collision_groups(&mut self, groups: &rbx_lua::server::CollisionGroups) {
        let mine = self.vm.collision_groups();
        if *mine.borrow() != *groups {
            *mine.borrow_mut() = groups.clone();
            self.dirty = true;
        }
    }

    fn rebuild_if_changed(&mut self) {
        let groups = self.vm.collision_groups();
        if *groups.borrow() != self.built_groups {
            self.built_groups = groups.borrow().clone();
            self.dirty = true;
        }
        if self.dirty
            || !self.added.is_empty()
            || !self.removed.is_empty()
            || !self.refit.is_empty()
            || !self.rejoined.is_empty()
            || !self.rerig.is_empty()
        {
            self.rebuild();
        }
    }

    /// Builds the world again, or only what was added and removed when
    /// that is enough.
    fn rebuild(&mut self) {
        self.bring_along();
        self.parting.clear();
        self.parted.clear();
        self.late = Late::default();
        let joints = std::mem::take(&mut self.unbuilt_joints);
        self.pull(&joints);
        let added = std::mem::take(&mut self.added);
        let removed = std::mem::take(&mut self.removed);
        let refit = std::mem::take(&mut self.refit);
        let mut rejoined = std::mem::take(&mut self.rejoined);
        self.world.forget_welds(&rejoined);
        self.world.forget_welds(&removed);
        let mut rig = std::mem::take(&mut self.rerig);
        let groups = self.vm.collision_groups();
        let groups = groups.borrow();
        let dom = self.dom.borrow();
        if !self.dirty {
            let present = |r| dom.get(r).is_some() && in_workspace(&dom, r);
            let roots: Vec<Ref> = added.into_iter().filter(|&r| present(r)).collect();
            if self.world.remove(
                &dom,
                self.db,
                &groups,
                &removed,
                present,
                &mut rejoined,
                &mut rig,
            ) && self.world.refit(&dom, self.db, &groups, &refit, &mut rig)
            {
                self.world
                    .add(&dom, self.db, &groups, &roots, &mut rejoined, &mut rig);
                if self
                    .world
                    .rejoin(&dom, self.db, &groups, &rejoined, present, &mut rig)
                {
                    self.world.rig(&dom, self.db, &rig, present);
                    return;
                }
            }
        }
        self.world.rebuild(&dom, self.db, &groups);
        self.dirty = false;
        self.full_rebuilds += 1;
    }

    /// How many times the client laid its GUI out, for tests.
    pub fn gui_layouts(&self) -> u64 {
        self.shared.borrow().gui.layouts
    }

    /// How many times the whole physics world was built again rather than
    /// just what changed: tests hold big places to it.
    #[doc(hidden)]
    pub fn full_rebuilds(&self) -> u64 {
        self.full_rebuilds
    }

    /// `Workspace.PhysicsSteppingMethod`: only `Fixed` keeps everything
    /// at 240 Hz; `Default` stepped adaptively on the server we recorded.
    fn adaptive_stepping(&self) -> bool {
        const FIXED: u32 = 1;
        let dom = self.dom.borrow();
        let method = dom
            .root_refs()
            .iter()
            .filter_map(|r| dom.get(*r))
            .find(|i| i.class() == "Workspace")
            .and_then(|w| self.db.stored_or_default(w, "PhysicsSteppingMethod"))
            .map(|(_, v)| v.clone());
        !matches!(method, Some(Variant::Enum(FIXED)))
    }

    fn workspace_numbers(&self) -> (f64, f64) {
        let dom = self.dom.borrow();
        let workspace = dom
            .root_refs()
            .iter()
            .filter_map(|r| dom.get(*r))
            .find(|i| i.class() == "Workspace");
        let number = |name: &str, default: f64| {
            workspace
                .and_then(|w| self.db.stored_or_default(w, name))
                .and_then(|(_, v)| match v {
                    Variant::Float32(x) => Some(f64::from(*x)),
                    Variant::Float64(x) => Some(*x),
                    _ => None,
                })
                .unwrap_or(default)
        };
        (
            number("Gravity", DEFAULT_GRAVITY),
            number("FallenPartsDestroyHeight", DEFAULT_FALLEN_HEIGHT),
        )
    }

    /// Scripts placed from now on wait for [`Simulation::release_scripts`]:
    /// a client's LocalScript in a replicated ScreenGui starts with all its
    /// siblings there, as in Roblox, though the instances (and their
    /// events) arrive one at a time.
    pub(crate) fn hold_scripts(&mut self) {
        self.held_scripts.get_or_insert_with(Vec::new);
    }

    pub(crate) fn holding_scripts(&self) -> bool {
        self.held_scripts.is_some()
    }

    pub(crate) fn release_scripts(&mut self) {
        for root in self.held_scripts.take().unwrap_or_default() {
            self.start_scripts_under(root);
        }
    }

    fn start_scripts_under(&mut self, root: Ref) {
        if let Some(held) = &mut self.held_scripts {
            held.push(root);
            return;
        }
        let found: Vec<Ref> = {
            let dom = self.dom.borrow();
            let client = self.shared.borrow().players.client_roots(&dom);
            let role = self.role;
            let mut under = scripts::subtree(&dom, root);
            // The local player can arrive after its character (a client
            // joining a place whose character already spawned): the
            // character's LocalScripts (Animate) start with the player.
            if let [player, character] = client[..] {
                if under.contains(&player) {
                    under.extend(scripts::subtree(&dom, character));
                }
            }
            under
                .into_iter()
                .filter(|r| {
                    (role != Role::Client && scripts::runs(&dom, *r))
                        || (role != Role::Server && scripts::runs_on_client(&dom, *r, &client))
                })
                .collect()
        };
        for script in found {
            if let Err(err) = self.vm.start_script(script) {
                self.output
                    .push_text(rbx_lua::LineKind::Error, err.to_string());
            }
        }
    }

    /// Feeds what scripts changed to physics: a moved part moves its body,
    /// a velocity write sets it, anything structural rebuilds the world
    /// before the next step. Scripts newly placed where they run start.
    fn apply(&mut self, changes: Vec<Change>) {
        self.seen(&changes);
        let first = self.dom.borrow().mutations() + 1 - changes.len() as u64;
        self.shared
            .borrow_mut()
            .note(&self.dom.borrow(), first, &changes);
        if let Some(stream) = &mut self.stream {
            stream.extend(
                changes
                    .iter()
                    .cloned()
                    .enumerate()
                    .map(|(i, c)| (first + i as u64, c)),
            );
        }

        for (i, change) in changes.iter().cloned().enumerate() {
            match change {
                // A character can arrive before the player's `Character`
                // names it (a respawn): its LocalScripts start then.
                Change::Property { referent, name } if name == "Character" => {
                    let character = match self
                        .dom
                        .borrow()
                        .get(referent)
                        .map(|i| i.properties().get("Character").cloned())
                    {
                        Some(Some(Variant::Ref(r))) => Some(r),
                        _ => None,
                    };
                    if let Some(character) = character {
                        self.start_scripts_under(character);
                    }
                }
                Change::Property { referent, name } => {
                    // One just made is painted with once it's put in.
                    let is_new = || changes[..i].contains(&Change::Added(referent));
                    if self.is_body_colors(referent) && !is_new() {
                        let mut dom = self.dom.borrow_mut();
                        crate::body_colors::paint(&mut dom, self.db, referent, Some(&name));
                    }
                    self.property_changed(referent, &name, &changes[i + 1..])
                }
                Change::Added(referent) | Change::Parent { referent, .. } => {
                    let moved = match change {
                        Change::Parent { old, .. } => Some(old),
                        _ => None,
                    };
                    self.wear(referent, moved, &changes[i + 1..]);
                    self.dirty |= self.is_variant(referent);
                    if !in_workspace(&self.dom.borrow(), referent) {
                        let dom = self.dom.borrow();
                        let from = self.removed.len();
                        self.removed.extend(
                            scripts::subtree(&dom, referent)
                                .into_iter()
                                .filter(|r| self.world.is_part(*r) || self.world.is_joint(*r)),
                        );
                        let gone = self.removed[from..].iter();
                        self.parting
                            .extend(gone.flat_map(|r| self.world.held_by(*r)));
                    } else if self.touches_physics(referent) {
                        self.snap(referent);
                        self.added.push(referent);
                    }
                    // A client's Terrain arrives with the place, voxels and
                    // all.
                    let terrain = crate::terrain::find(&self.dom.borrow());
                    if terrain.is_some() && self.shared.borrow().terrain.referent != terrain {
                        let dom = self.dom.borrow();
                        self.shared.borrow_mut().terrain.load(&dom);
                    }
                    self.watch_sounds_under(referent);
                    if in_workspace(&self.dom.borrow(), referent) {
                        let dom = self.dom.borrow();
                        let under = scripts::subtree(&dom, referent);
                        self.shared.borrow_mut().explosions.watch(&dom, &under);
                    }
                    self.start_scripts_under(referent);
                }
                Change::Removed(referent) => {
                    self.dirty |= self.is_variant(referent);
                    if self.world.is_part(referent) || self.world.is_joint(referent) {
                        self.removed.push(referent);
                        self.parting.extend(self.world.held_by(referent));
                    }
                }
                Change::Class(_) => self.dirty = true,
            }
        }
        self.shared.borrow_mut().placed_alone.clear();
        self.pull_together();
    }

    fn is_body_colors(&self, referent: Ref) -> bool {
        let dom = self.dom.borrow();
        dom.get(referent).is_some_and(|i| i.class() == "BodyColors")
    }

    /// The joints in `pulling` put their parts where they hold them.
    fn pull_together(&mut self) {
        let joints = std::mem::take(&mut self.pulling);
        let built = self.pull(&joints);
        self.unbuilt_joints.extend(joints);
        // Now: a built assembly still holds its parts the old way, and the
        // moves just written would take all of it along.
        if built {
            self.rebuild();
        }
    }

    /// `joints` put their parts where they hold them: whether that moved any
    /// the world has built.
    fn pull(&mut self, joints: &[Ref]) -> bool {
        if joints.is_empty() {
            return false;
        }
        self.bring_along();
        let pulled = {
            let dom = self.dom.borrow();
            let unbuilt = || match self.dirty {
                true => dom.joints().collect(),
                false => {
                    let roots = self.added.iter().filter(|r| dom.get(**r).is_some());
                    let mut new: Vec<Ref> =
                        roots.flat_map(|&r| scripts::subtree(&dom, r)).collect();
                    new.extend(&self.rejoined);
                    new.extend(joints);
                    let mut once = HashSet::default();
                    new.retain(|&r| once.insert(r));
                    new
                }
            };
            let posed = || crate::animation::posed_models(&dom, &self.shared.borrow().animations);
            let remote = self.shared.borrow().tools.remote;
            snap::pull(&dom, self.db, &self.world, joints, unbuilt, posed, remote)
        };
        if pulled.is_empty() {
            return false;
        }
        self.rejoined
            .extend(joints.iter().filter(|j| self.world.is_joint(**j)));
        let built = pulled.iter().any(|(part, _)| self.world.is_part(*part));
        self.carry(pulled);
        built
    }

    /// A `MaterialVariant`, also one just destroyed: the parts that use it
    /// weigh something else once it comes or goes.
    fn is_variant(&self, referent: Ref) -> bool {
        self.dom
            .borrow()
            .get_or_destroyed(referent)
            .is_some_and(|i| i.class() == "MaterialVariant")
    }

    /// An accessory a server script parented to a character is put on, as
    /// `AddAccessory` would, and one it moved out (`moved`: from where) is
    /// taken off. A client is sent what holds it.
    /// `after` is what changed since.
    fn wear(&mut self, referent: Ref, moved: Option<Option<Ref>>, after: &[Change]) {
        let put_on = !self.shared.borrow().players.client
            && crate::accessories::is_accessory(&self.dom.borrow(), self.db, referent);
        if put_on {
            let mut dom = self.dom.borrow_mut();
            if let Some(old) = moved {
                crate::accessories::let_go(&mut dom, self.db, referent, old);
            }
            let since = |joint| {
                after.iter().any(|change| {
                    matches!(change, Change::Added(r) | Change::Parent { referent: r, .. } if *r == joint)
                })
            };
            let own = crate::accessories::held_since(&dom, self.db, referent, since);
            crate::accessories::hold(&mut dom, self.db, referent, moved.is_some() && !own);
        }
        // One a script put on; a character that spawns with its own came
        // painted as it should be.
        if moved.is_some() && !self.shared.borrow().players.client {
            crate::body_colors::paint(&mut self.dom.borrow_mut(), self.db, referent, None);
        }
    }

    /// `after` is what changed since.
    fn property_changed(&mut self, referent: Ref, name: &str, after: &[Change]) {
        let dom = self.dom.borrow();
        let Some(instance) = dom.get(referent) else {
            return;
        };
        let class = instance.class();
        if snap::CLASSES.contains(&class) && snap::PROPERTIES.contains(&name) {
            self.pulling.push(referent);
        }
        // The player's own settings, outside the DataModel: shift lock and
        // first person ask for the character to turn with the camera.
        if class == "UserGameSettings" {
            if name == "RotationType" {
                const CAMERA_RELATIVE: u32 = 1;
                let on = matches!(
                    instance.properties().get("RotationType"),
                    Some(Variant::Enum(CAMERA_RELATIVE))
                );
                self.shared.borrow_mut().humanoids.rotation_camera_relative = on;
            }
            return;
        }
        // Terrain's voxels come back from an edit or the server, not a shape.
        if class == "Terrain" {
            if matches!(name, "SmoothGrid" | "MaterialColors") {
                let merged = self.shared.borrow_mut().terrain.changed(&dom, referent);
                drop(dom);
                if merged {
                    self.shared
                        .borrow_mut()
                        .terrain
                        .write_back(&mut self.dom.borrow_mut());
                }
            }
            return;
        }
        let is_part = self.db.is_subclass_of(class, "BasePart");
        let is_joint = self.db.is_subclass_of(class, "JointInstance")
            || matches!(class, "WeldConstraint" | "RigidConstraint");
        // Constraint parameters are re-read every frame; what a constraint
        // joins (and where its attachments sit) needs a rebuild.
        if crate::physics::is_constraint(class) {
            // A kinematic `AnimationConstraint` is a rigid joint, any other a
            // drive: a switch between the two changes both.
            if class == "AnimationConstraint" && in_workspace(&dom, referent) {
                if name == "Transform" {
                    drop(dom);
                    let mut shared = self.shared.borrow_mut();
                    shared.animations.scripted.insert(referent);
                    return;
                }
                if matches!(
                    name,
                    "Attachment0" | "Attachment1" | "Enabled" | "IsKinematic"
                ) {
                    drop(dom);
                    self.snap(referent);
                    self.rejoined.push(referent);
                    self.rerig.push(referent);
                    return;
                }
            }
            let switch = matches!(
                name,
                "Attachment0" | "Attachment1" | "Enabled" | "LimitsEnabled" | "Mode"
            ) || name.ends_with("AlignmentMode");
            if switch && (in_workspace(&dom, referent) || self.world.is_joint(referent)) {
                self.rerig.push(referent);
            }
            return;
        }
        if crate::physics::is_no_collision(class) {
            if in_workspace(&dom, referent) {
                self.world.keep_apart(self.db, referent, Some(instance));
            }
            return;
        }
        if self.db.is_subclass_of(class, "Attachment") {
            if self.world.is_joint(referent) && name != "Name" {
                // Only the constraints built on it, when that's all it is.
                let on = self.world.rigged_on(referent);
                if on.is_empty() {
                    self.dirty = true;
                }
                self.rerig.extend(on);
            }
            return;
        }
        // What parts of that material weigh and how they slide.
        if class == "MaterialVariant" || (class == "MaterialService" && name.ends_with("Name")) {
            self.dirty = true;
            return;
        }
        if !(is_part || is_joint) {
            if matches!(class, "Script" | "LocalScript") && name != "Source" {
                let disabled =
                    matches!(name, "Enabled" | "Disabled") && !scripts::enabled(&dom, referent);
                drop(dom);
                if disabled {
                    if let Err(err) = self.vm.stop_script(referent) {
                        self.output
                            .push_text(rbx_lua::LineKind::Error, err.to_string());
                    }
                } else {
                    self.start_scripts_under(referent);
                }
            }
            return;
        }
        // A part outside Workspace (a template in ReplicatedStorage being
        // posed) has no body: moving it rebuilds nothing.
        let placed = in_workspace(&dom, referent);
        let unbuilt = is_part && !self.world.is_part(referent) && placed;
        if unbuilt {
            self.added.push(referent);
            return;
        }
        if class == "Motor6D" && name == "Transform" && placed {
            drop(dom);
            self.shared
                .borrow_mut()
                .animations
                .scripted
                .insert(referent);
            return;
        }
        if STRUCTURAL.contains(&name) && placed {
            // A part's own shape and surface: its assembly is built again.
            if is_part {
                self.refit.push(referent);
                if name == "Anchored" {
                    let anchored = crate::humanoid::flag(&dom, self.db, referent, name);
                    drop(dom);
                    if anchored {
                        self.bring_along();
                    }
                    self.world.set_anchored(referent, anchored);
                    if anchored {
                        self.world
                            .measure_welds(&self.dom.borrow(), referent, false);
                    } else {
                        self.let_go(referent, after);
                    }
                }
            } else {
                self.rejoined.push(referent);
                self.parting.extend(self.world.held_by(referent));
            }
            return;
        }
        if !is_part {
            return;
        }
        let read = |n: &str| {
            self.db
                .stored_or_default(instance, n)
                .map(|(_, v)| v.clone())
        };
        match name {
            "CFrame" => {
                if let Some(Variant::CFrame(cf)) = read("CFrame") {
                    drop(dom);
                    if self.world.is_remote(referent) {
                        self.overruled.push(referent);
                    }
                    if self.moves_apart(referent, &cf) {
                        self.shared.borrow_mut().humanoids.turned(referent, &cf);
                        return;
                    }
                    // The server's frame brings every part it moved: an
                    // anchored assembly's go where it says one by one.
                    let alone = if self.shared.borrow().tools.remote {
                        self.world.is_held(referent)
                    } else {
                        self.shared.borrow_mut().placed_alone.remove(&referent)
                            && self.world.weld_constrained(&self.dom.borrow(), referent)
                    };
                    if alone {
                        self.world.place_alone(referent, &cf);
                        if !self.shared.borrow().tools.remote {
                            self.world.measure_welds(&self.dom.borrow(), referent, true);
                        }
                    } else if !self.world.stands_at(referent, &cf) {
                        if self.follows(referent) {
                            return;
                        }
                        let late = self.late_along(referent, &cf, after);
                        let carried = self.world.teleport(referent, &cf);
                        self.world.note_moved(referent, cf);
                        self.carry(carried);
                        // Now, or their own change would take this one along.
                        for (other, at) in &late {
                            self.world.teleport(*other, at);
                            self.world.note_moved(*other, *at);
                        }
                        self.carry(late);
                    }
                    self.shared.borrow_mut().humanoids.turned(referent, &cf);
                }
            }
            "AssemblyLinearVelocity" | "Velocity" | "AssemblyAngularVelocity" | "RotVelocity" => {
                let angular = matches!(name, "AssemblyAngularVelocity" | "RotVelocity");
                if let Some(Variant::Vector3(v)) = instance.properties().get(name).cloned() {
                    drop(dom);
                    self.world.set_velocity(referent, v, angular);
                }
            }
            _ => {}
        }
    }

    /// Moves `part` to `to` when its assembly came apart since the world was
    /// built: what still holds to it goes along, the seat it just left
    /// doesn't. In the DOM alone, which the body is built from next.
    fn moves_apart(&mut self, part: Ref, to: &rbx_dom::CFrameData) -> bool {
        let Some(assembly) = self.world.assembly_of(part) else {
            return false;
        };
        if !self.parting.contains(&assembly) {
            return false;
        }
        if (self.parted.get(&part)).is_some_and(|at| crate::physics::same_place(at, to)) {
            return true;
        }
        let (with, root) = {
            let dom = self.dom.borrow();
            let rejoined = self.rejoined.clone();
            let with = snap::held_with(&dom, self.db, &self.world, part, rejoined);
            let root = crate::joints::root_of(&dom, self.db, &with);
            (with, root.filter(|root| *root != part))
        };
        // As in `follows`.
        let theirs = self.shared.borrow().tools.remote || self.world.is_remote(part);
        if theirs && root.is_some_and(|root| self.parted.contains_key(&root)) {
            self.parted.insert(part, *to);
            return true;
        }
        self.bring_along();
        let along = self.world.along(part, to, &with);
        self.parted.extend(along.iter().copied());
        self.carry(along);
        true
    }

    /// `part` was let go: what holds it to an anchored part that moved away
    /// puts it back at once. `after` is what changed since.
    fn let_go(&mut self, part: Ref, after: &[Change]) {
        // The server's frame brings every part it moved.
        if self.shared.borrow().tools.remote {
            return;
        }
        let back = {
            let dom = self.dom.borrow();
            let posed = || crate::animation::posed_models(&dom, &self.shared.borrow().animations);
            snap::let_go(&dom, &self.world, part, posed)
        };
        let joints = self.world.joints_of(part);
        self.world.forget_welds(&joints);
        let Some(snap::LetGo { to, offset, with }) = back else {
            return;
        };
        // Physics is where it was at this change, the DOM where the last
        // one left it.
        let (Some(was), Some(stays)) = (self.world.stands(part), self.world.stands(to)) else {
            return;
        };
        let by = stays * offset * was.inverse();
        for &other in &with {
            if let Some(at) = self.world.stands(other) {
                (self.world).place_alone(other, &crate::physics::cframe_of(&(by * at)));
            }
        }
        let moves = |part: Ref| {
            (after.iter()).any(|change| {
                matches!(change, Change::Property { referent, name } if *referent == part && name == "CFrame")
            })
        };
        if moves(part) && !moves(to) {
            return; // and takes the other along from there
        }
        let at: Vec<_> = {
            let dom = self.dom.borrow();
            let read = |part| {
                let at = crate::humanoid::cframe(&dom, self.db, part)?;
                Some(crate::physics::pose_of(&at))
            };
            let (Some(was), Some(stays)) = (read(part), read(to)) else {
                return;
            };
            let by = stays * offset * was.inverse();
            (with.iter())
                .filter_map(|&other| Some((other, crate::physics::cframe_of(&(by * read(other)?)))))
                .collect()
        };
        self.carry(at);
    }

    /// Where the parts go that hold to `part` by joints the world has yet to
    /// build, when `part` goes to `to`: something a script welded on just
    /// before. Not one it moves itself `after`.
    fn late_along(
        &mut self,
        part: Ref,
        to: &rbx_dom::CFrameData,
        after: &[Change],
    ) -> Vec<(Ref, rbx_dom::CFrameData)> {
        let new = (self.added.len(), self.rejoined.len());
        // The server's frame brings every part it moved.
        if new == (0, 0) || self.shared.borrow().tools.remote {
            return Vec::new();
        }
        let dom = self.dom.borrow();
        if self.late.new != new {
            let under = (self.added.iter()).flat_map(|&r| scripts::subtree(&dom, r));
            let mut late = Late {
                new,
                ..Late::default()
            };
            for joint in under.chain(self.rejoined.iter().copied()) {
                let ends = (dom.get(joint))
                    .and_then(|i| crate::physics::joint_parts(&dom, self.db, i))
                    .map(|(a, b)| (self.world.assembly_of(a), self.world.assembly_of(b)));
                if let Some((a, b)) = ends.filter(|(a, b)| a != b) {
                    late.joints.push(joint);
                    late.on.extend([a, b].into_iter().flatten());
                }
            }
            self.late = late;
        }
        let own = self.world.assembly_of(part);
        let (Some(was), true) = (
            self.world.stands(part),
            own.is_some_and(|own| self.late.on.contains(&own)),
        ) else {
            return Vec::new();
        };
        if crate::physics::same_place(&crate::physics::cframe_of(&was), to) {
            return Vec::new();
        }
        let by = crate::physics::pose_of(to) * was.inverse();
        let joints = self.late.joints.clone();
        let mut along = snap::taken_along(&dom, self.db, &self.world, part, joints);
        along.retain(|&other| {
            let moves = |change: &Change| {
                matches!(change, Change::Property { referent, name } if *referent == other && name == "CFrame")
            };
            self.world.assembly_of(other) != own && !after.iter().any(moves)
        });
        (along.into_iter())
            .filter_map(|other| {
                let at = crate::humanoid::cframe(&dom, self.db, other)?;
                let to = by * crate::physics::pose_of(&at);
                Some((other, crate::physics::cframe_of(&to)))
            })
            .collect()
    }

    /// Whether the root of `part`'s assembly was placed since the last step
    /// where another peer has a say: that says where they go. A limb's pose
    /// there isn't the one here, and going by it would shift the lot.
    fn follows(&mut self, part: Ref) -> bool {
        if !(self.shared.borrow().tools.remote || self.world.is_remote(part)) {
            return false;
        }
        let parts = self.world.assembly_parts(part);
        if parts.len() < 2 {
            return false;
        }
        let follows = !self.placed.is_empty()
            && crate::joints::root_of(&self.dom.borrow(), self.db, parts)
                .is_some_and(|root| root != part && self.placed.contains(&root));
        self.placed.insert(part);
        follows
    }

    /// The DOM catches up with loose assemblies moved since the last step,
    /// whose parts are about to be read from it.
    fn bring_along(&mut self) {
        let mut dom = self.dom.borrow_mut();
        let along = self.world.took_along();
        // Unlogged, as a step writes it: nobody moved these themselves.
        for (part, cf) in along {
            if let Some(instance) = dom.get_mut(part) {
                (instance.properties_mut()).insert("CFrame".into(), Variant::CFrame(cf));
                self.shared.borrow_mut().moved.insert(part);
            }
        }
    }

    /// Writes where the parts an anchored assembly carried along stand
    /// now (see [`World::teleport`]), as logged edits: they replicate and
    /// redraw like the write that moved them. One already there is left
    /// alone, so the write this logs settles at once.
    fn carry(&mut self, carried: Vec<(Ref, rbx_dom::CFrameData)>) {
        if carried.is_empty() {
            return;
        }
        let mut dom = self.dom.borrow_mut();
        for (part, cf) in carried {
            let there = match dom.get(part).map(|i| i.properties().get("CFrame")) {
                Some(Some(Variant::CFrame(at))) => crate::physics::same_place(at, &cf),
                Some(_) => false,
                None => continue,
            };
            if !there {
                let _ = dom.set_property(part, "CFrame", Variant::CFrame(cf));
            }
        }
    }

    /// Sets off the explosions put in Workspace since the last step: their
    /// `Hit`s, broken joints and pushes (`explosion.rs`).
    fn explode(&mut self) {
        let lifetime = (crate::explosion::LIFETIME * crate::FRAME_HZ) as u64;
        let expired = self
            .shared
            .borrow_mut()
            .explosions
            .expired(self.frame, lifetime);
        for explosion in expired {
            if self.dom.borrow().get(explosion).is_some() {
                self.destroy(explosion);
            }
        }
        let pending = self.shared.borrow_mut().explosions.take(self.frame);
        for explosion in pending {
            let blast = {
                let dom = self.dom.borrow();
                if !in_workspace(&dom, explosion) {
                    continue;
                }
                let bridge = crate::physics::Bridge(self.shared.clone());
                crate::explosion::blast(&bridge, &dom, self.db, explosion)
            };
            for joint in blast.joints {
                self.destroy(joint);
            }
            {
                let bridge = crate::physics::Bridge(self.shared.clone());
                for (part, impulse) in &blast.impulses {
                    bridge.apply_impulse(*part, *impulse, false);
                }
            }
            for (part, distance) in blast.hits {
                self.fire(Event::Signal {
                    owner: explosion,
                    name: "Hit".into(),
                    args: vec![
                        rbx_lua::server::Arg::Instance(part),
                        rbx_lua::server::Arg::Number(distance),
                    ],
                });
            }
        }
    }

    fn watch_sounds_under(&mut self, root: Ref) {
        let dom = self.dom.borrow();
        let mut shared = self.shared.borrow_mut();
        let client = self.role == Role::Client;
        for r in scripts::subtree(&dom, root) {
            match dom.get(r).map(|i| i.class()) {
                Some("Sound") => shared.sounds.watch(r),
                // A client starts on an image the moment its label arrives.
                Some(class) if client && crate::images::is_property(class, "IsLoaded") => {
                    shared.images.watch(&dom, r)
                }
                Some(class) if crate::video::watches(class) => shared.videos.watch(r),
                Some(class) if crate::audio_api::watches(class) => shared.audio.watch(r),
                _ => {}
            }
        }
    }

    /// The joints under `root` pull their parts together (`snap.rs`).
    /// Kinematic `AnimationConstraint`s whose parts stand apart pull them together from now on, as a rig's do (the golden's bar is in
    /// place frames after it was put 2 studs off). A rig built in place
    /// needs nothing.
    fn snap(&mut self, root: Ref) {
        let dom = self.dom.borrow();
        let mut shared = self.shared.borrow_mut();
        let under = scripts::subtree(&dom, root);
        let pulls = |r: &&Ref| (dom.get(**r)).is_some_and(|i| snap::CLASSES.contains(&i.class()));
        self.pulling.extend(under.iter().filter(pulls));
        let apart = under
            .into_iter()
            .filter(|&r| crate::animation::stands_apart(&dom, r));
        shared.animations.scripted.extend(apart);
    }

    /// Whether `root`'s arrival or move changes the world: physical
    /// instances that came into Workspace, or ones with bodies that left.
    /// Whether the subtree at `root` (in Workspace) has anything physics
    /// builds.
    fn touches_physics(&self, root: Ref) -> bool {
        let dom = self.dom.borrow();
        scripts::subtree(&dom, root).into_iter().any(|r| {
            dom.get(r).is_some_and(|i| {
                let class = i.class();
                self.db.is_subclass_of(class, "BasePart")
                    || self.db.is_subclass_of(class, "JointInstance")
                    || matches!(class, "WeldConstraint" | "RigidConstraint")
                    || crate::physics::is_constraint(class)
                    || crate::physics::is_no_collision(class)
            })
        })
    }

    fn collect_output(&mut self) {
        self.output.extend(self.vm.take_output());
        let failures = {
            let mut shared = self.shared.borrow_mut();
            let mut all = std::mem::take(&mut shared.sounds.failures);
            all.append(&mut shared.animations.failures);
            all
        };
        for line in failures {
            self.output.push_text(rbx_lua::LineKind::Warn, line);
        }
    }
}

/// Whether `r` is under Workspace, where parts have bodies.
fn in_workspace(dom: &WeakDom, r: Ref) -> bool {
    let mut at = Some(r);
    while let Some(current) = at {
        let Some(instance) = dom.get(current) else {
            return false;
        };
        if instance.class() == "Workspace" {
            return true;
        }
        at = dom.parent(current);
    }
    false
}

/// A `leaderstats` value as the player list shows it (M18 probe on a real
/// client): thousands separated by commas, a fraction kept; once that runs
/// past 7 characters, cut to K, M or B with one decimal under 100 (12.3K,
/// 1.2M, 123M, 1B, 1,000B). A BoolValue isn't shown.
fn stat_text(value: Option<&Variant>) -> Option<String> {
    Some(match value? {
        Variant::Int64(v) => stat_number(*v as f64),
        Variant::Int32(v) => stat_number(f64::from(*v)),
        Variant::Float64(v) => stat_number(*v),
        Variant::Float32(v) => stat_number(f64::from(*v)),
        Variant::String(v) => v.clone(),
        _ => return None,
    })
}

fn stat_number(v: f64) -> String {
    let commas = |whole: u64| {
        let digits = whole.to_string();
        let mut out = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                out.push(',');
            }
            out.push(c);
        }
        out
    };
    let sign = if v < 0.0 { "-" } else { "" };
    let a = v.abs();
    // Rust's shortest form gives the fraction as typed (1234.1, not
    // 1234.0999…).
    let typed = format!("{a}");
    let fraction = typed.find('.').map_or("", |dot| &typed[dot..]);
    let plain = format!("{sign}{}{fraction}", commas(a.trunc() as u64));
    if plain.trim_start_matches('-').len() <= 7 || !a.is_finite() {
        return plain;
    }
    let (scaled, suffix) = match a {
        a if a >= 1e9 => (a / 1e9, "B"),
        a if a >= 1e6 => (a / 1e6, "M"),
        _ => (a / 1e3, "K"),
    };
    let body = if scaled < 100.0 {
        let tenths = (scaled * 10.0).trunc() / 10.0;
        let text = format!("{tenths:.1}");
        text.strip_suffix(".0").map(str::to_owned).unwrap_or(text)
    } else {
        commas(scaled.trunc() as u64)
    };
    format!("{sign}{body}{suffix}")
}

/// What `AssetService` downloads through outside a run (the editor's
/// command bar and plugins), the same way a run does.
pub fn asset_source(
    fetcher: std::sync::Arc<dyn rbx_assets::AssetFetcher>,
) -> std::sync::Arc<dyn rbx_lua::server::AssetSource> {
    std::sync::Arc::new(Models(fetcher))
}

/// `AssetService:LoadAssetAsync`'s models and `ContentProvider`'s
/// preloads: the asset cache first (an offline pack, an earlier run), else
/// the asset fetcher, kept.
struct Models(std::sync::Arc<dyn rbx_assets::AssetFetcher>);

impl std::fmt::Debug for Models {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Models")
    }
}

impl rbx_lua::server::AssetSource for Models {
    fn fetch(&self, id: u64) -> Result<Vec<u8>, String> {
        if let Some(bytes) = crate::replay::cached(Some(&self.0), id) {
            return Ok(bytes);
        }
        let bytes = self.0.fetch_id(id).map_err(|e| match e {
            rbx_assets::FetchError::NotFound(_) => "HTTP 404 (Not Found)".to_owned(),
            other => other.to_string(),
        })?;
        crate::replay::keep_asset(&*self.0, id, &bytes);
        Ok(bytes)
    }

    fn fetch_thumb(&self, spec: &str) -> Result<Vec<u8>, String> {
        self.0.fetch_thumb(spec).map_err(|e| e.to_string())
    }

    fn warm_mesh(
        &self,
        vertices: Vec<[f32; 3]>,
        triangles: Vec<[u32; 3]>,
        size: [f32; 3],
        fidelity: &str,
    ) {
        crate::physics::warm_mesh(vertices, triangles, size, fidelity);
    }

    fn warm_model(&self, model: &WeakDom) {
        crate::physics::warm_model(model);
    }

    /// Content shipped with the client (`rbxasset://`) and thumbnails are
    /// always there to a client; an asset id has to be had. A decal id
    /// fails as a real client's does: its asset is the model wrapping the
    /// image, not an image.
    fn preload(&self, content: &str) -> Result<(), String> {
        match rbx_assets::AssetRef::parse(content) {
            Ok(rbx_assets::AssetRef::Id(id)) => {
                let bytes = self.fetch(id)?;
                let asset = rbx_assets::Asset {
                    kind: rbx_assets::sniff(&bytes),
                    bytes,
                };
                match rbx_assets::wrapped_image(&asset) {
                    Some(_) => Err("Asset type does not match requested type".to_owned()),
                    None => Ok(()),
                }
            }
            Ok(_) => Ok(()),
            Err(err) => Err(err.to_string()),
        }
    }
}

#[cfg(test)]
mod stat_tests {
    use super::stat_number;

    #[test]
    fn leaderstats_numbers_read_as_the_real_client_shows_them() {
        for (value, shown) in [
            (0.0, "0"),
            (0.5, "0.5"),
            (1000.0, "1,000"),
            (1000.5, "1,000.5"),
            (9999.5, "9,999.5"),
            (12345.0, "12,345"),
            (12345.5, "12.3K"),
            (123456.5, "123K"),
            (766001.0, "766,001"),
            (766001.5, "766K"),
            (1234567.0, "1.2M"),
            (12345678.0, "12.3M"),
            (123456789.0, "123M"),
            (1e9, "1B"),
            (1e12, "1,000B"),
            (1e15, "1,000,000B"),
        ] {
            assert_eq!(stat_number(value), shown, "{value}");
        }
    }
}
