//! A leg bent so its foot is where it was told to be.

use glam::{Quat, Vec3};

use super::body::{Body, Transforms};

/// The most a knee bends, in radians.
const FOLDED: f32 = 2.6;
/// A joint bent less than this at rest doesn't say which way it bends.
const STRAIGHT: f32 = 0.05;
const TRIES: usize = 48;

pub(super) struct Limb {
    pub(super) end: usize,
    /// From the hip or shoulder down.
    joints: Vec<usize>,
    /// From each joint to the next at rest, the last to the end's.
    bones: Vec<Vec3>,
    /// What each joint past the first bends about, how far it is bent at
    /// rest, and its share of any more.
    bends: Vec<(Vec3, f32, f32)>,
    foot: Vec3,
    /// The end's corners from its joint, when it stands on the ground.
    sole: Vec<Vec3>,
}

impl Limb {
    /// The limb that carries `end`: every joint above it up to where the
    /// body branches.
    pub(super) fn new(body: &Body, end: usize) -> Result<Limb, String> {
        let rig = body.rig;
        let name = rig.part_name(rig.joints[end].part1);
        let mut joints = Vec::new();
        let mut at = rig.joints[end].part0;
        while body.below(at) < 2 && Some(at) != rig.root {
            let Some(up) = rig.joints.iter().position(|j| j.part1 == at) else {
                break;
            };
            joints.push(up);
            at = rig.joints[up].part0;
        }
        joints.reverse();
        if joints.len() < 2 {
            return Err(format!(
                "{name} can't `reach`: it takes two bones above it to bend, like an upper and a \
                 lower leg. Turn its bones in `bones` instead"
            ));
        }
        let mut points: Vec<Vec3> = joints.iter().map(|&j| body.pivot(j, &body.rest)).collect();
        let foot = body.pivot(end, &body.rest);
        points.push(foot);
        let bones: Vec<Vec3> = points.windows(2).map(|w| w[1] - w[0]).collect();
        if bones.iter().any(|b| b.length() < 1e-4) {
            return Err(format!("two joints above {name} are in the same place"));
        }
        let arm = ["Hand", "Arm", "Wrist"]
            .iter()
            .any(|word| name.contains(word));
        let bends = bones.windows(2).map(|w| {
            let bent = w[0].angle_between(w[1]);
            if bent > STRAIGHT {
                return (w[0].cross(w[1]).normalize(), bent, bent.max(0.35));
            }
            // An elbow brings the hand forward, a knee takes the foot back.
            let side = if arm { Vec3::X } else { -Vec3::X };
            let along = w[0].normalize();
            let side = side - along * side.dot(along);
            let axis = side
                .try_normalize()
                .unwrap_or(along.any_orthonormal_vector());
            (axis, 0.0, 0.35)
        });
        let part = rig.joints[end].part1;
        let sole = match body.stands(part) {
            true => body.corners(part, &body.rest),
            false => Vec::new(),
        };
        Ok(Limb {
            sole: sole.into_iter().map(|p| p - foot).collect(),
            end,
            joints,
            bends: bends.collect(),
            bones,
            foot,
        })
    }

    pub(super) fn owns(&self, joint: usize) -> bool {
        self.joints.contains(&joint)
    }

    /// How each bone is turned from rest with `more` bend shared out, and
    /// where that puts the end.
    fn bent(&self, more: f32) -> (Vec<Quat>, Vec3) {
        let mut turn = Quat::IDENTITY;
        let mut turns = vec![turn];
        let mut end = self.bones[0];
        for (&(axis, rest, share), bone) in self.bends.iter().zip(&self.bones[1..]) {
            let now = (rest + more * share).clamp(0.0, FOLDED.max(rest));
            turn *= Quat::from_axis_angle(axis, now - rest);
            turns.push(turn);
            end += turn * *bone;
        }
        (turns, end)
    }

    /// The bend that brings the end `far` from the first joint, looked for
    /// from how it stands at rest, so it never flips over to another one.
    fn bend_for(&self, far: f32) -> (f32, f32) {
        let long = |more: f32| self.bent(more).1.length();
        let least = self.bends.iter().map(|(_, _, share)| share);
        let least = least.fold(f32::MAX, |a, b| a.min(*b));
        let way = if far > long(0.0) { -1.0 } else { 1.0 };
        let limit = way * FOLDED / least;
        let (mut near, mut best) = (0.0, (0.0, (long(0.0) - far).abs()));
        for i in 1..=TRIES {
            let next = limit * i as f32 / TRIES as f32;
            let off = long(next) - far;
            if off.abs() < best.1 {
                best = (next, off.abs());
            }
            if (long(near) - far) * off <= 0.0 {
                let (mut a, mut b) = (near, next);
                for _ in 0..24 {
                    let middle = (a + b) / 2.0;
                    if (long(a) - far) * (long(middle) - far) <= 0.0 {
                        b = middle;
                    } else {
                        a = middle;
                    }
                }
                return ((a + b) / 2.0, 0.0);
            }
            near = next;
        }
        best
    }

    /// Bends the limb so its end is `off` from where it is at rest, turned
    /// `turn` from how it stands there. Answers how much too short it is.
    pub(super) fn solve(
        &self,
        body: &Body,
        transforms: &mut Transforms,
        off: Vec3,
        turn: Quat,
    ) -> f32 {
        let rig = body.rig;
        let world = body.world(transforms);
        let hip = body.pivot(self.joints[0], &world);
        // A turned foot rolls on its heel or its toes, not through the floor.
        let low = |turn: Quat| self.sole.iter().map(|p| (turn * *p).y).reduce(f32::min);
        let roll = low(Quat::IDENTITY).unwrap_or(0.0) - low(turn).unwrap_or(0.0);
        let way = self.foot + off + Vec3::Y * roll - hip;
        let (more, short) = self.bend_for(way.length());
        let (turns, end) = self.bent(more);
        let base = body.turned(rig.joints[self.joints[0]].part0, &world);
        let swing = match (way.try_normalize(), (base * end).try_normalize()) {
            (Some(to), Some(from)) => Quat::from_rotation_arc(from, to),
            _ => Quat::IDENTITY,
        };
        let mut above = base;
        for (&joint, bent) in self.joints.iter().zip(turns) {
            let now = swing * base * bent;
            self.put(body, transforms, joint, above.conjugate() * now);
            above = now;
        }
        self.put(body, transforms, self.end, above.conjugate() * turn);
        short
    }

    fn put(&self, body: &Body, transforms: &mut Transforms, joint: usize, turn: Quat) {
        let name = body.rig.part_name(body.rig.joints[joint].part1);
        let transform = body.transform(joint, turn, Vec3::ZERO);
        transforms.insert(name.to_owned(), transform);
    }

    /// How far off the end is after all, for the tests.
    #[cfg(test)]
    pub(super) fn miss(&self, body: &Body, transforms: &Transforms, off: Vec3) -> f32 {
        body.pivot(self.end, &body.world(transforms))
            .distance(self.foot + off)
    }
}
