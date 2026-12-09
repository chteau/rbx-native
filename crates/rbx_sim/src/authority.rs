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
//! frame and, if they differ, rolls back to the server's state and
//! resimulates up to where it was, inputs and `BindToSimulation` functions
//! replayed.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use rbx_dom::{Ref, Variant};
use rbx_lua::server::Arg;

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
/// get there: the golden's client is 5 to 8 frames ahead across a 2 frame
/// round trip.
const MARGIN: u64 = 3;

/// Studs from the character's root within which an unanchored assembly is
/// predicted under `Automatic`.
pub(crate) const RADIUS: f64 = 64.0;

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
    /// The humanoids' controllers as each peer ran them: what a rollback
    /// puts back with the poses.
    pub characters: Vec<Character>,
    /// A server script moved one of them this frame, outside the
    /// simulation.
    pub moved_by_script: bool,
}

/// One instance the client got wrong: the properties, with what it
/// predicted and what the server had.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Mismatch {
    pub instance: Ref,
    pub properties: Vec<(&'static str, Variant, Variant)>,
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

/// What `predicted` got wrong against the server's `authoritative`, for
/// the instances the server reported on: the poses of assembly `roots`
/// (the rest of an assembly follows its root). Attributes replicate as
/// they always do: the golden's server writes to the predicted character's
/// attributes, in the simulation or not, roll nothing back.
pub(crate) fn mismatches(
    predicted: &Snapshot,
    authoritative: &Snapshot,
    roots: &HashSet<Ref>,
) -> Vec<Mismatch> {
    let mut found: BTreeMap<Ref, Mismatch> = BTreeMap::new();
    fn entry(found: &mut BTreeMap<Ref, Mismatch>, instance: Ref) -> &mut Mismatch {
        found.entry(instance).or_insert_with(|| Mismatch {
            instance,
            properties: Vec::new(),
        })
    }
    for (part, server) in authoritative.poses.iter().filter(|(p, _)| roots.contains(p)) {
        let Some(mine) = predicted.poses.get(part) else {
            continue;
        };
        if far(mine.cframe.position, server.cframe.position, POSITION_TOLERANCE)
            || turned(&mine.cframe, &server.cframe)
        {
            entry(&mut found, *part).properties.push((
                "CFrame",
                Variant::CFrame(mine.cframe),
                Variant::CFrame(server.cframe),
            ));
        }
        if far(mine.linear, server.linear, VELOCITY_TOLERANCE) {
            entry(&mut found, *part).properties.push((
                "AssemblyLinearVelocity",
                Variant::Vector3(mine.linear),
                Variant::Vector3(server.linear),
            ));
        }
        if far(mine.angular, server.angular, VELOCITY_TOLERANCE) {
            entry(&mut found, *part).properties.push((
                "AssemblyAngularVelocity",
                Variant::Vector3(mine.angular),
                Variant::Vector3(server.angular),
            ));
        }
    }
    found.into_values().collect()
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
    /// Inputs that arrived after their frame ran.
    pub late: u64,
}

impl InputBuffer {
    pub(crate) fn arrive(&mut self, frame: u64, inputs: Inputs, now: u64) {
        if frame <= now {
            self.late += 1;
            return;
        }
        self.queued.insert(frame, inputs);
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

#[cfg(test)]
mod tests;
