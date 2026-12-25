//! Server Authority (`Workspace.AuthorityMode` `Server`) in a Local Run,
//! after creator-docs `projects/server-authority` and the ServerAuthority
//! golden recorded on the real client.
//!
//! The server simulates everything, players' characters too, from the
//! inputs each client sends for each frame: its character's move and jump
//! and the state of its `InputAction`s. A client runs ahead of the server
//! by the frames its inputs take to get there ([`lead`]), so they land on
//! the frame they were meant for, and predicts the instances near its
//! character (or forced on with `RunService:SetPredictionMode`) by
//! simulating them itself. Each frame the server sends back what it had for
//! those instances; the client checks it against what it predicted for that
//! frame and, if they differ, goes back to the server's state and replays
//! the frames since with the inputs it had. As on the real client (the
//! golden's `teleport`, `impulse` and `push` phases), scripts don't see
//! it: no `Rollback`, no `Misprediction`, no bound function run again.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use rbx_dom::Ref;
use rbx_lua::server::Arg;
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

use crate::humanoid::Character;
use crate::sim::Placed;
use crate::FRAME_HZ;

/// `Enum.PredictionMode` values.
pub(crate) const AUTOMATIC: u32 = 0;
pub(crate) const ON: u32 = 1;
pub(crate) const OFF: u32 = 2;

/// `Enum.PredictionStatus` values.
pub(crate) const AUTHORITATIVE: u32 = 0;
pub(crate) const PREDICTED: u32 = 1;
pub(crate) const NONE: u32 = 2;

/// The network ownership API under Server Authority (the golden's
/// `server_set_owner`).
pub(crate) const NO_OWNERSHIP: &str =
    "Can not call Network Ownership API when workspace.AuthorityMode = Enums.AuthorityMode.Server.";

/// Frames a client runs ahead of the server beyond what its inputs take to
/// get there: the golden's client is 4 to 10 frames ahead across a 1 to 2
/// frame round trip.
const MARGIN: u64 = 3;

/// How many frames apart the server and a client may make an instance and
/// still have it stitched.
const STITCH_WINDOW: u64 = 1;

/// Frames of predictions a client keeps to check the server's against: a
/// state older than that is past checking (a round trip of 2 s).
const KEPT: usize = 120;

/// How far a predicted pose may be from the server's before it counts as a
/// misprediction: studs, radians, studs/s.
const POSITION_TOLERANCE: f32 = 0.01;
const ROTATION_TOLERANCE: f32 = 0.001;
const VELOCITY_TOLERANCE: f32 = 0.05;

/// What a client sends for one frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Inputs {
    /// Its character's controls, as its scripts left them.
    pub steer: Option<Steer>,
    /// Every `InputAction` under its `Player`, with its state.
    pub actions: Vec<(Ref, Arg)>,
}

/// A character's controls for a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Steer {
    pub humanoid: Ref,
    /// `Humanoid:Move`'s direction, in world space.
    pub direction: [f64; 3],
    pub jump: bool,
    /// The camera's yaw while it turns the character (shift lock).
    pub facing: Option<f64>,
}

/// The predicted instances' state after one frame, as one peer had it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Snapshot {
    pub poses: BTreeMap<Ref, Placed>,
    /// What the server's bound functions made on the frame, by stitch id.
    pub created: Vec<(u64, Ref)>,
    /// Each predicted instance's attributes, as it stores them.
    pub attributes: BTreeMap<Ref, Option<rbx_dom::Variant>>,
    /// The humanoids' controllers as each peer ran them: what going back
    /// to a frame puts back with the poses.
    pub characters: Vec<Character>,
}

fn far(a: rbx_dom::Vector3Data, b: rbx_dom::Vector3Data, tolerance: f32) -> bool {
    let d = [a.x - b.x, a.y - b.y, a.z - b.z];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() > tolerance
}

fn turned(a: &rbx_dom::CFrameData, b: &rbx_dom::CFrameData) -> bool {
    a.rotation
        .iter()
        .zip(b.rotation.iter())
        .any(|(x, y)| (x - y).abs() > ROTATION_TOLERANCE)
}

/// What `predicted` got wrong of the server's `authoritative`, for the
/// instances the server reported on: the poses of assembly `roots` (the
/// rest of an assembly follows its root) and every instance's attributes
/// (the PredictedAttributes golden: a client-only write is put back).
/// Returns how many instances it checked and those it got wrong.
pub(crate) fn compare(
    predicted: &Snapshot,
    authoritative: &Snapshot,
    roots: &HashSet<Ref>,
) -> (usize, Vec<Ref>) {
    let mut checked = HashSet::default();
    let mut wrong = BTreeSet::new();
    for (r, server) in &authoritative.attributes {
        if let Some(mine) = predicted.attributes.get(r) {
            checked.insert(*r);
            if !same_attributes(mine, server) {
                wrong.insert(*r);
            }
        }
    }
    for (part, server) in authoritative
        .poses
        .iter()
        .filter(|(p, _)| roots.contains(p))
    {
        let Some(mine) = predicted.poses.get(part) else {
            continue;
        };
        checked.insert(*part);
        if far(
            mine.cframe.position,
            server.cframe.position,
            POSITION_TOLERANCE,
        ) || turned(&mine.cframe, &server.cframe)
            || far(mine.linear, server.linear, VELOCITY_TOLERANCE)
            || far(mine.angular, server.angular, VELOCITY_TOLERANCE)
        {
            wrong.insert(*part);
        }
    }
    (checked.len(), wrong.into_iter().collect())
}

/// Whether two attribute blobs hold the same attributes, whatever their
/// bytes.
pub(crate) fn same_attributes(a: &Option<rbx_dom::Variant>, b: &Option<rbx_dom::Variant>) -> bool {
    rbx_dom::attributes::decode(a.as_ref()) == rbx_dom::attributes::decode(b.as_ref())
}

/// Frames a client runs ahead of the server: what its inputs take to get
/// there on `up`, the most its jitter can add included, and a margin.
pub(crate) fn lead(up: &crate::link::Way) -> u64 {
    let frames = |s: f64| s * FRAME_HZ;
    frames(up.latency).round().max(0.0) as u64 + frames(up.jitter).ceil().max(0.0) as u64 + MARGIN
}

/// Who predicts what, as scripts read it (`GetPredictionStatus`): kept in
/// the physics bridge's shared state.
#[derive(Default)]
pub(crate) struct Prediction {
    /// Server Authority runs.
    pub on: bool,
    /// This peer is a client.
    pub client: bool,
    /// `SetPredictionMode` calls, by instance.
    pub modes: HashMap<Ref, u32>,
    /// The instances a client predicts this frame: parts, and their
    /// models and humanoids.
    pub predicted: HashSet<Ref>,
    /// The root part of each assembly it predicts.
    pub roots: HashSet<Ref>,
}

impl Prediction {
    /// `RunService:GetPredictionStatus(instance)` on a client: `Predicted`
    /// for what it predicts (each assembly's root, with its model and
    /// humanoid, and what was set `On`), `None` for the rest. The server's
    /// is the physics bridge's.
    pub(crate) fn client_status(&self, instance: Ref) -> u32 {
        if self.on && self.predicted.contains(&instance) {
            PREDICTED
        } else {
            NONE
        }
    }
}

/// A client's recent frames: per predicted frame, the inputs it ran with
/// and the state it left.
#[derive(Default)]
pub(crate) struct Predictor {
    history: VecDeque<(u64, Inputs, Snapshot)>,
    /// What its bound functions made, by frame, stitch id and instance,
    /// until the server's state for that frame comes.
    pub made: Vec<(u64, u64, Ref)>,
    /// Its instances the server made too, until the server's copy is here
    /// to stand in: (its own, the server's).
    pub stitching: Vec<(Ref, Ref)>,
    pub tally: Tally,
}

impl Predictor {
    /// Keeps frame `frame`'s inputs and resulting state, replacing what a
    /// resimulation redid.
    pub(crate) fn keep(&mut self, frame: u64, inputs: Inputs, snapshot: Snapshot) {
        if let Some(entry) = self.history.iter_mut().find(|e| e.0 == frame) {
            entry.1 = inputs;
            entry.2 = snapshot;
            return;
        }
        self.history.push_back((frame, inputs, snapshot));
        while self.history.len() > KEPT {
            self.history.pop_front();
        }
    }

    pub(crate) fn predicted(&self, frame: u64) -> Option<&Snapshot> {
        self.history.iter().find(|e| e.0 == frame).map(|e| &e.2)
    }

    /// The frames after `frame` kept so far, oldest first, with their
    /// inputs: what a rollback to `frame` resimulates.
    pub(crate) fn after(&self, frame: u64) -> Vec<(u64, Inputs)> {
        self.history
            .iter()
            .filter(|e| e.0 > frame)
            .map(|e| (e.0, e.1.clone()))
            .collect()
    }

    /// The server's state for `frame` came, with what it made then: an
    /// instance this client made a frame either side with the same stitch
    /// id goes on to [`Self::stitching`]; those made before `frame` that
    /// found none are returned, mispredicted (the InstanceStitching golden:
    /// the client's own goes as the server's arrives, also when the server
    /// made it a frame later; with none it goes a few frames on).
    pub(crate) fn settle_made(&mut self, frame: u64, created: &[(u64, Ref)]) -> Vec<Ref> {
        let mut matched = 0;
        for &(id, theirs) in created {
            let near = |&(made_on, mine, _): &(u64, u64, Ref)| {
                mine == id && made_on.abs_diff(frame) <= STITCH_WINDOW
            };
            if let Some(i) = self.made.iter().position(near) {
                matched += 1;
                let (_, _, own) = self.made.remove(i);
                self.stitching.push((own, theirs));
            }
        }
        let mut gone = Vec::new();
        self.made.retain(|&(made_on, _, own)| {
            let late = made_on + STITCH_WINDOW <= frame;
            if late {
                gone.push(own);
            }
            !late
        });
        self.tally.expired += gone.len() as u64;
        self.tally.server_only += (created.len() - matched) as u64;
        let mut ids: Vec<u64> = created.iter().map(|(id, _)| *id).collect();
        ids.sort_unstable();
        ids.dedup();
        self.tally.collisions[0] += (created.len() - ids.len()) as u64;
        gone
    }

    /// Forgets frames up to `frame`: checked against the server already.
    pub(crate) fn checked(&mut self, frame: u64) {
        while self.history.front().is_some_and(|e| e.0 <= frame) {
            self.history.pop_front();
        }
    }
}

/// A server's side for one client: the inputs that came in, by frame, and
/// the last it used (a frame whose inputs are late or lost runs with it).
#[derive(Default)]
pub(crate) struct InputBuffer {
    queued: BTreeMap<u64, Inputs>,
    last: Inputs,
    /// The newest frame inputs came for.
    newest: u64,
    /// Inputs taken, and those dropped: arrived after their frame ran,
    /// after a later frame's, or too far ahead to keep (creator-docs
    /// `projects/server-authority/techniques`: "too old", "out of order",
    /// "buffer full").
    pub accepted: u64,
    pub drops: [u64; 3],
}

impl InputBuffer {
    pub(crate) fn arrive(&mut self, frame: u64, inputs: Inputs, now: u64) {
        let drop = if frame <= now {
            Some(0)
        } else if frame < self.newest {
            Some(1)
        } else if frame > now + KEPT as u64 {
            Some(2)
        } else {
            None
        };
        if let Some(reason) = drop {
            self.drops[reason] += 1;
            return;
        }
        self.accepted += 1;
        self.newest = frame;
        self.queued.insert(frame, inputs);
    }

    /// The share of inputs taken: all of them before any came.
    pub(crate) fn accept_rate(&self) -> f64 {
        let total = self.accepted + self.drops.iter().sum::<u64>();
        if total == 0 {
            1.0
        } else {
            self.accepted as f64 / total as f64
        }
    }

    /// The visualizer's Clear: its tallies start again.
    pub(crate) fn clear_tallies(&mut self) {
        self.accepted = 0;
        self.drops = [0; 3];
    }

    /// The inputs for frame `frame`.
    pub(crate) fn take(&mut self, frame: u64) -> &Inputs {
        let mut stale: Vec<u64> = self.queued.range(..=frame).map(|(f, _)| *f).collect();
        if let Some(latest) = stale.pop() {
            if let Some(inputs) = self.queued.remove(&latest) {
                self.last = inputs;
            }
        }
        for f in stale {
            self.queued.remove(&f);
        }
        &self.last
    }
}

mod authored;
mod radius;
mod stats;

pub(crate) use authored::trim_all;
pub use authored::{sorted as authored_attributes, Dropped};
pub(crate) use radius::Radius;
pub(crate) use stats::Tally;
pub use stats::{AuthorityStats, Mispredicted, Misprediction};

#[cfg(test)]
mod tests;
