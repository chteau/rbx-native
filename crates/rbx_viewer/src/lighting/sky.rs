//! How the sky follows the sun below the horizon: what the skybox (and the
//! light it bounces) is multiplied by, and when the stars come out.
//!
//! Roblox keeps one set of skybox images for the whole day and darkens them by
//! the clock, a place with a noon panorama still reads as night at
//! `ClockTime = 0`. The darkening is measured on the real client, filmed at 16
//! hours: untouched from 6:30 to 17:30, orange as it goes, and close to a
//! straight line in the square root of light between a few hours.

use glam::Vec3;

/// What is left of the sky at midnight: (0.029, 0.02, 0.02) of its noon
/// light on the real client.
const NIGHT_BRIGHTNESS: f32 = 0.029;
const NIGHT_TINT: Vec3 = Vec3::new(1.0, 0.72, 0.7);

/// The square root of what the sky is multiplied by through dawn and dusk, by
/// `ClockTime`. `None` is the night's own, see [`tint`].
const TWILIGHT: [(f32, Option<Vec3>); 6] = [
    (5.67, None),
    (6.0, Some(Vec3::new(0.27, 0.19, 0.15))),
    (6.5, Some(Vec3::ONE)),
    (17.5, Some(Vec3::ONE)),
    (18.0, Some(Vec3::new(0.41, 0.25, 0.13))),
    (18.33, None),
];

/// Stars are out entirely below this elevation and gone by the time the sun is
/// back on the horizon, which is what "they come out as the sun sets" means in
/// a renderer with no twilight scattering of its own.
const STARS_FULL_ELEVATION: f32 = -0.25;
const STARS_GONE_ELEVATION: f32 = 0.0;

/// What the skybox, the sky's irradiance and the haze are all multiplied by at
/// this hour: white in daylight, nearly black at night.
///
/// What is left of the night is the environment's own light: black at an
/// `EnvironmentDiffuseScale` of 0 whatever the lamps and ambients say, and
/// growing as its square (at midnight Studio 0.751's sky reads 2, 5 and 11 of
/// 255 at 0.5, 0.75 and 1). The day's sky doesn't follow it.
pub(super) fn tint(clock: f32, environment_diffuse: f32) -> Vec3 {
    let scale = environment_diffuse.clamp(0.0, 1.0);
    let night = (NIGHT_TINT * NIGHT_BRIGHTNESS).powf(0.5) * scale;

    let hour = clock.rem_euclid(24.0);
    let after = TWILIGHT.partition_point(|(at, _)| *at <= hour);
    let (Some(before), Some(&(to, late))) = (after.checked_sub(1), TWILIGHT.get(after)) else {
        return night * night;
    };
    let (from, early) = TWILIGHT[before];
    let root = early
        .unwrap_or(night)
        .lerp(late.unwrap_or(night), (hour - from) / (to - from));
    root * root
}

/// How much of the star field shows, 0 by day to 1 at night.
pub(super) fn star_fade(sun_elevation: f32) -> f32 {
    1.0 - smoothstep(STARS_FULL_ELEVATION, STARS_GONE_ELEVATION, sun_elevation)
}

/// Hermite interpolation, as every shading language spells it: `glam` has no
/// scalar equivalent.
fn smoothstep(low: f32, high: f32, value: f32) -> f32 {
    let t = ((value - low) / (high - low)).clamp(0.0, 1.0);

    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The two ends of the curve are the whole contract: full daylight leaves the
    // sky exactly as its panels were painted, and midnight lands on the dim,
    // faintly warm sky the real client shows.
    #[test]
    fn the_sky_is_untouched_by_day_and_nearly_black_at_night() {
        for day in [6.5, 12.0, 17.0, 17.49] {
            assert!(tint(day, 1.0).abs_diff_eq(Vec3::ONE, 1e-5), "{day}");
        }

        let night = tint(0.0, 1.0);
        assert!(night.abs_diff_eq(NIGHT_TINT * NIGHT_BRIGHTNESS, 1e-6));
        assert_eq!(night, tint(18.4, 1.0));
        assert_eq!(night, tint(5.0, 1.0));
        assert_eq!(night, tint(24.0, 1.0));
    }

    #[test]
    fn with_no_environment_light_the_night_sky_is_black_and_the_day_is_not() {
        assert_eq!(tint(0.0, 0.0), Vec3::ZERO);
        assert!(tint(0.0, 0.5).abs_diff_eq(tint(0.0, 1.0) * 0.25, 1e-6));
        assert_eq!(tint(12.0, 0.0), Vec3::ONE);
    }

    // The real client's sky at these hours, over the same sky at 17:00.
    #[test]
    fn dusk_and_dawn_are_the_clients() {
        for (clock, client) in [
            (17.6, [0.772, 0.711, 0.665]),
            (17.8, [0.409, 0.291, 0.210]),
            (18.0, [0.169, 0.063, 0.018]),
            (6.2, [0.296, 0.245, 0.222]),
        ] {
            let ours = tint(clock, 0.45);
            assert!(
                ours.abs_diff_eq(Vec3::from(client), 0.035),
                "{clock}: {ours}"
            );
        }
    }

    #[test]
    fn the_sky_darkens_monotonically_as_the_sun_goes_down() {
        let mut previous = tint(17.0, 1.0).z;
        for step in 0..=20u8 {
            let clock = f32::from(step).mul_add(0.1, 17.0);
            let brightness = tint(clock, 1.0).z;
            // Blue is at its lowest just as the orange is at its deepest.
            assert!(brightness <= previous + 5e-3, "{clock}");
            previous = brightness;
        }
    }

    #[test]
    fn no_star_shows_while_the_sun_is_up() {
        assert_eq!(star_fade(1.0), 0.0);
        assert_eq!(star_fade(STARS_GONE_ELEVATION), 0.0);
        assert_eq!(star_fade(STARS_FULL_ELEVATION), 1.0);
        assert_eq!(star_fade(-1.0), 1.0);
        // Dusk, halfway through the band: visible, but not yet the full field.
        let dusk = star_fade((STARS_FULL_ELEVATION + STARS_GONE_ELEVATION) / 2.0);
        assert!(dusk > 0.0 && dusk < 1.0, "{dusk}");
    }
}
