//! Gradient and cell noise in three dimensions, for the clouds.

pub fn hash(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let mut h = seed.wrapping_mul(0x9e37_79b9)
        ^ (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ (z as u32).wrapping_mul(0xcb1a_b31f);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}

pub fn unit(h: u32) -> f32 {
    h as f32 / u32::MAX as f32
}

fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6. - 15.) + 10.)
}

/// About -1 to 1.
pub fn gradient([x, y, z]: [f32; 3], seed: u32) -> f32 {
    let (x0, y0, z0) = (x.floor(), y.floor(), z.floor());
    let (fx, fy, fz) = (x - x0, y - y0, z - z0);
    let corner = |dx: i32, dy: i32, dz: i32| {
        let h = hash(x0 as i32 + dx, y0 as i32 + dy, z0 as i32 + dz, seed);
        let (a, b, c) = (fx - dx as f32, fy - dy as f32, fz - dz as f32);
        match h % 12 {
            0 => a + b,
            1 => b - a,
            2 => a - b,
            3 => -a - b,
            4 => a + c,
            5 => c - a,
            6 => a - c,
            7 => -a - c,
            8 => b + c,
            9 => c - b,
            10 => b - c,
            _ => -b - c,
        }
    };
    let (u, v, w) = (fade(fx), fade(fy), fade(fz));
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    mix(
        mix(
            mix(corner(0, 0, 0), corner(1, 0, 0), u),
            mix(corner(0, 1, 0), corner(1, 1, 0), u),
            v,
        ),
        mix(
            mix(corner(0, 0, 1), corner(1, 0, 1), u),
            mix(corner(0, 1, 1), corner(1, 1, 1), u),
            v,
        ),
        w,
    )
}

/// 1 at a cell's point, falling to 0 a cell away: the billows of a cumulus.
pub fn puffs([x, y, z]: [f32; 3], seed: u32) -> f32 {
    let (x0, y0, z0) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
    let mut nearest = f32::MAX;
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (cx, cy, cz) = (x0 + dx, y0 + dy, z0 + dz);
                let h = hash(cx, cy, cz, seed);
                let at = |h: u32, c: i32, p: f32| c as f32 + unit(h) - p;
                let (a, b, c) = (
                    at(h, cx, x),
                    at(h.wrapping_mul(0x27d4_eb2f), cy, y),
                    at(h.wrapping_mul(0x1656_67b1), cz, z),
                );
                nearest = nearest.min(a * a + b * b + c * c);
            }
        }
    }
    (1. - nearest.sqrt()).max(0.)
}

pub fn octaves(
    noise: fn([f32; 3], u32) -> f32,
    p: [f32; 3],
    count: u32,
    gain: f32,
    seed: u32,
) -> f32 {
    let (mut sum, mut total, mut weight, mut scale) = (0., 0., 1., 1.);
    for octave in 0..count {
        sum += weight * noise(p.map(|c| c * scale), seed + octave);
        total += weight;
        weight *= gain;
        scale *= 2.03;
    }
    sum / total
}
