//! The `ParticleEmitter` properties most emitters leave alone, and which
//! `Fire`, `Smoke` and `Sparkles` don't have: how particles are shaped,
//! turned, lit and tied to their parent.

use glam::Vec3;
use rbx_dom::{NumberSequence, NumberSequenceKeypoint, Ref, Variant, WeakDom};

use super::flipbook::Flipbook;
use super::shape::Shape;
use crate::scene::props::{bool_or, float_or, number_sequence_or, vector3_or, Properties};

/// `Orientation`: which way a particle's quad faces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Facing {
    Camera = 0,
    /// The camera, but standing upright in the world.
    CameraWorldUp = 1,
    /// Lying along the way it moves, its other side to the camera.
    VelocityParallel = 2,
    /// Square to the way it moves, whatever the camera does.
    VelocityPerpendicular = 3,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Manner {
    pub(crate) shape: Shape,
    pub(crate) facing: Facing,
    /// `s` draws a particle `2^-s` as wide and `2^s` as tall.
    pub(crate) squash: NumberSequence,
    pub(crate) flipbook: Flipbook,
    /// 0 glows at the emitter's own brightness, 1 is lit by the place.
    pub(crate) light_influence: f32,
    /// Particles in the air follow the parent.
    pub(crate) locked: bool,
    /// How much of the parent's velocity a particle leaves with.
    pub(crate) inheritance: f32,
    /// The air a particle's `Drag` slows it towards: `Workspace.GlobalWind`
    /// with `WindAffectsDrag`, else still.
    pub(crate) wind: Vec3,
}

impl Manner {
    /// An emitter that only names the way it emits, in its parent's axes.
    pub(crate) fn plain(axis: Vec3) -> Self {
        Manner {
            shape: Shape::filled(axis),
            facing: Facing::Camera,
            squash: NumberSequence {
                keypoints: vec![NumberSequenceKeypoint {
                    time: 0.0,
                    value: 0.0,
                    envelope: 0.0,
                }],
            },
            flipbook: Flipbook::STILL,
            light_influence: 0.0,
            locked: false,
            inheritance: 0.0,
            wind: Vec3::ZERO,
        }
    }

    pub(super) fn read(properties: &Properties, axis: Vec3, wind: Vec3) -> Self {
        Manner {
            shape: Shape::read(properties, axis),
            facing: match properties.get("Orientation") {
                Some(Variant::Enum(1)) => Facing::CameraWorldUp,
                Some(Variant::Enum(2)) => Facing::VelocityParallel,
                Some(Variant::Enum(3)) => Facing::VelocityPerpendicular,
                _ => Facing::Camera,
            },
            squash: number_sequence_or(properties, "Squash", &[(0.0, 0.0), (1.0, 0.0)]),
            flipbook: Flipbook::read(properties),
            light_influence: float_or(properties, "LightInfluence", 0.0).clamp(0.0, 1.0),
            locked: bool_or(properties, "LockedToPart", false),
            inheritance: float_or(properties, "VelocityInheritance", 0.0),
            wind: match bool_or(properties, "WindAffectsDrag", false) {
                true => wind,
                false => Vec3::ZERO,
            },
        }
    }
}

/// `Workspace.GlobalWind`, studs per second.
pub(super) fn global_wind(dom: &WeakDom) -> Vec3 {
    let mut look: Vec<Ref> = dom.root_refs().to_vec();
    // The services sit at the top, or one down under a `DataModel`.
    look.extend(
        dom.root_refs()
            .iter()
            .filter_map(|&root| dom.get(root))
            .filter(|root| root.class() == "DataModel")
            .flat_map(|root| root.children().iter().copied()),
    );
    look.into_iter()
        .filter_map(|at| dom.get(at))
        .find(|instance| instance.class() == "Workspace")
        .map_or(Vec3::ZERO, |workspace| {
            vector3_or(workspace.properties(), "GlobalWind", Vec3::ZERO)
        })
}
