//! Our own particle pictures, for the names games ask Roblox's by: what a
//! beam, a trail or an emitter is drawn with. Made from what each name says,
//! never from Roblox's pictures. A name we don't know gets the soft dot: with
//! no picture at all a beam is a solid sheet, and one of light covers the
//! screen in it.

use super::{disc, draw, tint};

const FOLDER: &str = "textures/particles/";
const WHITE: [f32; 3] = [1.; 3];

pub(super) fn describe(path: &str) -> Option<&'static str> {
    Some(match kind(path)? {
        Kind::Glow => "a soft glow drawn in code",
        Kind::Ring => "a soft ring drawn in code",
        Kind::Blaze => "a ball of fire drawn in code",
        Kind::Flame => "a flame drawn in code",
        Kind::Smoke => "a puff of smoke drawn in code",
        Kind::Soot => "a dark puff of smoke drawn in code",
        Kind::Star => "a sparkle drawn in code",
        Kind::Burst => "a burst of light drawn in code",
        Kind::Sparks => "sparks drawn in code",
        Kind::Swirl => "a swirl drawn in code",
        Kind::Square => "a square drawn in code",
    })
}

pub(super) fn file(path: &str) -> Option<Vec<u8>> {
    match kind(path)? {
        Kind::Glow => draw(128, |x, y| tint(glow(x, y), WHITE)),
        Kind::Ring => draw(128, |x, y| {
            let off = (length(x, y) - 0.78) / 0.1;
            tint((-off * off).exp() * rim(x, y), WHITE)
        }),
        Kind::Blaze => draw(128, |x, y| {
            let heat = puff(x, y, 5, 0.45);
            tint((heat * 2.2).min(1.), fire(heat))
        }),
        Kind::Flame => draw(128, |x, y| {
            // Narrow at the top, wide at the foot.
            let wide = 0.55 + 0.45 * (y * 0.5 + 0.5);
            tint(0.85 * puff(x / wide, y, 11, 0.5), WHITE)
        }),
        Kind::Smoke => draw(128, |x, y| {
            let shade = 0.8 + 0.2 * noise(x * 3. + 9., y * 3., 23);
            tint(0.8 * puff(x, y, 17, 0.5), [shade; 3])
        }),
        Kind::Soot => draw(128, |x, y| {
            let shade = 0.12 + 0.2 * noise(x * 3., y * 3. + 9., 31);
            tint(0.9 * puff(x, y, 29, 0.5), [shade; 3])
        }),
        Kind::Star => draw(64, |x, y| {
            // Four thin rays that fade outward.
            let ray = |along: f32, across: f32| {
                (1. - along.abs()).max(0.) * (1. - across.abs() * 12.).max(0.)
            };
            tint((ray(x, y) + ray(y, x)).min(1.), WHITE)
        }),
        Kind::Burst => draw(128, |x, y| {
            // Rays of uneven length round a bright middle.
            let turn = y.atan2(x) / std::f32::consts::TAU * 14.;
            let (ray, across) = (turn.floor() as i32, turn.fract().abs() - 0.5);
            let reach = 0.55 + 0.45 * lattice(ray.rem_euclid(14), 0, 41);
            let along = (1. - length(x, y) / reach).max(0.);
            let spike = along * (1. - across.abs() * 2.).max(0.);
            tint((spike + glow(x * 1.8, y * 1.8)).min(1.), WHITE)
        }),
        Kind::Sparks => draw(128, |x, y| {
            let spark = |i: i32| {
                let at = |salt| lattice(i, salt, 43) * 1.5 - 0.75;
                disc(x - at(0), y - at(1), 0.01, 0.05 + 0.05 * lattice(i, 2, 43))
            };
            tint((0..12).map(spark).fold(0., f32::max), WHITE)
        }),
        Kind::Swirl => draw(128, |x, y| {
            let out = length(x, y);
            let turn = (y.atan2(x) * 3. + out * 9.).sin() * 0.5 + 0.5;
            let left = (1. - x * x - y * y).max(0.);
            tint(turn * left * left.sqrt() * out * 1.8, WHITE)
        }),
        Kind::Square => draw(16, |_, _| tint(1., WHITE)),
    }
}

enum Kind {
    Glow,
    Ring,
    Blaze,
    Flame,
    Smoke,
    Soot,
    Star,
    Burst,
    Sparks,
    Swirl,
    Square,
}

fn kind(path: &str) -> Option<Kind> {
    if path == "textures/glow.png" {
        return Some(Kind::Burst);
    }
    let name = path.strip_prefix(FOLDER)?;
    let (name, _) = name.rsplit_once('.')?;
    let says = |word: &str| name.contains(word);
    Some(match name {
        _ if says("implosion") || says("glow") => Kind::Glow,
        _ if says("shockwave") => Kind::Ring,
        _ if says("explosion") && says("smoke") => Kind::Soot,
        _ if says("explosion") => Kind::Blaze,
        _ if says("sparks") => Kind::Sparks,
        _ if says("sparkle") => Kind::Star,
        _ if says("fire") => Kind::Flame,
        _ if says("smoke") => Kind::Smoke,
        _ if says("vortex") => Kind::Swirl,
        _ if says("square") => Kind::Square,
        _ => Kind::Glow,
    })
}

fn length(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}

/// Bright in the middle, falling off like a bell and gone well before the edge.
fn glow(x: f32, y: f32) -> f32 {
    const WIDE: f32 = 0.353;
    0.9 * (-(x * x + y * y) / (WIDE * WIDE)).exp()
}

/// 1, falling to 0 just inside the picture's edge.
fn rim(x: f32, y: f32) -> f32 {
    ((1. - length(x, y)) / 0.08).clamp(0., 1.)
}

/// A ragged cloud, `solid` of its reach wide before it thins out.
fn puff(x: f32, y: f32, seed: u32, solid: f32) -> f32 {
    let ragged = noise(x * 2.5, y * 2.5, seed) * 0.6 + noise(x * 6., y * 6., seed + 1) * 0.3;
    let left = 1. - length(x, y) - (ragged - 0.45) * 0.6;
    let body = (left / solid).clamp(0., 1.);
    body * body * (3. - 2. * body) * rim(x, y)
}

/// Dark red through orange to a pale yellow.
fn fire(heat: f32) -> [f32; 3] {
    [
        (0.5 + heat).min(1.),
        (heat * 1.15 - 0.1).clamp(0., 0.95),
        ((heat - 0.6) * 1.8).clamp(0., 0.75),
    ]
}

/// Smooth noise from 0 to 1.
fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (left, top) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * (3. - 2. * t);
    let (u, v) = (ease(x - left), ease(y - top));
    let at = |dx: i32, dy: i32| lattice(left as i32 + dx, top as i32 + dy, seed);
    let across = |dy| at(0, dy) + (at(1, dy) - at(0, dy)) * u;
    across(0) + (across(1) - across(0)) * v
}

fn lattice(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1)
        ^ (y as u32).wrapping_mul(0x85EB_CA77)
        ^ seed.wrapping_mul(0xC2B2_AE3D);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A beam stretches its picture over a sheet as large as the sky: were
    /// the edge not clear, so would the sheet's be.
    #[test]
    fn every_particle_is_clear_at_its_edges() {
        for name in [
            "explosion01_implosion_main.dds",
            "explosion01_shockwave_main.dds",
            "explosion01_core_main.dds",
            "explosion01_smoke_main.dds",
            "fire_main.dds",
            "fire_sparks_main.dds",
            "smoke_main.dds",
            "sparkles_main.dds",
            "forcefield_vortex_main.dds",
            "one_we_do_not_know.dds",
        ] {
            let bytes = file(&format!("{FOLDER}{name}")).expect(name);
            let mut reader = ::png::Decoder::new(std::io::Cursor::new(bytes))
                .read_info()
                .unwrap();
            let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
            let side = reader.next_frame(&mut pixels).unwrap().width as usize;
            let alpha = |x: usize, y: usize| pixels[(y * side + x) * 4 + 3];
            for i in 0..side {
                for (x, y) in [(i, 0), (i, side - 1), (0, i), (side - 1, i)] {
                    assert!(alpha(x, y) < 12, "{name} at {x} {y}: {}", alpha(x, y));
                }
            }
            let brightest = pixels.chunks(4).map(|p| p[3]).max().unwrap();
            assert!(brightest > 120, "{name}: {brightest}");
        }
    }

    #[test]
    fn only_particles_get_a_particle() {
        assert!(describe("textures/glow.png").is_some());
        assert!(describe("textures/face.png").is_none());
        assert!(describe("textures/particles/").is_none());
    }
}
