//! Evaluates a [`Clip`] at a time: each joint's `Transform`, interpolated
//! between the two keyframes around that time that pose it.
//!
//! A keyframe that does not pose a joint is invisible to that joint. Its
//! motion runs from its previous pose to its next one, with the easing of the
//! earlier pose, which is the one that `Pose.EasingStyle` documents as
//! governing the way to the next keyframe. Before a joint's first key it
//! holds that key, and after its last key it holds that one too.

use std::collections::BTreeMap;

use crate::clip::{Clip, PoseKey};
use crate::easing::ease;
use crate::facs::FaceKey;
use crate::frame::Frame;

/// One joint's sampled pose: the `Transform` and how much of it applies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sampled {
    pub transform: Frame,
    pub weight: f32,
}

/// Where `time` lands inside a clip that may loop. A looped clip wraps;
/// anything else clamps to its ends.
pub fn wrap(clip: &Clip, time: f32) -> f32 {
    let length = clip.length();
    if length <= 0. {
        return 0.;
    }
    if clip.looped {
        time.rem_euclid(length)
    } else {
        time.clamp(0., length)
    }
}

fn between(from: (f32, &PoseKey), to: (f32, &PoseKey), time: f32) -> Sampled {
    let span = to.0 - from.0;
    let t = if span > 0. {
        (time - from.0) / span
    } else {
        1.
    };
    let alpha = ease(from.1.style, from.1.direction, t);
    Sampled {
        transform: from.1.cframe.lerp(&to.1.cframe, alpha),
        weight: from.1.weight + (to.1.weight - from.1.weight) * alpha.clamp(0., 1.),
    }
}

/// One joint at `time` (already wrapped), or `None` when the clip never
/// poses it.
pub fn sample_joint(clip: &Clip, joint: &str, time: f32) -> Option<Sampled> {
    sample_track(clip.track(joint), time)
}

/// One joint's `keys` (in time order) at `time`, as [`sample_joint`] samples
/// it, skipping straight to the keys around `time`.
pub fn sample_keys(keys: &[(f32, PoseKey)], time: f32) -> Option<Sampled> {
    let after = keys.partition_point(|(t, _)| *t <= time);
    let from = &keys[after.saturating_sub(1)..];
    sample_track(from.iter().map(|(t, key)| (*t, key)), time)
}

fn sample_track<'a>(keys: impl Iterator<Item = (f32, &'a PoseKey)>, time: f32) -> Option<Sampled> {
    let mut previous: Option<(f32, &PoseKey)> = None;
    for (t, key) in keys {
        if t > time {
            return Some(match previous {
                Some(from) => between(from, (t, key), time),
                None => Sampled {
                    transform: key.cframe,
                    weight: key.weight,
                },
            });
        }
        previous = Some((t, key));
    }
    previous.map(|(_, key)| Sampled {
        transform: key.cframe,
        weight: key.weight,
    })
}

/// One face channel's value at `time` (already wrapped), clamped to 0..1,
/// with the same per-channel interpolation and easing as a joint.
pub fn sample_face(clip: &Clip, channel: &str, time: f32) -> Option<f32> {
    face_at(clip.face_track(channel), time)
}

/// One face channel's `keys` (in time order) at `time`, as [`sample_face`]
/// samples it, skipping straight to the keys around `time`.
pub fn sample_face_keys(keys: &[(f32, FaceKey)], time: f32) -> Option<f32> {
    let after = keys.partition_point(|(t, _)| *t <= time);
    face_at(
        keys[after.saturating_sub(1)..].iter().map(|(t, k)| (*t, k)),
        time,
    )
}

fn face_at<'a>(keys: impl Iterator<Item = (f32, &'a FaceKey)>, time: f32) -> Option<f32> {
    let mut previous: Option<(f32, &FaceKey)> = None;
    for (t, key) in keys {
        if t > time {
            let value = match previous {
                Some((t0, from)) => {
                    let span = t - t0;
                    let alpha = ease(
                        from.style,
                        from.direction,
                        if span > 0. { (time - t0) / span } else { 1. },
                    );
                    from.value + (key.value - from.value) * alpha
                }
                None => key.value,
            };
            return Some(value.clamp(0., 1.));
        }
        previous = Some((t, key));
    }
    previous.map(|(_, k)| k.value.clamp(0., 1.))
}

/// Every face channel the clip keys, at `time` (wrapped or clamped here).
pub fn sample_faces(clip: &Clip, time: f32) -> BTreeMap<String, f32> {
    let time = wrap(clip, time);
    clip.face_channels()
        .into_iter()
        .filter_map(|c| sample_face(clip, &c, time).map(|v| (c, v)))
        .collect()
}

/// Every joint the clip poses, at `time` (wrapped or clamped here).
pub fn sample(clip: &Clip, time: f32) -> BTreeMap<String, Sampled> {
    let time = wrap(clip, time);
    clip.joints()
        .into_iter()
        .filter_map(|joint| sample_joint(clip, &joint, time).map(|s| (joint, s)))
        .collect()
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;
    use crate::easing::{Direction, Style};

    fn at(x: f32) -> PoseKey {
        PoseKey::new(Frame::at(Vec3::new(x, 0., 0.)))
    }

    fn x(s: Option<Sampled>) -> f32 {
        s.unwrap().transform.position.x
    }

    #[test]
    fn interpolates_and_holds_the_ends() {
        let mut clip = Clip::default();
        clip.set_pose(1., "Head", at(0.));
        clip.set_pose(3., "Head", at(10.));
        assert_eq!(x(sample_joint(&clip, "Head", 0.)), 0.);
        assert!((x(sample_joint(&clip, "Head", 2.)) - 5.).abs() < 1e-5);
        assert_eq!(x(sample_joint(&clip, "Head", 4.)), 10.);
        assert!(sample_joint(&clip, "Torso", 1.).is_none());
    }

    #[test]
    fn keyframes_without_the_joint_are_skipped() {
        let mut clip = Clip::default();
        clip.set_pose(0., "Head", at(0.));
        clip.set_pose(1., "Torso", at(99.));
        clip.set_pose(2., "Head", at(4.));
        assert!((x(sample_joint(&clip, "Head", 1.)) - 2.).abs() < 1e-5);
    }

    #[test]
    fn one_joints_keys_sample_like_the_whole_clip() {
        let mut clip = Clip::default();
        clip.set_pose(0.5, "Head", at(2.));
        clip.set_pose(1., "Torso", at(99.));
        clip.set_pose(2., "Head", at(6.));
        clip.set_pose(3., "Head", at(-1.));
        let keys: Vec<(f32, PoseKey)> = clip.track("Head").map(|(t, k)| (t, *k)).collect();
        for time in [0., 0.5, 0.75, 1., 2., 2.5, 3., 9.] {
            assert_eq!(
                sample_keys(&keys, time),
                sample_joint(&clip, "Head", time),
                "at {time}"
            );
        }
        assert!(sample_keys(&[], 1.).is_none());
    }

    #[test]
    fn the_earlier_pose_easing_governs_the_segment() {
        let mut clip = Clip::default();
        let mut first = at(0.);
        first.style = Style::CubicV2;
        first.direction = Direction::In;
        clip.set_pose(0., "Head", first);
        clip.set_pose(1., "Head", at(8.));
        assert!((x(sample_joint(&clip, "Head", 0.5)) - 1.).abs() < 1e-5);

        let mut hold = at(0.);
        hold.style = Style::Constant;
        hold.direction = Direction::Out;
        clip.set_pose(0., "Head", hold);
        assert_eq!(x(sample_joint(&clip, "Head", 0.9)), 0.);
    }

    #[test]
    fn looped_clips_wrap_and_others_clamp() {
        let mut clip = Clip::default();
        clip.set_pose(0., "Head", at(0.));
        clip.set_pose(2., "Head", at(2.));
        assert_eq!(wrap(&clip, 3.), 2.);
        clip.looped = true;
        assert!((wrap(&clip, 3.) - 1.).abs() < 1e-6);
        assert!((wrap(&clip, -0.5) - 1.5).abs() < 1e-6);
        let all = sample(&clip, 3.);
        assert!((all["Head"].transform.position.x - 1.).abs() < 1e-5);
    }

    #[test]
    fn weight_interpolates_with_the_pose() {
        let mut clip = Clip::default();
        let mut light = at(0.);
        light.weight = 0.;
        clip.set_pose(0., "Head", light);
        clip.set_pose(1., "Head", at(0.));
        assert!((sample_joint(&clip, "Head", 0.25).unwrap().weight - 0.25).abs() < 1e-5);
    }
}
