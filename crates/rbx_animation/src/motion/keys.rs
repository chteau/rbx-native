//! From a pose on every frame to as few keys as look the same.

use crate::clip::PoseKey;
use crate::frame::Frame;

/// What nobody sees: a turn in radians, and a move as a share of a stud.
const TURN: f32 = 0.006;
const MOVE: f32 = 0.004;

/// The frames worth a key: the ends, and wherever a straight line between
/// two others would be seen to be off.
pub(super) fn needed(track: &[Frame]) -> Vec<usize> {
    let last = track.len() - 1;
    let mut keep = vec![false; track.len()];
    keep[0] = true;
    keep[last] = true;
    let mut open = vec![(0, last)];
    while let Some((a, b)) = open.pop() {
        let mut worst = (1.0, None);
        for i in a + 1..b {
            let t = (i - a) as f32 / (b - a) as f32;
            let line = track[a].lerp(&track[b], t);
            let turn = line.rotation.angle_between(track[i].rotation) / TURN;
            let off = (line.position - track[i].position).length() / MOVE;
            if turn.max(off) > worst.0 {
                worst = (turn.max(off), Some(i));
            }
        }
        if let Some(i) = worst.1 {
            keep[i] = true;
            open.extend([(a, i), (i, b)]);
        }
    }
    (0..track.len()).filter(|&i| keep[i]).collect()
}

pub(super) fn key(at: &Frame) -> PoseKey {
    PoseKey::new(*at)
}
