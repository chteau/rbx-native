//! Metals, which show the sky as much as their own colour.

use super::stone::tone;
use super::Surface;
use crate::noise::{cells, fbm, hash, mix, pocks, ridges, smooth, unit, Field};

pub(super) fn brushed(side: usize) -> Surface {
    let brush = fbm(side, [2, 200], 3, 0.75, 401);
    let coarse = fbm(side, [3, 40], 4, 0.6, 402);
    let cloud = fbm(side, [3, 3], 4, 0.5, 403);
    let height = brush.clone().with(&coarse, |b, c| b * 0.0035 + c * 0.003);
    Surface::new(
        height,
        0.,
        |i| {
            let v =
                0.74 + 0.12 * brush.values[i] + 0.07 * coarse.values[i] + 0.06 * cloud.values[i];
            tone(v, [0.995, 1., 1.005])
        },
        |i| 0.44 + 0.10 * brush.values[i] + 0.10 * cloud.values[i],
    )
    .metal(|_| 0.75)
}

pub(super) fn diamond_plate(side: usize) -> Surface {
    /// Bars to a tile each way, leaning left and right in turn.
    const BARS: i32 = 12;
    let bars = Field::of(side, |x, y| {
        let (u, v) = (x * BARS as f32, y * BARS as f32);
        let mut up = 0f32;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (cx, cy) = (u.floor() as i32 + dx, v.floor() as i32 + dy);
                let lean = match (cx + cy).rem_euclid(2) {
                    0 => std::f32::consts::FRAC_1_SQRT_2,
                    _ => -std::f32::consts::FRAC_1_SQRT_2,
                };
                let (px, py) = (u - cx as f32 - 0.5, v - cy as f32 - 0.5);
                let long = px * std::f32::consts::FRAC_1_SQRT_2 + py * lean;
                let wide = py * std::f32::consts::FRAC_1_SQRT_2 - px * lean;
                // A lens: two arcs meeting in a point at both ends.
                let room = 0.15 * (1. - (long / 0.56).powi(2)) - wide.abs();
                up = up.max(smooth(0., 0.075, room));
            }
        }
        up
    });
    let scratch = fbm(side, [60, 4], 3, 0.7, 411);
    let cloud = fbm(side, [3, 3], 5, 0.6, 412);
    let height = bars.clone().with(&scratch, |b, s| b * 0.032 + s * 0.0015);
    Surface::new(
        height,
        7.,
        |i| {
            let v =
                0.66 + 0.16 * bars.values[i] + 0.08 * scratch.values[i] + 0.09 * cloud.values[i];
            tone(v, [1., 1., 1.005])
        },
        |i| mix(0.46, 0.28, bars.values[i]) + 0.12 * cloud.values[i],
    )
    .metal(|_| 0.72)
}

pub(super) fn corroded(side: usize) -> Surface {
    let spread = fbm(side, [3, 3], 6, 0.62, 421);
    let bloom = fbm(side, [12, 12], 5, 0.6, 422);
    let grain = fbm(side, [90, 90], 3, 0.7, 423);
    let pits = pocks(side, 44, 0.20, 424);
    let runs = fbm(side, [40, 3], 4, 0.55, 425);
    let rust = spread
        .clone()
        .with(&bloom, |s, b| s + 0.35 * b)
        .with(&runs, |s, r| smooth(-0.16, 0.10, s + 0.12 * r + 0.06));
    let height = Field {
        side,
        values: (0..side * side)
            .map(|i| {
                rust.values[i] * (0.03 + 0.03 * bloom.values[i] + 0.016 * grain.values[i])
                    - 0.012 * pits.values[i]
            })
            .collect(),
    };
    Surface::new(
        height,
        9.,
        |i| {
            let r = rust.values[i];
            let bare =
                0.56 + 0.10 * bloom.values[i] + 0.05 * grain.values[i] - 0.22 * pits.values[i];
            let v = 0.40
                + 0.20 * bloom.values[i]
                + 0.09 * grain.values[i]
                + 0.10 * runs.values[i]
                + 0.22 * (spread.values[i] - 0.2).abs();
            // Dark old scale, with fresh orange where it still spreads.
            let new = smooth(0.05, 0.5, bloom.values[i] + 0.4 * runs.values[i]);
            let red = [v * 1.30, v * mix(0.66, 0.74, new), v * mix(0.46, 0.38, new)];
            std::array::from_fn(|c| mix(bare, red[c], r))
        },
        |i| mix(0.52, 0.95, rust.values[i]),
    )
    .metal(|i| 0.7 * (1. - rust.values[i]))
}

pub(super) fn foil(side: usize) -> Surface {
    // Crumpled and pressed flat again: straight creases between small faces.
    let mut height = Field::flat(side, 0.);
    for (n, deep, seed) in [(5, 0.42, 431), (11, 0.22, 432), (23, 0.09, 433)] {
        let faces = cells(side, [n, n], 1., seed);
        for (h, id_edge) in height
            .values
            .iter_mut()
            .zip(faces.id.values.iter().zip(&faces.edge.values))
        {
            // Every face leans away from its border by an amount of its own.
            let lean = unit(hash((id_edge.0 * 65_535.) as u32, 1, seed)) * 2. - 1.;
            *h += deep * lean * id_edge.1;
        }
    }
    let crease = ridges(side, [8, 8], 4, 0.5, 434);
    let height = height.with(&crease, |h, c| h + 0.02 * c);
    Surface::new(
        height,
        2.,
        |i| tone(0.86 + 0.08 * crease.values[i], [1., 1., 1.005]),
        |i| 0.20 + 0.10 * crease.values[i],
    )
    .metal(|_| 0.9)
}
