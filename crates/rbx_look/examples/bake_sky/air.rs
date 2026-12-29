//! The clear sky: sunlight scattered once by air, dust and ozone, summed
//! along each line of sight, with a share added for light scattered more
//! than once. Textbook constants for an Earth-like atmosphere.
//!
//! The panels hang still while a place's sun moves, so the sky is averaged
//! round the compass: it keeps its gradient and shows no glow where a sun
//! would have to stand.

const GROUND: f32 = 6_360_000.;
const TOP: f32 = 6_420_000.;
const RAYLEIGH: [f32; 3] = [5.8e-6, 13.5e-6, 33.1e-6];
const RAYLEIGH_HEIGHT: f32 = 8_000.;
const DUST: f32 = 4.5e-6;
const DUST_HEIGHT: f32 = 1_200.;
const DUST_FORWARD: f32 = 0.76;
const OZONE: [f32; 3] = [0.65e-6, 1.88e-6, 0.085e-6];
/// The sine of how high the sun lighting the panels stands.
pub const SUN_UP: f32 = 0.77;
/// What comes back up from the ground and is scattered again.
const MANY_TIMES: f32 = 0.09;

type Rgb = [f32; 3];

/// Metres from `height` along a direction rising by `up` to a sphere.
fn reach(height: f32, up: f32, sphere: f32) -> f32 {
    let r = GROUND + height;
    let b = r * up;
    let root = (b * b - r * r + sphere * sphere).max(0.).sqrt();
    root - b
}

fn density(height: f32) -> [f32; 3] {
    [
        (-height / RAYLEIGH_HEIGHT).exp(),
        (-height / DUST_HEIGHT).exp(),
        (1. - (height - 25_000.).abs() / 15_000.).max(0.),
    ]
}

fn depth(sums: [f32; 3]) -> Rgb {
    std::array::from_fn(|i| RAYLEIGH[i] * sums[0] + 1.1 * DUST * sums[1] + OZONE[i] * sums[2])
}

fn sunlight(height: f32) -> Rgb {
    const STEPS: usize = 24;
    let step = reach(height, SUN_UP, TOP) / STEPS as f32;
    let mut sums = [0.; 3];
    for i in 0..STEPS {
        let along = (i as f32 + 0.5) * step;
        let r = GROUND + height;
        let h = (r * r + along * along + 2. * r * along * SUN_UP).sqrt() - GROUND;
        for (sum, d) in sums.iter_mut().zip(density(h)) {
            *sum += d * step;
        }
    }
    depth(sums).map(|d| (-d).exp())
}

/// The two phase functions averaged round the compass.
fn phases(up: f32) -> (f32, f32) {
    const TURNS: usize = 64;
    let flat = ((1. - up * up) * (1. - SUN_UP * SUN_UP)).max(0.).sqrt();
    let (mut air, mut dust) = (0., 0.);
    for i in 0..TURNS {
        let turn = (i as f32 + 0.5) / TURNS as f32 * std::f32::consts::TAU;
        let cos = up * SUN_UP + flat * turn.cos();
        air += 0.0597 * (1. + cos * cos);
        let g = DUST_FORWARD;
        dust += 0.0796 * (1. - g * g) / (1. + g * g - 2. * g * cos).powf(1.5);
    }
    (air / TURNS as f32, dust / TURNS as f32)
}

/// The light of the clear sky `up` (a sine) above the horizon, for a sun of
/// radiance 1 per steradian above the air.
pub fn sky(up: f32) -> Rgb {
    const STEPS: usize = 96;
    let far = reach(2., up, TOP);
    let (air, dust) = phases(up);
    let mut sums = [0.; 3];
    let mut light = [0.; 3];
    let mut from = 0.;
    for i in 0..STEPS {
        // Shorter steps near the eye, where the air is thick.
        let to = far * ((i + 1) as f32 / STEPS as f32).powi(3);
        let (along, step) = ((from + to) / 2., to - from);
        from = to;
        let r = GROUND + 2.;
        let h = (r * r + along * along + 2. * r * along * up).sqrt() - GROUND;
        let here = density(h);
        for (sum, d) in sums.iter_mut().zip(here) {
            *sum += d * step;
        }
        let through = depth(sums);
        let sun = sunlight(h.max(0.));
        for c in 0..3 {
            let air_here = RAYLEIGH[c] * here[0];
            let dust_here = DUST * here[1];
            light[c] += (-through[c]).exp()
                * step
                * (sun[c] * (air_here * air + dust_here * dust)
                    + MANY_TIMES * (air_here + dust_here) * sun[c]);
        }
    }
    light
}
