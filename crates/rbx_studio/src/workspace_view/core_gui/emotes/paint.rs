//! The wheel's and the notice's own drawing: what GPUI's boxes can't do
//! (sectors, seams fading out, the lit arc, the tipped alert icon).

use std::f32::consts::{PI, TAU};

use gpui_kit::*;

use super::{INNER, SECTOR, SLOTS};

/// The hover glow fades out by here; the lit arc sits inside the disc.
const GLOW_END: f32 = 186.;
const GLOW_ALPHA: f32 = 0.41;
const ARC_AT: f32 = 84.;
const ARC_WIDTH: f32 = 4.;
/// The lines between slots: solid to `SEAM_SOLID`, gone by `SEAM_END`.
const SEAM_SOLID: f32 = 118.;
const SEAM_END: f32 = 197.;
const SEAM_ALPHA: f32 = 0.67;

/// A point `r` out from `centre` at `angle` clockwise from the top.
fn polar(centre: Point<Pixels>, r: f32, angle: f32) -> Point<Pixels> {
    point(
        centre.x + px(r * angle.sin()),
        centre.y - px(r * angle.cos()),
    )
}

/// The ring between `r0` and `r1` across `from..to`.
fn band(window: &mut Window, c: Point<Pixels>, r0: f32, r1: f32, from: f32, to: f32, colour: Rgba) {
    const STEPS: usize = 16;
    let mut points = Vec::with_capacity(STEPS * 2 + 2);
    for i in 0..=STEPS {
        points.push(polar(c, r1, from + (to - from) * i as f32 / STEPS as f32));
    }
    for i in (0..=STEPS).rev() {
        points.push(polar(c, r0, from + (to - from) * i as f32 / STEPS as f32));
    }
    let mut builder = PathBuilder::fill();
    builder.add_polygon(&points, true);
    if let Ok(path) = builder.build() {
        window.paint_path(path, colour);
    }
}

pub(super) fn white(alpha: f32) -> Rgba {
    Rgba {
        r: 1.,
        g: 1.,
        b: 1.,
        a: alpha,
    }
}

fn line(window: &mut Window, from: Point<Pixels>, to: Point<Pixels>, width: f32, colour: Rgba) {
    let mut builder = PathBuilder::stroke(px(width));
    builder.add_polygon(&[from, to], false);
    if let Ok(path) = builder.build() {
        window.paint_path(path, colour);
    }
}

/// The seams between slots, and the hovered slot's glow and arc.
pub(super) fn paint_wheel(window: &mut Window, bounds: Bounds<Pixels>, hover: Option<u8>) {
    let c = bounds.center();
    if let Some(slot) = hover {
        let mid = f32::from(slot - 1) * SECTOR;
        let (from, to) = (mid - SECTOR / 2., mid + SECTOR / 2.);
        // No radial gradient here: thin bands, each a step fainter.
        const BANDS: usize = 24;
        let step = (GLOW_END - INNER) / BANDS as f32;
        for i in 0..BANDS {
            let r0 = INNER + step * i as f32;
            let alpha = GLOW_ALPHA * (1. - (i as f32 + 0.5) / BANDS as f32);
            band(window, c, r0, r0 + step, from, to, white(alpha));
        }
    }
    // The disc goes over the glow's inner edge, the arc over the disc.
    let disc = Bounds::centered_at(c, size(px(INNER * 2.), px(INNER * 2.)));
    window.paint_quad(fill(disc, rgb(0x17181b)).corner_radii(px(INNER)));
    if let Some(slot) = hover {
        let mid = f32::from(slot - 1) * SECTOR;
        let half = SECTOR / 2.;
        let points: Vec<_> = (0..=24)
            .map(|i| polar(c, ARC_AT, mid - half + SECTOR * i as f32 / 24.))
            .collect();
        let mut builder = PathBuilder::stroke(px(ARC_WIDTH));
        builder.add_polygon(&points, false);
        if let Ok(path) = builder.build() {
            window.paint_path(path, white(1.));
        }
        // Round caps.
        for end in [mid - half, mid + half] {
            let at = polar(c, ARC_AT, end);
            let cap = Bounds::centered_at(at, size(px(ARC_WIDTH), px(ARC_WIDTH)));
            window.paint_quad(fill(cap, white(1.)).corner_radii(px(ARC_WIDTH / 2.)));
        }
    }
    for k in 0..SLOTS {
        let angle = SECTOR / 2. + f32::from(k) * SECTOR;
        line(
            window,
            polar(c, INNER, angle),
            polar(c, SEAM_SOLID, angle),
            1.,
            white(SEAM_ALPHA),
        );
        const FADE: usize = 12;
        let step = (SEAM_END - SEAM_SOLID) / FADE as f32;
        for i in 0..FADE {
            let r0 = SEAM_SOLID + step * i as f32;
            let alpha = SEAM_ALPHA * (1. - (i as f32 + 0.5) / FADE as f32);
            line(
                window,
                polar(c, r0, angle),
                polar(c, r0 + step, angle),
                1.,
                white(alpha),
            );
        }
    }
}

/// The notice's icon: a white rounded square tipped back a little, a black
/// `!` on it.
pub(super) fn paint_alert(window: &mut Window, bounds: Bounds<Pixels>) {
    let c = bounds.center();
    let tilt = -12f32.to_radians();
    let turn = |x: f32, y: f32| {
        let (s, k) = tilt.sin_cos();
        point(c.x + px(x * k - y * s), c.y + px(x * s + y * k))
    };
    let rounded = |half: f32, radius: f32| {
        let mut points = Vec::new();
        for (cx, cy, start) in [
            (half - radius, -half + radius, -PI / 2.),
            (half - radius, half - radius, 0.),
            (-half + radius, half - radius, PI / 2.),
            (-half + radius, -half + radius, PI),
        ] {
            for i in 0..=6 {
                let a = start + PI / 2. * i as f32 / 6.;
                points.push(turn(cx + radius * a.cos(), cy + radius * a.sin()));
            }
        }
        points
    };
    let shape = |window: &mut Window, points: Vec<Point<Pixels>>, colour: Rgba| {
        let mut builder = PathBuilder::fill();
        builder.add_polygon(&points, true);
        if let Ok(path) = builder.build() {
            window.paint_path(path, colour);
        }
    };
    shape(window, rounded(13., 3.), white(1.));
    let black = rgb(0x000000);
    shape(
        window,
        vec![
            turn(-1.6, -7.),
            turn(1.6, -7.),
            turn(1.1, 2.5),
            turn(-1.1, 2.5),
        ],
        black,
    );
    shape(
        window,
        (0..12)
            .map(|i| {
                let a = TAU * i as f32 / 12.;
                turn(1.8 * a.cos(), 6. + 1.8 * a.sin())
            })
            .collect(),
        black,
    );
}
