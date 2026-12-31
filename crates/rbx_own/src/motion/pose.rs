//! A pose as an animator thinks of it (hips here, foot planted there), and
//! what it asks of the joints of either rig.
//!
//! Angles are radians away from the standing pose: `x` forward for a limb,
//! back for the body; `y` a turn to the left; `z` a tilt to the left. For
//! the arms' `out`, away from the body is positive on both sides.

use std::collections::BTreeMap;

use glam::{EulerRot, Mat3, Quat, Vec3};
use rbx_animation::{Frame, Keyframe, PoseKey};

use crate::character::rig;

#[derive(Clone, Copy)]
pub enum Leg {
    /// The ankle is here, in the body's space at rest; the knee works itself
    /// out. The foot is pitched (toes down is negative) and turned out.
    Planted { ankle: Vec3, pitch: f32, out: f32 },
    /// Swung from the hip with this much bend in the knee and ankle.
    Free {
        swing: f32,
        out: f32,
        twist: f32,
        knee: f32,
        ankle: f32,
    },
}

#[derive(Clone, Copy, Default)]
pub struct Arm {
    pub swing: f32,
    pub out: f32,
    /// Turns the arm in toward the body around its own length.
    pub twist: f32,
    pub elbow: f32,
    /// Bend of the wrist, palm toward the forearm, then side to side.
    pub wrist: f32,
    pub wave: f32,
}

#[derive(Clone)]
pub struct Pose {
    /// The hips, away from where they stand.
    pub hips: Vec3,
    pub pelvis: Vec3,
    /// Relative to the pelvis, and the head to the chest.
    pub chest: Vec3,
    pub head: Vec3,
    /// Right, then left.
    pub arms: [Arm; 2],
    /// A hand that holds on to something: where its wrist is. The elbow
    /// works itself out, [`Arm::out`] and the rest are left alone.
    pub hands: [Option<Vec3>; 2],
    pub legs: [Leg; 2],
    pub face: Vec<(&'static str, f32)>,
}

pub const RIGHT: usize = 0;
pub const LEFT: usize = 1;

/// +1 on the right, where X is positive.
pub fn side(i: usize) -> f32 {
    if i == RIGHT {
        1.
    } else {
        -1.
    }
}

pub fn on(i: usize, at: rig::V3) -> Vec3 {
    Vec3::new(at[0] * side(i), at[1], at[2])
}

impl Default for Pose {
    fn default() -> Pose {
        Pose {
            hips: Vec3::ZERO,
            pelvis: Vec3::ZERO,
            chest: Vec3::ZERO,
            head: Vec3::ZERO,
            arms: [Arm::default(); 2],
            hands: [None; 2],
            legs: [RIGHT, LEFT].map(|i| Leg::Planted {
                ankle: on(i, rig::ANKLE),
                pitch: 0.,
                out: 0.,
            }),
            face: Vec::new(),
        }
    }
}

fn turn(v: Vec3) -> Quat {
    Quat::from_euler(EulerRot::YXZ, v.y, v.x, v.z)
}

/// Where a part is, with the point of it that was at `pivot` now at `to`.
#[derive(Clone, Copy)]
struct Placed {
    pivot: Vec3,
    to: Vec3,
    turn: Quat,
}

impl Placed {
    fn point(&self, rest: Vec3) -> Vec3 {
        self.to + self.turn * (rest - self.pivot)
    }

    fn frame(&self, part: rig::V3) -> Frame {
        Frame::new(self.point(part.into()), self.turn)
    }
}

/// Every R15 part's place.
struct Body {
    parts: BTreeMap<&'static str, Placed>,
}

const SHOULDER: usize = 0;
const HIP: usize = 3;
const ARMS: [[&str; 3]; 2] = [
    ["RightUpperArm", "RightLowerArm", "RightHand"],
    ["LeftUpperArm", "LeftLowerArm", "LeftHand"],
];
const LEGS: [[&str; 3]; 2] = [
    ["RightUpperLeg", "RightLowerLeg", "RightFoot"],
    ["LeftUpperLeg", "LeftLowerLeg", "LeftFoot"],
];
const PIVOTS: [rig::V3; 6] = [
    rig::SHOULDER,
    rig::ELBOW,
    rig::WRIST,
    rig::HIP,
    rig::KNEE,
    rig::ANKLE,
];

impl Body {
    fn new(pose: &Pose) -> Body {
        let mut parts = BTreeMap::new();
        let root = Vec3::from(rig::ROOT);
        let pelvis = Placed {
            pivot: root,
            to: root + pose.hips,
            turn: turn(pose.pelvis),
        };
        let hang = |from: &Placed, at: Vec3, turned: Quat| Placed {
            pivot: at,
            to: from.point(at),
            turn: from.turn * turned,
        };
        let chest = hang(&pelvis, rig::WAIST.into(), turn(pose.chest));
        let head = hang(&chest, rig::NECK.into(), turn(pose.head));
        for i in [RIGHT, LEFT] {
            let at = |k: usize| on(i, PIVOTS[k]);
            let s = side(i);
            let arm = pose.arms[i];
            // Out first and then forward, as a shoulder has it.
            let swing = Quat::from_rotation_x(arm.swing)
                * Quat::from_rotation_z(arm.out * s)
                * Quat::from_rotation_y(arm.twist * s);
            let [upper, fore] = match pose.hands[i] {
                None => {
                    let upper = hang(&chest, at(SHOULDER), swing);
                    let fore = hang(&upper, at(1), Quat::from_rotation_x(arm.elbow));
                    [upper, fore]
                }
                Some(wrist) => {
                    // Elbows point down, back and a little out.
                    let to = chest.turn * Vec3::new(0.7 * s, -0.7, 0.45);
                    reach(chest.point(at(SHOULDER)), [0, 1, 2].map(at), wrist, to, -1.)
                }
            };
            let bend = Quat::from_rotation_z(-arm.wrist * s) * Quat::from_rotation_x(arm.wave);
            let hand = hang(&fore, at(2), bend);
            let leg = match pose.legs[i] {
                Leg::Free {
                    swing,
                    out,
                    twist,
                    knee,
                    ankle,
                } => {
                    let swing = Quat::from_rotation_x(swing)
                        * Quat::from_rotation_z(out * s)
                        * Quat::from_rotation_y(-twist * s);
                    let thigh = hang(&pelvis, at(HIP), swing);
                    let shin = hang(&thigh, at(4), Quat::from_rotation_x(-knee));
                    let foot = hang(&shin, at(5), Quat::from_rotation_x(ankle));
                    [thigh, shin, foot]
                }
                Leg::Planted { ankle, pitch, out } => {
                    let facing = Quat::from_rotation_y(pose.pelvis.y * 0.4 - out * s);
                    let to = facing * Vec3::NEG_Z;
                    let [thigh, shin] =
                        reach(pelvis.point(at(HIP)), [3, 4, 5].map(at), ankle, to, 1.);
                    let foot = Placed {
                        pivot: at(5),
                        to: shin.point(at(5)),
                        turn: Quat::from_rotation_y(-out * s) * Quat::from_rotation_x(pitch),
                    };
                    [thigh, shin, foot]
                }
            };
            for (names, placed) in [(ARMS[i], [upper, fore, hand]), (LEGS[i], leg)] {
                parts.extend(names.into_iter().zip(placed));
            }
        }
        parts.extend([
            ("LowerTorso", pelvis),
            ("UpperTorso", chest),
            ("Head", head),
        ]);
        Body { parts }
    }
}

/// The two bones between `joints` (where they are at rest), hung at `from`
/// and ending at `goal`, their middle joint pushed toward `pole`, a `hinge`
/// of +1 for one that bends forward and -1 for one that bends back.
fn reach(from: Vec3, joints: [Vec3; 3], goal: Vec3, pole: Vec3, hinge: f32) -> [Placed; 2] {
    let [hip, knee, foot] = joints;
    let (a, b) = ((knee - hip).length(), (foot - knee).length());
    let way = goal - from;
    let far = way.length().clamp((a - b).abs() + 0.05, a + b - 1e-3);
    let way = way.normalize_or(Vec3::NEG_Y);
    let front = (pole - way * pole.dot(way)).normalize_or(Vec3::NEG_Z);
    let cos = ((a * a + far * far - b * b) / (2. * a * far)).clamp(-1., 1.);
    let bent = from + way * (a * cos) + front * (a * (1. - cos * cos).sqrt());
    let end = from + way * far;
    // A bone's turn keeps the limb's sideways axis where it was.
    // A knee is pushed forward and an elbow back: the hinge points right on
    // both.
    let across = way.cross(front) * hinge;
    let turned = |rest: Vec3, now: Vec3| {
        let basis = |down: Vec3, side: Vec3| {
            let y = -down.normalize();
            let x = (side - y * side.dot(y)).normalize();
            Mat3::from_cols(x, y, x.cross(y))
        };
        Quat::from_mat3(&(basis(now, across) * basis(rest, Vec3::X).transpose())).normalize()
    };
    [
        Placed {
            pivot: hip,
            to: from,
            turn: turned(knee - hip, bent - from),
        },
        Placed {
            pivot: knee,
            to: bent,
            turn: turned(foot - knee, end - bent),
        },
    ]
}

/// Which joints a motion moves: a tool in the hand leaves the rest to
/// whatever else plays.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Moves {
    Everything,
    RightArm,
    RightArmAndChest,
    /// Nothing but the face.
    Face,
}

impl Moves {
    fn has(self, part: &str) -> bool {
        let arm = part.starts_with("Right") && (part.contains("Arm") || part.contains("Hand"));
        match self {
            Moves::Everything => true,
            Moves::RightArm => arm,
            Moves::RightArmAndChest => arm || part == "UpperTorso",
            Moves::Face => false,
        }
    }
}

/// `pose` as the keys of the rig's joints at `time`.
pub fn keyframe(time: f32, pose: &Pose, r15: bool, moves: Moves) -> Keyframe {
    let mut keyframe = Keyframe::at(time);
    let body = Body::new(pose);
    let turns = if r15 {
        r15_joints(&body)
    } else {
        r6_joints(&body, pose)
    };
    for (part, frame) in turns {
        if moves.has(part) {
            keyframe.poses.insert(part.into(), PoseKey::new(frame));
        }
    }
    for (control, value) in &pose.face {
        let key = rbx_animation::facs::FaceKey::new(value.clamp(0., 1.));
        keyframe.faces.insert((*control).into(), key);
    }
    keyframe
}

fn r15_joints(body: &Body) -> Vec<(&'static str, Frame)> {
    let rest = Placed {
        pivot: Vec3::ZERO,
        to: Vec3::ZERO,
        turn: Quat::IDENTITY,
    };
    let of = |name: &str| body.parts.get(name).unwrap_or(&rest);
    (rig::R15_JOINTS.iter())
        .map(|joint| {
            let at = Vec3::from(joint.at);
            let (from, to) = (of(joint.part0), of(joint.part1));
            let inward = from.turn.inverse();
            let moved = inward * (to.point(at) - from.point(at));
            (joint.part1, Frame::new(moved, inward * to.turn))
        })
        .collect()
}

/// How far a leg in one piece may slide up into the body for the bend its
/// knee doesn't have: any further and it shows through the torso.
const TUCK: f32 = 0.09;

/// The direction and length of a leg in one piece whose foot should be at
/// `goal`, and how much too close to the `hip` that is. What the leg can't
/// give by tucking up it gives by swinging further forward, unless the foot
/// is behind.
fn straight_leg(hip: Vec3, goal: Vec3, long: f32) -> (Vec3, f32) {
    let way = goal - hip;
    let short = (long - TUCK - way.length()).max(0.);
    let way = way.normalize_or(Vec3::NEG_Y) * way.length().max(long - TUCK);
    let ahead = ((0.2 - way.z / long) / 0.6).clamp(0., 1.);
    let ahead = ahead * ahead * (3. - 2. * ahead);
    (Quat::from_rotation_x(0.6 * short * ahead) * way, short)
}

/// Where the parts of a rig with one part to a limb go to look the same.
fn r6_parts(body: &Body, pose: &Pose) -> Vec<(&'static str, Placed)> {
    let of = |name: &str| body.parts[name];
    let (pelvis, chest) = (of("LowerTorso"), of("UpperTorso"));
    let mut torso = Placed {
        pivot: rig::ROOT.into(),
        to: pelvis.to,
        turn: pelvis.turn.slerp(chest.turn, 0.6),
    };
    let long = Vec3::from(rig::HIP).distance(rig::ANKLE.into());
    // Knees that don't bend can't lower the body: it stays as high as the
    // leg it stands on.
    let sunk = (0..2)
        .filter(|i| matches!(pose.legs[*i], Leg::Planted { .. }))
        .map(|i| {
            let foot = of(LEGS[i][2]).to;
            let (_, short) = straight_leg(torso.point(on(i, rig::HIP)), foot, long);
            short - (foot.y - rig::ANKLE[1]).max(0.)
        });
    torso.to.y += sunk.fold(0., f32::max);
    let head = Placed {
        to: torso.point(rig::NECK.into()),
        ..of("Head")
    };
    let mut placed = vec![("Torso", torso), ("Head", head)];
    for (i, names) in [["Right Arm", "Right Leg"], ["Left Arm", "Left Leg"]]
        .into_iter()
        .enumerate()
    {
        let shoulder = on(i, rig::SHOULDER);
        let upper = of(ARMS[i][0]);
        // Straight from the shoulder to where the hand is, near enough.
        let rest = on(i, rig::WRIST) - shoulder;
        let now = of(ARMS[i][2]).to - upper.to;
        let lean = Quat::from_rotation_arc((upper.turn * rest).normalize(), now.normalize());
        let arm = Placed {
            pivot: shoulder,
            to: torso.point(shoulder),
            turn: Quat::IDENTITY.slerp(lean, 0.75) * upper.turn,
        };
        placed.push((names[0], arm));
        let hip = on(i, rig::HIP);
        let leg = match pose.legs[i] {
            Leg::Free { .. } => Placed {
                to: torso.point(hip),
                ..of(LEGS[i][0])
            },
            Leg::Planted { .. } => {
                let from = torso.point(hip);
                let (way, _) = straight_leg(from, of(LEGS[i][2]).to, long);
                let rest = on(i, rig::ANKLE);
                Placed {
                    pivot: rest,
                    to: from + way,
                    turn: Quat::from_rotation_arc((rest - hip).normalize(), way.normalize()),
                }
            }
        };
        placed.push((names[1], leg));
    }
    placed
}

fn r6_joints(body: &Body, pose: &Pose) -> Vec<(&'static str, Frame)> {
    let placed = r6_parts(body, pose);
    let frame = |name: &str| match placed.iter().find(|(n, _)| *n == name) {
        Some((_, placed)) => placed.frame(r6_part(name)),
        None => Frame::at(r6_part(name).into()),
    };
    (rig::R6_JOINTS.iter())
        .map(|joint| {
            let turn = Quat::from_mat3(&Mat3::from_cols_array(&joint.turn).transpose());
            let c0 = Frame::new(joint.c0.into(), turn);
            let c1 = Frame::new(joint.c1.into(), turn);
            let moved = frame(joint.part0).inverse().mul(&frame(joint.part1));
            (joint.part1, c0.inverse().mul(&moved).mul(&c1))
        })
        .collect()
}

fn r6_part(name: &str) -> rig::V3 {
    let part = rig::R6.iter().find(|p| p.name == name);
    part.expect("a part of the rig").at
}

#[cfg(test)]
mod tests {
    use super::super::gait;
    use super::*;

    #[test]
    fn standing_moves_no_joint() {
        for r15 in [true, false] {
            let key = keyframe(0., &Pose::default(), r15, Moves::Everything);
            assert_eq!(key.poses.len(), if r15 { 15 } else { 6 });
            for (part, pose) in key.poses {
                let still = Frame::new(Vec3::ZERO, Quat::IDENTITY);
                assert!(
                    pose.cframe.approx_eq(&still, 0.02),
                    "{part}: {:?}",
                    pose.cframe
                );
            }
        }
    }

    #[test]
    fn a_planted_foot_stays_when_the_hips_move() {
        let pose = Pose {
            hips: Vec3::new(0.1, -0.2, 0.1),
            pelvis: Vec3::new(0.1, 0.2, 0.05),
            ..Pose::default()
        };
        let body = Body::new(&pose);
        for (i, foot) in ["RightFoot", "LeftFoot"].into_iter().enumerate() {
            let gone = body.parts[foot].to.distance(on(i, rig::ANKLE));
            assert!(gone < 1e-3, "{foot} moved {gone}");
        }
    }

    /// Neither rig's ankle leaves the way a foot on the ground goes, however
    /// far the step is and with a knee or without.
    #[test]
    fn both_rigs_reach_the_ground_they_walk_on() {
        for gait in [&gait::WALK, &gait::RUN] {
            let (mut worst, mut worst_r6) = (0f32, 0f32);
            for k in 0..=50 {
                let lap = gait.contact() / gait.lap * k as f32 / 50.;
                let pose = gait.pose(lap);
                let Leg::Planted { ankle, .. } = pose.legs[RIGHT] else {
                    panic!("a step on no foot")
                };
                let body = Body::new(&pose);
                worst = worst.max(body.parts["RightFoot"].to.distance(ankle));
                let parts = r6_parts(&body, &pose);
                let leg = parts.iter().find(|(name, _)| *name == "Right Leg").unwrap();
                worst_r6 = worst_r6.max((leg.1.to.z - ankle.z).abs());
            }
            assert!(worst < 0.03, "R15 off by {worst} studs at {}", gait.speed);
            assert!(
                worst_r6 < 0.1,
                "R6 off by {worst_r6} studs at {}",
                gait.speed
            );
        }
    }
}
