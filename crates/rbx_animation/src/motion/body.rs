//! The rig a motion is made for, measured at rest in its own axes.

use std::collections::{BTreeMap, HashMap};

use glam::{Quat, Vec3};
use rbx_dom::Ref;

use crate::frame::Frame;
use crate::rig::Rig;

pub struct Body<'a> {
    pub rig: &'a Rig,
    /// The size of each part's box.
    pub sizes: HashMap<Ref, Vec3>,
    pub(super) rest: HashMap<Ref, Frame>,
    /// How each joint's own axes stand in the model's.
    axes: Vec<Quat>,
    /// The height of its lowest point: the ground it stands on.
    pub ground: f32,
    pub(super) tall: f32,
}

pub(super) type Transforms = BTreeMap<String, Frame>;

impl<'a> Body<'a> {
    pub fn new(rig: &'a Rig, sizes: HashMap<Ref, Vec3>) -> Body<'a> {
        let rest = rig.layout(Frame::IDENTITY, &|_| None);
        let joints = rig.joints.iter();
        let axes = joints.map(|j| {
            rest.get(&j.part0)
                .map_or(Quat::IDENTITY, |p| j.pivot(p).rotation)
        });
        let mut body = Body {
            axes: axes.collect(),
            rig,
            sizes,
            rest,
            ground: 0.0,
            tall: 1.0,
        };
        let ends = |at: &dyn Fn(f32, f32) -> f32, start| {
            let corners = body
                .rig
                .joints
                .iter()
                .flat_map(|j| body.corners(j.part1, &body.rest));
            corners.map(|p| p.y).fold(start, at)
        };
        let (low, high) = (ends(&f32::min, f32::MAX), ends(&f32::max, f32::MIN));
        if low <= high {
            body.ground = low;
            body.tall = (high - low).max(0.1);
        }
        body
    }

    pub(super) fn joint(&self, bone: &str) -> Option<usize> {
        let named = |j: &crate::Joint| self.rig.part_name(j.part1) == bone;
        self.rig.joints.iter().position(named)
    }

    pub(super) fn bones(&self) -> Vec<&str> {
        let joints = self.rig.joints.iter();
        joints.map(|j| self.rig.part_name(j.part1)).collect()
    }

    /// The `Transform` of a turn and a move in the model's axes.
    pub(super) fn transform(&self, joint: usize, turn: Quat, shift: Vec3) -> Frame {
        let back = self.axes[joint].conjugate();
        Frame::new(back * shift, (back * turn * self.axes[joint]).normalize())
    }

    /// [`Body::transform`] backwards.
    pub(super) fn read(&self, joint: usize, of: &Frame) -> (Quat, Vec3) {
        let axes = self.axes[joint];
        let turn = axes * of.rotation * axes.conjugate();
        (turn.normalize(), axes * of.position)
    }

    pub(super) fn world(&self, transforms: &Transforms) -> HashMap<Ref, Frame> {
        let of = |name: &str| transforms.get(name).copied();
        self.rig.layout(Frame::IDENTITY, &of)
    }

    /// Where the joint is that `joint` turns about.
    pub(super) fn pivot(&self, joint: usize, world: &HashMap<Ref, Frame>) -> Vec3 {
        let joint = &self.rig.joints[joint];
        world
            .get(&joint.part0)
            .map_or(Vec3::ZERO, |p| joint.pivot(p).position)
    }

    /// How a part is turned from how it stands at rest.
    pub(super) fn turned(&self, part: Ref, world: &HashMap<Ref, Frame>) -> Quat {
        match (world.get(&part), self.rest.get(&part)) {
            (Some(now), Some(rest)) => (now.rotation * rest.rotation.conjugate()).normalize(),
            _ => Quat::IDENTITY,
        }
    }

    pub(super) fn corners(&self, part: Ref, world: &HashMap<Ref, Frame>) -> Vec<Vec3> {
        let (Some(at), Some(size)) = (world.get(&part), self.sizes.get(&part)) else {
            return Vec::new();
        };
        let corner = |i: u32| {
            let side = |bit: u32| if i >> bit & 1 == 1 { 0.5 } else { -0.5 };
            at.transform_point(*size * Vec3::new(side(0), side(1), side(2)))
        };
        (0..8).map(corner).collect()
    }

    /// Whether a part is on the ground at rest with nothing hanging off it.
    pub(super) fn stands(&self, part: Ref) -> bool {
        let corners = self.corners(part, &self.rest);
        let low = corners.iter().map(|p| p.y).reduce(f32::min);
        self.below(part) == 0 && low.is_some_and(|y| y - self.ground < self.tall * 0.02)
    }

    pub(super) fn below(&self, part: Ref) -> usize {
        self.rig.joints.iter().filter(|j| j.part0 == part).count()
    }
}
