//! The poses played through once, frame by frame.

use std::collections::BTreeMap;

use glam::{EulerRot, Quat, Vec3};

use super::body::{Body, Transforms};
use super::curve::Curve;
use super::limb::Limb;
use super::{keys, loose, report, Ease, Motion, Pose};
use crate::clip::{Clip, Marker, Priority};
use crate::frame::Frame;

/// Frames worked out for each second.
const RATE: f32 = 60.0;

pub struct Made {
    pub clip: Clip,
    /// What went another way than asked, and what a picture doesn't show.
    pub notes: Vec<String>,
}

fn quat(degrees: Vec3) -> Quat {
    let r = degrees * std::f32::consts::PI / 180.0;
    Frame::angles(r.x, r.y, r.z).rotation
}

fn priority(name: &str) -> Result<Priority, String> {
    use Priority as P;
    let all = [
        P::Idle,
        P::Movement,
        P::Action,
        P::Action2,
        P::Action3,
        P::Action4,
        P::Core,
    ];
    let found = all.into_iter().find(|p| p.label() == name);
    found.ok_or_else(|| {
        let known: Vec<_> = all.iter().map(|p| p.label()).collect();
        format!(
            "no priority is called \"{name}\", only {}",
            known.join(", ")
        )
    })
}

impl Motion {
    /// The animation, for `body`.
    pub fn make(&self, name: &str, body: &Body) -> Result<Made, String> {
        let (poses, length) = self.played()?;
        let joint = |bone: &str| {
            body.joint(bone).ok_or_else(|| {
                format!(
                    "the rig has no bone \"{bone}\", only {}",
                    body.bones().join(", ")
                )
            })
        };
        let around = self.looped.then_some(length);
        let curve = |foot: bool, of: &dyn Fn(&Pose) -> Option<Vec3>| {
            let keys: Vec<(f32, Vec3, Ease)> = poses
                .iter()
                .filter_map(|p| Some((p.at, of(p)?, p.ease)))
                .collect();
            (!keys.is_empty()).then(|| Curve::new(&keys, around, foot))
        };
        let mut notes = Vec::new();
        let mut turns: BTreeMap<usize, (Option<Curve>, Option<Curve>)> = BTreeMap::new();
        let mut limbs: BTreeMap<usize, (Limb, Curve)> = BTreeMap::new();
        for pose in &poses {
            for bone in pose.bones.keys() {
                turns.entry(joint(bone)?).or_insert_with(|| {
                    let set = |p: &Pose| p.bones.get(bone).copied();
                    let turn = curve(false, &|p| set(p)?.turn());
                    let shift = curve(false, &|p| set(p)?.shift());
                    (turn, shift)
                });
            }
            for bone in pose.reach.keys() {
                let end = joint(bone)?;
                if limbs.contains_key(&end) {
                    continue;
                }
                let limb = Limb::new(body, end)?;
                let to = curve(true, &|p| p.reach.get(bone).copied().map(Vec3::from));
                limbs.insert(end, (limb, to.ok_or("a reach needs a place")?));
            }
        }
        for (limb, _) in limbs.values() {
            for (&own, _) in turns.iter().filter(|(own, _)| limb.owns(**own)) {
                let name = |j: usize| body.rig.part_name(body.rig.joints[j].part1);
                notes.push(format!(
                    "{} follows where {} reaches, so its own turn is passed over",
                    name(own),
                    name(limb.end)
                ));
            }
        }
        let count = ((length * RATE).round() as usize).max(1);
        let step = length / count as f32;
        let mut short: BTreeMap<usize, (f32, f32)> = BTreeMap::new();
        let mut frames: Vec<Transforms> = Vec::with_capacity(count + 1);
        for i in 0..=count {
            let time = length * i as f32 / count as f32;
            let at = |curve: &Option<Curve>| curve.as_ref().map_or(Vec3::ZERO, |c| c.at(time));
            let mut frame = Transforms::new();
            for (&joint, (turn, shift)) in &turns {
                let name = body.rig.part_name(body.rig.joints[joint].part1);
                let transform = body.transform(joint, quat(at(turn)), at(shift));
                frame.insert(name.to_owned(), transform);
            }
            for (&end, (limb, to)) in &limbs {
                let turn = turns.get(&end).map_or(Vec3::ZERO, |(turn, _)| at(turn));
                let off = limb.solve(body, &mut frame, to.at(time), quat(turn));
                let worst = short.entry(end).or_default();
                if off > worst.0 {
                    *worst = (off, time);
                }
            }
            frames.push(frame);
        }
        for (end, (off, time)) in short {
            if off > body.tall * 0.01 {
                notes.push(format!(
                    "{} can't get as far as asked: {off:.2} studs short at {time:.2} s. Move the \
                     body closer or ask for less",
                    body.rig.part_name(body.rig.joints[end].part1)
                ));
            }
        }
        let mut hanging = Vec::new();
        for (bone, &amount) in &self.loose {
            if !(0.0..=1.0).contains(&amount) {
                return Err(format!("`loose` goes from 0 to 1, not {amount} for {bone}"));
            }
            hanging.push((joint(bone)?, amount));
        }
        // Joints come parents first: a tail's end drags behind its middle.
        hanging.sort_by_key(|(joint, _)| *joint);
        for (joint, amount) in hanging.into_iter().filter(|(_, a)| *a > 0.0) {
            loose::drag(body, &mut frames, joint, amount, step, self.looped);
        }
        notes.extend(report::seen(body, &frames, step, self.looped));
        let mut clip = Clip {
            name: name.to_owned(),
            looped: self.looped,
            priority: priority(&self.priority)?,
            keyframes: Vec::new(),
        };
        let bones: Vec<String> = frames[0].keys().cloned().collect();
        for bone in bones {
            let track: Vec<Frame> = frames.iter().map(|frame| frame[&bone]).collect();
            for i in keys::needed(&track) {
                clip.set_pose(
                    length * i as f32 / count as f32,
                    &bone,
                    keys::key(&track[i]),
                );
            }
        }
        // A key at the very end, or a pose held there would be cut off.
        clip.keyframe_mut(length);
        for pose in &poses {
            if let Some(marker) = &pose.marker {
                clip.keyframe_mut(pose.at).markers.push(Marker {
                    name: marker.clone(),
                    value: String::new(),
                });
            }
        }
        Ok(Made { clip, notes })
    }

    /// A clip somebody made by hand, as poses that can be changed: one for
    /// each keyframe.
    pub fn of(clip: &Clip, body: &Body) -> Motion {
        let round = |v: f32| (v * 1000.0).round() / 1000.0 + 0.0;
        let pose = |keyframe: &crate::Keyframe| {
            let set = |(bone, key): (&String, &crate::PoseKey)| {
                let (turn, shift) = body.read(body.joint(bone)?, &key.cframe);
                let (x, y, z) = turn.to_euler(EulerRot::XYZ);
                let turn = [x, y, z].map(|v| round(v.to_degrees()));
                let shift = shift.to_array().map(round);
                let both = super::Both {
                    turn: Some(turn),
                    shift: Some(shift),
                };
                let set = match shift == [0.0; 3] {
                    true => super::Set::Turn(turn),
                    false => super::Set::Both(both),
                };
                Some((bone.clone(), set))
            };
            Pose {
                at: keyframe.time,
                ease: eased(keyframe),
                bones: keyframe.poses.iter().filter_map(set).collect(),
                reach: BTreeMap::new(),
                marker: keyframe.markers.first().map(|m| m.name.clone()),
            }
        };
        Motion {
            length: Some(clip.length()),
            looped: clip.looped,
            priority: clip.priority.label().to_owned(),
            mirror_half: false,
            loose: BTreeMap::new(),
            poses: clip.keyframes.iter().map(pose).collect(),
        }
    }
}

fn eased(keyframe: &crate::Keyframe) -> Ease {
    use crate::{Direction as D, Style as S};
    let Some(key) = keyframe.poses.values().next() else {
        return Ease::Linear;
    };
    match (key.style, key.direction) {
        (S::Constant, _) => Ease::Hold,
        (S::Bounce, _) => Ease::Bounce,
        (S::Elastic, _) => Ease::Elastic,
        // The old cubic plays with its direction the other way round.
        (S::CubicV2, D::In) | (S::Cubic, D::Out) => Ease::In,
        (S::CubicV2, D::Out) | (S::Cubic, D::In) => Ease::Out,
        (S::CubicV2 | S::Cubic, D::InOut) => Ease::InOut,
        (S::Linear, _) => Ease::Linear,
    }
}
