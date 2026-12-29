//! Fair weather clouds, marched through as a volume: cumulus between one and
//! two and a half kilometres, and thin streaks of ice far above.

use crate::noise::{gradient, hash, octaves, puffs, unit};

const EARTH: f32 = 6_360_000.;
const LOW: f32 = 1_300.;
const HIGH: f32 = 2_700.;
const ICE: f32 = 9_000.;
/// Toward the light the clouds are lit by, which is `air::SUN_UP` high.
pub const SUN: [f32; 3] = [0.42, crate::air::SUN_UP, -0.48];
/// How much light a metre of the thickest cloud takes.
const THICK: f32 = 0.016;

/// What hangs in front of the sky: light, and how much of the sky still
/// shows, and how far off it is on average.
pub struct Cloud {
    pub light: f32,
    /// How much of `light` is the sky's rather than the sun's.
    pub shade: f32,
    pub clear: f32,
    pub distance: f32,
}

/// Metres to height `h` over the curved ground.
fn reach(up: f32, h: f32) -> f32 {
    let b = EARTH * up;
    (b * b + 2. * EARTH * h + h * h).sqrt() - b
}

fn height(p: [f32; 3]) -> f32 {
    p[1] + (p[0] * p[0] + p[2] * p[2]) / (2. * EARTH)
}

fn step(low: f32, high: f32, x: f32) -> f32 {
    let t = ((x - low) / (high - low)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// How much cloud is at `p`, 0 to 1. `fine` adds the crisp edge.
fn density(p: [f32; 3], fine: bool) -> f32 {
    let h = (height(p) - LOW) / (HIGH - LOW);
    if !(0. ..=1.).contains(&h) {
        return 0.;
    }
    let ground = [p[0], 0., p[2]];
    // Where clouds stand at all, and how tall each may grow.
    let field = octaves(gradient, ground.map(|c| c / 3_100.), 4, 0.5, 17);
    // None right overhead, where one would hang over a place like a lid.
    let away = (p[0] * p[0] + p[2] * p[2]) / (3_400. * 3_400.);
    let cover = step(0.02, 0.42, field - 0.45 * (-away).exp());
    if cover <= 0. {
        return 0.;
    }
    let top = 0.25 + 0.75 * cover;
    // A flat base and a rounded top.
    let shape = step(0., 0.09, h) * (1. - step(top * 0.35, top, h));
    // Churned a little, so that no puff is a ball.
    let turn = |axis: u32| 90. * gradient(p.map(|c| c / 260.), 41 + axis);
    let p = [p[0] + turn(0), p[1] + turn(1), p[2] + turn(2)];
    let billow = octaves(puffs, p.map(|c| c / 700.), 3, 0.5, 29);
    let mut d = cover * shape * 1.5 - 0.5 - (0.5 - billow) * 1.7;
    if d <= 0. {
        return 0.;
    }
    if fine {
        let wisps = octaves(puffs, p.map(|c| c / 190.), 5, 0.62, 53);
        d -= (0.34 + (0.5 - wisps) * 2.6) * (1. - 0.75 * d).max(0.);
    }
    (d * 3.2).clamp(0., 1.)
}

/// How much sun reaches `p` through the cloud above it.
fn lit(p: [f32; 3]) -> f32 {
    let mut through = 0.;
    let mut along = 0.;
    for i in 0..7 {
        let step = 45. * 1.55f32.powi(i);
        let at = along + step / 2.;
        along += step;
        through += density(std::array::from_fn(|c| p[c] + SUN[c] * at), i < 3) * step;
    }
    let depth = through * THICK;
    // Light that bounced its way through goes further than straight light.
    0.52 * (-depth).exp() + 0.29 * (-depth * 0.25).exp() + 0.19 * (-depth * 0.05).exp()
}

pub fn cumulus(direction: [f32; 3], pixel: u32) -> Cloud {
    let nothing = Cloud {
        light: 0.,
        shade: 0.,
        clear: 1.,
        distance: 0.,
    };
    let up = direction[1];
    if up < 0.012 {
        return nothing;
    }
    let (near, far) = (reach(up, LOW), reach(up, HIGH));
    if near > 90_000. {
        return nothing;
    }
    let steps = 140 + (120. * (1. - up)) as u32;
    let step = (far - near) / steps as f32;
    let jitter = unit(hash(pixel as i32, 7, 3, 1));
    let (mut light, mut shade, mut clear, mut away, mut seen) = (0., 0., 1f32, 0., 0.);
    for i in 0..steps {
        let along = near + (i as f32 + jitter) * step;
        let p = direction.map(|c| c * along);
        let d = density(p, along < 40_000.);
        if d <= 0. {
            continue;
        }
        let taken = 1. - (-d * THICK * step).exp();
        let h = (height(p) - LOW) / (HIGH - LOW);
        // Thin edges scatter less of the sun back than the body does.
        let body = 0.72 + 0.28 * step_in(d);
        light += clear * taken * lit(p) * body;
        shade += clear * taken * (0.45 + 0.55 * h.clamp(0., 1.));
        away += clear * taken * along;
        seen += clear * taken;
        clear *= 1. - taken;
        if clear < 0.004 {
            clear = 0.;
            break;
        }
    }
    if seen <= 0. {
        return nothing;
    }
    Cloud {
        light,
        shade,
        clear,
        distance: away / seen,
    }
}

fn step_in(d: f32) -> f32 {
    step(0., 0.35, d)
}

/// Streaks of ice, as how much of the sky they cover and how far they are.
pub fn cirrus(direction: [f32; 3]) -> (f32, f32) {
    let up = direction[1];
    if up < 0.02 {
        return (0., 0.);
    }
    let away = reach(up, ICE);
    let (x, z) = (direction[0] * away, direction[2] * away);
    // Combed out along the wind, and bent by it.
    let (along, across) = (x * 0.86 + z * 0.5, z * 0.86 - x * 0.5);
    let bend = octaves(
        gradient,
        [along / 24_000., 0.3, across / 24_000.],
        3,
        0.5,
        71,
    );
    let across = across + bend * 9_000.;
    let streaks = octaves(
        gradient,
        [along / 16_000., 5.1, across / 2_300.],
        6,
        0.6,
        83,
    );
    let patch = octaves(gradient, [x / 30_000., 9.7, z / 30_000.], 2, 0.5, 97);
    let cover = step(-0.05, 0.75, streaks + 0.1) * step(-0.1, 0.45, patch);
    (cover * 0.55 * step(0.02, 0.2, up), away)
}
