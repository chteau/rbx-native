//! What lies on the ground: earth, sand, snow, and what grows there.

use super::canvas::{Canvas, Stroke};
use super::stone::tone;
use super::Surface;
use crate::noise::{cells, fbm, hash, mix, ridges, smooth, specks, unit, worn_cells, Field};

const TAU: f32 = std::f32::consts::TAU;

/// Blades of grass over `ground`, `count` of them, each `length` tiles long.
fn blades(ground: Field, count: u32, length: f32, width: f32, seed: u32) -> Canvas {
    let clump = fbm(ground.side, [5, 5], 3, 0.5, seed + 9);
    let mut canvas = Canvas::new(ground);
    for k in 0..count {
        let h = hash(k, 0, seed);
        let r = |n: u32| unit(hash(k, n, seed + 1));
        let from = [unit(h), r(1)];
        let tall = 1. + 0.55 * clump.at(from[0], from[1]);
        canvas.draw(
            &Stroke {
                from,
                turn: r(2) * TAU,
                bend: 1.8 * (r(3) - 0.5),
                length: length * (0.6 + 0.7 * r(4)) * tall,
                width: width * (0.7 + 0.6 * r(5)),
                lift: [0.02 + 0.05 * r(6), (0.12 + 0.20 * r(7)) * tall],
                crown: 0.012,
                id: r(8),
            },
            |t| (1. - t).powf(0.6) * (0.55 + 0.9 * t).min(1.),
        );
    }
    canvas
}

fn blade_color(canvas: &Canvas, i: usize, patch: f32) -> [f32; 3] {
    let (id, along) = (canvas.who.values[i], canvas.along.values[i]);
    // Lighter toward the tip, a pale rib down the middle, and one blade in
    // nine gone dry.
    let rib = 1. - smooth(0., 0.35, canvas.across.values[i].abs());
    let v = 0.42 + 0.34 * along + 0.20 * id + 0.05 * rib + 0.09 * patch;
    let dry = f32::from((id * 91.7).fract() < 0.11);
    tone(
        v * (1. + 0.12 * dry),
        [
            0.96 + 0.10 * id + 0.16 * dry,
            1.03,
            0.80 + 0.12 * (1. - along) - 0.05 * dry,
        ],
    )
}

pub(super) fn grass(side: usize) -> Surface {
    let soil = fbm(side, [40, 40], 3, 0.6, 601);
    let patch = fbm(side, [4, 4], 4, 0.55, 602);
    let canvas = blades(soil.clone().map(|s| s * 0.015), 13_000, 0.062, 0.0078, 603);
    Surface::new(
        canvas.height.clone(),
        3.6,
        |i| match canvas.who.values[i] < 0. {
            true => tone(0.26 + 0.08 * soil.values[i], [1.05, 1., 0.8]),
            false => blade_color(&canvas, i, patch.values[i]),
        },
        |i| 0.92 - 0.14 * canvas.along.values[i],
    )
}

pub(super) fn leafy_grass(side: usize) -> Surface {
    let soil = fbm(side, [40, 40], 3, 0.6, 611);
    let patch = fbm(side, [4, 4], 4, 0.55, 612);
    let mut canvas = blades(soil.clone().map(|s| s * 0.015), 8_000, 0.052, 0.0072, 613);
    // Clover and fallen leaves among the blades, marked by an id over 1.
    for k in 0..2_600u32 {
        let r = |n: u32| unit(hash(k, n, 617));
        let from = [r(0), r(1)];
        if patch.at(from[0], from[1]) < 0.35 - 0.9 * r(2) {
            continue;
        }
        let lift = 0.16 + 0.17 * r(3);
        canvas.draw(
            &Stroke {
                from,
                turn: r(4) * TAU,
                bend: 0.9 * (r(5) - 0.5),
                length: 0.020 + 0.016 * r(6),
                width: 0.013 + 0.007 * r(7),
                lift: [lift, lift + 0.10 * (r(8) - 0.5)],
                crown: 0.03,
                id: 1.01 + r(9),
            },
            |t| (t * std::f32::consts::PI).sin().max(0.05).powf(0.75),
        );
    }
    Surface::new(
        canvas.height.clone(),
        3.6,
        |i| match canvas.who.values[i] {
            who if who < 0. => tone(0.24 + 0.08 * soil.values[i], [1.05, 1., 0.8]),
            who if who > 1. => {
                let across = canvas.across.values[i].abs();
                let rib = 1. - smooth(0., 0.16, across);
                let id = who - 1.;
                let v = 0.58 + 0.24 * id + 0.10 * rib - 0.08 * across;
                tone(v, [0.92 + 0.14 * id, 1.03, 0.80])
            }
            _ => blade_color(&canvas, i, patch.values[i]),
        },
        |i| match canvas.who.values[i] > 1. {
            true => 0.66,
            false => 0.9,
        },
    )
}

pub(super) fn ground(side: usize) -> Surface {
    let large = fbm(side, [4, 4], 6, 0.6, 621);
    let clods = worn_cells(side, [34, 34], 1., 622);
    let bend = fbm(side, [30, 30], 3, 0.55, 623);
    let edge = clods.edge.bent(&bend, &large, 0.012);
    let stones = specks(side, [22, 22], 1., 624);
    let (near, id) = (
        stones.near.bent(&bend, &large, 0.010),
        stones.id.bent(&bend, &large, 0.010),
    );
    let grain = fbm(side, [110, 110], 2, 0.8, 625);
    // Most of a cell is earth: only some hold a stone, few of them a big one.
    let size = |i: usize| match id.values[i] > 0.66 {
        true => 0.07 + 0.24 * (id.values[i] * 9.7).fract().powi(3),
        false => 0.,
    };
    let stone = |i: usize| smooth(-0.02, 0.03, size(i) - near.values[i]) * f32::from(size(i) > 0.);
    let height = Field {
        side,
        values: (0..side * side)
            .map(|i| {
                let round = (1. - (near.values[i] / size(i).max(1e-3)).powi(2)).max(0.);
                let clod = smooth(0., 0.45, edge.values[i]) * 0.055 * clods.id.values[i];
                let lumps = 0.16 * large.values[i] + 0.05 * bend.values[i];
                // Half sunk, so flatter than it is wide.
                lumps + clod.max(round.powf(0.7) * size(i) * 0.20) + 0.014 * grain.values[i]
            })
            .collect(),
    };
    Surface::new(
        height,
        5.,
        |i| {
            let v = 0.60
                + 0.17 * large.values[i]
                + 0.13 * grain.values[i]
                + 0.10 * (clods.id.values[i] - 0.5);
            let earth = tone(v, [1.04, 0.985, 0.90]);
            let pebble = tone(
                0.52 + 0.9 * (id.values[i] - 0.66) + 0.08 * grain.values[i],
                [1., 1., 0.97],
            );
            let s = stone(i);
            std::array::from_fn(|c| mix(earth[c], pebble[c], s))
        },
        |i| mix(0.97, 0.8, stone(i)),
    )
}

pub(super) fn mud(side: usize) -> Surface {
    let large = fbm(side, [3, 3], 5, 0.5, 631);
    let lumps = fbm(side, [11, 11], 4, 0.5, 632);
    let grain = fbm(side, [90, 90], 2, 0.7, 633);
    let height = Field {
        side,
        values: (0..side * side)
            .map(|i| 0.22 * large.values[i] + 0.13 * lumps.values[i])
            .collect(),
    };
    // Water stands in the low spots and keeps them flat.
    let wet = height.clone().map(|h| 1. - smooth(-0.085, -0.035, h));
    let height = Field {
        side,
        values: (0..side * side)
            .map(|i| height.values[i].max(-0.07) + 0.008 * grain.values[i] * (1. - wet.values[i]))
            .collect(),
    };
    Surface::new(
        height,
        3.,
        |i| {
            let v = 0.60 + 0.13 * large.values[i] + 0.12 * lumps.values[i] + 0.05 * grain.values[i];
            tone(v * mix(1., 0.62, wet.values[i]), [1.03, 0.99, 0.92])
        },
        |i| mix(0.62 + 0.15 * lumps.values[i], 0.08, wet.values[i]),
    )
}

pub(super) fn sand(side: usize) -> Surface {
    let sway = fbm(side, [2, 2], 4, 0.45, 641);
    let level = fbm(side, [3, 3], 4, 0.5, 642);
    let grain = fbm(side, [200, 200], 2, 0.9, 643);
    let coarse = fbm(side, [60, 60], 2, 0.6, 644);
    // Wind ripples: a long back and a short front.
    let ripples = Field::of(side, |_, y| y * 11.)
        .with(&sway, |y, s| y + 2.1 * s)
        .map(|a| {
            let t = a - a.floor();
            match t < 0.68 {
                true => smooth(0., 0.68, t),
                false => 1. - smooth(0.68, 1., t),
            }
        });
    let height = Field {
        side,
        values: (0..side * side)
            .map(|i| {
                let strong = 0.4 + 0.6 * smooth(-0.4, 0.4, level.values[i]);
                0.075 * ripples.values[i] * strong
                    + 0.12 * level.values[i]
                    + 0.005 * grain.values[i]
                    + 0.007 * coarse.values[i]
            })
            .collect(),
    };
    Surface::new(
        height,
        2.4,
        |i| {
            let v = 0.84
                + 0.05 * ripples.values[i]
                + 0.05 * level.values[i]
                + 0.13 * grain.values[i]
                + 0.03 * coarse.values[i];
            tone(v, [1.025, 0.995, 0.93])
        },
        |_| 0.95,
    )
}

pub(super) fn snow(side: usize) -> Surface {
    let drift = fbm(side, [3, 3], 5, 0.42, 651);
    let lumps = fbm(side, [16, 16], 3, 0.5, 652);
    let grain = fbm(side, [150, 150], 2, 0.8, 653);
    let height = Field {
        side,
        values: (0..side * side)
            .map(|i| {
                0.30 * drift.values[i] + 0.022 * lumps.values[i].abs() + 0.005 * grain.values[i]
            })
            .collect(),
    };
    Surface::new(
        height,
        1.2,
        |i| {
            let v = 0.94 + 0.035 * drift.values[i] + 0.035 * grain.values[i];
            tone(v, [0.99, 1., 1.015])
        },
        // A few crystals lie flat and glint.
        |i| 0.80 - 0.35 * smooth(0.45, 0.6, grain.values[i]),
    )
}

pub(super) fn pebble(side: usize) -> Surface {
    let bend = fbm(side, [20, 20], 2, 0.5, 661);
    let back = fbm(side, [20, 20], 2, 0.5, 662);
    let grain = fbm(side, [80, 80], 3, 0.65, 663);
    let mut height = Field::flat(side, 0.);
    let mut id = Field::flat(side, 0.);
    let studs = 7.;
    // Three sizes, each lying in the gaps of the larger one.
    for (n, rise, seed) in [(34u32, 0.0, 664), (21, 0.05, 665), (13, 0.10, 666)] {
        let layer = worn_cells(side, [n, n], 0.9, seed);
        let edge = layer.edge.bent(&bend, &back, 0.004);
        let cell = studs / n as f32;
        for i in 0..side * side {
            let who = layer.id.values[i];
            // The larger the size, the fewer of its places are filled.
            if n < 34 && who > 0.62 {
                continue;
            }
            let t = ((edge.values[i] - 0.01) / 0.38).clamp(0., 1.);
            let h = rise + cell * 0.40 * (1. - (1. - t) * (1. - t)).sqrt();
            if t > 0. && h > height.values[i] {
                height.values[i] = h;
                id.values[i] = unit(hash((who * 65_535.) as u32, n, 667));
            }
        }
    }
    let up = height.clone();
    let height = height.with(&grain, |h, g| h + 0.004 * g);
    Surface::new(
        height,
        3.2,
        |i| {
            let who = id.values[i];
            let hue = (who * 11.3).fract();
            let v =
                (0.48 + 0.42 * who + 0.08 * grain.values[i]) * smooth(-0.03, 0.09, up.values[i]);
            tone(v, [0.98 + 0.10 * hue, 1., 1.03 - 0.14 * hue])
        },
        |_| 0.58,
    )
}

pub(super) fn salt(side: usize) -> Surface {
    let bend = fbm(side, [12, 12], 4, 0.55, 671);
    let back = fbm(side, [12, 12], 4, 0.55, 672);
    let plates = cells(side, [6, 6], 0.9, 673);
    let edge = plates.edge.bent(&bend, &back, 0.022);
    let crust = ridges(side, [30, 30], 4, 0.6, 674);
    let grain = fbm(side, [140, 140], 2, 0.8, 675);
    // Dried into plates that push each other up along their borders.
    let rim = edge.map(|e| 1. - smooth(0., 0.09, e));
    let height = Field {
        side,
        values: (0..side * side)
            .map(|i| {
                0.11 * rim.values[i] * (0.7 + crust.values[i])
                    + 0.03 * crust.values[i]
                    + 0.007 * grain.values[i]
            })
            .collect(),
    };
    Surface::new(
        height,
        3.,
        |i| {
            let v = 0.85
                + 0.09 * rim.values[i]
                + 0.10 * (crust.values[i] - 0.25)
                + 0.05 * grain.values[i]
                + 0.05 * (plates.id.values[i] - 0.5);
            tone(v, [1.01, 1., 0.985])
        },
        |i| 0.74 - 0.15 * rim.values[i],
    )
}
