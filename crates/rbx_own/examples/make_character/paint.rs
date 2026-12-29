//! The picture laid over the parts' own colours. Where it is clear the
//! colour of the part shows, so a character can be recoloured; the soft
//! shade in the folds, the white sleeves and shoes and the face are painted.

use glam::{Vec2, Vec3};

use crate::body::{down_the_arm, HEAD, HEM, SLEEVE};
use crate::face::{BROW, EYE, EYE_HALF, MOUTH};
use crate::sdf::{normal, openness, smooth};
use crate::skin::{Piece, PICTURE};

type Paint = [f32; 4];

const SHADE: Vec3 = Vec3::new(0.10, 0.06, 0.12);
const CLEAR: Paint = [SHADE.x, SHADE.y, SHADE.z, 0.];
const WHITE: Vec3 = Vec3::new(0.955, 0.945, 0.925);
const DARK: Vec3 = Vec3::new(0.125, 0.10, 0.135);

fn over(under: Paint, color: Vec3, alpha: f32) -> Paint {
    let a = alpha + under[3] * (1. - alpha);
    if a < 1e-4 {
        return [color.x, color.y, color.z, 0.];
    }
    let below = Vec3::new(under[0], under[1], under[2]) * under[3] * (1. - alpha);
    let c = (color * alpha + below) / a;
    [c.x, c.y, c.z, a]
}

/// 1 within `half` of zero, with a soft edge.
fn line(x: f32, half: f32) -> f32 {
    smooth(half + 0.012, half - 0.004, x.abs())
}

fn ribs(turn: f32, many: f32) -> f32 {
    0.5 + 0.5 * (turn * many).sin()
}

fn vest(p: Vec3) -> Paint {
    let turn = p.x.atan2(-p.z);
    let front = smooth(-0.1, -0.25, p.z);
    // The band at the hip, ribbed.
    let band = smooth(HEM + 0.015, HEM - 0.01, p.y);
    let mut c = over(CLEAR, SHADE, band * (0.12 + 0.16 * ribs(turn, 46.)));
    // The zip and its tape.
    let zip = front * smooth(3.86, 3.82, p.y);
    c = over(c, SHADE, 0.35 * zip * line(p.x, 0.05));
    c = over(c, WHITE, zip * line(p.x, 0.02));
    // Two slanted pockets.
    let q = Vec2::new(p.x.abs() - 0.43, p.y - 2.56);
    let slant = q.x * 0.92 + q.y * 0.38;
    let along = q.y * 0.92 - q.x * 0.38;
    let pocket = front * smooth(0.2, 0.18, along.abs());
    c = over(c, SHADE, 0.5 * pocket * line(slant, 0.012));
    over(c, WHITE, 0.22 * pocket * line(slant - 0.04, 0.001))
}

fn trousers(p: Vec3, n: Vec3) -> Paint {
    let cuff = smooth(0.545, 0.52, p.y);
    let turn = (p.x - 0.47).atan2(-(p.z - 0.05));
    let c = over(CLEAR, SHADE, cuff * (0.14 + 0.16 * ribs(turn, 22.)));
    // The seam down the outside.
    let outer = smooth(0.3, 0.6, n.x) * (1. - cuff);
    over(c, SHADE, 0.28 * outer * line(p.z - 0.02, 0.006))
}

fn shoe(p: Vec3, n: Vec3) -> Paint {
    let sock = smooth(0.445, 0.455, p.y);
    let mut c = over(CLEAR, WHITE, 1.);
    // The heel and a stripe on the sides show the trousers' own colour, so
    // the shoes go with whatever is worn.
    let up = smooth(0.17, 0.185, p.y);
    let heel = smooth(0.17, 0.2, p.z) * up * smooth(0.36, 0.345, p.y);
    let q = p.z + 0.10 + (p.y - 0.25) * 0.55;
    let side = smooth(0.5, 0.75, n.x.abs());
    let stripe = line(q, 0.04) * up * smooth(0.35, 0.33, p.y) * side;
    c[3] *= 1. - 0.92 * heel.max(stripe) * (1. - sock);
    // The sole's edge and tread, and the laces.
    c = over(c, SHADE, 0.42 * line(p.y - 0.165, 0.006) * (1. - sock));
    c = over(c, SHADE, 0.35 * smooth(0.02, 0., p.y));
    let top = smooth(0.2, 0.5, n.y - n.z * 0.6) * up * (1. - sock);
    let tongue = smooth(0.105, 0.09, (p.x - 0.485).abs()) * top;
    let laces = [-0.34f32, -0.27, -0.2, -0.13].map(|z| line(p.z - z, 0.014));
    c = over(
        c,
        SHADE,
        0.45 * tongue * laces.into_iter().fold(0., f32::max),
    );
    over(c, Vec3::new(0.90, 0.89, 0.88), sock * 0.6)
}

fn arm(p: Vec3) -> Paint {
    let t = down_the_arm(p);
    let sleeve = smooth(SLEEVE + 0.012, SLEEVE + 0.004, t);
    let c = over(CLEAR, WHITE, sleeve);
    over(c, SHADE, 0.22 * sleeve * line(t - SLEEVE + 0.055, 0.004))
}

/// Cheeks a little pink.
fn head(p: Vec3) -> Paint {
    let q = p - HEAD;
    let far = Vec2::new((q.x.abs() - 0.355) / 0.115, (q.y + 0.155) / 0.07).length();
    let pink = 0.24 * smooth(0., -0.2, q.z) * smooth(1., 0.25, far);
    over(CLEAR, Vec3::new(0.93, 0.33, 0.30), pink)
}

fn own(piece: Piece, p: Vec3, n: Vec3) -> Paint {
    match piece {
        Piece::Vest => vest(p),
        Piece::Trousers => trousers(p, n),
        Piece::Shoe => shoe(p, n),
        Piece::Arm => arm(p),
        Piece::Head => head(p),
        Piece::Hair => CLEAR,
    }
}

/// What lies close enough to keep light off `piece` in every pose.
fn shaded_by(piece: Piece) -> &'static [Piece] {
    match piece {
        Piece::Vest => &[Piece::Vest],
        Piece::Trousers => &[Piece::Trousers, Piece::Vest],
        Piece::Shoe => &[Piece::Shoe, Piece::Trousers],
        Piece::Arm => &[Piece::Arm],
        Piece::Head => &[Piece::Head, Piece::Hair, Piece::Vest],
        Piece::Hair => &[Piece::Hair],
    }
}

fn texel(piece: Piece, x: u32, y: u32) -> Paint {
    let (turn, down) = piece.at_pixel(x, y);
    let Some(p) = piece.seen(turn, down) else {
        return CLEAR;
    };
    let n = normal(piece.shape(), p);
    let near = shaded_by(piece);
    let all = |q: Vec3| near.iter().map(|o| o.shape()(q)).fold(f32::MAX, f32::min);
    let shade = smooth(0.9, 0.15, openness(&all, p, n));
    let strength = if piece == Piece::Head { 0.38 } else { 0.62 };
    over(own(piece, p, n), SHADE, shade * strength)
}

fn eye(u: f32, v: f32) -> Paint {
    let p = Vec2::new(u * 2. - 1., v * 2. - 1.);
    let iris = Vec3::new(0.40, 0.25, 0.20);
    let glow = smooth(0.9, 0.2, (p - Vec2::new(0., 0.62)).length());
    let c = over(CLEAR, DARK.lerp(iris, 0.75 * glow), 1.);
    // Light from the upper left as seen from the front, where +X is on the
    // left, the same on both eyes.
    let round = |at: Vec2, r: f32| {
        let q = (p - at) * EYE_HALF / EYE_HALF.x;
        smooth(r + 0.07, r - 0.05, q.length())
    };
    let c = over(c, Vec3::ONE, round(Vec2::new(0.3, -0.42), 0.36));
    over(c, Vec3::ONE, 0.7 * round(Vec2::new(-0.32, 0.38), 0.15))
}

fn mouth(u: f32, v: f32) -> Paint {
    let inside = Vec3::new(0.36, 0.09, 0.12);
    let tongue = Vec3::new(0.90, 0.40, 0.40);
    let t = u * 2. - 1.;
    let bump = smooth(0.66, 0.72, v - 0.22 * t * t);
    let c = inside.lerp(tongue, bump * smooth(0.85, 0.6, t.abs()));
    let lip = smooth(0.12, 0.04, v).max(smooth(0.95, 0.99, v));
    let c = c.lerp(DARK, lip);
    [c.x, c.y, c.z, 1.]
}

fn brow(_: f32, _: f32) -> Paint {
    [0.20, 0.13, 0.11, 1.]
}

/// The whole picture, as rows of 8-bit sRGB and alpha.
pub fn picture() -> Vec<u8> {
    const THREADS: usize = 3;
    let rows: Vec<(Piece, u32)> = (Piece::ALL.into_iter())
        .flat_map(|piece| {
            let [_, y, _, h] = piece.tile();
            (y..y + h).map(move |row| (piece, row))
        })
        .collect();
    let paint = |&(piece, y): &(Piece, u32)| {
        let [x, _, w, _] = piece.tile();
        let row: Vec<Paint> = (x..x + w).map(|x| texel(piece, x, y)).collect();
        ((y * PICTURE + x) as usize, row)
    };
    let share = |k: usize| -> Vec<(usize, Vec<Paint>)> {
        rows.iter().skip(k).step_by(THREADS).map(paint).collect()
    };
    let done: Vec<_> = std::thread::scope(|scope| {
        let share = &share;
        let workers: Vec<_> = (0..THREADS)
            .map(|k| scope.spawn(move || share(k)))
            .collect();
        let done = workers.into_iter().flat_map(|w| w.join().unwrap());
        done.collect()
    });
    let mut pixels = vec![CLEAR; (PICTURE * PICTURE) as usize];
    for (start, row) in done {
        pixels[start..start + row.len()].copy_from_slice(&row);
    }
    type Swatch = ([u32; 4], fn(f32, f32) -> Paint);
    let swatches: [Swatch; 3] = [(EYE, eye), (MOUTH, mouth), (BROW, brow)];
    for ([left, top, w, h], color) in swatches {
        for y in 0..h {
            for x in 0..w {
                let at = |i: u32, n: u32| ((i as f32 - 1.5) / (n as f32 - 4.)).clamp(0., 1.);
                pixels[((top + y) * PICTURE + left + x) as usize] = color(at(x, w), at(y, h));
            }
        }
    }
    (pixels.iter().flatten())
        .map(|c| (c.clamp(0., 1.) * 255.).round() as u8)
        .collect()
}
