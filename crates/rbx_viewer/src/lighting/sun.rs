//! Where the sun stands in the sky for a given `Lighting`, and the other way
//! round: what `Lighting` has to say for the sun, or the moon, to stand
//! somewhere chosen.
//!
//! Both directions live here so the sky has one model. The renderer lights
//! with [`sun_direction`]; an editor that places the sun by pointing at the
//! scene asks [`place`] for the `ClockTime` and `GeographicLatitude` that put
//! it there, and gets back exactly what the renderer will then draw.

use glam::Vec3;

// The community reproduction of `Lighting:GetSunDirection()` (no official
// formula is published): Earth's axial tilt, the sky's 15 degrees an hour, and
// the 6 a.m. origin that puts sunrise on +X.
const AXIAL_TILT_DEGREES: f32 = 23.5;
const DEGREES_PER_HOUR: f32 = 15.0;
const SUNRISE_HOUR: f32 = 6.0;
const HOURS_PER_DAY: f32 = 24.0;
/// [`place`] never writes a latitude past a pole. creator-docs gives
/// `GeographicLatitude` no range and does not say whether Roblox clamps it;
/// a value inside ±90° means the same thing whichever it does, and one
/// outside it might not.
const MAX_LATITUDE_DEGREES: f32 = 90.0;

/// Colour (sRGB) of the light by `ClockTime`, a straight line in sRGB from
/// one to the next: whole from 6:30 to 17:30, yellow through dawn, gone in a
/// quarter of an hour at dusk with a dim red left behind, and a dim grey
/// moonlight at night.
///
/// Measured in Studio 0.751 on a white plate facing the light, `Brightness` 2
/// with no ambient or environment light, at fifty hours. It goes by the hour
/// alone: a noon sun 2 degrees up at a far latitude shines whole, and the
/// real client's 5 degrees up at 6:20 (the `tone_sun_5` fidelity scene) falls
/// on the same line. `Technology` changes nothing.
const LIGHT_BY_HOUR: [(f32, [f32; 3]); 10] = [
    (0.0, [71.0, 71.0, 71.0]),
    (5.0, [32.0, 32.0, 32.0]),
    (6.0, [0.0, 0.0, 0.0]),
    (6.125, [203.0, 203.0, 0.0]),
    (6.5, [255.0, 255.0, 255.0]),
    (17.5, [255.0, 255.0, 255.0]),
    (17.75, [33.0, 33.0, 23.0]),
    (18.0, [32.0, 12.0, 12.0]),
    (18.5, [33.0, 33.0, 33.0]),
    (HOURS_PER_DAY, [71.0, 71.0, 71.0]),
];

/// Below this `sun_direction.y` the light comes from the moon: the sun still
/// holds it at 19:15 and at 5:00, the moon has it at 19:30 and 4:30.
pub(crate) const MOONRISE: f32 = -0.32;

/// What the sun, or the moon at night, is multiplied by at `clock` hours, in
/// linear light.
///
/// An `EnvironmentDiffuseScale` over a half keeps it from going dark: at 1 no
/// channel falls under about 126 of 255, day or night, and the floor rises to
/// there in a straight line in sRGB.
pub(crate) fn light_at(clock: f32, environment_diffuse: f32) -> Vec3 {
    const FLOOR: f32 = 126.0;
    const FLOOR_SHARE: f32 = 0.14;
    let clock = clock.rem_euclid(HOURS_PER_DAY);
    let next = LIGHT_BY_HOUR
        .iter()
        .position(|&(hour, _)| hour > clock)
        .unwrap_or(1)
        .max(1);
    let ((from, a), (to, b)) = (LIGHT_BY_HOUR[next - 1], LIGHT_BY_HOUR[next]);
    let t = (clock - from) / (to - from);
    let raised = (environment_diffuse * 2.0 - 1.0).clamp(0.0, 1.0);
    let channel = |i: usize| {
        let light = a[i] + (b[i] - a[i]) * t;
        let floor = (FLOOR + FLOOR_SHARE * light).max(light);
        crate::scene::srgb_to_linear((light + (floor - light) * raised) / 255.0)
    };
    Vec3::new(channel(0), channel(1), channel(2))
}

/// What `SunRaysEffect` glows with, by `ClockTime` in the afternoon: a pale
/// blue for as long as the sun is well up, the sunset's orange from an hour
/// before dark, and gone as the sun sets. Read off the real client at 14
/// hours; it is the same colour in the morning, as long before noon.
const RAYS_BY_HOUR: [(f32, Vec3); 6] = [
    (16.25, Vec3::new(0.505, 0.594, 0.95)),
    (16.5, Vec3::new(0.593, 0.606, 0.793)),
    (16.75, Vec3::new(0.788, 0.501, 0.225)),
    (17.0, Vec3::new(1.03, 0.395, 0.0)),
    (17.5, Vec3::new(1.03, 0.395, 0.0)),
    (18.0, Vec3::ZERO),
];

pub(crate) fn rays_at(clock: f32) -> Vec3 {
    let noon = HOURS_PER_DAY / 2.0;
    let hour = noon + (clock.rem_euclid(HOURS_PER_DAY) - noon).abs();
    let after = RAYS_BY_HOUR.partition_point(|(at, _)| *at <= hour);
    let Some(&(to, late)) = RAYS_BY_HOUR.get(after) else {
        return Vec3::ZERO;
    };
    match after.checked_sub(1).map(|before| RAYS_BY_HOUR[before]) {
        Some((from, early)) => early.lerp(late, (hour - from) / (to - from)),
        None => late,
    }
}

/// Direction of the sun in Roblox's own axes, as the only known-good community
/// reproduction of `Lighting:GetSunDirection()` computes it, Roblox publishes
/// no formula, so this is reverse-engineered rather than authoritative.
///
/// Checks out at the three angles anyone can name from memory: noon at the
/// tropic is straight up, 6:00 is on the horizon due +X, 18:00 due -X.
pub(crate) fn sun_direction(clock: f32, latitude_degrees: f32) -> Vec3 {
    let time = clock.rem_euclid(HOURS_PER_DAY);
    let latitude = (latitude_degrees - AXIAL_TILT_DEGREES).to_radians();
    let longitude = ((time - SUNRISE_HOUR) * DEGREES_PER_HOUR).to_radians();

    Vec3::new(
        latitude.cos() * longitude.cos(),
        latitude.cos() * longitude.sin(),
        latitude.sin(),
    )
    .normalize_or(Vec3::Y)
}

/// Which body [`place`] points at the scene.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Body {
    #[default]
    Sun,
    Moon,
}

/// The `Lighting` settings [`place`] arrived at, and where they really put
/// the body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// `Lighting.ClockTime`, in hours.
    pub clock_time: f32,
    /// `Lighting.GeographicLatitude`, in degrees.
    pub geographic_latitude: f32,
    /// Unit vector toward the body under these settings: the direction asked
    /// for, unless [`Placement::clamped`].
    pub direction: Vec3,
    /// The direction asked for is one no latitude within ±90° reaches, so
    /// [`Placement::direction`] is the nearest one that is.
    pub clamped: bool,
}

/// The inverse of [`sun_direction`]: the clock time and latitude that put
/// `body` in the direction `toward`.
///
/// [`sun_direction`] is `(cos φ cos λ, cos φ sin λ, sin φ)` with
/// `φ = latitude − 23.5°` and `λ = (clock − 6h)·15°/h`, so `φ = asin z` and
/// `λ = atan2(y, x)`. `φ` spans ±90°, which puts the latitude anywhere from
/// −66.5° to 113.5°. Past 90° there is no answer: that is a cone 23.5° wide
/// about +Z the sun never reaches, and a direction inside it is held at 90°,
/// the same hour, so the nearest point on the cone's rim.
///
/// The moon is placed through the sun it goes with: the real client's
/// `GetMoonDirection` is the sun's direction with X and Y turned round
/// (`crate::lighting::moon_direction`), which is its own inverse.
pub fn place(body: Body, toward: Vec3) -> Placement {
    let body_of = |sun: Vec3| match body {
        Body::Sun => sun,
        Body::Moon => crate::lighting::moon_direction(sun),
    };
    let sun = body_of(toward).normalize_or(Vec3::Y);
    let latitude = sun.z.clamp(-1.0, 1.0).asin().to_degrees() + AXIAL_TILT_DEGREES;
    let longitude = sun.y.atan2(sun.x).to_degrees();
    let clock_time = (longitude / DEGREES_PER_HOUR + SUNRISE_HOUR).rem_euclid(HOURS_PER_DAY);
    let geographic_latitude = latitude.min(MAX_LATITUDE_DEGREES);

    Placement {
        clock_time,
        geographic_latitude,
        direction: body_of(sun_direction(clock_time, geographic_latitude)),
        clamped: latitude > MAX_LATITUDE_DEGREES,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPSILON: f32 = 1e-4;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < EPSILON
    }

    /// Every direction the sun can reach, on a grid of azimuth about +Z and
    /// elevation toward it, kept a hair short of the unreachable cone.
    fn reachable() -> impl Iterator<Item = Vec3> {
        let rim = (90.0 - AXIAL_TILT_DEGREES).to_radians();
        (0..36).flat_map(move |around| {
            (0..=20).map(move |up| {
                let azimuth = (around as f32 * 10.0).to_radians();
                let elevation = -std::f32::consts::FRAC_PI_2
                    + (rim + std::f32::consts::FRAC_PI_2 - 1e-3) * up as f32 / 20.0;
                Vec3::new(
                    elevation.cos() * azimuth.cos(),
                    elevation.cos() * azimuth.sin(),
                    elevation.sin(),
                )
            })
        })
    }

    #[test]
    fn placing_the_sun_and_reading_it_back_lands_where_it_was_asked() {
        for toward in reachable() {
            let placed = place(Body::Sun, toward);
            assert!(!placed.clamped, "{toward} is reachable");
            assert!(
                close(
                    sun_direction(placed.clock_time, placed.geographic_latitude),
                    toward
                ),
                "{toward} came back as {}",
                sun_direction(placed.clock_time, placed.geographic_latitude)
            );
            assert!(close(placed.direction, toward));
            assert!((-90.0..=90.0).contains(&placed.geographic_latitude));
        }
    }

    #[test]
    fn the_moon_is_placed_through_the_sun_it_goes_with() {
        for toward in reachable() {
            let moon = crate::lighting::moon_direction(toward);
            let placed = place(Body::Moon, moon);
            assert!(close(placed.direction, moon));
            assert!(close(
                sun_direction(placed.clock_time, placed.geographic_latitude),
                toward
            ));
        }
    }

    // The three settings the forward formula is checked against, read back.
    #[test]
    fn noon_sunrise_and_sunset_read_back_as_their_own_hours() {
        let noon = place(Body::Sun, Vec3::Y);
        assert!((noon.clock_time - 12.0).abs() < EPSILON);
        assert!((noon.geographic_latitude - AXIAL_TILT_DEGREES).abs() < EPSILON);
        assert!((place(Body::Sun, Vec3::X).clock_time - 6.0).abs() < EPSILON);
        assert!((place(Body::Sun, -Vec3::X).clock_time - 18.0).abs() < EPSILON);
    }

    // Inside the cone about +Z: held at the pole, on the same hour circle,
    // which is the rim's nearest point to where the cursor aimed.
    #[test]
    fn a_direction_past_the_pole_is_held_at_the_rim_and_says_so() {
        let rim = (90.0 - AXIAL_TILT_DEGREES).to_radians().sin();
        for toward in [
            Vec3::Z,
            Vec3::new(0.2, 0.1, 1.0).normalize(),
            Vec3::new(-0.3, -0.2, 1.0).normalize(),
        ] {
            let placed = place(Body::Sun, toward);
            assert!(placed.clamped, "{toward} is past the pole");
            assert_eq!(placed.geographic_latitude, MAX_LATITUDE_DEGREES);
            assert!((placed.direction.z - rim).abs() < EPSILON);
            let (asked, got) = (toward.truncate(), placed.direction.truncate());
            if asked.length() > EPSILON {
                assert!(asked.normalize().dot(got.normalize()) > 1.0 - EPSILON);
            }
        }
    }
}
