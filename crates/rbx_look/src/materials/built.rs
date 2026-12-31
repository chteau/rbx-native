//! What people build with: brick, concrete, tiles, roads and roofs.

use super::stone::tone;
use super::Surface;
use crate::noise::{cells, fbm, hash, mix, pocks, ridges, smooth, specks, unit, Field};

pub(super) fn plastic(side: usize) -> Surface {
    Surface::new(Field::flat(side, 0.), 0., |_| [1.; 3], |_| 0.5)
}

/// Where a point falls in courses of blocks laid `across` by `rows` to a
/// tile, every other row shifted by half a block.
struct Laid {
    /// How far the block's edge is, in studs.
    edge: Field,
    /// A number from 0 to 1 for each block.
    id: Field,
    /// How far down its row a point is, 0 to 1.
    down: Field,
}

struct Courses {
    across: u32,
    rows: u32,
    shift: f32,
    studs: f32,
    /// How far the edges stray, in studs.
    ragged: f32,
    seed: u32,
}

fn lay(side: usize, courses: &Courses) -> Laid {
    let Courses {
        across,
        rows,
        shift,
        studs,
        ragged,
        seed,
    } = *courses;
    let dx = fbm(side, [40, 40], 3, 0.6, seed + 1);
    let dy = fbm(side, [40, 40], 3, 0.6, seed + 2);
    let mut laid = Laid {
        edge: Field::flat(side, 0.),
        id: Field::flat(side, 0.),
        down: Field::flat(side, 0.),
    };
    let (wide, tall) = (studs / across as f32, studs / rows as f32);
    for y in 0..side {
        for x in 0..side {
            let i = y * side + x;
            let at = |c: usize, off: f32| (c as f32 + 0.5) / side as f32 * studs + off;
            let v = at(y, dy.values[i] * ragged) / tall;
            let row = v.floor();
            let u = at(x, dx.values[i] * ragged) / wide + shift * (row.rem_euclid(2.));
            let (fu, fv) = (u - u.floor(), v - row);
            let edge = (fu.min(1. - fu) * wide).min(fv.min(1. - fv) * tall);
            laid.edge.values[i] = edge;
            laid.id.values[i] = unit(hash(
                (u.floor() as i32).rem_euclid(across as i32) as u32,
                (row as i32).rem_euclid(rows as i32) as u32,
                seed,
            ));
            laid.down.values[i] = fv;
        }
    }
    laid
}

pub(super) fn brick(side: usize) -> Surface {
    let laid = lay(
        side,
        &Courses {
            across: 5,
            rows: 12,
            shift: 0.5,
            studs: 6.,
            ragged: 0.022,
            seed: 201,
        },
    );
    let face = laid.edge.clone().map(|e| smooth(0.022, 0.062, e));
    let coarse = fbm(side, [16, 24], 5, 0.6, 204);
    let grain = fbm(side, [120, 120], 2, 0.7, 205);
    let pits = pocks(side, 60, 0.16, 206);
    let soot = fbm(side, [3, 3], 4, 0.55, 207);
    let height = Field {
        side,
        values: (0..side * side)
            .map(|i| {
                let brick = 0.052 + 0.02 * laid.id.values[i] + 0.012 * coarse.values[i]
                    - 0.02 * pits.values[i];
                mix(0.008 * coarse.values[i], brick, face.values[i]) + 0.005 * grain.values[i]
            })
            .collect(),
    };
    Surface::new(
        height,
        7.,
        |i| {
            let id = laid.id.values[i];
            let hue = (id * 5.7).fract();
            // One brick in eight was fired darker.
            let fired = if (id * 13.1).fract() < 0.13 { 0.72 } else { 1. };
            let v = (0.50 + 0.24 * hue + 0.15 * coarse.values[i] + 0.08 * grain.values[i]) * fired
                - 0.12 * pits.values[i];
            let brick = tone(v, [1.04, 0.97 + 0.02 * hue, 0.93 + 0.04 * hue]);
            let mortar = 0.95 + 0.08 * coarse.values[i] + 0.10 * grain.values[i];
            let dirt = 1. - 0.12 * smooth(0., 0.6, soot.values[i]);
            std::array::from_fn(|c| mix(mortar, brick[c], face.values[i]) * dirt)
        },
        |i| mix(0.97, 0.84, face.values[i]),
    )
}

pub(super) fn concrete(side: usize) -> Surface {
    let cloud = fbm(side, [3, 3], 6, 0.55, 211);
    let stain = fbm(side, [5, 4], 5, 0.6, 212);
    let grain = fbm(side, [130, 130], 2, 0.7, 213);
    let pits = pocks(side, 80, 0.06, 214);
    let hair = cells(side, [3, 3], 1., 215).edge.bent(&cloud, &stain, 0.10);
    let faint = fbm(side, [2, 2], 3, 0.5, 216);
    let crack =
        |i: usize| (1. - smooth(0., 0.007, hair.values[i])) * smooth(0.05, 0.4, faint.values[i]);
    let height = Field {
        side,
        values: (0..side * side)
            .map(|i| {
                0.03 * cloud.values[i] + 0.006 * grain.values[i]
                    - 0.022 * pits.values[i]
                    - 0.02 * crack(i)
            })
            .collect(),
    };
    Surface::new(
        height,
        5.,
        |i| {
            let v = 0.80 + 0.09 * cloud.values[i] + 0.07 * stain.values[i] + 0.05 * grain.values[i]
                - 0.16 * pits.values[i]
                - 0.25 * crack(i);
            tone(v, [1.005, 1., 0.985])
        },
        |i| 0.88 + 0.08 * stain.values[i],
    )
}

pub(super) fn plaster(side: usize) -> Surface {
    // Trowelled on: broad overlapping strokes, each with a soft ridge.
    let a = fbm(side, [3, 4], 4, 0.45, 221);
    let b = fbm(side, [4, 3], 4, 0.45, 222);
    let strokes = ridges(side, [4, 6], 3, 0.45, 223).bent(&a, &b, 0.09);
    let grain = fbm(side, [90, 90], 3, 0.6, 224);
    let height = strokes
        .clone()
        .with(&a, |s, a| s * 0.05 + a * 0.03)
        .with(&grain, |h, g| h + 0.005 * g);
    Surface::new(
        height,
        3.,
        |i| {
            let v = 0.93
                + 0.05 * b.values[i]
                + 0.05 * (strokes.values[i] - 0.3)
                + 0.03 * grain.values[i];
            tone(v, [1.003, 1., 0.985])
        },
        |_| 0.93,
    )
}

/// Stones pressed into a dark binder.
fn aggregate(side: usize, n: u32, seed: u32) -> (Field, Field) {
    let stones = cells(side, [n, n], 1., seed);
    let small = cells(side, [n * 2, n * 2], 1., seed + 1);
    let mut up = Field::flat(side, 0.);
    let mut tint = Field::flat(side, 0.);
    for i in 0..side * side {
        let big = stones.id.values[i];
        let a = f32::from(big > 0.35) * smooth(0.02, 0.2, stones.edge.values[i]);
        let b = f32::from(small.id.values[i] > 0.3) * smooth(0.02, 0.22, small.edge.values[i]);
        up.values[i] = a.max(b * 0.6);
        tint.values[i] = if a > b * 0.6 { big } else { small.id.values[i] };
    }
    (up, tint)
}

pub(super) fn asphalt(side: usize) -> Surface {
    let (up, id) = aggregate(side, 150, 231);
    let cloud = fbm(side, [3, 3], 5, 0.55, 234);
    let grain = fbm(side, [100, 100], 2, 0.7, 235);
    let height = up.clone().with(&grain, |u, g| u * 0.011 + g * 0.004);
    Surface::new(
        height,
        9.,
        |i| {
            let light = id.values[i].powi(6);
            let v = 0.33
                + 0.12 * up.values[i] * id.values[i]
                + 0.34 * light * up.values[i]
                + 0.05 * cloud.values[i]
                + 0.05 * grain.values[i];
            tone(v, [1., 1., 1.01])
        },
        |i| 0.92 - 0.12 * up.values[i],
    )
}

/// Small setts in a running bond.
pub(super) fn pavement(side: usize) -> Surface {
    let laid = lay(
        side,
        &Courses {
            across: 10,
            rows: 20,
            shift: 0.5,
            studs: 10.,
            ragged: 0.012,
            seed: 241,
        },
    );
    let slab = laid.edge.clone().map(|e| smooth(0.016, 0.045, e));
    let (up, id) = aggregate(side, 120, 245);
    let cloud = fbm(side, [4, 4], 5, 0.6, 248);
    let height = Field {
        side,
        values: (0..side * side)
            .map(|i| {
                slab.values[i] * (0.035 + 0.012 * laid.id.values[i])
                    + 0.007 * up.values[i]
                    + 0.012 * cloud.values[i]
            })
            .collect(),
    };
    Surface::new(
        height,
        6.,
        |i| {
            let v = 0.68
                + 0.16 * laid.id.values[i]
                + 0.10 * cloud.values[i]
                + 0.09 * (id.values[i] - 0.5) * up.values[i];
            tone(mix(0.36, v, slab.values[i]), [1.005, 1., 0.98])
        },
        |_| 0.92,
    )
}

pub(super) fn ceramic_tiles(side: usize) -> Surface {
    let laid = lay(
        side,
        &Courses {
            across: 8,
            rows: 8,
            shift: 0.,
            studs: 8.,
            ragged: 0.,
            seed: 251,
        },
    );
    let tile = laid.edge.clone().map(|e| smooth(0.022, 0.034, e));
    let round = laid.edge.clone().map(|e| {
        let t = ((e - 0.022) / 0.06).clamp(0., 1.);
        (1. - (1. - t) * (1. - t)).sqrt()
    });
    let wave = fbm(side, [12, 12], 3, 0.45, 254);
    let grout = fbm(side, [110, 110], 2, 0.7, 255);
    let height = Field {
        side,
        values: (0..side * side)
            .map(|i| {
                round.values[i] * 0.034
                    + 0.006 * wave.values[i]
                    + 0.004 * grout.values[i] * (1. - tile.values[i])
            })
            .collect(),
    };
    Surface::new(
        height,
        6.,
        |i| {
            let glaze = 0.93 + 0.05 * (laid.id.values[i] - 0.5) + 0.02 * wave.values[i];
            let v = mix(0.56 + 0.1 * grout.values[i], glaze, tile.values[i]);
            tone(v, [1., 1., 0.995])
        },
        |i| mix(0.92, 0.10, tile.values[i]),
    )
}

pub(super) fn clay_roof_tiles(side: usize) -> Surface {
    const ACROSS: f32 = 8.;
    const ROWS: f32 = 5.;
    let grain = fbm(side, [90, 90], 3, 0.6, 261);
    let moss = fbm(side, [4, 4], 5, 0.6, 262);
    let wobble = fbm(side, [20, 20], 3, 0.5, 263);
    let mut height = Field::flat(side, 0.);
    let mut id = Field::flat(side, 0.);
    let mut lip = Field::flat(side, 0.);
    for y in 0..side {
        for x in 0..side {
            let i = y * side + x;
            let at = |c: usize| (c as f32 + 0.5) / side as f32;
            let u = at(x) * ACROSS;
            let column = u.floor();
            let fu = u - column;
            // The front edge of a tile curves with its back, and no two lie
            // quite in line.
            let hang = 0.16 * (1. - ((fu - 0.5) / 0.36).powi(2)).max(0.);
            let slip = 0.07 * unit(hash((column as i32).rem_euclid(8) as u32, 9, 265));
            let v = at(y) * ROWS - hang - slip + 0.02 * wobble.values[i];
            let row = v.floor();
            let fv = v - row;
            // A round tile over the trough between its neighbours, each row
            // resting on the one below it.
            let over = 1. - ((fu - 0.5) / 0.36).powi(2);
            let (shape, cover) = match over > 0. {
                true => (0.30 * over.sqrt() + 0.10, 1),
                false => (0.10 * ((fu - 0.5).abs() * 2. - 0.72) / 0.28, 0),
            };
            height.values[i] = shape + 0.15 * fv * (1. - smooth(0.965, 1., fv));
            lip.values[i] = smooth(0.86, 0.96, fv) + (1. - smooth(0., 0.05, fv));
            id.values[i] = unit(hash(
                (column as i32).rem_euclid(ACROSS as i32) as u32 * 2 + cover,
                (row as i32).rem_euclid(ROWS as i32) as u32,
                264,
            ));
        }
    }
    let height = height.with(&grain, |h, g| h + 0.006 * g);
    Surface::new(
        height,
        2.2,
        |i| {
            let v = 0.66 + 0.22 * id.values[i] + 0.09 * grain.values[i]
                - 0.12 * smooth(0.15, 0.7, moss.values[i])
                - 0.08 * lip.values[i];
            tone(v, [1.03, 0.98, 0.94])
        },
        |i| 0.80 + 0.1 * smooth(0., 0.6, moss.values[i]),
    )
}

pub(super) fn roof_shingles(side: usize) -> Surface {
    const ROWS: f32 = 10.;
    const ACROSS: f32 = 8.;
    let grit = fbm(side, [140, 140], 2, 0.8, 271);
    let fleck = specks(side, [130, 130], 1., 272);
    let worn = fbm(side, [4, 4], 4, 0.55, 273);
    let ragged = fbm(side, [50, 50], 3, 0.6, 274);
    let mut height = Field::flat(side, 0.);
    let mut id = Field::flat(side, 0.);
    let mut gap = Field::flat(side, 0.);
    for y in 0..side {
        for x in 0..side {
            let i = y * side + x;
            let at = |c: usize| (c as f32 + 0.5) / side as f32;
            let v = at(y) * ROWS + 0.05 * ragged.values[i];
            let row = v.floor();
            let r = (row as i32).rem_euclid(ROWS as i32) as u32;
            let u = at(x) * ACROSS + unit(hash(r, 3, 275)) + 0.02 * ragged.values[i];
            let (tab, fu, fv) = (u.floor(), u - u.floor(), v - row);
            let h = hash((tab as i32).rem_euclid(ACROSS as i32) as u32, r, 276);
            id.values[i] = unit(h);
            // The slit between two tabs, and the step down to the next row.
            let slit = 1. - smooth(0.012, 0.035, fu.min(1. - fu));
            let drop = smooth(0.95, 0.985, fv);
            gap.values[i] = slit.max(drop);
            height.values[i] =
                (0.03 + 0.05 * fv + 0.02 * unit(h.rotate_left(9))) * (1. - gap.values[i]);
        }
    }
    let height = height.with(&grit, |h, g| h + 0.009 * g);
    Surface::new(
        height,
        6.,
        |i| {
            let v = 0.50
                + 0.22 * id.values[i]
                + 0.20 * (fleck.id.values[i] - 0.5)
                + 0.08 * grit.values[i]
                + 0.08 * worn.values[i];
            tone(v * (1. - 0.6 * gap.values[i]), [1.01, 1., 0.985])
        },
        |_| 0.95,
    )
}

pub(super) fn glass(side: usize) -> Surface {
    let wave = fbm(side, [3, 3], 3, 0.4, 281);
    Surface::new(
        wave.map(|w| w * 0.035),
        0.,
        |_| [0.97, 0.985, 0.99],
        |_| 0.04,
    )
}
