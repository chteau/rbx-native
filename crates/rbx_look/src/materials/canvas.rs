//! Things laid on the ground one over another: blades, leaves, twigs. The
//! highest one shows, as they would lie.

use crate::noise::Field;

pub(super) struct Canvas {
    side: usize,
    pub(super) height: Field,
    /// Which stroke shows, as the number it was given.
    pub(super) who: Field,
    /// How far along its stroke a point is, 0 to 1.
    pub(super) along: Field,
    /// And across it, -1 to 1.
    pub(super) across: Field,
}

/// One thing, in tiles.
pub(super) struct Stroke {
    pub(super) from: [f32; 2],
    /// Where it heads, in radians, and how much it has turned by its end.
    pub(super) turn: f32,
    pub(super) bend: f32,
    pub(super) length: f32,
    pub(super) width: f32,
    /// Its height at both ends, in studs, and how much its middle line
    /// stands over its edges.
    pub(super) lift: [f32; 2],
    pub(super) crown: f32,
    pub(super) id: f32,
}

impl Canvas {
    pub(super) fn new(ground: Field) -> Canvas {
        let side = ground.side;
        Canvas {
            side,
            height: ground,
            who: Field::flat(side, -1.),
            along: Field::flat(side, 0.),
            across: Field::flat(side, 0.),
        }
    }

    /// `shape` is the width at a share of the way along, 1 at the widest.
    pub(super) fn draw(&mut self, stroke: &Stroke, shape: impl Fn(f32) -> f32) {
        let side = self.side as f32;
        let steps = (stroke.length * side * 1.5).ceil().max(2.);
        let step = stroke.length * side / steps;
        let [mut x, mut y] = stroke.from.map(|c| c * side);
        for i in 0..=steps as u32 {
            let t = i as f32 / steps;
            let (sin, cos) = (stroke.turn + stroke.bend * t).sin_cos();
            x += cos * step;
            y += sin * step;
            // A blade thinner than a pixel still has to be one wide.
            let half = (stroke.width * side * 0.5 * shape(t)).max(0.5);
            let reach = half.ceil() as i32;
            let lift = stroke.lift[0] + (stroke.lift[1] - stroke.lift[0]) * t;
            for k in -reach * 2..=reach * 2 {
                let off = k as f32 * 0.5;
                if off.abs() > half {
                    continue;
                }
                let across = off / half;
                let h = lift + stroke.crown * (1. - across * across);
                let wrap = |c: f32| (c.floor() as i32).rem_euclid(self.side as i32) as usize;
                let at = wrap(y + cos * off) * self.side + wrap(x - sin * off);
                if h > self.height.values[at] {
                    self.height.values[at] = h;
                    self.who.values[at] = stroke.id;
                    self.along.values[at] = t;
                    self.across.values[at] = across;
                }
            }
        }
    }
}
