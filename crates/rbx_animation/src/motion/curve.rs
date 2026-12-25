//! One value over time, through what the poses say it is.

use glam::Vec3;

use super::Ease;
use crate::easing::{ease, Direction, Style};

/// A foot this close to where it stands at rest is on the ground.
const ON_GROUND: f32 = 1e-3;

#[derive(Debug, Clone)]
pub(super) struct Curve {
    keys: Vec<(f32, Vec3, Ease)>,
    /// Which way it goes at each key, per second.
    ways: Vec<Vec3>,
    /// The way from each key to the next is walked: straight and even.
    walked: Vec<bool>,
}

impl Curve {
    /// `keys` in order. `around` is the length of a loop, whose end runs
    /// into its beginning. For a `foot`, it moves evenly while on the
    /// ground, the way ground goes by under a body at an even speed.
    pub(super) fn new(keys: &[(f32, Vec3, Ease)], around: Option<f32>, foot: bool) -> Curve {
        let mut keys = keys.to_vec();
        if let Some(length) = around {
            // One pose given at both ends is one pose of the circle.
            let ends = keys.last().is_some_and(|k| k.0 > length - 1e-3) && keys[0].0 < 1e-3;
            if ends && keys.len() > 1 {
                keys.pop();
            }
            // Two each side: what a curve through the first or last sees.
            let round = keys.clone();
            let at = |by: f32| round.iter().map(move |k| (k.0 + by, k.1, k.2));
            keys = at(-2.0 * length)
                .chain(at(-length))
                .chain(at(0.0))
                .chain(at(length))
                .chain(at(2.0 * length))
                .collect();
        }
        let count = keys.len();
        let slope = |i: usize| {
            let (a, b) = (&keys[i], &keys[i + 1]);
            (b.1 - a.1) / (b.0 - a.0).max(1e-6)
        };
        let steps: Vec<f32> = keys.windows(2).map(|w| w[1].0 - w[0].0).collect();
        let mut ways = vec![Vec3::ZERO; count];
        for i in 1..count.saturating_sub(1) {
            let (before, after) = (slope(i - 1), slope(i));
            let (h0, h1) = (steps[i - 1], steps[i]);
            ways[i] = Vec3::from_array(std::array::from_fn(|c| {
                let (a, b) = (before[c], after[c]);
                // Never past a pose: a turning point is held for a moment,
                // and what stands still between two poses stays still.
                if a * b <= 0.0 {
                    return 0.0;
                }
                let (w0, w1) = (2.0 * h1 + h0, h1 + 2.0 * h0);
                (w0 + w1) / (w0 / a + w1 / b)
            }));
        }
        let down = |i: usize| keys[i].1.y.abs() < ON_GROUND;
        let walked: Vec<bool> = (0..count.saturating_sub(1))
            .map(|i| foot && down(i) && down(i + 1))
            .collect();
        for (i, _) in walked.iter().enumerate().filter(|(_, on)| **on) {
            // It leaves the ground and comes back to it at the ground's
            // speed, so nothing scuffs.
            let way = slope(i);
            for k in [i, i + 1] {
                ways[k].x = way.x;
                ways[k].z = way.z;
            }
        }
        Curve { keys, ways, walked }
    }

    pub(super) fn at(&self, time: f32) -> Vec3 {
        let after = self.keys.partition_point(|k| k.0 <= time);
        let (Some(from), Some(to)) = (after.checked_sub(1), self.keys.get(after)) else {
            let end = after.min(self.keys.len() - 1);
            return self.keys[end].1;
        };
        let (a, b, h) = (self.keys[from], to, to.0 - self.keys[from].0);
        let t = (time - a.0) / h;
        let eased = |style, direction| a.1.lerp(b.1, ease(style, direction, t));
        match a.2 {
            Ease::Smooth if self.walked[from] => a.1.lerp(b.1, t),
            Ease::Smooth => {
                let (t2, t3) = (t * t, t * t * t);
                a.1 * (2.0 * t3 - 3.0 * t2 + 1.0)
                    + self.ways[from] * h * (t3 - 2.0 * t2 + t)
                    + b.1 * (3.0 * t2 - 2.0 * t3)
                    + self.ways[after] * h * (t3 - t2)
            }
            Ease::Linear => eased(Style::Linear, Direction::In),
            Ease::Hold => a.1,
            Ease::In => eased(Style::CubicV2, Direction::In),
            Ease::Out => eased(Style::CubicV2, Direction::Out),
            Ease::InOut => eased(Style::CubicV2, Direction::InOut),
            Ease::Bounce => eased(Style::Bounce, Direction::Out),
            Ease::Elastic => eased(Style::Elastic, Direction::Out),
        }
    }
}
