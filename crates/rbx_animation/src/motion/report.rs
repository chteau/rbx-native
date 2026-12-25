//! What is wrong with a motion that a few still pictures don't show: feet
//! through the ground, feet that slide, a loop that jumps.

use glam::Vec3;

use super::body::{Body, Transforms};

/// Of its height: what counts as on the ground, and as through it.
const ON: f32 = 0.01;
const THROUGH: f32 = 0.025;

pub(super) fn seen(body: &Body, frames: &[Transforms], step: f32, looped: bool) -> Vec<String> {
    let rig = body.rig;
    let mut notes = Vec::new();
    let worlds: Vec<_> = frames.iter().map(|frame| body.world(frame)).collect();
    let low = |i: usize, part| {
        let corners = body.corners(part, &worlds[i]);
        corners.iter().map(|p| p.y).fold(f32::MAX, f32::min) - body.ground
    };
    let mut speeds: Vec<Vec3> = Vec::new();
    for (j, joint) in rig.joints.iter().enumerate() {
        let name = rig.part_name(joint.part1);
        let depth = (0..frames.len()).map(|i| (low(i, joint.part1), i));
        let deepest = depth.min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((under, i)) = deepest.filter(|(low, _)| *low < -body.tall * THROUGH) {
            notes.push(format!(
                "{name} goes {:.2} studs into the ground at {:.2} s",
                -under,
                i as f32 * step
            ));
        }
        if !body.stands(joint.part1) {
            continue;
        }
        for i in 1..frames.len() {
            let on = |i| low(i, joint.part1) < body.tall * ON;
            if on(i - 1) && on(i) {
                // By its joint: a foot rolling over its toes isn't sliding.
                let at = |i: usize| body.pivot(j, &worlds[i]);
                speeds.push((at(i) - at(i - 1)) / step);
            }
        }
    }
    if let Some(note) = looped.then(|| walked(&speeds)).flatten() {
        notes.push(note);
    }
    if looped {
        let (first, last) = (&frames[0], &frames[frames.len() - 1]);
        let jump = first.iter().filter_map(|(bone, a)| {
            let turn = a.rotation.angle_between(last.get(bone)?.rotation);
            Some((turn.to_degrees(), bone))
        });
        let worst = jump.max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((turn, bone)) = worst.filter(|(turn, _)| *turn > 3.0) {
            notes.push(format!(
                "the loop jumps: {bone} ends {turn:.0} degrees from where it starts. Leave the \
                 last pose out and it runs back to the first by itself"
            ));
        }
    }
    notes
}

/// The speed a walk is made for, from its feet on the ground. The middle
/// one of them all: a foot brushes the ground as it lifts and lands.
fn walked(speeds: &[Vec3]) -> Option<String> {
    let middle = |of: &dyn Fn(&Vec3) -> f32| {
        let mut all: Vec<f32> = speeds.iter().map(of).collect();
        all.sort_by(f32::total_cmp);
        all.get(all.len() / 2).copied().unwrap_or(0.0)
    };
    let flat = Vec3::new(middle(&|v| v.x), 0.0, middle(&|v| v.z));
    let speed = flat.length();
    if speed < 0.3 {
        return None;
    }
    let off = |v: &&Vec3| Vec3::new(v.x, 0.0, v.z).distance(flat) > 0.15 * speed;
    let sliding = speeds.iter().filter(off).count() as f32 / speeds.len() as f32;
    Some(match sliding < 0.3 {
        true => format!(
            "its feet stay planted when it travels at {speed:.1} studs/s: set WalkSpeed to that, \
             or play it at WalkSpeed / {speed:.1}"
        ),
        false => format!(
            "feet on the ground slide: they go by at {speed:.1} studs/s, but not evenly. Give \
             them height 0 at both ends of a step with `reach`, and the same step for every foot"
        ),
    })
}
