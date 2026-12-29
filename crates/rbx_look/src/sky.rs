//! Our own daytime sky: six panels worked out by `examples/bake_sky`, and a
//! sun and a moon drawn here.

use crate::noise::{fbm, hash, mix, smooth, unit};
use crate::Pixels;

/// One panel of the sky, named as a `Sky`'s own properties are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Rt,
    Lf,
    Up,
    Dn,
    Bk,
    Ft,
}

impl Side {
    pub const ALL: [Side; 6] = [Side::Rt, Side::Lf, Side::Up, Side::Dn, Side::Bk, Side::Ft];

    pub fn name(self) -> &'static str {
        match self {
            Side::Rt => "rt",
            Side::Lf => "lf",
            Side::Up => "up",
            Side::Dn => "dn",
            Side::Bk => "bk",
            Side::Ft => "ft",
        }
    }

    /// Where a point of the panel lies from the eye, a unit vector; `x` and
    /// `y` run from -1 to 1, right and down. How Roblox hangs each panel, so
    /// that ours could be a place's own `Sky` too.
    pub fn toward(self, x: f32, y: f32) -> [f32; 3] {
        let raw = match self {
            Side::Rt => [-1., -y, -x],
            Side::Lf => [1., -y, x],
            Side::Up => [-y, 1., -x],
            Side::Dn => [y, -1., -x],
            Side::Bk => [-x, -y, 1.],
            Side::Ft => [x, -y, -1.],
        };
        let length = (x * x + y * y + 1.).sqrt();
        raw.map(|c| c / length)
    }
}

macro_rules! panel {
    ($name:literal) => {
        include_bytes!(concat!("../sky/", $name, ".jpg"))
    };
}

impl Side {
    /// The panel as it ships, a JPEG.
    pub fn jpeg(self) -> &'static [u8] {
        match self {
            Side::Rt => panel!("rt"),
            Side::Lf => panel!("lf"),
            Side::Up => panel!("up"),
            Side::Dn => panel!("dn"),
            Side::Bk => panel!("bk"),
            Side::Ft => panel!("ft"),
        }
    }

    /// Where the panel answers under `rbxasset://`.
    pub fn path(self) -> String {
        format!("{}sky/{}", crate::PREFIX, self.name())
    }
}

/// Where the sun's and the moon's pictures answer under `rbxasset://`.
pub const SUN: &str = "rbxnative/sky/sun";
pub const MOON: &str = "rbxnative/sky/moon";

pub(crate) fn has(name: &str) -> bool {
    matches!(name, "sun" | "moon") || Side::ALL.iter().any(|side| side.name() == name)
}

/// The picture called `name` (`up`, `sun`, ...), a panel no wider than
/// `side`.
pub(crate) fn picture(name: &str, side: u32) -> Option<Pixels> {
    match name {
        "sun" => Some(sun()),
        "moon" => Some(moon()),
        _ => panel(Side::ALL.into_iter().find(|s| s.name() == name)?, side),
    }
}

/// How wide the panels ship.
const PANEL: u32 = 1024;

fn panel(panel: Side, side: u32) -> Option<Pixels> {
    let decoded = image::load_from_memory_with_format(panel.jpeg(), image::ImageFormat::Jpeg);
    let mut picture = decoded.ok()?.to_rgba8();
    // The ground side is one slow slope, which a JPEG only makes steps of; it
    // ships small and is drawn out again with the steps broken up.
    if panel == Side::Dn {
        return Some(slope(&picture, side.min(PANEL)));
    }
    while picture.width() > side.max(1) {
        let half = picture.width() / 2;
        picture = image::imageops::thumbnail(&picture, half, half);
    }
    Some(Pixels {
        width: picture.width(),
        height: picture.height(),
        rgba: picture.into_raw(),
    })
}

/// `small` stretched to `side`, with grain in place of the steps between one
/// value and the next.
fn slope(small: &image::RgbaImage, side: u32) -> Pixels {
    let last = small.width() - 1;
    let at = |i: u32| {
        let f = ((i as f32 + 0.5) / side as f32 * small.width() as f32 - 0.5).max(0.);
        (f as u32, (f as u32 + 1).min(last), f.fract())
    };
    let raw = small.as_raw();
    let mut rgba = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        let (top, low, down) = at(y);
        for x in 0..side {
            let (left, right, across) = at(x);
            let grain = unit(hash(x, y, 77));
            for c in 0..3 {
                let of =
                    |x: u32, y: u32| f32::from(raw[((y * small.width() + x) * 4 + c) as usize]);
                let v = mix(
                    mix(of(left, top), of(right, top), across),
                    mix(of(left, low), of(right, low), across),
                    down,
                );
                rgba.push((v + grain) as u8);
            }
            rgba.push(u8::MAX);
        }
    }
    Pixels::square(side as usize, rgba)
}

/// The sun and the moon are added to the sky behind them, so black is
/// nothing. `light` is given where a point is, -1 to 1 right and down.
fn body(side: usize, light: impl Fn(f32, f32) -> [f32; 3]) -> Pixels {
    let at = |i: usize| (i as f32 + 0.5) / side as f32 * 2. - 1.;
    let mut rgba = Vec::with_capacity(side * side * 4);
    for y in 0..side {
        for x in 0..side {
            let bytes = light(at(x), at(y)).map(|c| (c.clamp(0., 1.) * 255.).round() as u8);
            rgba.extend([bytes[0], bytes[1], bytes[2], u8::MAX]);
        }
    }
    Pixels::square(side, rgba)
}

/// A small white disc in a wide soft glow that is gone by the edge.
fn sun() -> Pixels {
    body(256, |x, y| {
        let from = (x * x + y * y).sqrt();
        let disc = 1. - smooth(0.13, 0.17, from);
        let out = (1. - from).max(0.);
        let glow = 0.55 * (-(from / 0.17).powi(2) * 0.30).exp() + 0.42 * out.powf(2.6);
        let light = glow * smooth(0., 0.25, out);
        [
            disc + light,
            disc * 0.985 + light * 0.93,
            disc * 0.94 + light * 0.76,
        ]
    })
}

/// A full moon: a grey ball with dark seas and a few bright young craters.
fn moon() -> Pixels {
    const SIDE: usize = 256;
    let seas = fbm(SIDE, [3, 3], 5, 0.5, 901);
    let rough = fbm(SIDE, [14, 14], 4, 0.6, 902);
    let craters = [
        [-0.10, 0.58, 0.050],
        [-0.38, 0.05, 0.036],
        [0.30, -0.42, 0.030],
        [0.44, 0.30, 0.040],
        [-0.22, -0.38, 0.026],
        [0.12, 0.22, 0.022],
    ];
    body(SIDE, |x, y| {
        const RADIUS: f32 = 0.62;
        let (u, v) = (x / RADIUS, y / RADIUS);
        let from = (u * u + v * v).sqrt();
        let edge = 1. - smooth(0.97, 1., from);
        let glow = 0.05 * (1. - (x * x + y * y).sqrt()).max(0.).powi(2);
        if edge <= 0. {
            return [glow, glow, glow * 1.1];
        }
        // The ball's own curve pushes the marks together near its edge.
        let bulge = 1. + 0.35 * from * from;
        let at = |f: &crate::noise::Field| f.at(0.5 + u * bulge * 0.33, 0.5 + v * bulge * 0.33);
        let sea = smooth(0.02, 0.24, at(&seas) - 0.15 * v);
        let mut light = 0.86 - 0.30 * sea + 0.14 * at(&rough);
        for [cx, cy, size] in craters {
            let d = ((u - cx).powi(2) + (v - cy).powi(2)).sqrt() / size;
            light += 0.16 * (-(d - 1.).powi(2) * 6.).exp() - 0.08 * (-d * d * 2.).exp();
            // Rays thrown out when it was struck.
            light += 0.05 * (-d * 0.28).exp();
        }
        let light = light * (1. - 0.22 * from.powi(4)) * edge;
        [
            light.max(glow),
            light.max(glow) * 0.985,
            light.max(glow) * 0.95,
        ]
    })
}
