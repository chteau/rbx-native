//! Rock of every kind, cut, broken or frozen.

use super::Surface;
use crate::noise::{cells, contours, fbm, mix, pocks, ridges, smooth, specks, worn_cells, Field};

/// `grey` tinted by a share of a colour of the same brightness.
pub(super) fn tone(grey: f32, [r, g, b]: [f32; 3]) -> [f32; 3] {
    [grey * r, grey * g, grey * b]
}

/// Lines where bent cells meet, 1 on a line `width` cells wide.
fn cracks(side: usize, n: u32, bend: f32, width: f32, seed: u32) -> Field {
    let dx = fbm(side, [6, 6], 5, 0.6, seed + 1);
    let dy = fbm(side, [6, 6], 5, 0.6, seed + 2);
    cells(side, [n, n], 1., seed)
        .edge
        .bent(&dx, &dy, bend)
        .map(|e| 1. - smooth(0., width, e))
}

/// The same, thinning out and closing up in places, so that they don't read
/// as a net thrown over the rock.
fn broken_cracks(side: usize, n: u32, bend: f32, width: f32, seed: u32) -> Field {
    let open = fbm(side, [4, 4], 3, 0.5, seed + 3);
    let dx = fbm(side, [6, 6], 5, 0.6, seed + 1);
    let dy = fbm(side, [6, 6], 5, 0.6, seed + 2);
    cells(side, [n, n], 1., seed)
        .edge
        .bent(&dx, &dy, bend)
        .with(&open, |e, o| {
            let wide = width * (0.35 + 2.2 * o).clamp(0., 1.5);
            (1. - smooth(wide * 0.2, wide + 1e-4, e)) * smooth(-0.15, 0.05, o)
        })
}

/// Ground cut into steps, flat on top and steep between.
fn terraces(field: &Field, steps: f32, hard: f32) -> Field {
    field.clone().map(|v| {
        let at = v * steps;
        let t = at - at.floor();
        (at.floor() + smooth(0.5 - hard, 0.5 + hard, t)) / steps
    })
}

pub(super) fn rock(side: usize) -> Surface {
    // Broken faces, each leaning its own way, weathered over.
    let large = fbm(side, [3, 3], 6, 0.52, 11);
    let bend = fbm(side, [7, 7], 5, 0.55, 12);
    let mut faces = Field::flat(side, 0.);
    for (n, deep, seed) in [(5u32, 0.34f32, 17u32), (11, 0.15, 18)] {
        let part = cells(side, [n, n], 1., seed);
        let lean = part.id.bent(&bend, &large, 0.035);
        let edge = part.edge.bent(&bend, &large, 0.035);
        for ((h, l), e) in faces.values.iter_mut().zip(&lean.values).zip(&edge.values) {
            *h += deep * (0.5 * l + (l - 0.35) * e.min(0.5));
        }
    }
    let folds = ridges(side, [4, 3], 5, 0.5, 13).bent(&bend, &large, 0.05);
    let crack = broken_cracks(side, 4, 0.07, 0.035, 14);
    let grain = fbm(side, [64, 64], 3, 0.6, 15);
    let stain = fbm(side, [4, 4], 4, 0.6, 16);
    let mottle = fbm(side, [13, 10], 5, 0.62, 19).bent(&bend, &large, 0.04);
    let height = Field {
        side,
        values: (0..side * side)
            .map(|i| {
                faces.values[i] + 0.34 * large.values[i] + 0.20 * folds.values[i]
                    - 0.12 * crack.values[i]
                    + 0.014 * grain.values[i]
            })
            .collect(),
    };
    Surface::new(
        height,
        2.6,
        |i| {
            // The faces show in the light more than in the colour: painted on,
            // their straight edges read as paving.
            let v = 0.64
                + 0.05 * stain.values[i]
                + 0.10 * grain.values[i]
                + 0.24 * mottle.values[i]
                + 0.12 * (faces.values[i] - 0.15)
                - 0.12 * crack.values[i];
            let warm = smooth(-0.1, 0.5, stain.values[i]);
            tone(v, [1. + 0.03 * warm, 1., 0.985 - 0.05 * warm])
        },
        |i| 0.86 + 0.1 * grain.values[i],
    )
}

pub(super) fn slate(side: usize) -> Surface {
    // Split along its layers: broad flat sheets with ragged edges.
    let sheet = fbm(side, [2, 3], 6, 0.55, 21);
    let bend = fbm(side, [6, 6], 4, 0.55, 22);
    let sheet = sheet.bent(&bend, &bend, 0.03);
    let steps = terraces(&sheet, 7., 0.1);
    let grain = fbm(side, [24, 70], 4, 0.55, 23);
    let stain = fbm(side, [3, 3], 4, 0.55, 24);
    let height = steps
        .clone()
        .with(&sheet, |s, b| s * 0.42 + b * 0.05)
        .with(&grain, |h, g| h + 0.012 * g);
    Surface::new(
        height,
        4.5,
        |i| {
            let v = 0.62 + 0.13 * stain.values[i] + 0.10 * grain.values[i] + 0.10 * steps.values[i];
            let rust = smooth(0.25, 0.7, stain.values[i]) * 0.5;
            tone(v, [0.985 + 0.05 * rust, 1., 1.02 - 0.07 * rust])
        },
        |i| 0.68 + 0.14 * grain.values[i],
    )
}

pub(super) fn basalt(side: usize) -> Surface {
    let large = fbm(side, [3, 3], 6, 0.55, 31);
    let holes = specks(side, [46, 46], 1., 32);
    let small = specks(side, [90, 90], 1., 33);
    let grain = fbm(side, [90, 90], 2, 0.6, 34);
    let pit = |i: usize| {
        let big = holes.id.values[i];
        let small_id = small.id.values[i];
        let a = 1. - smooth(0.5 * big - 0.12, 0.5 * big, holes.near.values[i]);
        let b = 1. - smooth(0.45 * small_id - 0.1, 0.45 * small_id, small.near.values[i]);
        (a * f32::from(big > 0.55)).max(b * f32::from(small_id > 0.6) * 0.6)
    };
    let pits = Field {
        side,
        values: (0..side * side).map(pit).collect(),
    };
    let crack = broken_cracks(side, 4, 0.06, 0.03, 35);
    let height = large
        .clone()
        .with(&pits, |l, p| l * 0.30 - p * 0.075)
        .with(&crack, |h, c| h - 0.1 * c)
        .with(&grain, |h, g| h + 0.012 * g);
    Surface::new(
        height,
        4.,
        |i| {
            let v = 0.44 + 0.13 * large.values[i] + 0.09 * grain.values[i]
                - 0.20 * pits.values[i]
                - 0.16 * crack.values[i];
            tone(v, [0.98, 1., 1.03])
        },
        |i| 0.84 + 0.12 * pits.values[i],
    )
}

pub(super) fn limestone(side: usize) -> Surface {
    let large = fbm(side, [3, 4], 5, 0.5, 41);
    let beds = fbm(side, [2, 14], 4, 0.5, 42);
    let pits = pocks(side, 34, 0.20, 43);
    let grain = fbm(side, [80, 80], 2, 0.6, 44);
    let height = large
        .clone()
        .with(&beds, |l, b| l * 0.12 + b * 0.05)
        .with(&pits, |h, p| h - 0.06 * p)
        .with(&grain, |h, g| h + 0.009 * g);
    Surface::new(
        height,
        4.,
        |i| {
            let v = 0.83 + 0.08 * large.values[i] + 0.09 * beds.values[i] + 0.05 * grain.values[i]
                - 0.2 * pits.values[i];
            tone(v, [1.015, 1., 0.95 - 0.04 * beds.values[i]])
        },
        |_| 0.9,
    )
}

pub(super) fn sandstone(side: usize) -> Surface {
    let sway = fbm(side, [2, 3], 4, 0.5, 51);
    let layers = fbm(side, [1, 26], 3, 0.6, 52).bent(&Field::flat(side, 0.), &sway, 0.045);
    let worn = fbm(side, [5, 9], 5, 0.55, 53);
    let grain = fbm(side, [120, 120], 2, 0.7, 54);
    let height = layers
        .clone()
        .with(&worn, |l, w| smooth(-0.6, 0.6, l) * 0.16 + w * 0.10)
        .with(&grain, |h, g| h + 0.01 * g);
    Surface::new(
        height,
        3.5,
        |i| {
            let l = layers.values[i];
            let v = 0.76 + 0.16 * l + 0.09 * worn.values[i] + 0.07 * grain.values[i];
            let red = smooth(-0.2, 0.5, l);
            tone(v, [1.05, 0.985 + 0.015 * red, 0.87 + 0.09 * red])
        },
        |_| 0.93,
    )
}

pub(super) fn granite(side: usize) -> Surface {
    let coarse = specks(side, [58, 58], 1., 61);
    let fine = specks(side, [124, 124], 1., 62);
    let bend = fbm(side, [40, 40], 2, 0.5, 63);
    let coarse_id = coarse.id.bent(&bend, &bend, 0.008);
    let cloud = fbm(side, [4, 4], 4, 0.55, 64);
    let height = fine.id.clone().map(|v| v * 0.004);
    Surface::new(
        height,
        0.,
        |i| {
            let (a, b) = (coarse_id.values[i], fine.id.values[i]);
            // Black mica, white quartz, and grey and pink feldspar between.
            let (v, tint) = match (a, b) {
                (_, b) if b < 0.13 => (0.24, [1., 1., 1.02]),
                (a, _) if a < 0.12 => (0.34, [1., 1., 1.02]),
                (a, _) if a > 0.72 => (0.94, [1., 1., 1.]),
                (a, _) if a > 0.5 => (0.76, [1.05, 0.985, 0.95]),
                _ => (0.68, [1., 1., 1.01]),
            };
            tone(v * (0.93 + 0.12 * b + 0.10 * cloud.values[i]), tint)
        },
        |i| 0.34 + 0.18 * fine.id.values[i],
    )
}

pub(super) fn marble(side: usize) -> Surface {
    let a = fbm(side, [3, 3], 6, 0.5, 71);
    let b = fbm(side, [3, 3], 6, 0.5, 72);
    let strength = fbm(side, [4, 4], 4, 0.5, 77);
    // Veins run one way on the whole, as the rock was folded. Even turns only:
    // an odd one meets the next tile upside down, which draws a vein there.
    let vein = |[across, down]: [f32; 2], sway: f32, width: f32, seed: u32| {
        let off = fbm(side, [2, 2], 5, 0.5, seed);
        let line = Field::of(side, |x, y| x * across + y * down)
            .with(&off, |v, o| (std::f32::consts::PI * (v + sway * o)).sin())
            .bent(&a, &b, 0.045);
        contours(&line, width)
    };
    // More sway than turns would close them into rings.
    let main = vein([2., 2.], 0.55, 0.009, 73);
    let soft = vein([2., 2.], 0.55, 0.06, 73);
    let thin = vein([4., 6.], 1.2, 0.0045, 74);
    let faint = vein([4., 8.], 1.5, 0.010, 75);
    let cloud = fbm(side, [3, 3], 5, 0.55, 76);
    Surface::new(
        Field::flat(side, 0.),
        0.,
        |i| {
            let s = smooth(-0.35, 0.35, strength.values[i]);
            let ink = 0.40 * main.values[i] * (0.25 + 0.75 * s)
                + 0.13 * soft.values[i] * s
                + 0.24 * thin.values[i] * s * s
                + 0.08 * faint.values[i] * (1. - s);
            let v = 0.94 + 0.05 * cloud.values[i] - 0.12 * smooth(0.0, 0.6, -cloud.values[i]) - ink;
            tone(v, [1., 1., 1.005 + 0.05 * ink])
        },
        |i| 0.14 + 0.05 * main.values[i],
    )
}

pub(super) fn cobblestone(side: usize) -> Surface {
    let bend = fbm(side, [14, 14], 3, 0.5, 81);
    let back = fbm(side, [14, 14], 3, 0.5, 82);
    let stones = worn_cells(side, [8, 8], 0.72, 83);
    let edge = stones.edge.bent(&bend, &back, 0.0045);
    let rough = fbm(side, [20, 20], 5, 0.55, 84);
    let grain = fbm(side, [90, 90], 2, 0.6, 85);
    let dome = edge.clone().map(|e| {
        // A gap wider than the bend, or a stone would show past its border.
        let t = ((e - 0.018) / 0.34).clamp(0., 1.);
        (1. - (1. - t) * (1. - t)).sqrt()
    });
    let height = dome
        .clone()
        .with(&rough, |d, r| d * 0.24 + 0.035 * r * d)
        .with(&stones.id, |h, id| h * (0.82 + 0.3 * id))
        .with(&grain, |h, g| h + 0.01 * g);
    Surface::new(
        height,
        2.4,
        |i| {
            let id = stones.id.values[i];
            let on = smooth(0., 0.22, dome.values[i]);
            let stone = 0.58 + 0.26 * id + 0.12 * rough.values[i] + 0.06 * grain.values[i];
            let hue = (id * 7.3).fract();
            let tint = [1.02 + 0.03 * hue, 1., 1. - 0.06 * hue];
            let v = mix(0.40 + 0.08 * grain.values[i], stone, on);
            tone(v, tint)
        },
        |i| mix(0.95, 0.74, dome.values[i]),
    )
}

pub(super) fn cracked_lava(side: usize) -> Surface {
    let crack = cracks(side, 5, 0.06, 0.09, 91);
    let hair = cracks(side, 13, 0.03, 0.06, 92);
    let crust = fbm(side, [5, 5], 6, 0.6, 93);
    let folds = ridges(side, [9, 6], 4, 0.55, 94);
    let height = crust
        .clone()
        .with(&folds, |c, f| c * 0.22 + f * 0.16)
        .with(&crack, |h, c| h - 0.3 * c)
        .with(&hair, |h, c| h - 0.05 * c);
    let heat = crack.blurred(side / 90);
    Surface::new(
        height,
        1.6,
        |i| {
            // The part's own colour is the lava's, so the cracks are white.
            let glow = crack.values[i].powf(1.4);
            let v = 0.20 + 0.09 * crust.values[i] + 0.10 * folds.values[i];
            tone(mix(v + 0.10 * heat.values[i], 1., glow), [1.; 3])
        },
        |i| mix(0.9, 0.5, crack.values[i]),
    )
}

pub(super) fn ice(side: usize) -> Surface {
    let cloud = fbm(side, [3, 3], 6, 0.58, 101);
    let crack = cracks(side, 4, 0.05, 0.016, 102);
    let small = cracks(side, 9, 0.05, 0.02, 103);
    let where_small = fbm(side, [3, 3], 3, 0.5, 104);
    let wave = fbm(side, [5, 5], 3, 0.45, 105);
    let line = Field {
        side,
        values: (0..side * side)
            .map(|i| {
                let some = smooth(0., 0.4, where_small.values[i]);
                crack.values[i].max(small.values[i] * 0.7 * some)
            })
            .collect(),
    };
    let halo = line.blurred(side / 100);
    let height = wave.clone().with(&line, |w, l| w * 0.05 - l * 0.012);
    Surface::new(
        height,
        0.,
        |i| {
            let v = 0.80 + 0.12 * cloud.values[i] + 0.22 * line.values[i] + 0.25 * halo.values[i];
            let deep = smooth(0.4, -0.5, cloud.values[i]);
            tone(v, [0.95 - 0.07 * deep, 0.99, 1.03])
        },
        |i| 0.10 + 0.08 * smooth(0., 0.6, cloud.values[i]) + 0.35 * line.values[i],
    )
}

pub(super) fn glacier(side: usize) -> Surface {
    let large = fbm(side, [2, 3], 5, 0.5, 111);
    let folds = ridges(side, [3, 4], 5, 0.5, 112);
    let cut = terraces(&large.clone().with(&folds, |a, b| a + b), 4., 0.18);
    let crack = broken_cracks(side, 4, 0.05, 0.05, 113);
    let snow = fbm(side, [40, 40], 3, 0.55, 114);
    let height = cut
        .clone()
        .with(&folds, |c, f| c * 0.42 + f * 0.14)
        .with(&crack, |h, c| h - 0.22 * c)
        .with(&snow, |h, s| h + 0.008 * s);
    Surface::new(
        height,
        1.6,
        |i| {
            let deep = (crack.values[i] * 0.8 + smooth(0.32, 0.02, folds.values[i]) * 0.4).min(1.);
            let v = 0.90 + 0.07 * cut.values[i] + 0.05 * snow.values[i];
            [
                v * mix(0.985, 0.60, deep),
                v * mix(1., 0.80, deep),
                v * mix(1.02, 0.95, deep),
            ]
        },
        |i| mix(0.42, 0.2, crack.values[i]) + 0.12 * snow.values[i],
    )
}
