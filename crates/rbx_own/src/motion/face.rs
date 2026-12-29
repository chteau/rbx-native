//! What the face does: the mood that never stops, and a smile for the
//! gestures. Controls are named as `FaceControls` has them.

use glam::Vec3;

use super::curve::during;
use super::pose::Pose;

pub const MOOD: f32 = 9.;

/// Blinks at uneven times and a glance now and then. It leaves the mouth
/// and brows to whatever gesture plays with it.
pub fn mood(t: f32) -> Pose {
    let blinks = [1.1, 3.35, 3.62, 6.2, 8.15];
    let shut = blinks.map(|at| during(at - 0.07, at + 0.11, 0.07, t));
    let shut = shut.into_iter().fold(0., f32::max);
    let left = during(3.4, 4.7, 0.08, t) * 0.55;
    let right = during(6.22, 7.3, 0.08, t) * 0.5;
    Pose {
        hips: Vec3::ZERO,
        face: vec![
            ("LeftEyeClosed", shut),
            ("RightEyeClosed", shut),
            ("EyesLookLeft", left),
            ("EyesLookRight", right),
            ("EyesLookUp", 0.3 * left),
        ],
        ..Pose::default()
    }
}

/// A smile, and eyes that smile along.
pub fn smile(pose: &mut Pose, mouth: f32, eyes: f32) {
    pose.face.extend([
        ("LeftLipCornerPuller", mouth),
        ("RightLipCornerPuller", mouth),
        ("LeftCheekRaiser", eyes),
        ("RightCheekRaiser", eyes),
        ("LeftOuterBrowRaiser", 0.6 * mouth),
        ("RightOuterBrowRaiser", 0.6 * mouth),
    ]);
}
