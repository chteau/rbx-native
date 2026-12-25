//! Bones that drag behind: a spring between where a bone's end should be
//! and where it is.

use glam::{Quat, Vec3};

use super::body::{Body, Transforms};

/// The furthest one lags, in radians.
const MOST: f32 = 1.0;
/// Times round a loop until its end meets its beginning.
const ROUNDS: usize = 4;

/// Lets bone `joint` lag by `amount` in `frames`, `step` seconds apart.
pub(super) fn drag(
    body: &Body,
    frames: &mut [Transforms],
    joint: usize,
    amount: f32,
    step: f32,
    looped: bool,
) {
    let rig = body.rig;
    let own = &rig.joints[joint];
    let name = rig.part_name(own.part1).to_owned();
    let (Some(rest), pivot) = (body.rest.get(&own.part1), body.pivot(joint, &body.rest)) else {
        return;
    };
    let end = rest.position * 2.0 - pivot;
    let end = rest.inverse().transform_point(end);
    let still: Vec<(Vec3, Vec3)> = frames
        .iter()
        .map(|frame| {
            let world = body.world(frame);
            let part = world.get(&own.part1).copied().unwrap_or_default();
            (body.pivot(joint, &world), part.transform_point(end))
        })
        .collect();
    // From a stiff ear to a heavy tail.
    let quick = 26.0 - 19.0 * amount.clamp(0.0, 1.0);
    let damp = 2.0 * 0.45 * quick;
    let (mut at, mut speed) = (still[0].1, Vec3::ZERO);
    let rounds = if looped { ROUNDS } else { 1 };
    let mut lag = vec![at; frames.len()];
    for round in 0..rounds {
        // The last frame of a loop is its first again.
        let from = usize::from(round > 0);
        for (i, (_, goal)) in still.iter().enumerate().skip(from) {
            for _ in 0..4 {
                let dt = step / 4.0;
                speed += ((*goal - at) * quick * quick - speed * damp) * dt;
                at += speed * dt;
            }
            lag[i] = at;
        }
        lag[0] = if looped { at } else { lag[0] };
    }
    for ((frame, (pivot, goal)), lag) in frames.iter_mut().zip(still).zip(lag) {
        let (Some(to), Some(from)) = (
            (lag - pivot).try_normalize(),
            (goal - pivot).try_normalize(),
        ) else {
            continue;
        };
        let (axis, angle) = Quat::from_rotation_arc(from, to).to_axis_angle();
        let turn = Quat::from_axis_angle(axis, angle.min(MOST));
        let world = body.world(frame);
        let above = body.turned(own.part0, &world);
        let held = frame.get(&name).copied().unwrap_or_default();
        let (held, shift) = body.read(joint, &held);
        let turn = above.conjugate() * turn * above * held;
        frame.insert(name.clone(), body.transform(joint, turn, shift));
    }
}
