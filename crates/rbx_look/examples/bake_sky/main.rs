//! Works out the six panels of our own daytime sky and writes them to
//! `crates/rbx_look/sky/`, which is where the library reads them from.
//!
//! ```text
//! cargo run -p rbx_look --release --example bake_sky -- [--side 1024] [--out DIR]
//! ```
//!
//! Everything in the picture is computed here: the air's own colour
//! (`air.rs`) and the clouds (`clouds.rs`).

mod air;
mod clouds;
mod noise;

use std::path::PathBuf;

use rbx_look::sky::Side;

type Rgb = [f32; 3];

/// Turns the sky's light into what the panels store, 1 being the brightest
/// a panel can hold.
const EXPOSURE: f32 = 12.;
/// The same for a cloud in full sun, and in the sky's light alone.
const CLOUD_SUN: f32 = 1.22;
const CLOUD_SKY: Rgb = [0.30, 0.345, 0.41];
/// How far off haze has taken over, in metres.
const HAZE: f32 = 42_000.;
/// Light scattered many times over, which `air` leaves out: it whitens the
/// whole sky a little and the thick air at the horizon a lot, where one
/// bounce alone comes out green.
const WHITENED: Rgb = [0.72, 0.83, 0.94];
/// Overhead, a shade clearer than the sums give: they leave a violet cast
/// that reads as smog once a screen shows it.
const DEEPENED: Rgb = [0.74, 1.03, 1.06];
/// What is far below: no land but more sky, a clear blue. Half the light on
/// a wall comes from under the horizon, so this is what keeps shade blue.
const LAND: Rgb = [0.20, 0.54, 0.98];
/// The whole picture's colour by height (the sine of it): the sums above are
/// the air over a summer's day, paler than the sky games are lit for. Fitted
/// to how bright a white wall and a white floor come out under Roblox's
/// default sky, seen in its client, so that a place's own light settings
/// give what its author saw.
const GRADE: [(f32, Rgb); 10] = [
    (0., [0.48, 0.86, 0.89]),
    (0.05, [0.41, 0.79, 0.85]),
    (0.1, [0.41, 0.79, 0.84]),
    (0.15, [0.46, 0.82, 0.87]),
    (0.22, [0.54, 0.87, 0.87]),
    (0.3, [0.62, 0.90, 0.89]),
    (0.38, [0.64, 0.91, 0.88]),
    (0.46, [0.74, 0.91, 0.85]),
    (0.71, [0.95, 0.95, 0.78]),
    (1., [0.58, 0.60, 0.55]),
];
/// How much of that a cloud escapes: the sun's own white lights it.
const CLOUD_KEEPS: f32 = 0.6;
const QUALITY: u8 = 96;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flag = |name: &str| {
        let at = args.iter().position(|a| a == name)?;
        args.get(at + 1).cloned()
    };
    let side: u32 = flag("--side").map_or(1024, |s| s.parse().expect("--side"));
    let out = flag("--out").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("sky"),
        PathBuf::from,
    );
    std::fs::create_dir_all(&out).expect("output directory");
    let sky = Sky::new();
    let mut ground = Light::default();
    let mut wall = Light::default();
    for panel in Side::ALL {
        // The ground is one slow slope: small and exact, `rbx_look` draws it
        // out to size.
        let (side, quality) = match panel {
            Side::Dn => (side / 8, 100),
            _ => (side, QUALITY),
        };
        let pixels = draw(&sky, panel, side);
        let each = f64::from(1. / (side * side) as f32);
        for y in (0..side).step_by(8) {
            for x in (0..side).step_by(8) {
                let direction = panel.toward(centre(x, side), centre(y, side));
                let length = f64::from(1. + centre(x, side).powi(2) + centre(y, side).powi(2));
                let share = each / length.powf(1.5);
                let at = ((y * side + x) * 3) as usize;
                let color = [0, 1, 2].map(|c| decode(pixels[at + c]));
                // A wall is lit from below too; its light is the mean of one
                // facing each way round the compass.
                let sideways = (direction[0].powi(2) + direction[2].powi(2)).sqrt();
                ground.add(color, share * f64::from(direction[1].max(0.)));
                wall.add(color, share * f64::from(sideways));
            }
        }
        let file = out.join(format!("{}.jpg", panel.name()));
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality)
            .encode(&pixels, side, side, image::ExtendedColorType::Rgb8)
            .expect("encode");
        std::fs::write(&file, &bytes).expect("write");
        println!("{} {} KB", file.display(), bytes.len() / 1024);
    }
    for up in [0.015, 0.1, 0.3, 0.6, 1.] {
        println!("air {up}: {:.3?}", sky.air(up));
    }
    println!("light on open ground {:.3?}", ground.mean());
    println!("light on a wall {:.3?}", wall.mean());
}

#[derive(Default)]
struct Light {
    sum: [f64; 3],
    weight: f64,
}

impl Light {
    fn add(&mut self, color: Rgb, share: f64) {
        self.weight += share;
        for (sum, c) in self.sum.iter_mut().zip(color) {
            *sum += share * f64::from(c);
        }
    }

    fn mean(&self) -> [f64; 3] {
        self.sum.map(|sum| sum / self.weight)
    }
}

struct Sky {
    /// The clear sky by height, finest near the horizon.
    clear: Vec<Rgb>,
}

const HEIGHTS: usize = 2048;

impl Sky {
    fn new() -> Sky {
        Sky {
            clear: (0..HEIGHTS)
                .map(|i| air::sky((i as f32 / (HEIGHTS - 1) as f32).powi(2)))
                .collect(),
        }
    }

    fn air(&self, up: f32) -> Rgb {
        let at = up.clamp(0., 1.).sqrt() * (HEIGHTS - 1) as f32;
        let (i, t) = (at as usize, at.fract());
        let (a, b) = (self.clear[i], self.clear[(i + 1).min(HEIGHTS - 1)]);
        let once = shoulder(mix(a, b, t).map(|c| c * EXPOSURE));
        let whole = mix(once, WHITENED, 0.07 + 0.80 * (-up * 9.).exp());
        let deep = 1. - (-up * 5.).exp();
        std::array::from_fn(|c| whole[c] * (1. + (DEEPENED[c] - 1.) * deep))
    }

    fn at(&self, direction: [f32; 3], pixel: u32) -> Rgb {
        let up = direction[1];
        let horizon = self.air(0.015);
        if up < 0. {
            let horizon = graded(horizon, 0.);
            // The land shows once a look down passes through less haze.
            let clear = 1. - (up * 4.).exp();
            return mix(horizon, LAND, clear.powf(0.8));
        }
        let mut color = mix(horizon, self.air(up), (up / 0.02).min(1.));
        let (ice, away) = clouds::cirrus(direction);
        let seen = (-away / (HAZE * 4.)).exp();
        color = mix(color, [0.93, 0.95, 0.98], ice * seen);
        let cloud = clouds::cumulus(direction, pixel);
        if cloud.clear < 1. {
            let body: Rgb =
                std::array::from_fn(|c| cloud.light * CLOUD_SUN + cloud.shade * CLOUD_SKY[c]);
            let cover = 1. - cloud.clear;
            let seen = (-cloud.distance / HAZE).exp();
            let behind = self.air((up * 0.6).max(0.015));
            let hazed = mix(behind, shoulder(body.map(|c| c / cover)), seen);
            let whiter = mix(graded(hazed, up), hazed, CLOUD_KEEPS * seen);
            return mix(graded(color, up), whiter, cover * (0.25 + 0.75 * seen));
        }
        graded(color, up)
    }
}

/// `color` as [`GRADE`] has it at height `up`.
fn graded(color: Rgb, up: f32) -> Rgb {
    let next = GRADE.partition_point(|(at, _)| *at <= up);
    let (from, low) = GRADE[next.saturating_sub(1)];
    let (to, high) = GRADE[next.min(GRADE.len() - 1)];
    let t = (up - from) / (to - from).max(1e-6);
    let gain = mix(low, high, t.clamp(0., 1.));
    std::array::from_fn(|c| (color[c] * gain[c]).min(1.))
}

/// Rolls the brightest light off below white, keeping its hue.
fn shoulder(light: Rgb) -> Rgb {
    let most = light.iter().fold(0f32, |a, b| a.max(*b));
    if most <= 0.6 {
        return light;
    }
    let kept = 0.6 + 0.38 * (1. - (-(most - 0.6) / 0.38).exp());
    light.map(|c| c * kept / most)
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn centre(i: u32, side: u32) -> f32 {
    (i as f32 + 0.5) / side as f32 * 2. - 1.
}

fn draw(sky: &Sky, panel: Side, side: u32) -> Vec<u8> {
    let mut pixels = vec![0u8; (side * side * 3) as usize];
    let row = (side * 3) as usize;
    let next = std::sync::Mutex::new(pixels.chunks_mut(row).enumerate());
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| loop {
                let Some((y, line)) = next.lock().expect("rows").next() else {
                    return;
                };
                for x in 0..side {
                    let pixel = y as u32 * side + x;
                    let color =
                        sky.at(panel.toward(centre(x, side), centre(y as u32, side)), pixel);
                    // A little noise under one step, so the slow gradients
                    // don't band.
                    let dither = match panel {
                        Side::Dn => 0.,
                        _ => noise::unit(noise::hash(pixel as i32, 1, 2, 5)) - 0.5,
                    };
                    for c in 0..3 {
                        let value = encode(color[c]) * 255. + dither;
                        line[(x * 3) as usize + c] = value.round().clamp(0., 255.) as u8;
                    }
                }
            });
        }
    });
    pixels
}

fn encode(c: f32) -> f32 {
    match c <= 0.003_130_8 {
        true => c * 12.92,
        false => 1.055 * c.powf(1. / 2.4) - 0.055,
    }
}

fn decode(v: u8) -> f32 {
    let c = f32::from(v) / 255.;
    match c <= 0.04045 {
        true => c / 12.92,
        false => ((c + 0.055) / 1.055).powf(2.4),
    }
}
