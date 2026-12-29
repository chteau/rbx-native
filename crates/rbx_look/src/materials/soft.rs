//! Cloth, leather, rubber and board.

use super::canvas::{Canvas, Stroke};
use super::stone::tone;
use super::Surface;
use crate::noise::{cells, fbm, hash, mix, smooth, specks, unit, Field};

pub(super) fn fabric(side: usize) -> Surface {
    /// Threads to a tile each way.
    const THREADS: f32 = 48.;
    let uneven = fbm(side, [24, 24], 3, 0.5, 501);
    let across = fbm(side, [6, 48], 3, 0.6, 502);
    let down = fbm(side, [48, 6], 3, 0.6, 503);
    let cloud = fbm(side, [3, 3], 4, 0.5, 504);
    let mut height = Field::flat(side, 0.);
    let mut warp = vec![false; side * side];
    for y in 0..side {
        for x in 0..side {
            let i = y * side + x;
            let at = |c: usize| (c as f32 + 0.5) / side as f32 * THREADS + 0.18 * uneven.values[i];
            let (u, v) = (at(x), at(y));
            let (cu, cv) = (u.floor(), v.floor());
            let round = |f: f32| (1. - (2. * f - 1.).powi(2)).max(0.).sqrt();
            // Each thread dips under every other one it crosses.
            let over = ((cu + cv) as i32).rem_euclid(2) == 0;
            let hump = |f: f32| (f * std::f32::consts::PI).sin();
            let (fu, fv) = (u - cu, v - cv);
            let weft = round(fv) * (0.5 + if over { 0.5 } else { -0.45 } * hump(fu));
            let wefts = round(fu) * (0.5 + if over { -0.45 } else { 0.5 } * hump(fv));
            warp[i] = wefts > weft;
            height.values[i] = weft.max(wefts);
        }
    }
    let up = height.clone();
    Surface::new(
        height.map(|h| h * 0.026),
        0.,
        |i| {
            let thread = if warp[i] { &down } else { &across }.values[i];
            let v = 0.55 + 0.36 * up.values[i] + 0.10 * thread + 0.05 * cloud.values[i];
            tone(v, [1.; 3])
        },
        |_| 0.95,
    )
}

pub(super) fn carpet(side: usize) -> Surface {
    let lay = fbm(side, [3, 3], 4, 0.5, 511);
    let mut pile = Canvas::new(Field::flat(side, 0.));
    const TUFTS: u32 = 72;
    for cy in 0..TUFTS {
        for cx in 0..TUFTS {
            for k in 0..4 {
                let h = hash(cx + k * TUFTS, cy, 512);
                let off = |n: u32| unit(h.rotate_left(n)) - 0.5;
                let at = |c: u32, o: f32| (c as f32 + 0.5 + o * 1.1) / TUFTS as f32;
                pile.draw(
                    &Stroke {
                        from: [at(cx, off(0)), at(cy, off(7))],
                        turn: unit(h.rotate_left(13)) * std::f32::consts::TAU,
                        bend: 2.2 * off(17),
                        length: 0.017,
                        width: 0.0062,
                        lift: [0.03, 0.09 + 0.05 * off(21)],
                        crown: 0.02,
                        id: unit(h.rotate_left(3)),
                    },
                    |t| 1. - 0.5 * t,
                );
            }
        }
    }
    let up = pile.height.clone();
    Surface::new(
        pile.height,
        7.,
        |i| {
            let v = 0.52
                + 2.6 * up.values[i]
                + 0.16 * pile.who.values[i].max(0.)
                + 0.07 * lay.values[i];
            tone(v, [1., 1., 0.995])
        },
        |_| 1.,
    )
}

pub(super) fn leather(side: usize) -> Surface {
    let bend = fbm(side, [30, 30], 3, 0.5, 521);
    let back = fbm(side, [30, 30], 3, 0.5, 522);
    let grain = cells(side, [54, 54], 0.95, 523);
    let small = cells(side, [110, 110], 1., 524);
    let folds = fbm(side, [4, 5], 5, 0.55, 525);
    let edge = grain.edge.bent(&bend, &back, 0.006);
    let height = Field {
        side,
        values: (0..side * side)
            .map(|i| {
                let bump = smooth(0., 0.28, edge.values[i]);
                bump * 0.017
                    + 0.004 * smooth(0., 0.3, small.edge.values[i])
                    + 0.02 * folds.values[i]
            })
            .collect(),
    };
    Surface::new(
        height,
        14.,
        |i| {
            let bump = smooth(0., 0.22, edge.values[i]);
            let v =
                mix(0.60, 0.84, bump) + 0.08 * (grain.id.values[i] - 0.5) + 0.10 * folds.values[i];
            tone(v, [1.01, 0.995, 0.98])
        },
        |i| mix(0.68, 0.46, smooth(0., 0.25, edge.values[i])),
    )
}

pub(super) fn rubber(side: usize) -> Surface {
    let grain = fbm(side, [70, 70], 3, 0.65, 531);
    let fleck = specks(side, [80, 80], 1., 532);
    let cloud = fbm(side, [3, 3], 4, 0.5, 533);
    let dimple = fleck.near.clone().map(|d| 1. - smooth(0.1, 0.5, d));
    let height = grain.clone().with(&dimple, |g, d| g * 0.006 + d * 0.008);
    Surface::new(
        height,
        8.,
        |i| {
            let v = 0.68
                + 0.06 * cloud.values[i]
                + 0.07 * grain.values[i]
                + 0.05 * (fleck.id.values[i] - 0.5);
            tone(v, [1.; 3])
        },
        |i| 0.76 + 0.06 * grain.values[i],
    )
}

pub(super) fn cardboard(side: usize) -> Surface {
    let fibre = fbm(side, [40, 90], 3, 0.6, 541);
    let cloud = fbm(side, [4, 3], 5, 0.55, 542);
    let fleck = specks(side, [70, 70], 1., 543);
    // The waves inside, just showing through the face.
    let waves = Field::of(side, |x, _| (x * 88. * std::f32::consts::TAU).cos());
    let height = waves
        .clone()
        .with(&fibre, |w, f| w * 0.004 + f * 0.003)
        .with(&cloud, |h, c| h + 0.02 * c);
    Surface::new(
        height,
        4.,
        |i| {
            let bit = f32::from(fleck.id.values[i] > 0.9)
                * (1. - smooth(0.05, 0.22, fleck.near.values[i]));
            let v =
                0.85 + 0.025 * waves.values[i] + 0.07 * fibre.values[i] + 0.05 * cloud.values[i]
                    - 0.22 * bit;
            tone(v, [1.02, 0.99, 0.94])
        },
        |_| 0.9,
    )
}
