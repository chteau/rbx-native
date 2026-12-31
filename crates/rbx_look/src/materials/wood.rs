//! Sawn wood.

use super::stone::tone;
use super::Surface;
use crate::noise::{fbm, hash, mix, smooth, unit, Field};

/// The face of a board: its rings, cut lengthwise.
struct Grain {
    /// 0 pale early wood, 1 the dark line at the end of a year.
    ring: Field,
    fibre: Field,
    pore: Field,
}

/// `knots` are where branches grew, in tiles, with how far each bends the
/// rings round it.
fn grain(side: usize, years: f32, knots: &[[f32; 3]], seed: u32) -> Grain {
    let sway = fbm(side, [1, 3], 5, 0.40, seed);
    let dark = fbm(side, [2, 9], 3, 0.5, seed + 4);
    let fine = fbm(side, [3, 24], 3, 0.5, seed + 1);
    let ring = Field::of(side, |x, y| {
        let mut at = y * years;
        for &[kx, ky, size] in knots {
            let near = |a: f32, b: f32| {
                let d = (a - b).abs();
                d.min(1. - d)
            };
            let (dx, dy) = (near(x, kx) / 0.10, near(y, ky) / 0.026);
            at += size * (-(dx * dx + dy * dy).sqrt()).exp();
        }
        at
    })
    .with(&sway, |a, s| a + 4.2 * s)
    .with(&fine, |a, f| a + 0.30 * f)
    .map(|a| {
        let t = a - a.floor();
        smooth(0.35, 0.86, t) * (1. - smooth(0.90, 1., t))
    })
    // Some years were better than others.
    .with(&dark, |r, d| r * (0.72 + 0.9 * d).clamp(0.2, 1.));
    Grain {
        ring,
        fibre: fbm(side, [5, 170], 3, 0.6, seed + 2),
        pore: fbm(side, [14, 230], 2, 0.6, seed + 3),
    }
}

impl Grain {
    fn height(&self, i: usize) -> f32 {
        0.008 * self.fibre.values[i] - 0.007 * self.ring.values[i] - 0.010 * self.pores(i)
    }

    fn pores(&self, i: usize) -> f32 {
        smooth(0.28, 0.6, self.pore.values[i])
    }

    fn color(&self, i: usize) -> [f32; 3] {
        let ring = self.ring.values[i];
        let v = 0.90 - 0.30 * ring + 0.13 * self.fibre.values[i] - 0.22 * self.pores(i);
        tone(v, [1.02, 0.97 - 0.05 * ring, 0.89 - 0.11 * ring])
    }
}

const KNOTS: [[f32; 3]; 3] = [[0.23, 0.31, 5.2], [0.71, 0.66, 4.1], [0.52, 0.05, 3.0]];

pub(super) fn wood(side: usize) -> Surface {
    let grain = grain(side, 26., &KNOTS, 301);
    let cloud = fbm(side, [2, 4], 4, 0.5, 309);
    let height = Field {
        side,
        values: (0..side * side).map(|i| grain.height(i)).collect(),
    };
    Surface::new(
        height,
        9.,
        |i| grain.color(i).map(|c| c * (1. + 0.09 * cloud.values[i])),
        |i| 0.58 + 0.16 * grain.ring.values[i] + 0.1 * grain.fibre.values[i],
    )
}

pub(super) fn planks(side: usize) -> Surface {
    const BOARDS: usize = 8;
    /// Each board's own share of the one sheet of grain below, which covers
    /// more ground than a board does.
    const SPREAD: f32 = 0.55;
    let sheet = grain(side, 30., &KNOTS, 321);
    let ragged = fbm(side, [30, 30], 3, 0.5, 329);
    let wear = fbm(side, [3, 5], 5, 0.6, 330);
    let studs = 8. / side as f32;
    let mut height = Field::flat(side, 0.);
    let mut color = vec![[0.; 3]; side * side];
    let mut rough = Field::flat(side, 0.);
    for y in 0..side {
        for x in 0..side {
            let i = y * side + x;
            let tall = side as f32 / BOARDS as f32;
            let v = (y as f32 + 0.5) / tall;
            let board = (v as usize).min(BOARDS - 1);
            let h = hash(board as u32, 5, 331);
            // One joint in every board, never in line with the next one's.
            let joint = (board as f32 * 0.382 + 0.21).fract();
            let along = ((x as f32 + 0.5) / side as f32 + 1. - joint).fract();
            let end = along.min(1. - along) * 8.;
            let fv = v - board as f32;
            let edge = (fv.min(1. - fv) * tall * studs).min(end) + 0.007 * ragged.values[i];
            // Read as far along the sheet but from a strip of its own.
            let from = unit(h) + fv * SPREAD / BOARDS as f32;
            let sy = ((from * side as f32) as usize) % side;
            let sx = (x + (unit(h.rotate_left(11)) * side as f32) as usize) % side;
            let s = sy * side + sx;
            let on = smooth(0.012, 0.045, edge);
            let nail = {
                let across = (fv - 0.25).abs().min((fv - 0.75).abs()) * tall * studs;
                let d = (across * across + (end - 0.16).powi(2)).sqrt();
                1. - smooth(0.022, 0.036, d)
            };
            height.values[i] =
                on * 0.07 + sheet.height(s) + 0.012 * unit(h.rotate_left(17)) - 0.02 * nail;
            let shade = 0.80 + 0.28 * unit(h.rotate_left(5)) + 0.10 * wear.values[i];
            // Quieter than a single face of wood: the boards are the pattern.
            let wood = sheet.color(s).map(|c| 0.80 + (c - 0.80) * 0.62);
            let hue = unit(h.rotate_left(23)) - 0.5;
            let tint = [1. + 0.03 * hue, 1., 1. - 0.08 * hue];
            color[i] = std::array::from_fn(|c| {
                mix(0.14, wood[c] * shade * tint[c], on) * (1. - 0.6 * nail)
            });
            rough.values[i] = mix(0.95, 0.66 + 0.14 * sheet.ring.values[s], on);
        }
    }
    Surface::new(height, 5., |i| color[i], |i| rough.values[i])
}
