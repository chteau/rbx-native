//! Humanoids: the state machine, health and death, `Move`/`MoveTo`, jumps,
//! climbing, seats, and the drive handed to physics every frame
//! (`physics::Drive`). Clean room: written from the Humanoid docs and the
//! Humanoid goldens recorded on a real server; numbers are cited where
//! they're used.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use rbx_dom::{CFrameData, Change, Ref, Variant, Vector3Data, WeakDom};
use rbx_lua::server::{Arg, CallReply, Event};
use rbx_reflection::ReflectionDatabase;
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

use crate::physics::{Drive, DriveMode, SwimDrive, World, FLOOR_REACH};

pub(crate) mod wire;

/// Frames without a floor before Running turns to Freefall (HumanoidDrop and
/// HumanoidSensor: `Running>Freefall@7`, the ledge 7 frames after the floor
/// went).
const FREEFALL_FRAMES: u32 = 7;
/// Frames a character stays Landed (HumanoidDrop `Landed>Running` 2 after).
const LANDED_FRAMES: u32 = 2;
/// `MoveTo` gives up after 8 s (HumanoidMoveTo `timeout`: 480 beats).
const MOVE_TO_TIMEOUT: u64 = 480;
/// A `MoveTo` counts as there once the root, where the last frame left it,
/// is this close (HumanoidMoveTo `near_5`, `near_12`, `near_20` and the
/// 0.87 stud short `arrive_dx` bound it to 1.01 to 1.07).
const MOVE_TO_REACHED: f64 = 1.04;
/// JumpPower 30, 50, 70, 100 take off at 1.06 times the power
/// (HumanoidJumpScale); JumpHeight h at sqrt(2 g h).
pub(crate) const JUMP_POWER_SCALE: f64 = 1.06;
/// Climbing speed per WalkSpeed: 11.2 stud/s at 16 (HumanoidClimb).
const CLIMB_PER_WALKSPEED: f64 = 0.7;
/// How far from a truss an R15 holds while climbing (HumanoidClimb
/// `r15_gap` 1.96 = 1 + 0.5 + 0.46); an R6 holds against it.
const CLIMB_GAP_R15: f64 = 0.46;
/// A truss this close past the holding gap starts a climb, and the rig
/// walks in to the gap as it climbs (HumanoidClimb `_r15_x`, `_r6_x`: an
/// R15 starts 0.15 stud past it, not 0.42; an R6 only once it touches).
const CLIMB_REACH_R15: f64 = 0.25;
const CLIMB_REACH_R6: f64 = 0.1;
/// Swim speed per WalkSpeed at the surface (SwimMove `_*_fast`: 23.6 and
/// 27 stud/s at 32, Swim `vx*`: 11.8 and 13.5 at 16).
const SWIM_PER_WALKSPEED_R15: f64 = 0.715;
const SWIM_PER_WALKSPEED_R6: f64 = 0.845;
/// How fast an R15 swimmer's motion dies out, per second, on top of the
/// water's own drag (WaterEntry `r15_lake*_vy`: from 96 stud/s to 11 in 6
/// frames, an R6 still at 34; Swim `_r15_sink` settles in a second where an
/// R6 one bobs for two; SwimMove `_r15_rise`: let go deep down it floats up
/// at 4.7 stud/s, an R6 at 9.3).
const SWIM_DAMPING_R15: f64 = 9.2;
/// The water fraction at the root, 0.5 being the surface, that starts
/// Swimming from a fall or a jump: 1.07 studs over the surface for an R6,
/// 0.48 for an R15, where the root was this many seconds back.
///
/// Fitted so every Freefall > Swimming lands on the real client's frame:
/// WaterEntry `*_trace` (falls at 47 to 140 stud/s), SwimMove
/// `_*_jumphold` (hops at 47) and Swim `_*_jump`. An R6 swims from 0.85
/// over at 48 stud/s but not from 0.76 at 100, and swims again from 1.15
/// over on its way up, an R15 doesn't from 1.32. The falls are read off
/// our own trajectory, which runs up to 0.2 stud above Roblox's by then.
const SWIM_DEPTH_R6: f64 = 0.233;
const SWIM_DEPTH_R15: f64 = 0.38;
const SWIM_LAG: f64 = 0.0035;
/// Below this water fraction at the root a swimmer is out (a stud and a
/// bit over the surface, or the edge's last stud).
const SWIM_LEAVE: f64 = 0.2;
/// An R6 jumping from the surface is held up by the water for that frame
/// (Swim `_r6_jump`: 52.3 stud/s against an R15's 50.8); one already
/// swimming up faster than this isn't (SwimMove `_r6_jumphold`: 47.3 a
/// frame after each hop, like an R15).
const SWIM_RISING: f64 = 5.0;
/// A swimmer can jump once its root is this close under the surface; held
/// deeper, Jump swims it up (SwimMove `_*_jumphold`: the jump goes at 3.9
/// studs down, R6 and R15).
const SWIM_JUMP_DEPTH: f64 = 4.0;
/// Jump held under water pushes a swimmer up this hard, stud/s², on top
/// of the water's push (SwimMove `_*_jumphold`: an R15 climbs 0.585 stud
/// every 3 frames, 11.7 stud/s, an R6 22, from 4.7 and 9.3 let go).
const SWIM_RISE_R15: f64 = 128.0;
const SWIM_RISE_R6: f64 = 132.0;
/// How a swimmer's body leans toward where it swims: the root's up vector
/// heads for MoveDirection plus this much of its facing (SwimMove
/// `_*_down`: up.y -0.895 swimming straight down, -0.507 and 0.506 on the
/// diagonals, 0 level), and stands back up once it stops.
const SWIM_LEAN_FACING: f64 = 0.5;

/// How a rig swims once it's steered, fitted to SwimMove: under water it
/// keeps `share` of its pace across and up or down, and the water lifts it
/// `drift` stud/s on top (an R15 straight down at
/// 9.1 stud/s, on the diagonals 7.5 across and 5.9 down or 9.2 up; an R6 at
/// 10.5, 9.1 and 6.9). At the surface it swims at its whole pace and the
/// lift holds it 0.2 stud under (`*_fast_y`), or a stud over swimming up
/// (`cam_up_dy`). `rate` is how fast the vertical speed follows, per second.
struct Stroke {
    share: f64,
    drift: f64,
    rate: f64,
    /// An R6 let go glides to a stop at this many stud/s² (SwimMove
    /// `_r6_stop`: 13.5 to 0 in 16 frames); an R15 stops like on land.
    coast: Option<f64>,
}

const SWIM_STROKE_R15: Stroke = Stroke {
    share: 0.923,
    drift: 1.55,
    rate: 20.0,
    coast: None,
};
const SWIM_STROKE_R6: Stroke = Stroke {
    share: 0.95,
    drift: 2.4,
    rate: 20.0,
    coast: Some(50.0),
};

impl Stroke {
    /// The share of its pace a swimmer this deep keeps across.
    fn across(&self, depth: f64) -> f64 {
        let under = ((depth - 0.5) / 1.0).clamp(0.0, 1.0);
        1.0 + (self.share - 1.0) * under
    }

    /// The vertical speed a swimmer this deep heads for, moving `up` (the
    /// up part of MoveDirection) at `pace`.
    fn vertical(&self, pace: f64, up: f64, depth: f64) -> f64 {
        let surface = if up > 0.0 {
            (depth + 1.0).clamp(0.0, 1.0)
        } else {
            1.0
        };
        self.share * pace * up * surface + self.drift * (depth - 0.2).clamp(-1.0, 1.0)
    }
}

/// `Enum.HumanoidStateType`, by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    FallingDown,
    Ragdoll,
    GettingUp,
    Jumping,
    Swimming,
    Freefall,
    Flying,
    Landed,
    Running,
    RunningNoPhysics,
    StrafingNoPhysics,
    Climbing,
    Seated,
    PlatformStanding,
    Dead,
    Physics,
    None,
}

const STATES: [State; 17] = [
    State::FallingDown,
    State::Ragdoll,
    State::GettingUp,
    State::Jumping,
    State::Swimming,
    State::Freefall,
    State::Flying,
    State::Landed,
    State::Running,
    State::RunningNoPhysics,
    State::StrafingNoPhysics,
    State::Climbing,
    State::Seated,
    State::PlatformStanding,
    State::Dead,
    State::Physics,
    State::None,
];

impl State {
    pub fn name(self) -> &'static str {
        match self {
            State::FallingDown => "FallingDown",
            State::Ragdoll => "Ragdoll",
            State::GettingUp => "GettingUp",
            State::Jumping => "Jumping",
            State::Swimming => "Swimming",
            State::Freefall => "Freefall",
            State::Flying => "Flying",
            State::Landed => "Landed",
            State::Running => "Running",
            State::RunningNoPhysics => "RunningNoPhysics",
            State::StrafingNoPhysics => "StrafingNoPhysics",
            State::Climbing => "Climbing",
            State::Seated => "Seated",
            State::PlatformStanding => "PlatformStanding",
            State::Dead => "Dead",
            State::Physics => "Physics",
            State::None => "None",
        }
    }

    fn from_name(name: &str) -> Option<State> {
        STATES.iter().copied().find(|s| s.name() == name)
    }

    fn index(self) -> usize {
        STATES.iter().position(|s| *s == self).unwrap_or(0)
    }

    fn arg(self) -> Arg {
        Arg::Enum {
            enum_name: "HumanoidStateType".into(),
            item: self.name().into(),
        }
    }

    /// States the character walks in.
    fn walks(self) -> bool {
        matches!(
            self,
            State::Running
                | State::RunningNoPhysics
                | State::Landed
                | State::Jumping
                | State::Freefall
        )
    }

    fn grounded(self) -> bool {
        matches!(
            self,
            State::Running | State::RunningNoPhysics | State::Landed
        )
    }
}

/// Whether `Enum.HumanoidStateType` has an item called `name`.
pub(crate) fn is_state(name: &str) -> bool {
    State::from_name(name).is_some()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Rig {
    R6,
    R15,
}

#[derive(Clone, Debug)]
struct WalkTo {
    point: [f64; 3],
    part: Option<Ref>,
    started: u64,
}

/// Frames after leaving a seat before touching one sits again.
const SEAT_COOLDOWN: u64 = 60;
const SEAT_JUMP_LIFT: f64 = 0.945;

/// One humanoid the simulation runs.
#[derive(Clone, Debug)]
pub struct Character {
    pub humanoid: Ref,
    pub model: Ref,
    /// The model's descendants this frame, for its floor and truss checks;
    /// gathered again after an edit adds to, takes from or moves within it.
    own: Arc<HashSet<Ref>>,
    own_stale: bool,
    /// Whether the model has its neck, as [`has_neck`] last found; `None`
    /// once an edit to the model may have changed it.
    neck: Option<bool>,
    pub root: Ref,
    pub state: State,
    rig: Rig,
    /// Frames since the state was entered, counted at the end of each
    /// frame's update.
    age: u32,
    no_floor: u32,
    fresh: bool,
    yaw: f64,
    /// How fast AutoRotate is turning it, rad/s.
    spin: f64,
    move_dir: [f64; 3],
    /// `move_dir` as this step walks it: read once `PreAnimation` has fired
    /// (see [`Humanoids::read_moves`]).
    walk_dir: [f64; 3],
    /// How far the root has leaned over swimming, radians, and how fast it
    /// is leaning.
    tilt: [f64; 2],
    /// Studs the root is under the water's surface (within two of it),
    /// and whether it is close enough to the surface to jump out.
    depth: f64,
    surfacing: bool,
    /// Already rising fast, as under water with Jump held.
    rising: bool,
    /// Swimming but stopped and upright over a floor it can stand on.
    wading: bool,
    /// The floor's velocity under the root, zero with no floor.
    floor_velocity: [f64; 3],
    /// The normal of the last floor it walked on, straight up in the air.
    plane: [f64; 3],
    walk_to: Option<WalkTo>,
    /// The speed `Running` last fired with, and the root's ground speed
    /// after the last physics step.
    running: f64,
    speed: f64,
    had_neck: bool,
    disabled: u32,
    stand: f64,
    /// The `HipHeight` `stand` was worked out for: a change moves the
    /// standing height with it (HumanoidPosture `_up`, `_down`).
    hip: f64,
    half: [f64; 3],
    /// A jump's take-off speed and how far the root is lifted first.
    launch: Option<[f64; 2]>,
    /// How far to walk in to a truss this frame while climbing.
    approach: f64,
    /// The frame it died on.
    pub died_at: Option<u64>,
    /// Its limbs collide, the state having let go of the body.
    limp: bool,
    /// The frame it last left a seat: a seat it is still touching doesn't
    /// take it back straight away (HumanoidSeat `jump_sit`).
    left_seat: Option<u64>,
    /// Seated here by `Seat:Sit` while another peer simulates it: that
    /// peer's reports from before the seat reached it don't get it up.
    pub(crate) seated_here: bool,
}

/// Every humanoid in the place, by referent, and what's waiting to fire.
#[derive(Default)]
pub struct Humanoids {
    pub characters: BTreeMap<Ref, Character>,
    /// Every `Humanoid` in the DOM, kept up from its edits.
    found: BTreeSet<Ref>,
    journal: crate::journal::Journal,
    health_seen: HashMap<Ref, f64>,
    /// The frame each character model died on, kept after its humanoid
    /// stops being run (its rig fell into the void, its root was
    /// destroyed): `Players` still respawns it (see [`Humanoids::died_at`]).
    deaths: BTreeMap<Ref, u64>,
    /// Live humanoids no longer run because their rig is gone, to their
    /// model: they die once their neck is gone as well.
    rigless: BTreeMap<Ref, Ref>,
    /// The state a live humanoid was in when it stopped being run, which
    /// `GetState` keeps answering (Studio 0.751: a character whose parts
    /// are all gone, `RequiresNeck` off, still reads Running or Physics).
    last_state: BTreeMap<Ref, State>,
    /// The states a script turned off on a humanoid not in the world yet.
    disabled: BTreeMap<Ref, u32>,
    /// Live humanoids that had a neck when they stopped being run because
    /// their root changed: run again, they keep that, though the neck may
    /// be gone by then (a fall into the void takes the parts over a few
    /// frames), so losing it still kills them.
    necked: BTreeSet<Ref>,
    pub events: Vec<Event>,
    /// `Seat:Sit` calls waiting for their character to reach Workspace:
    /// (humanoid, seat).
    seating: Vec<(Ref, Ref)>,
    /// Instances to destroy (broken joints), in order.
    pub destroy: Vec<Ref>,
    pub frame: u64,
    /// Whether the client's `UserGameSettings.RotationType` is
    /// `CameraRelative` (shift lock, first person).
    pub rotation_camera_relative: bool,
    /// The humanoids turned to a camera's yaw while it is (the local
    /// player's; on a Server Authority server, each player's that sent
    /// one): with AutoRotate on, each turns to that facing, moving or not,
    /// at its usual turn rate.
    pub camera_relative: Vec<(Ref, f64)>,
}

/// `found` after `changes`: a humanoid comes with its `Added` and goes with
/// its `Removed`, wherever it sits.
fn track(found: &mut BTreeSet<Ref>, dom: &WeakDom, changes: &[Change]) {
    for change in changes {
        match change {
            Change::Added(r) | Change::Class(r) => {
                if dom.get(*r).is_some_and(|i| i.class() == "Humanoid") {
                    found.insert(*r);
                } else {
                    found.remove(r);
                }
            }
            Change::Removed(r) => {
                found.remove(r);
            }
            _ => {}
        }
    }
}

/// Marks the characters whose model `changes` add to, take from or move
/// within, for their descendants to be gathered again, and those where a
/// joint may have been made or broken, for their neck to be looked for again.
fn reshape(characters: &mut BTreeMap<Ref, Character>, dom: &WeakDom, changes: &[Change]) {
    let under = |r: Ref, model: Ref| {
        std::iter::successors(Some(r), |&at| dom.parent(at)).any(|at| at == model)
    };
    for change in changes {
        let (a, b, tree) = match change {
            Change::Added(r) => (dom.parent(*r), None, true),
            Change::Parent { old, new, .. } => (*old, *new, true),
            Change::Class(r) => (Some(*r), None, false),
            Change::Property { referent, name }
                if matches!(name.as_str(), "Name" | "Part0" | "Part1") =>
            {
                (Some(*referent), None, false)
            }
            // Gone from the tree: it was the model's if the model held it.
            Change::Removed(r) => {
                for c in characters.values_mut() {
                    if c.own_stale || c.own.contains(r) || *r == c.model {
                        c.own_stale = true;
                        c.neck = None;
                    }
                }
                continue;
            }
            Change::Property { .. } => continue,
        };
        for c in characters.values_mut() {
            let within = |r: Option<Ref>| r.is_some_and(|r| under(r, c.model));
            if within(a) || within(b) {
                c.neck = None;
                c.own_stale |= tree;
            }
        }
    }
}

fn signal(owner: Ref, name: &str, args: Vec<Arg>) -> Event {
    Event::Signal {
        owner,
        name: name.into(),
        args,
    }
}

pub(crate) fn number(dom: &WeakDom, db: &ReflectionDatabase, r: Ref, name: &str) -> f64 {
    let Some(instance) = dom.get(r) else {
        return 0.0;
    };
    match db.stored_or_default(instance, name).map(|(_, v)| v) {
        Some(Variant::Float32(v)) => f64::from(*v),
        Some(Variant::Float64(v)) => *v,
        Some(Variant::Int32(v)) => f64::from(*v),
        Some(Variant::Int64(v)) => *v as f64,
        _ => 0.0,
    }
}

pub(crate) fn flag(dom: &WeakDom, db: &ReflectionDatabase, r: Ref, name: &str) -> bool {
    dom.get(r)
        .and_then(|i| db.stored_or_default(i, name))
        .is_some_and(|(_, v)| matches!(v, Variant::Bool(true)))
}

fn enum_value(dom: &WeakDom, db: &ReflectionDatabase, r: Ref, name: &str) -> u32 {
    match dom.get(r).and_then(|i| db.stored_or_default(i, name)) {
        Some((_, Variant::Enum(v))) => *v,
        _ => 0,
    }
}

pub(crate) fn reference(dom: &WeakDom, r: Ref, name: &str) -> Option<Ref> {
    match dom.get(r)?.properties().get(name) {
        Some(Variant::Ref(v)) if dom.get(*v).is_some() => Some(*v),
        _ => None,
    }
}

pub(crate) fn vector(dom: &WeakDom, db: &ReflectionDatabase, r: Ref, name: &str) -> [f64; 3] {
    match dom.get(r).and_then(|i| db.stored_or_default(i, name)) {
        Some((_, Variant::Vector3(v))) => [f64::from(v.x), f64::from(v.y), f64::from(v.z)],
        _ => [0.0; 3],
    }
}

pub(crate) fn cframe(dom: &WeakDom, db: &ReflectionDatabase, r: Ref) -> Option<CFrameData> {
    match dom.get(r).and_then(|i| db.stored_or_default(i, "CFrame")) {
        Some((_, Variant::CFrame(c))) => Some(*c),
        _ => None,
    }
}

/// `Humanoid:Move(v, true)`: `v` in the current camera's frame, its -Z the
/// camera's look direction laid flat (its up direction when it looks
/// straight down). A swimmer takes the camera's whole turn, so it swims
/// where the camera looks (SwimMove `cam_down_movedir`: 0, -0.71, -0.71).
fn relative_to_camera(dom: &WeakDom, v: [f64; 3], swimming: bool) -> [f64; 3] {
    let Some((camera, _)) = crate::input::camera(dom) else {
        return v;
    };
    let r = camera.rotation.map(f64::from);
    if swimming {
        return [
            r[0] * v[0] + r[1] * v[1] + r[2] * v[2],
            r[3] * v[0] + r[4] * v[1] + r[5] * v[2],
            r[6] * v[0] + r[7] * v[1] + r[8] * v[2],
        ];
    }
    let flat = |x: f64, z: f64| {
        let length = (x * x + z * z).sqrt();
        (length > 1e-4).then_some([x / length, z / length])
    };
    let Some(ahead) = flat(-r[2], -r[8]).or_else(|| flat(r[1], r[7])) else {
        return v;
    };
    // Right of "ahead", on the ground.
    let right = [-ahead[1], ahead[0]];
    [
        right[0] * v[0] - ahead[0] * v[2],
        0.0,
        right[1] * v[0] - ahead[1] * v[2],
    ]
}

/// Writes `name` under the name the DOM stores it as (logged, so scripts
/// see `Changed` and the simulation routes it).
pub(crate) fn set(dom: &mut WeakDom, db: &ReflectionDatabase, r: Ref, name: &str, value: Variant) {
    let Some(instance) = dom.get(r) else { return };
    let key = match db.stored_or_default(instance, name) {
        Some((key, old)) => {
            let value = match (old, &value) {
                (Variant::Float32(_), Variant::Float64(v)) => Variant::Float32(*v as f32),
                // The renderer reads a part's colour as the bytes it is saved as.
                (Variant::Color3uint8 { .. }, Variant::Color3(c)) => {
                    let [r, g, b] = [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8);
                    Variant::Color3uint8 { r, g, b }
                }
                _ => value.clone(),
            };
            let key = key.to_owned();
            let _ = dom.set_property(r, &key, value);
            return;
        }
        None => db.stored_names(instance.class(), name)[0].to_owned(),
    };
    let _ = dom.set_property(r, &key, value);
}

fn vec3(v: [f64; 3]) -> Variant {
    Variant::Vector3(Vector3Data {
        x: v[0] as f32,
        y: v[1] as f32,
        z: v[2] as f32,
    })
}

fn position(c: &CFrameData) -> [f64; 3] {
    [
        f64::from(c.position.x),
        f64::from(c.position.y),
        f64::from(c.position.z),
    ]
}

/// The turn about +Y a CFrame faces (0 faces -Z, its LookVector).
fn yaw_of(c: &CFrameData) -> f64 {
    let r = c.rotation;
    let look = [-f64::from(r[2]), -f64::from(r[8])];
    (-look[0]).atan2(-look[1])
}

/// How far under the root's centre, in its own space, the hips are: the
/// mean of the LowerTorso's `LeftHipRigAttachment` and
/// `RightHipRigAttachment`, `None` without them.
fn hip_depth(dom: &WeakDom, db: &ReflectionDatabase, model: Ref, root: &CFrameData) -> Option<f64> {
    let torso = children_named(dom, model, "LowerTorso")?;
    let torso_cf = cframe(dom, db, torso)?;
    let to_root = inverse(root);
    let mut depths = Vec::new();
    for name in ["LeftHipRigAttachment", "RightHipRigAttachment"] {
        let Some(attachment) = children_named(dom, torso, name) else {
            continue;
        };
        let Some(Variant::CFrame(local)) = dom
            .get(attachment)
            .and_then(|i| i.properties().get("CFrame"))
        else {
            continue;
        };
        let at = mul(&to_root, &mul(&torso_cf, local));
        depths.push(-f64::from(at.position.y));
    }
    (!depths.is_empty()).then(|| depths.iter().sum::<f64>() / depths.len() as f64)
}

/// Half the depth of the upper leg: the thighs rest on the seat, so that is
/// how far over it the hips sit (Studio's default R15, 0.9727 deep there,
/// sits 0.48635 up). `None` on a rig without one.
fn thigh_radius(dom: &WeakDom, db: &ReflectionDatabase, model: Ref) -> Option<f64> {
    let leg = children_named(dom, model, "LeftUpperLeg")
        .or_else(|| children_named(dom, model, "RightUpperLeg"))?;
    Some(vector(dom, db, leg, "Size")[2] / 2.0)
}

fn children_named(dom: &WeakDom, parent: Ref, name: &str) -> Option<Ref> {
    dom.get(parent)?
        .children()
        .iter()
        .copied()
        .find(|c| dom.get(*c).is_some_and(|i| i.name() == name))
}

fn descendants(dom: &WeakDom, root: Ref) -> Vec<Ref> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(at) = stack.pop() {
        if let Some(i) = dom.get(at) {
            stack.extend(i.children().iter().rev());
            if at != root {
                out.push(at);
            }
        }
    }
    out
}

fn is_joint(db: &ReflectionDatabase, class: &str) -> bool {
    db.is_subclass_of(class, "JointInstance") || class == "WeldConstraint"
}

/// An upgraded rig's `AnimationConstraint`s go with the joints; its ball
/// sockets stay (Studio: 15 and 14 before `Health` 0, 0 and 14 after).
fn breaks_on_death(db: &ReflectionDatabase, class: &str) -> bool {
    is_joint(db, class) || class == "AnimationConstraint"
}

fn has_neck(dom: &WeakDom, db: &ReflectionDatabase, model: Ref) -> bool {
    descendants(dom, model).into_iter().any(|r| {
        dom.get(r).is_some_and(|i| {
            i.name() == "Neck"
                && if i.class() == "AnimationConstraint" {
                    reference(dom, r, "Attachment0").is_some()
                        && reference(dom, r, "Attachment1").is_some()
                } else {
                    is_joint(db, i.class())
                        && reference(dom, r, "Part0").is_some()
                        && reference(dom, r, "Part1").is_some()
                }
        })
    })
}

/// The parts of a rig that keep colliding (HumanoidStand `*_collide`): the
/// rest are turned off when the humanoid takes it over.
/// `BodyPartsCollidableOnDeath` of the first `AvatarCollisionRules` in the
/// game, true when there is none (the class default, read live).
fn collidable_on_death(dom: &WeakDom, db: &ReflectionDatabase) -> bool {
    let mut stack = dom.root_refs().to_vec();
    while let Some(r) = stack.pop() {
        let Some(i) = dom.get(r) else { continue };
        if i.class() == "AvatarCollisionRules" {
            return flag(dom, db, r, "BodyPartsCollidableOnDeath");
        }
        stack.extend(i.children().iter().copied());
    }
    true
}

fn keeps_colliding(rig: Rig, name: &str) -> bool {
    match rig {
        Rig::R15 => matches!(
            name,
            "Head" | "HumanoidRootPart" | "UpperTorso" | "LowerTorso"
        ),
        Rig::R6 => matches!(name, "Head" | "HumanoidRootPart" | "Torso"),
    }
}

/// Whether the limbs, which pass through things while the humanoid holds the
/// body up, collide: all but the head, torso and root.
fn limbs_collide(dom: &mut WeakDom, db: &ReflectionDatabase, model: Ref, rig: Rig, collide: bool) {
    let children = dom.get(model).map(|m| m.children().to_vec());
    for part in children.unwrap_or_default() {
        let limb = dom.get(part).is_some_and(|i| {
            db.is_subclass_of(i.class(), "BasePart") && !keeps_colliding(rig, i.name())
        });
        if limb {
            set(dom, db, part, "CanCollide", Variant::Bool(collide));
        }
    }
}

/// Whether `humanoid` sits in a model in Workspace with a root part: its
/// model and root.
fn rig_of(dom: &WeakDom, db: &ReflectionDatabase, humanoid: Ref) -> Option<(Ref, Ref)> {
    let model = dom.parent(humanoid)?;
    if !db.is_subclass_of(dom.get(model)?.class(), "Model") || !in_workspace(dom, model) {
        return None;
    }
    let root = children_named(dom, model, "HumanoidRootPart")
        .or_else(|| reference(dom, model, "PrimaryPart"))
        .filter(|r| {
            dom.get(*r)
                .is_some_and(|i| db.is_subclass_of(i.class(), "BasePart"))
        })?;
    Some((model, root))
}

fn in_workspace(dom: &WeakDom, mut at: Ref) -> bool {
    while let Some(parent) = dom.parent(at) {
        at = parent;
    }
    dom.get(at).is_some_and(|i| i.class() == "Workspace")
}

impl Character {
    /// `Humanoid:Move`'s direction now, in world space.
    pub(crate) fn move_dir(&self) -> [f64; 3] {
        self.move_dir
    }
}

impl Humanoids {
    /// Every `Humanoid` in the DOM as of the last [`Humanoids::sync`].
    pub(crate) fn found(&self) -> &BTreeSet<Ref> {
        &self.found
    }

    /// Starts running every humanoid newly in Workspace with a rig, stops
    /// those that left. A new one is Running at once (HumanoidStand
    /// `*_state0`) and says so a beat later (`RunningNoPhysics>Running@0`).
    pub fn sync(&mut self, dom: &mut WeakDom, db: &ReflectionDatabase) {
        let log = self.journal.log(dom);
        track(&mut self.found, dom, log);
        reshape(&mut self.characters, dom, log);
        if !self.journal.reset(dom) {
            for c in self.characters.values_mut() {
                c.own_stale = true;
            }
            self.found.clear();
            let mut stack: Vec<Ref> = dom.root_refs().to_vec();
            while let Some(at) = stack.pop() {
                let Some(i) = dom.get(at) else { continue };
                stack.extend(i.children().iter().copied());
                if i.class() == "Humanoid" {
                    self.found.insert(at);
                }
            }
        }
        let found = &self.found;
        let deaths = &mut self.deaths;
        let rigless = &mut self.rigless;
        let necked = &mut self.necked;
        let last_state = &mut self.last_state;
        self.characters.retain(|h, c| {
            let rig = rig_of(dom, db, *h);
            let keep = found.contains(h) && rig.is_some_and(|(_, r)| r == c.root);
            if !keep && found.contains(h) {
                last_state.insert(*h, c.state);
            }
            if !keep {
                if let (State::Dead, Some(at)) = (c.state, c.died_at) {
                    deaths.entry(c.model).or_insert(at);
                } else if found.contains(h) && c.had_neck {
                    if rig.is_some() {
                        necked.insert(*h);
                    } else {
                        // Its root is gone, alive: watched until it is back
                        // or its neck goes too.
                        rigless.insert(*h, c.model);
                    }
                }
            }
            keep
        });
        self.necked.retain(|h| found.contains(h));
        // A live humanoid whose parts are gone (FallenPartsDestroyHeight
        // takes a character that falls off the map, head and all, often
        // over a few frames) dies with its neck, as in `health`.
        let mut lost = Vec::new();
        self.rigless.retain(|h, model| {
            if !found.contains(h) || rig_of(dom, db, *h).is_some() {
                return false;
            }
            if flag(dom, db, *h, "RequiresNeck") && !has_neck(dom, db, *model) {
                lost.push((*h, *model));
                return false;
            }
            true
        });
        for (humanoid, model) in lost {
            self.last_state.insert(humanoid, State::Dead);
            set(dom, db, humanoid, "Health", Variant::Float64(0.0));
            self.health_written(dom, db, humanoid, "Health");
            self.events.push(signal(humanoid, "Died", Vec::new()));
            self.deaths.entry(model).or_insert(self.frame);
        }
        // A model that is gone needs no respawn noted any more: the
        // player's own record of the death (`Players::due`) took it.
        self.deaths.retain(|model, _| dom.get(*model).is_some());
        for humanoid in self.found.clone() {
            self.register(dom, db, humanoid);
        }
        for (humanoid, seat) in std::mem::take(&mut self.seating) {
            if dom.get(seat).is_some() && dom.get(humanoid).is_some() {
                self.sit(dom, db, humanoid, seat);
            }
        }
        let (found, characters) = (&self.found, &self.characters);
        self.last_state
            .retain(|h, _| found.contains(h) && !characters.contains_key(h));
    }

    /// The frame the character `model` died on, whether its humanoid is
    /// still run (dead, lying there) or not any more (its rig is gone).
    pub fn died_at(&self, model: Ref) -> Option<u64> {
        self.characters
            .values()
            .find(|h| h.model == model && h.state == State::Dead)
            .and_then(|h| h.died_at)
            .or_else(|| self.deaths.get(&model).copied())
    }

    /// A script moved `part`: when it is a character's root, the facing it
    /// was given is the one the humanoid keeps (a game's own shift lock
    /// turns the root itself every frame).
    pub(crate) fn turned(&mut self, part: Ref, cframe: &CFrameData) {
        if let Some(c) = self.characters.values_mut().find(|c| c.root == part) {
            c.yaw = yaw_of(cframe);
        }
    }

    /// Takes note of `changes`, drained from the DOM's log (numbered from
    /// `first`): the humanoids that came and went.
    pub(crate) fn note(&mut self, dom: &WeakDom, first: u64, changes: &[Change]) {
        let fresh = self.journal.fresh(first, changes);
        track(&mut self.found, dom, fresh);
        reshape(&mut self.characters, dom, fresh);
    }

    /// Takes `humanoid` over if it has a rig and isn't run yet.
    pub fn register(&mut self, dom: &mut WeakDom, db: &ReflectionDatabase, humanoid: Ref) -> bool {
        if self.characters.contains_key(&humanoid) {
            return true;
        }
        let Some((model, root)) = rig_of(dom, db, humanoid) else {
            return false;
        };
        let rig = if enum_value(dom, db, humanoid, "RigType") == 1 {
            Rig::R15
        } else {
            Rig::R6
        };
        let size = vector(dom, db, root, "Size");
        let root_cf = cframe(dom, db, root).unwrap_or(CFrameData {
            position: Vector3Data {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        });
        let hip = number(dom, db, humanoid, "HipHeight");
        let mut stand = hip + size[1] / 2.0;
        if rig == Rig::R6 {
            let feet = ["Left Leg", "Right Leg"]
                .iter()
                .filter_map(|n| children_named(dom, model, n))
                .filter_map(|leg| {
                    let c = cframe(dom, db, leg)?;
                    Some(f64::from(c.position.y) - vector(dom, db, leg, "Size")[1] / 2.0)
                })
                .fold(f64::INFINITY, f64::min);
            if feet.is_finite() {
                stand = f64::from(root_cf.position.y) - feet + hip;
            }
        }
        limbs_collide(dom, db, model, rig, false);
        let had_neck = has_neck(dom, db, model) || self.necked.remove(&humanoid);
        // Taken over again on a new root (the old one fell off the map): a
        // dead one stays dead and doesn't die twice.
        let dead = self.last_state.get(&humanoid) == Some(&State::Dead);
        self.characters.insert(
            humanoid,
            Character {
                humanoid,
                model,
                own: Arc::default(),
                own_stale: true,
                neck: None,
                root,
                state: if dead { State::Dead } else { State::Running },
                rig,
                age: 0,
                no_floor: 0,
                fresh: true,
                yaw: yaw_of(&root_cf),
                spin: 0.0,
                move_dir: [0.0; 3],
                walk_dir: [0.0; 3],
                tilt: [0.0; 2],
                depth: -2.0,
                surfacing: false,
                rising: false,
                wading: false,
                floor_velocity: [0.0; 3],
                plane: [0.0, 1.0, 0.0],
                walk_to: None,
                running: 0.0,
                speed: 0.0,
                had_neck,
                disabled: self.disabled.remove(&humanoid).unwrap_or(0),
                stand,
                hip,
                half: [size[0] / 2.0, size[1] / 2.0, size[2] / 2.0],
                launch: None,
                approach: 0.0,
                limp: false,
                died_at: dead.then(|| self.deaths.get(&model).copied()).flatten(),
                left_seat: None,
                seated_here: false,
            },
        );
        self.health_seen
            .insert(humanoid, number(dom, db, humanoid, "Health"));
        if dead {
            return true;
        }
        self.events.push(signal(
            humanoid,
            "StateChanged",
            vec![State::RunningNoPhysics.arg(), State::Running.arg()],
        ));
        true
    }

    /// A state another peer's humanoid went into (state replication):
    /// `StateChanged` and the state's own signals fire here too.
    /// It arrives at the start of the next frame, which is when it counts
    /// here (a respawn waits from then: PlayersCharacter `respawn`).
    pub fn replicate_state(
        &mut self,
        dom: &mut WeakDom,
        db: &ReflectionDatabase,
        humanoid: Ref,
        to: State,
    ) {
        let frame = self.frame + 1;
        if to == State::Dead {
            if let Some(c) = self.characters.get_mut(&humanoid) {
                c.died_at.get_or_insert(frame);
                // Died fires on every peer, not only the one that saw
                // Health reach 0: a server script's kill brick on a
                // character its client simulates hears it too. Health
                // reads 0 in it, as where Health itself runs out
                // (`health`), and Died comes before the state change.
                if c.state != State::Dead {
                    if number(dom, db, humanoid, "Health") > 0.0 {
                        set(dom, db, humanoid, "Health", Variant::Float64(0.0));
                        self.health_written(dom, db, humanoid, "Health");
                    }
                    self.events.push(signal(humanoid, "Died", Vec::new()));
                    self.fall_apart(dom, db, humanoid);
                }
            }
        }
        // Its speed lives on that peer: `Running` stays there too.
        self.transition(humanoid, to, false);
    }

    fn change(&mut self, humanoid: Ref, to: State) {
        self.transition(humanoid, to, true);
    }

    fn transition(&mut self, humanoid: Ref, to: State, local: bool) {
        let frame = self.frame;
        let Some(c) = self.characters.get_mut(&humanoid) else {
            return;
        };
        if c.state == to {
            return;
        }
        let from = std::mem::replace(&mut c.state, to);
        // However it got up, still touching the seat doesn't sit it again
        // at once.
        if from == State::Seated {
            c.left_seat = Some(frame);
        }
        c.age = 0;
        c.no_floor = 0;
        if to == State::Swimming {
            // `Swimming` fires on the way in, at rest too (Swim `idle_speed`).
            c.running = -1.0;
        }
        // `Running` around a jump, ahead of the state change (HumanoidRunning
        // `_*`): the speed on take off; on touching down only when moving;
        // back into Running once, and a moving one a second time. The
        // default Animate leaves its fall pose on these.
        let speed = c.speed;
        let times = match (from, to) {
            _ if !local => 0,
            (from, State::Jumping) if from.grounded() => 1,
            (State::Jumping | State::Freefall, State::Landed) => usize::from(speed > 0.0),
            (from, State::Running) if from != State::RunningNoPhysics => {
                1 + usize::from(speed > 0.0)
            }
            _ => 0,
        };
        if times > 0 {
            c.running = speed;
        }
        for _ in 0..times {
            self.events
                .push(signal(humanoid, "Running", vec![Arg::Number(speed)]));
        }
        self.events
            .push(signal(humanoid, "StateChanged", vec![from.arg(), to.arg()]));
        let state_event = |name: &str, on: bool| signal(humanoid, name, vec![Arg::Bool(on)]);
        for (state, name) in [
            (State::Jumping, "Jumping"),
            (State::Freefall, "FreeFalling"),
            (State::PlatformStanding, "PlatformStanding"),
            (State::GettingUp, "GettingUp"),
            (State::FallingDown, "FallingDown"),
            (State::Ragdoll, "Ragdoll"),
        ] {
            if from == state {
                self.events.push(state_event(name, false));
            }
            if to == state {
                self.events.push(state_event(name, true));
            }
        }
    }

    /// `Health` or `MaxHealth` was just written: `HealthChanged` when the
    /// health moved, and on every MaxHealth write (HumanoidHealth: three
    /// `health:100` for `Health = 200`, `MaxHealth = 50`, `MaxHealth = 100`).
    pub fn health_written(
        &mut self,
        dom: &WeakDom,
        db: &ReflectionDatabase,
        humanoid: Ref,
        name: &str,
    ) {
        let health = number(dom, db, humanoid, "Health");
        self.health_changed(humanoid, name, health);
    }

    /// The same for a script's write about to be stored, `health` being
    /// what `Health` will read: the event carries the value of the moment
    /// even when the script writes again before it yields.
    pub fn health_changed(&mut self, humanoid: Ref, name: &str, health: f64) {
        let seen = self.health_seen.insert(humanoid, health);
        if name == "MaxHealth" || seen != Some(health) {
            self.events
                .push(signal(humanoid, "HealthChanged", vec![Arg::Number(health)]));
        }
    }

    /// The floor under a character, with `FloorMaterial` set from it: the
    /// floor's material, Air with none, and while swimming (Swim
    /// `*_shelf`: over the shelf, and an R6 standing on it).
    fn floor(
        &self,
        dom: &mut WeakDom,
        db: &ReflectionDatabase,
        world: &World,
        id: Ref,
    ) -> Option<crate::physics::Floor> {
        const AIR: u32 = 1792;
        let c = self.characters.get(&id)?;
        let floor = world.floor_under(c.root, &c.own, c.stand, c.half, c.yaw);
        let material = floor
            .filter(|_| c.state != State::Swimming)
            .map_or(AIR, |f| {
                f.terrain_material
                    .unwrap_or_else(|| enum_value(dom, db, f.part, "Material"))
            });
        set(dom, db, id, "FloorMaterial", Variant::Enum(material));
        floor
    }

    /// How far below its root any character looks for the floor, at most.
    pub(crate) fn sight(&self) -> f64 {
        (self.characters.values())
            .map(|c| c.stand + FLOOR_REACH)
            .fold(0.0, f64::max)
    }

    /// Everything that happens before physics in a frame, in order: death,
    /// `MoveTo` steering, property-driven states, the state machine's
    /// floor checks (on where the last frame left the root), jumps,
    /// climbing; then each character's drive.
    pub(crate) fn before_physics(
        &mut self,
        dom: &mut WeakDom,
        db: &ReflectionDatabase,
        world: &World,
        terrain: &crate::terrain::Terrain,
        gravity: f64,
    ) -> Vec<Drive> {
        let ids: Vec<Ref> = self.characters.keys().copied().collect();
        let mut drives = Vec::new();
        for id in ids {
            self.health(dom, db, id);
            if let Some(c) = self.characters.get_mut(&id).filter(|c| c.own_stale) {
                c.own = Arc::new(descendants(dom, c.model).into_iter().collect());
                c.own_stale = false;
            }
            // Another peer simulates it: its state comes from there, but
            // for `FloorMaterial`, which never replicates and each peer
            // reads off its own world (a server reads a standing player's
            // floor, not Air).
            if self
                .characters
                .get(&id)
                .is_some_and(|c| world.is_remote(c.root))
            {
                self.floor(dom, db, world, id);
                self.limbs(dom, db, id);
                continue;
            }
            self.arrive(dom, db, world, id);
            self.steer(dom, db, id);
            self.properties(dom, db, id);
            self.machine(dom, db, world, terrain, id, gravity);
            self.limbs(dom, db, id);
            let Some(c) = self.characters.get_mut(&id) else {
                continue;
            };
            c.age = c.age.saturating_add(1);
            c.fresh = false;
            // Welded into a seat's assembly, however the weld was made, it
            // is only mass in the vehicle: no standing, walking or turning.
            let seated = world.assembly_parts(c.root).iter().any(|p| {
                dom.get(*p)
                    .is_some_and(|i| matches!(i.class(), "Seat" | "VehicleSeat"))
            });
            drives.push(self.drive(dom, db, id, seated));
        }
        drives
    }

    /// The limbs collide for as long as the state leaves the body to physics
    /// (every state measured in Studio 0.751; `PlatformStanding` doesn't).
    /// Without it a ragdoll's legs sink in the floor. Death has its own rule
    /// ([`Self::fall_apart`]).
    fn limbs(&mut self, dom: &mut WeakDom, db: &ReflectionDatabase, id: Ref) {
        let Some(c) = self.characters.get_mut(&id) else {
            return;
        };
        let limp = matches!(
            c.state,
            State::Physics | State::FallingDown | State::Ragdoll
        );
        if c.state == State::Dead || limp == c.limp {
            return;
        }
        c.limp = limp;
        let (model, rig) = (c.model, c.rig);
        limbs_collide(dom, db, model, rig, limp);
    }

    /// [`has_neck`] for character `id`, kept until an edit to its model.
    fn neck(&mut self, dom: &WeakDom, db: &ReflectionDatabase, id: Ref) -> bool {
        let Some(c) = self.characters.get_mut(&id) else {
            return false;
        };
        *c.neck.get_or_insert_with(|| has_neck(dom, db, c.model))
    }

    fn health(&mut self, dom: &mut WeakDom, db: &ReflectionDatabase, id: Ref) {
        let Some(c) = self.characters.get(&id) else {
            return;
        };
        let (state, had_neck) = (c.state, c.had_neck);
        if state == State::Dead {
            // A dead humanoid's Health goes back to 0 (HumanoidHealth
            // `health:50@91 health:0@91`).
            if number(dom, db, id, "Health") > 0.0 {
                set(dom, db, id, "Health", Variant::Float64(0.0));
                self.health_written(dom, db, id, "Health");
            }
            return;
        }
        // In the Physics state the humanoid runs nothing, the neck check
        // included: a ragdoll that takes its Motor6Ds out lives (seen live
        // in a real game that does exactly that).
        if had_neck
            && state != State::Physics
            && flag(dom, db, id, "RequiresNeck")
            && !self.neck(dom, db, id)
        {
            set(dom, db, id, "Health", Variant::Float64(0.0));
        }
        if number(dom, db, id, "Health") > 0.0 {
            return;
        }
        // Health is pulled up to 0, then Died, then the Dead state
        // (HumanoidHealth `health:-890 health:0 died state:Dead`).
        set(dom, db, id, "Health", Variant::Float64(0.0));
        self.health_written(dom, db, id, "Health");
        self.events.push(signal(id, "Died", Vec::new()));
        self.change(id, State::Dead);
        let frame = self.frame;
        if let Some(c) = self.characters.get_mut(&id) {
            c.died_at = Some(frame);
        }
        self.fall_apart(dom, db, id);
    }

    /// What a death does to the body, on every peer whichever one saw it
    /// first: the limbs collide again and the joints go.
    fn fall_apart(&mut self, dom: &mut WeakDom, db: &ReflectionDatabase, id: Ref) {
        let Some(model) = self.characters.get(&id).map(|c| c.model) else {
            return;
        };
        // The limbs collide again once dead (`AvatarCollisionRules.
        // BodyPartsCollidableOnDeath`, true by default; HumanoidDeath: every
        // part reads CanCollide true after Died, and an unbroken body
        // stands on its feet).
        if collidable_on_death(dom, db) {
            if let Some(rig) = self.characters.get(&id).map(|c| c.rig) {
                limbs_collide(dom, db, model, rig, true);
            }
        }
        // An upgraded rig (Studio 0.751, a frame after `Health` 0): broken,
        // its sockets are switched off with the joints gone; kept whole, its
        // joints are switched off and the sockets leave it a ragdoll.
        let breaks = flag(dom, db, id, "BreakJointsOnDeath");
        for r in descendants(dom, model) {
            let class = dom.get(r).map(|i| i.class()).unwrap_or_default();
            if breaks && breaks_on_death(db, class) {
                self.destroy.push(r);
            } else if class == "BallSocketConstraint" && breaks
                || class == "AnimationConstraint" && !breaks
            {
                set(dom, db, r, "Enabled", Variant::Bool(false));
            }
        }
    }

    fn steer(&mut self, dom: &mut WeakDom, db: &ReflectionDatabase, id: Ref) {
        let Some(c) = self.characters.get(&id) else {
            return;
        };
        let Some(to) = c.walk_to.clone() else { return };
        let root = cframe(dom, db, c.root)
            .map(|c| position(&c))
            .unwrap_or_default();
        let target = target_of(dom, db, &to);
        let flat = [target[0] - root[0], 0.0, target[2] - root[2]];
        let length = (flat[0] * flat[0] + flat[2] * flat[2]).sqrt();
        if length > 1e-9 {
            let dir = [flat[0] / length, 0.0, flat[2] / length];
            self.set_move(dom, db, id, dir);
            self.read_move(id);
        }
    }

    /// A Server Authority input's move for `id`: `Humanoid:Move` as the
    /// client's controls left it, in world space.
    pub(crate) fn steer_input(
        &mut self,
        dom: &mut WeakDom,
        db: &ReflectionDatabase,
        id: Ref,
        dir: [f64; 3],
    ) {
        if self.register(dom, db, id) {
            if let Some(c) = self.characters.get_mut(&id) {
                c.walk_to = None;
            }
            self.set_move(dom, db, id, dir);
            self.read_move(id);
        }
    }

    /// The frame's walk is what `Move` last asked for by the end of
    /// `PreAnimation`: Studio 0.751 leaves one from `Stepped` or
    /// `PreSimulation` to the next frame, so there the default controls'
    /// own `Move`, every render step, always wins over it.
    pub(crate) fn read_moves(&mut self) {
        for c in self.characters.values_mut() {
            c.walk_dir = c.move_dir;
        }
    }

    fn read_move(&mut self, id: Ref) {
        if let Some(c) = self.characters.get_mut(&id) {
            c.walk_dir = c.move_dir;
        }
    }

    fn set_move(&mut self, dom: &mut WeakDom, db: &ReflectionDatabase, id: Ref, dir: [f64; 3]) {
        if let Some(c) = self.characters.get_mut(&id) {
            c.move_dir = dir;
        }
        set(dom, db, id, "MoveDirection", vec3(dir));
    }

    fn properties(&mut self, dom: &mut WeakDom, db: &ReflectionDatabase, id: Ref) {
        let Some(c) = self.characters.get(&id) else {
            return;
        };
        let (state, root) = (c.state, c.root);
        if state == State::Dead {
            return;
        }
        let platform = flag(dom, db, id, "PlatformStand");
        if platform && state != State::PlatformStanding {
            self.change(id, State::PlatformStanding);
        } else if !platform && state == State::PlatformStanding {
            self.change(id, State::Running);
        }
        let sit = flag(dom, db, id, "Sit");
        if sit && state != State::Seated && self.enabled(id, State::Seated) {
            self.change(id, State::Seated);
        }
        // `Sit = false`, or the seat's weld to the root gone (destroyed, or
        // its Part1 moved), gets up: SeatPart and Occupant nil, Running.
        if state == State::Seated {
            let welded = |seat| {
                children_named(dom, seat, "SeatWeld")
                    .is_some_and(|weld| reference(dom, weld, "Part1") == Some(root))
            };
            let held = reference(dom, id, "SeatPart").is_none_or(welded);
            if !sit || !held {
                self.unsit(dom, db, id);
                self.change(id, State::Running);
            }
        }
    }

    fn enabled(&self, id: Ref, state: State) -> bool {
        self.characters
            .get(&id)
            .is_some_and(|c| c.disabled & (1 << state.index()) == 0)
    }

    fn machine(
        &mut self,
        dom: &mut WeakDom,
        db: &ReflectionDatabase,
        world: &World,
        terrain: &crate::terrain::Terrain,
        id: Ref,
        gravity: f64,
    ) {
        let Some(c) = self.characters.get(&id) else {
            return;
        };
        let (state, age, root, fresh) = (c.state, c.age, c.root, c.fresh);
        let floor = self.floor(dom, db, world, id);
        let vy = world.part_velocity(root).map_or(0.0, |v| v[1]);
        if let Some(c) = self.characters.get_mut(&id) {
            c.floor_velocity = floor.map_or([0.0; 3], |f| f.velocity);
        }
        // In water once the root is under the surface (Swim: in at beat 13
        // of a drop from 2 above it).
        let water = if terrain.has_water() {
            world
                .part_pose(root)
                .map_or(0.0, |p| terrain.water_at(p.translation))
        } else {
            0.0
        };
        let rig = self.characters.get(&id).map(|c| c.rig);
        let ahead = if terrain.has_water() {
            world.part_pose(root).map_or(0.0, |p| {
                let back = rapier3d::prelude::Vector::new(0.0, vy * SWIM_LAG, 0.0);
                terrain.water_at(p.translation - back)
            })
        } else {
            0.0
        };
        let deep = match rig {
            Some(Rig::R6) => SWIM_DEPTH_R6,
            _ => SWIM_DEPTH_R15,
        };
        let wet = ahead >= deep;
        let surfacing = terrain.has_water()
            && world.part_pose(root).is_some_and(|p| {
                let above = rapier3d::prelude::Vector::new(0.0, SWIM_JUMP_DEPTH, 0.0);
                terrain.water_at(p.translation + above) < 0.5
            });
        let wading = self.characters.get_mut(&id).is_some_and(|c| {
            c.depth = (water - 0.5) * 4.0;
            c.surfacing = surfacing;
            c.rising = vy > SWIM_RISING;
            c.wading = floor.is_some() && water < 0.75 && c.tilt[0] < std::f64::consts::FRAC_PI_4;
            c.wading
        });
        match state {
            // Up or down (SwimMove `_*_jumphold_states`: Jump held from deep
            // down goes Swimming > Jumping > Freefall > Swimming every three
            // frames until it's out).
            State::Freefall if wet && self.enabled(id, State::Swimming) => {
                self.change(id, State::Swimming)
            }
            // Put or walked in with its root under, it swims straight away
            // (SwimMove `*_rise_states`: Running>Swimming 15 down, and on
            // the first frame with the root at the surface).
            State::Running | State::RunningNoPhysics | State::Landed
                if water >= 0.5 && self.enabled(id, State::Swimming) =>
            {
                // Born deep under, it never says it was Running first (one
                // born at the surface does: SwimMove `*_stop_states`).
                let born = State::RunningNoPhysics.arg();
                self.events.retain(|e| {
                    surfacing
                        || !matches!(e, Event::Signal { owner, name, args }
                        if *owner == id && name == "StateChanged" && args.first() == Some(&born))
                });
                self.change(id, State::Swimming)
            }
            // An R15 whose feet find the bottom with its root at the
            // surface gets up once it has stopped and stood back up (Swim
            // `shelf_state`, `_r15_states`: 8 frames after letting go). One
            // still under that touches the bottom keeps swimming (WaterEntry
            // `*_pool48_states`), and an R6 never stands up out of it (Swim
            // `r6_shelf_state`).
            State::Swimming if wading && rig == Some(Rig::R15) => self.change(id, State::GettingUp),
            // Out of it through the side or the top: getting up, then running
            // or falling from there (CharacterSounds `swim`: up 4 frames
            // before the water's edge, then 12 frames of falling). Bobbing a
            // little over the surface is still swimming (Swim `_r6_sink`).
            // Jump held, it hops on out instead (SwimMove `_*_jumphold_states`).
            State::Swimming
                if water < SWIM_LEAVE && !(age >= 1 && surfacing && flag(dom, db, id, "Jump")) =>
            {
                self.change(id, State::GettingUp)
            }
            State::Jumping if age >= 1 => self.change(id, State::Freefall),
            State::Freefall if age >= 1 && floor.is_some() && vy <= 0.0 => {
                self.change(id, State::Landed)
            }
            State::Landed if age >= LANDED_FRAMES => self.change(id, State::Running),
            State::GettingUp if age >= 1 => self.change(id, State::Running),
            State::Ragdoll if age >= 1 => self.change(id, State::GettingUp),
            State::Running | State::RunningNoPhysics if floor.is_none() => {
                if let Some(c) = self.characters.get_mut(&id) {
                    if !fresh {
                        c.no_floor += 1;
                    }
                    // Already falling as fast as that much gravity would
                    // make it, it doesn't wait (CharacterSounds `swim`: out
                    // of the water's side, one frame of Running).
                    let falling = vy < -f64::from(FREEFALL_FRAMES) * gravity / 60.0;
                    if c.no_floor >= FREEFALL_FRAMES || falling {
                        self.change(id, State::Freefall);
                    }
                }
            }
            State::Running | State::RunningNoPhysics => {
                if let Some(c) = self.characters.get_mut(&id) {
                    c.no_floor = 0;
                }
            }
            _ => {}
        }
        self.climb_check(dom, db, world, id);
        self.jump_check(dom, db, id, gravity);
    }

    fn climb_check(&mut self, dom: &WeakDom, db: &ReflectionDatabase, world: &World, id: Ref) {
        let Some(c) = self.characters.get(&id) else {
            return;
        };
        let (state, root, half, yaw, rig, move_dir) =
            (c.state, c.root, c.half, c.yaw, c.rig, c.walk_dir);
        let own = c.own.clone();
        if !(state.grounded() || state == State::Climbing || state == State::Freefall)
            || !self.enabled(id, State::Climbing)
        {
            return;
        }
        let (gap, reach) = match rig {
            Rig::R15 => (CLIMB_GAP_R15, CLIMB_REACH_R15),
            Rig::R6 => (0.0, CLIMB_REACH_R6),
        };
        let ahead = world
            .part_ahead(root, &own, half[2], yaw, gap + reach)
            .filter(|(part, _)| dom.get(*part).is_some_and(|i| i.class() == "TrussPart"));
        let step = number(dom, db, id, "WalkSpeed") / 60.0;
        if let Some(c) = self.characters.get_mut(&id) {
            c.approach = ahead.map_or(0.0, |(_, d)| (d - gap).clamp(0.0, step));
        }
        let look = [-yaw.sin(), -yaw.cos()];
        let pushing = move_dir[0] * look[0] + move_dir[2] * look[1] > 0.1;
        match (state, ahead) {
            (State::Climbing, None) => self.change(id, State::Freefall),
            (State::Climbing, Some(_)) => {}
            (_, Some(_)) if pushing => {
                self.change(id, State::Climbing);
                self.events
                    .push(signal(id, "Climbing", vec![Arg::Number(0.0)]));
            }
            _ => {}
        }
    }

    fn jump_check(&mut self, dom: &mut WeakDom, db: &ReflectionDatabase, id: Ref, gravity: f64) {
        let Some(c) = self.characters.get(&id) else {
            return;
        };
        let state = c.state;
        if !flag(dom, db, id, "Jump") {
            return;
        }
        // Not from Landed: Jump held through a landing goes Landed >
        // Running > Jumping (SwimMove `_*_ledge3_states`).
        let can = matches!(
            state,
            State::Running
                | State::RunningNoPhysics
                | State::Climbing
                | State::Seated
                | State::Swimming
        );
        // Back to Swimming, a swimmer jumps again on the next frame, not
        // this one (SwimMove `_r15_jumphold_states`: Freefall>Swimming@68,
        // Swimming>Jumping@69).
        let swim_ready = c.surfacing && c.age > 0;
        // Nor on the frame Running starts (SwimMove `_*_ledge3_states`:
        // Landed>Running@149, Running>Jumping@150).
        let ready = match state {
            State::Swimming => swim_ready,
            State::Running => c.age > 0,
            _ => true,
        };
        if !can || !ready || !self.enabled(id, State::Jumping) {
            return;
        }
        if state == State::Seated {
            self.unsit(dom, db, id);
        }
        let mut speed = if flag(dom, db, id, "UseJumpPower") {
            JUMP_POWER_SCALE * number(dom, db, id, "JumpPower")
        } else {
            (2.0 * gravity * number(dom, db, id, "JumpHeight").max(0.0)).sqrt()
        };
        // Off a seat the root is lifted first and leaves three substeps of
        // gravity slower (HumanoidSeat `_jump_y`: 0.945 stud, 50.55 stud/s
        // for JumpPower 50).
        let mut lift = 0.0;
        if state == State::Seated {
            speed -= 3.0 * gravity / 240.0;
            lift = SEAT_JUMP_LIFT;
        }
        if let Some(c) = self.characters.get_mut(&id) {
            c.launch = Some([speed, lift]);
        }
        set(dom, db, id, "Jump", Variant::Bool(false));
        self.change(id, State::Jumping);
    }

    fn drive(&mut self, dom: &WeakDom, db: &ReflectionDatabase, id: Ref, seated: bool) -> Drive {
        let c = self.characters.get_mut(&id).expect("character");
        let hip = number(dom, db, id, "HipHeight");
        c.stand += hip - c.hip;
        c.hip = hip;
        let mode = match c.state {
            // Jumping out, the seat's weld only goes at the end of the frame.
            s if seated && s != State::Jumping => DriveMode::Off,
            s if s.grounded() => DriveMode::Ground,
            State::Jumping | State::Freefall => DriveMode::Air,
            State::Climbing => DriveMode::Climb,
            // An R6 stands on a floor it finds while still Swimming (Swim
            // `r6_shelf_y`: 0.62 over the surface stopped on the shelf, at
            // an R15's standing height, against -0.2 swimming over it).
            State::Swimming if c.wading && c.rig == Rig::R6 => DriveMode::Ground,
            State::Swimming => DriveMode::Swim,
            State::Seated if reference(dom, id, "SeatPart").is_none() => DriveMode::Ground,
            _ => DriveMode::Off,
        };
        let speed = number(dom, db, id, "WalkSpeed");
        let walks = c.state.walks();
        // Jumping out from under water, the water doesn't slow a swimmer
        // (SwimMove `_*_jumphold`: an R15 leaves at 50 stud/s, Swim
        // `_r15_jump`: gravity alone takes 3.3 stud/s a frame off), and it
        // holds an R6 up (Swim `r6_jump_rise`).
        // Nor between the hops of a Jump held in reach of the surface
        // (SwimMove `_r15_jumphold`: 49.6, 50.2, 50.6 stud/s three frames
        // apart, a Freefall and a Swimming frame between each).
        let hopping = matches!(c.state, State::Swimming | State::Freefall)
            && c.surfacing
            && flag(dom, db, id, "Jump");
        let launched = (c.state == State::Jumping || hopping) && c.depth > 0.0;
        let mut swim = SwimDrive {
            launched,
            buoyed: c.state == State::Jumping && c.depth > 0.0 && c.rig == Rig::R6 && !c.rising,
            ..SwimDrive::default()
        };
        let walk = if c.state == State::Swimming {
            let (pace, stroke) = match c.rig {
                Rig::R15 => (SWIM_PER_WALKSPEED_R15 * speed, SWIM_STROKE_R15),
                Rig::R6 => (SWIM_PER_WALKSPEED_R6 * speed, SWIM_STROKE_R6),
            };
            let m = c.walk_dir;
            let across = (m[0] * m[0] + m[2] * m[2]).sqrt();
            let moving = across + m[1].abs() > 1e-6;
            if !moving && flag(dom, db, id, "Jump") {
                swim.rise = match c.rig {
                    Rig::R15 => SWIM_RISE_R15,
                    Rig::R6 => SWIM_RISE_R6,
                };
            }
            swim.coast = stroke.coast;
            if moving {
                swim.lean = (across + SWIM_LEAN_FACING).atan2(m[1]);
                swim.vertical = Some([stroke.vertical(pace, m[1], c.depth), stroke.rate]);
            }
            let pace = pace * stroke.across(c.depth);
            [m[0] * pace, 0.0, m[2] * pace]
        } else if walks {
            [c.walk_dir[0] * speed, 0.0, c.walk_dir[2] * speed]
        } else {
            [0.0; 3]
        };
        let moving = c.walk_dir[0].abs() + c.walk_dir[2].abs() > 1e-6;
        let auto = flag(dom, db, id, "AutoRotate");
        let camera = self
            .camera_relative
            .iter()
            .find(|(h, _)| *h == id)
            .map(|(_, yaw)| *yaw)
            .filter(|_| {
                matches!(mode, DriveMode::Ground | DriveMode::Air | DriveMode::Swim)
                    && c.state != State::Seated
            });
        let camera_relative = auto && camera.is_some();
        let turn = match camera {
            Some(yaw) if auto => Some(yaw),
            _ => ((walks || c.state == State::Swimming) && moving && auto)
                .then(|| (-c.walk_dir[0]).atan2(-c.walk_dir[2])),
        };
        let look = [-c.yaw.sin(), -c.yaw.cos()];
        let up = c.walk_dir[0] * look[0] + c.walk_dir[2] * look[1];
        Drive {
            root: c.root,
            own: c.own.clone(),
            mode,
            stand: c.stand,
            half: c.half,
            floor: None,
            // Not for ever: with Freefall turned off it never leaves Running.
            plane: if c.no_floor < FREEFALL_FRAMES {
                c.plane
            } else {
                [0.0, 1.0, 0.0]
            },
            walk,
            max_slope: number(dom, db, id, "MaxSlopeAngle").to_radians(),
            yaw: c.yaw,
            turn,
            camera_relative,
            spin: c.spin,
            launch: c.launch.take(),
            approach: c.approach,
            climb: CLIMB_PER_WALKSPEED * speed * up.max(0.0),
            swim_damping: match c.rig {
                Rig::R15 => SWIM_DAMPING_R15,
                Rig::R6 => 0.0,
            },
            swim,
            tilt: c.tilt,
        }
    }

    /// After physics: facings back from the drives, `MoveTo` arrival and
    /// timeout, `Running` when the speed moved.
    pub fn after_physics(&mut self, world: &World, drives: &[Drive]) {
        for drive in drives {
            let Some(id) = self
                .characters
                .values()
                .find(|c| c.root == drive.root)
                .map(|c| c.humanoid)
            else {
                continue;
            };
            if drive.mode != DriveMode::Off {
                if let Some(c) = self.characters.get_mut(&id) {
                    c.yaw = drive.yaw;
                    c.spin = drive.spin;
                    c.tilt = drive.tilt;
                    c.plane = drive.plane;
                }
            }
            let v = world.part_velocity(drive.root).unwrap_or_default();
            let mut speed = (v[0] * v[0] + v[2] * v[2]).sqrt();
            if speed < 0.1 {
                speed = 0.0;
            }
            let Some(c) = self.characters.get_mut(&id) else {
                continue;
            };
            c.speed = speed;
            let event = match c.state {
                State::Swimming => "Swimming",
                // Airborne speed changes are not running: the default Animate
                // would cut its jump and fall poses short for them.
                s if s.grounded() => "Running",
                _ => continue,
            };
            if (speed - c.running).abs() > 0.01 {
                c.running = speed;
                self.events
                    .push(signal(id, event, vec![Arg::Number(speed)]));
            }
        }
    }

    fn arrive(&mut self, dom: &mut WeakDom, db: &ReflectionDatabase, world: &World, id: Ref) {
        let Some(c) = self.characters.get(&id) else {
            return;
        };
        let Some(to) = c.walk_to.clone() else { return };
        let root = world
            .part_pose(c.root)
            .map(|p| p.translation.to_array())
            .unwrap_or_default();
        let target = target_of(dom, db, &to);
        let distance = ((target[0] - root[0]).powi(2) + (target[2] - root[2]).powi(2)).sqrt();
        let reached = distance < MOVE_TO_REACHED;
        if reached || self.frame >= to.started + MOVE_TO_TIMEOUT {
            if let Some(c) = self.characters.get_mut(&id) {
                c.walk_to = None;
            }
            self.set_move(dom, db, id, [0.0; 3]);
            self.read_move(id);
            self.events
                .push(signal(id, "MoveToFinished", vec![Arg::Bool(reached)]));
        }
    }

    /// Seats `humanoid` on `seat`: a `SeatWeld` from the seat's top to the
    /// root (HumanoidSeat `weld`: C0 0.5 up on a 1 stud seat, the root
    /// facing the seat's way), `Sit`, `SeatPart`, `Occupant`, Seated. The
    /// character is moved onto the seat first. C1 puts the hips (the
    /// LowerTorso's hip rig attachments) half a stud over the seat: 1.486
    /// down on Studio's default R15, whose hips are 0.99 under the root; a
    /// rig without them sits its root 0.5 up (HumanoidSeat's plain-part
    /// R15).
    pub fn sit(
        &mut self,
        dom: &mut WeakDom,
        db: &ReflectionDatabase,
        humanoid: Ref,
        seat: Ref,
    ) -> bool {
        if !self.register(dom, db, humanoid) {
            // A character not in Workspace yet (`CharacterAdded` with
            // immediate signals runs before it is parented) sits once it
            // is there.
            let unplaced = dom
                .parent(humanoid)
                .is_some_and(|model| dom.parent(model).is_none());
            if unplaced && !self.seating.contains(&(humanoid, seat)) {
                self.seating.push((humanoid, seat));
            }
            return false;
        }
        let c = self.characters[&humanoid].clone();
        if c.state == State::Dead || reference(dom, seat, "Occupant").is_some() {
            return false;
        }
        let Some(seat_cf) = cframe(dom, db, seat) else {
            return false;
        };
        let Some(root_cf) = cframe(dom, db, c.root) else {
            return false;
        };
        let up = (vector(dom, db, seat, "Size")[1] / 2.0) as f32;
        // Both ends are turned a quarter back about X, as Roblox's
        // SeatWeld reads; the turns cancel in the pose.
        let turned = CFrameData {
            rotation: [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -1.0, 0.0],
            ..identity()
        };
        let c0 = translated(turned, [0.0, up, 0.0]);
        let drop = hip_depth(dom, db, c.model, &root_cf)
            .map_or(0.5, |d| d + thigh_radius(dom, db, c.model).unwrap_or(0.5));
        let c1 = translated(turned, [0.0, -drop as f32, 0.0]);
        let target = mul(&mul(&seat_cf, &c0), &inverse(&c1));
        let delta = mul(&target, &inverse(&root_cf));
        for part in descendants(dom, c.model) {
            if dom
                .get(part)
                .is_some_and(|i| db.is_subclass_of(i.class(), "BasePart"))
            {
                if let Some(cf) = cframe(dom, db, part) {
                    set(dom, db, part, "CFrame", Variant::CFrame(mul(&delta, &cf)));
                }
            }
        }
        let weld = dom.new_instance("Weld", "SeatWeld", Some(seat));
        set(dom, db, weld, "Part0", Variant::Ref(seat));
        set(dom, db, weld, "Part1", Variant::Ref(c.root));
        set(dom, db, weld, "C0", Variant::CFrame(c0));
        set(dom, db, weld, "C1", Variant::CFrame(c1));
        set(dom, db, humanoid, "Sit", Variant::Bool(true));
        set(dom, db, humanoid, "SeatPart", Variant::Ref(seat));
        set(dom, db, seat, "Occupant", Variant::Ref(humanoid));
        self.change(humanoid, State::Seated);
        if let Some(c) = self.characters.get_mut(&humanoid) {
            c.seated_here = true;
        }
        self.events.push(signal(
            humanoid,
            "Seated",
            vec![Arg::Bool(true), Arg::Instance(seat)],
        ));
        true
    }

    pub(crate) fn unsit(&mut self, dom: &mut WeakDom, db: &ReflectionDatabase, humanoid: Ref) {
        if let Some(seat) = reference(dom, humanoid, "SeatPart") {
            if let Some(weld) = children_named(dom, seat, "SeatWeld") {
                self.destroy.push(weld);
            }
            let _ = dom.remove_property(seat, "Occupant");
            // Nobody drives it any more, whatever keys are still held.
            if dom.get(seat).is_some_and(|i| i.class() == "VehicleSeat") {
                for name in ["ThrottleFloat", "SteerFloat"] {
                    set(dom, db, seat, name, Variant::Float32(0.0));
                }
                for name in ["Throttle", "Steer"] {
                    set(dom, db, seat, name, Variant::Int32(0));
                }
            }
            self.events
                .push(signal(humanoid, "Seated", vec![Arg::Bool(false), Arg::Nil]));
        }
        let _ = dom.remove_property(humanoid, "SeatPart");
        set(dom, db, humanoid, "Sit", Variant::Bool(false));
        let frame = self.frame;
        if let Some(c) = self.characters.get_mut(&humanoid) {
            c.left_seat = Some(frame);
            c.seated_here = false;
        }
    }

    /// A part touched another: a humanoid's part on an enabled, empty seat
    /// sits it there (HumanoidSeat `touch_sit`, `disabled_sit`).
    pub fn touched(&mut self, dom: &mut WeakDom, db: &ReflectionDatabase, a: Ref, b: Ref) {
        // `Humanoid.Touched(touchingPart, humanoidPart)` for a body part.
        for (mine, other) in [(a, b), (b, a)] {
            let model = dom.parent(mine);
            if let Some(c) = self.characters.values().find(|c| Some(c.model) == model) {
                let args = vec![Arg::Instance(other), Arg::Instance(mine)];
                self.events.push(signal(c.humanoid, "Touched", args));
            }
        }
        for (seat, other) in [(a, b), (b, a)] {
            let Some(class) = dom.get(seat).map(|i| i.class().to_owned()) else {
                continue;
            };
            if !matches!(class.as_str(), "Seat" | "VehicleSeat") || flag(dom, db, seat, "Disabled")
            {
                continue;
            }
            let Some(model) = dom.parent(other) else {
                continue;
            };
            let Some(c) = self.characters.values().find(|c| c.model == model) else {
                continue;
            };
            if matches!(c.state, State::Jumping | State::Dead | State::Seated)
                || c.left_seat.is_some_and(|f| self.frame < f + SEAT_COOLDOWN)
            {
                continue;
            }
            let humanoid = c.humanoid;
            self.sit(dom, db, humanoid, seat);
        }
    }

    /// A humanoid method a script called.
    pub fn call(
        &mut self,
        dom: &mut WeakDom,
        db: &ReflectionDatabase,
        humanoid: Ref,
        method: &str,
        args: &[Arg],
    ) -> Result<CallReply, String> {
        let state_arg = |i: usize| match args.get(i) {
            Some(Arg::Enum { item, .. }) => State::from_name(item).ok_or("bad state".to_owned()),
            // An enum argument may be given by name.
            Some(Arg::String(item)) => State::from_name(item)
                .ok_or("Invalid value for enum 'HumanoidStateType'".to_owned()),
            _ => Err(format!("Argument {} missing or nil", i + 1)),
        };
        match method {
            "GetState" => {
                let state = if self.register(dom, db, humanoid) {
                    self.characters[&humanoid].state
                } else {
                    self.last_state
                        .get(&humanoid)
                        .copied()
                        .unwrap_or(State::None)
                };
                Ok(CallReply::value(state.arg()))
            }
            "ChangeState" => {
                let state = state_arg(0)?;
                self.register(dom, db, humanoid);
                if self.enabled(humanoid, state) {
                    self.change(humanoid, state);
                }
                Ok(self.take_reply())
            }
            "SetStateEnabled" => {
                let state = state_arg(0)?;
                let on = matches!(args.get(1), Some(Arg::Bool(true)));
                self.register(dom, db, humanoid);
                let disabled = match self.characters.get_mut(&humanoid) {
                    Some(c) => &mut c.disabled,
                    None => self.disabled.entry(humanoid).or_default(),
                };
                if on {
                    *disabled &= !(1 << state.index());
                } else {
                    *disabled |= 1 << state.index();
                }
                Ok(CallReply::default())
            }
            "GetStateEnabled" => {
                let state = state_arg(0)?;
                let disabled = match self.characters.get(&humanoid) {
                    Some(c) => c.disabled,
                    None => self.disabled.get(&humanoid).copied().unwrap_or(0),
                };
                let on = disabled & (1 << state.index()) == 0;
                Ok(CallReply::value(Arg::Bool(on)))
            }
            "Move" => {
                // Only a swimmer keeps the up and down of a move (SwimMove
                // `*_down_y`: Move(0, -1, 0) swims down).
                let swimming = self
                    .characters
                    .get(&humanoid)
                    .is_some_and(|c| c.state == State::Swimming);
                let v = match args.first() {
                    Some(Arg::Vector3(v)) => v.map(f64::from),
                    _ => return Err("Argument 1 missing or nil".into()),
                };
                let v = match args.get(1) {
                    Some(Arg::Bool(true)) => relative_to_camera(dom, v, swimming),
                    _ => v,
                };
                let v = if swimming { v } else { [v[0], 0.0, v[2]] };
                let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                let dir = if length > 1.0 {
                    v.map(|x| x / length)
                } else {
                    v
                };
                self.register(dom, db, humanoid);
                // A zero move leaves a `MoveTo` walking: the default
                // controls send one every frame (ClientReplication's
                // `client_speed` walks 16 with them running).
                if length < 1e-6
                    && self
                        .characters
                        .get(&humanoid)
                        .is_some_and(|c| c.walk_to.is_some())
                {
                    return Ok(self.take_reply());
                }
                let turned = self.characters.get_mut(&humanoid).is_some_and(|c| {
                    c.walk_to = None;
                    c.move_dir != dir
                });
                self.set_move(dom, db, humanoid, dir);
                // `Running` with the speed it has when the move changes
                // (HumanoidWalk `running`: 16 first, then the slowdown), not
                // for the same move again every frame (HumanoidRunning
                // `*_landed_count`), nor in the air.
                if let Some(c) = self
                    .characters
                    .get(&humanoid)
                    .filter(|c| turned && c.state.grounded())
                {
                    let v = vector(dom, db, c.root, "AssemblyLinearVelocity");
                    let speed = (v[0] * v[0] + v[2] * v[2]).sqrt();
                    self.events
                        .push(signal(humanoid, "Running", vec![Arg::Number(speed)]));
                }
                Ok(self.take_reply())
            }
            "MoveTo" => {
                let point = match args.first() {
                    Some(Arg::Vector3(v)) => [f64::from(v[0]), f64::from(v[1]), f64::from(v[2])],
                    _ => return Err("Argument 1 missing or nil".into()),
                };
                let part = match args.get(1) {
                    Some(Arg::Instance(p)) => Some(*p),
                    _ => None,
                };
                let walk_to = WalkTo {
                    point,
                    part,
                    started: self.frame,
                };
                set(dom, db, humanoid, "WalkToPoint", vec3(point));
                if let Some(p) = part {
                    set(dom, db, humanoid, "WalkToPart", Variant::Ref(p));
                }
                self.register(dom, db, humanoid);
                if let Some(c) = self.characters.get_mut(&humanoid) {
                    c.walk_to = Some(walk_to);
                }
                Ok(CallReply::default())
            }
            // The walk it is asked for: `MoveDirection` at `WalkSpeed`.
            "GetMoveVelocity" => {
                let speed = number(dom, db, humanoid, "WalkSpeed");
                let dir = self
                    .characters
                    .get(&humanoid)
                    .map_or([0.0; 3], |c| c.move_dir);
                Ok(CallReply::value(vec_arg(dir.map(|d| d * speed))))
            }
            "GetRelativeVelocityAtFloor" => {
                let Some(c) = self.characters.get(&humanoid) else {
                    return Ok(CallReply::value(vec_arg([0.0; 3])));
                };
                let v = vector(dom, db, c.root, "AssemblyLinearVelocity");
                let f = c.floor_velocity;
                Ok(CallReply::value(vec_arg([
                    v[0] - f[0],
                    v[1] - f[1],
                    v[2] - f[2],
                ])))
            }
            // With no AvatarRules in the game a live server answers the
            // default it's given, for every part (NewApis `collide_on_death`).
            "GetCanCollideOnDeath" => Ok(CallReply::value(Arg::Bool(matches!(
                args.get(1),
                Some(Arg::Bool(true))
            )))),
            "TakeDamage" => {
                let amount = match args.first() {
                    Some(Arg::Number(n)) => *n,
                    _ => return Err("Argument 1 missing or nil".into()),
                };
                let shielded = dom.parent(humanoid).is_some_and(|model| {
                    dom.get(model).is_some_and(|m| {
                        m.children()
                            .iter()
                            .any(|c| dom.get(*c).is_some_and(|i| i.class() == "ForceField"))
                    })
                });
                if !shielded {
                    let health = number(dom, db, humanoid, "Health");
                    set(
                        dom,
                        db,
                        humanoid,
                        "Health",
                        Variant::Float64(health - amount),
                    );
                    self.health_written(dom, db, humanoid, "Health");
                }
                Ok(CallReply::default())
            }
            _ => Err(format!("{method} is not a valid member of Humanoid")),
        }
    }

    /// Events queued during a call, fired before the call returns.
    fn take_reply(&mut self) -> CallReply {
        let fire = std::mem::take(&mut self.events)
            .into_iter()
            .filter_map(|e| match e {
                Event::Signal { owner, name, args } => Some((owner, name, args)),
                _ => None,
            })
            .collect();
        CallReply {
            fire,
            ..CallReply::default()
        }
    }
}

fn target_of(dom: &WeakDom, db: &ReflectionDatabase, to: &WalkTo) -> [f64; 3] {
    match to.part.and_then(|p| cframe(dom, db, p)) {
        Some(c) => {
            let p = position(&c);
            [p[0] + to.point[0], p[1] + to.point[1], p[2] + to.point[2]]
        }
        None => to.point,
    }
}

pub(crate) fn identity() -> CFrameData {
    CFrameData {
        position: Vector3Data {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    }
}

pub(crate) fn translated(mut c: CFrameData, by: [f32; 3]) -> CFrameData {
    c.position.x += by[0];
    c.position.y += by[1];
    c.position.z += by[2];
    c
}

/// `a * b`, CFrames as Roblox composes them.
pub(crate) fn mul(a: &CFrameData, b: &CFrameData) -> CFrameData {
    let r = &a.rotation;
    let s = &b.rotation;
    let mut out = [0.0f32; 9];
    for i in 0..3 {
        for j in 0..3 {
            out[i * 3 + j] = (0..3).map(|k| r[i * 3 + k] * s[k * 3 + j]).sum();
        }
    }
    let p = &b.position;
    let at = |i: usize| r[i * 3] * p.x + r[i * 3 + 1] * p.y + r[i * 3 + 2] * p.z;
    CFrameData {
        position: Vector3Data {
            x: a.position.x + at(0),
            y: a.position.y + at(1),
            z: a.position.z + at(2),
        },
        rotation: out,
    }
}

pub(crate) fn inverse(c: &CFrameData) -> CFrameData {
    let r = &c.rotation;
    let t = [r[0], r[3], r[6], r[1], r[4], r[7], r[2], r[5], r[8]];
    let p = &c.position;
    let at = |i: usize| -(t[i * 3] * p.x + t[i * 3 + 1] * p.y + t[i * 3 + 2] * p.z);
    CFrameData {
        position: Vector3Data {
            x: at(0),
            y: at(1),
            z: at(2),
        },
        rotation: t,
    }
}

fn vec_arg(v: [f64; 3]) -> Arg {
    Arg::Vector3(v.map(|x| x as f32))
}
