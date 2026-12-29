//! The moves a character can't do without (standing, walking, jumping,
//! falling, climbing, sitting, holding a tool), worked out as limbs that
//! swing back and forth. Emotes and moods have none.

use std::f32::consts::TAU;

use rbx_animation::{Clip, Frame, Keyframe, PoseKey, Priority};
use rbx_dom::WeakDom;

#[derive(Clone, Copy)]
enum Limb {
    RightArm,
    LeftArm,
    RightLeg,
    LeftLeg,
}

/// A limb and how far forward it swings, in radians.
type Swing = (Limb, f32);

/// Keys a loop is cut into; the joints ease between them.
const KEYS: usize = 8;

/// The motion for `state` (`walk`, `idle`, ...) on an R15 or an R6 rig.
pub(super) fn clip(state: &str, r15: bool) -> Option<Clip> {
    use Limb::*;
    let (seconds, pose): (f32, fn(f32) -> [Swing; 4]) = match state {
        "idle" | "swimidle" => (3., |t| {
            let s = 0.04 * t.sin();
            [(RightArm, s), (LeftArm, s), (RightLeg, 0.), (LeftLeg, 0.)]
        }),
        "walk" => (0.9, |t| stride(0.55, t)),
        "run" => (0.7, |t| stride(0.85, t)),
        "climb" | "swim" => (0.8, |t| {
            let s = t.sin();
            [
                (RightArm, 2.3 + 0.5 * s),
                (LeftArm, 2.3 - 0.5 * s),
                (RightLeg, 0.3 - 0.4 * s),
                (LeftLeg, 0.3 + 0.4 * s),
            ]
        }),
        "jump" => (0., |_| {
            [
                (RightArm, 2.8),
                (LeftArm, 2.8),
                (RightLeg, 0.),
                (LeftLeg, 0.),
            ]
        }),
        "fall" => (0., |_| {
            [
                (RightArm, 2.5),
                (LeftArm, 2.5),
                (RightLeg, 0.25),
                (LeftLeg, -0.25),
            ]
        }),
        "sit" => (0., |_| {
            [
                (RightArm, 0.35),
                (LeftArm, 0.35),
                (RightLeg, 1.5),
                (LeftLeg, 1.5),
            ]
        }),
        "toolnone" => return Some(still(state, &[(RightArm, 1.5)], r15)),
        _ => return None,
    };
    if seconds == 0. {
        return Some(still(state, &pose(0.), r15));
    }
    let keyframes = (0..=KEYS)
        .map(|i| {
            let part = i as f32 / KEYS as f32;
            keyframe(part * seconds, &pose(part * TAU), r15)
        })
        .collect();
    Some(Clip {
        name: state.to_owned(),
        looped: true,
        priority: Priority::Core,
        keyframes,
    })
}

/// Arms against legs, `reach` radians each way.
fn stride(reach: f32, t: f32) -> [Swing; 4] {
    let s = reach * t.sin();
    [
        (Limb::RightArm, s),
        (Limb::LeftArm, -s),
        (Limb::RightLeg, -s),
        (Limb::LeftLeg, s),
    ]
}

/// One pose held for as long as the state lasts.
fn still(name: &str, pose: &[Swing], r15: bool) -> Clip {
    Clip {
        name: name.to_owned(),
        looped: true,
        priority: Priority::Core,
        keyframes: [0., 0.5].map(|time| keyframe(time, pose, r15)).to_vec(),
    }
}

fn keyframe(time: f32, pose: &[Swing], r15: bool) -> Keyframe {
    let mut keyframe = Keyframe::at(time);
    for &(limb, forward) in pose {
        let (part, frame) = joint(limb, forward, r15);
        keyframe.poses.insert(part.to_owned(), PoseKey::new(frame));
    }
    keyframe
}

/// The part a limb hangs by and its joint's turn. An R15 joint's own X axis
/// points right, like the body's. An R6 one is turned a quarter around: its
/// Z axis points right on the right side and left on the left one.
fn joint(limb: Limb, forward: f32, r15: bool) -> (&'static str, Frame) {
    let (new, old, side) = match limb {
        Limb::RightArm => ("RightUpperArm", "Right Arm", 1.),
        Limb::LeftArm => ("LeftUpperArm", "Left Arm", -1.),
        Limb::RightLeg => ("RightUpperLeg", "Right Leg", 1.),
        Limb::LeftLeg => ("LeftUpperLeg", "Left Leg", -1.),
    };
    match r15 {
        true => (new, Frame::angles(forward, 0., 0.)),
        false => (old, Frame::angles(0., 0., forward * side)),
    }
}

/// [`clip`] as the model file an animation asset is.
pub(super) fn model(state: &str, r15: bool) -> Option<Vec<u8>> {
    let clip = clip(state, r15)?;
    let mut dom = WeakDom::new();
    rbx_animation::sequence::write(&mut dom, None, &clip, None);
    rbx_binary::serialize(&dom).ok()
}

#[cfg(test)]
mod tests {
    use rbx_animation::import::asset::clip_from_model;

    use super::*;

    #[test]
    fn a_motion_reads_back_as_an_animation_asset() {
        for r15 in [true, false] {
            let bytes = model("walk", r15).unwrap();
            let read = clip_from_model(&bytes, "walk").unwrap();
            assert!(read.looped);
            assert_eq!(read.keyframes.len(), KEYS + 1);
            assert_eq!(read.keyframes[0].poses.len(), 4);
        }
    }

    #[test]
    fn loops_end_where_they_start() {
        for state in ["idle", "walk", "run", "climb"] {
            let clip = clip(state, false).unwrap();
            let (first, last) = (&clip.keyframes[0], &clip.keyframes[KEYS]);
            for (part, key) in &first.poses {
                assert!(key.cframe.approx_eq(&last.poses[part].cframe, 1e-3));
            }
        }
    }

    #[test]
    fn a_leg_lifted_to_sit_points_forward_on_both_rigs() {
        // The joint's axes in the body's, as the default R6 character has
        // its right hip.
        let quarter = Frame::angles(0., std::f32::consts::FRAC_PI_2, 0.);
        let (_, r15) = joint(Limb::RightLeg, 1.5, true);
        let (_, r6) = joint(Limb::RightLeg, 1.5, false);
        let r6 = quarter.mul(&r6).mul(&quarter.inverse());
        assert!(r15.approx_eq(&r6, 1e-3));
    }
}
