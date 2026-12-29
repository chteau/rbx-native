// The sky's own shading: the clouds and the haze over them.
//
// Split out of lighting.wgsl and concatenated only in front of the passes that
// draw at infinity (skybox.wgsl, sun.wgsl and stars.wgsl): a surface shader
// has no use for them, and the whole model was outgrowing one file.

// `Clouds`, fitted to 138 views of the real client: `Cover`, `Density`, the
// colour, the clock and the lights one at a time, with black clouds for how
// thick they are and white ones for how they are lit.
//
// How wide the dome they float on is, in heights of the deck: clouds are as
// big near the horizon as overhead only on this one.
const CLOUD_DOME: f32 = 15.0;
// The deck's height in studs, by how far 4000 studs of walking move it.
const CLOUD_HEIGHT: f32 = 19000.0;
// Every spot of the deck has a `Cover` it closes from, spread around this one
// by the noise below. That is why 0.42 leaves a few tufts and 0.9 no gap.
const CLOUD_THRESHOLD: f32 = 0.564;
// The noise: how many of its biggest cells one height of the deck spans, how
// much weaker each octave is than the one before, and how far the sum strays.
const CLOUD_CELLS: f32 = 1.7;
const CLOUD_GAIN: f32 = 0.6;
const CLOUD_SPREAD: f32 = 0.25;
const CLOUD_OCTAVES: i32 = 7;
// Past its threshold a cloud thickens with the cube of the way, one unit of
// optical depth at this much more cover when `Density` is `CLOUD_DENSITY`,
// and with this power of `Density`.
const CLOUD_RISE: f32 = 0.175;
const CLOUD_DENSITY: f32 = 0.35;
const CLOUD_DENSITY_POWER: f32 = 1.29;
// The sun's share of a cloud's light, in shares of the sun lamp: under a
// closed deck, from the side of a thinner one, and through it toward the sun.
const CLOUD_SUN_DEEP: f32 = 0.106;
const CLOUD_SUN_SIDE: f32 = 0.235;
const CLOUD_SUN_GLOW: f32 = 0.390;
// How narrow that glow is (Henyey-Greenstein's g), and the depths the light
// takes to build up and to be lost again.
const CLOUD_FORWARD: f32 = 0.507;
const CLOUD_SUN_RISE: f32 = 1.07;
const CLOUD_SUN_FADE: f32 = 3.0;
// How much stronger the glow is the lower the sun, as a power of its height.
const CLOUD_SUN_LOW: f32 = 0.44;
// How far the deck around has to be closed for that light to get lost in it,
// which leaves a closed one an even grey.
const CLOUD_SUN_AROUND: f32 = 1.3;
// The sky's own light on a cloud, against what it gives a part.
const CLOUD_SKY = vec3<f32>(0.98, 0.606, 0.585);
// About what one pixel spans, as an angle: octaves finer than that are left
// out, or the far clouds would sparkle.
const CLOUD_PIXEL: f32 = 0.0015;

// Whole numbers all the way, so that the cells on both sides of a corner agree
// on it: a `sin` of coordinates this far from zero doesn't, and leaves seams.
fn cloud_hash(cell: vec2<i32>) -> f32 {
    var h = bitcast<vec2<u32>>(cell) * vec2<u32>(1664525u, 22695477u);
    h.x += h.y * 1013904223u;
    h.x = (h.x ^ (h.x >> 16u)) * 2654435769u;
    h.x = (h.x ^ (h.x >> 15u)) * 3266489917u;
    return f32((h.x ^ (h.x >> 16u)) >> 8u) / 16777215.0;
}

/// Bilinear value noise: one hashed value per integer cell corner, eased by a
/// Hermite curve so the field has a continuous derivative and no visible grid.
fn value_noise(point: vec2<f32>) -> f32 {
    let cell = vec2<i32>(floor(point));
    let local = fract(point);
    let eased = local * local * (3.0 - 2.0 * local);

    let bottom = mix(cloud_hash(cell), cloud_hash(cell + vec2<i32>(1, 0)), eased.x);
    let top = mix(
        cloud_hash(cell + vec2<i32>(0, 1)),
        cloud_hash(cell + vec2<i32>(1, 1)),
        eased.x,
    );
    return mix(bottom, top, eased.y);
}

/// The `Cover` the deck closes from at `point`, in heights of the deck, where
/// one pixel spans `footprint` of them.
fn cloud_threshold(point: vec2<f32>, footprint: f32) -> f32 {
    var sum = 0.0;
    var amplitude = CLOUD_SPREAD;
    var frequency = CLOUD_CELLS;
    for (var octave = 0; octave < CLOUD_OCTAVES; octave++) {
        let seen = saturate(2.0 - 2.0 * frequency * footprint);
        if seen <= 0.0 {
            break;
        }
        // Moved apart, or every octave would have a corner at the same place.
        let moved = point * frequency + vec2<f32>(37.2, 17.7) * f32(octave);
        sum += (value_noise(moved) - 0.5) * amplitude * seen;
        amplitude *= CLOUD_GAIN;
        frequency *= 2.0;
    }
    return CLOUD_THRESHOLD - sum;
}

/// The sky's light on something that faces every way at once.
fn sky_all_round() -> vec3<f32> {
    let sides = lighting.sky_irradiance[0].rgb + lighting.sky_irradiance[1].rgb
        + lighting.sky_irradiance[2].rgb + lighting.sky_irradiance[3].rgb
        + lighting.sky_irradiance[4].rgb + lighting.sky_irradiance[5].rgb;
    return sides / 6.0 * CLOUD_SKY * lighting.tuning.z * lighting.sky_tint.rgb;
}

/// The optical depth of the clouds that way. A `Cover` or a `Density` of 0
/// draws none, and so does no enabled `Clouds` (see `renderer::lighting`).
fn cloud_depth(direction: vec3<f32>) -> f32 {
    let cover = lighting.clouds_extra.x;
    if cover <= 0.0 || lighting.clouds_extra.y <= 0.0 || direction.y <= 0.0 {
        return 0.0;
    }
    // Where the view ray leaves the dome, over the point the eye stands under.
    let up = CLOUD_DOME * direction.y;
    let away = sqrt(up * up + 2.0 * CLOUD_DOME + 1.0) - up;
    let point = direction.xz * away + lighting.camera.xz / CLOUD_HEIGHT;
    let past = cover - cloud_threshold(point, away * away * CLOUD_PIXEL);
    let deep = max(past, 0.0) / CLOUD_RISE;
    return deep * deep * deep * pow(lighting.clouds_extra.y / CLOUD_DENSITY, CLOUD_DENSITY_POWER);
}

// The light that leaves a cloud on the frame's 1. Theirs is square there all
// the way down, unlike a part's colour.
const CLOUD_WHITE: f32 = 0.66;

/// `Clouds`, laid over the sky.
fn clouds(sky: vec3<f32>, direction: vec3<f32>) -> vec3<f32> {
    let depth = cloud_depth(direction);
    if depth <= 0.0 {
        return sky;
    }

    // Whichever is brighter of `OutdoorAmbient` and the sky's own light, and
    // the sun, whose light goes on ahead more than it turns aside.
    let ambient = max(lighting.ambient.rgb, sky_all_round());
    let g = CLOUD_FORWARD;
    let toward = dot(direction, normalize(lighting.sun_direction.xyz));
    let ahead = (1.0 - g * g) / pow(1.0 + g * g - 2.0 * g * toward, 1.5)
        / pow(max(normalize(lighting.sun_direction.xyz).y, 0.05), CLOUD_SUN_LOW);
    let around = max(lighting.clouds_extra.x - CLOUD_THRESHOLD, 0.0) / CLOUD_RISE;
    let sun = (CLOUD_SUN_DEEP
        + (CLOUD_SUN_SIDE + CLOUD_SUN_GLOW * ahead)
            * exp(-depth / CLOUD_SUN_FADE - around * around * around / CLOUD_SUN_AROUND))
        * (1.0 - exp(-depth / CLOUD_SUN_RISE));
    let lit = lighting.clouds_color.rgb * (ambient + lighting.sun_color.rgb * sun);

    // Over the sky on the frame, like the sun: only there does the film
    // give the thin edges the same grey as the rest of a cloud.
    let through = exp(-depth);
    let cloud = sqrt(max(lit, vec3<f32>(0.0)) / CLOUD_WHITE);
    return from_frame(mix(cloud, to_frame(sky), through));
}

/// The same atmosphere, over the sky itself: a skybox panel is infinitely far
/// away, so its haze is set by how high the view ray points rather than by
/// any distance.
fn shade_sky(color: vec3<f32>, direction: vec3<f32>) -> vec3<f32> {
    // One set of panels covers the whole day, so the night comes from here:
    // the same tint the sky's own bounce and haze are dimmed by.
    var lit = color * lighting.sky_tint.rgb;
    // Before the haze below: the deck sits far closer than the "infinite" air
    // mass the atmosphere models, so the same horizon whiteout that dims the
    // panel behind it dims the clouds too, rather than painting over them.
    lit = clouds(lit, direction);
    if lighting.fog_color.w > 0.5 {
        lit = hazed_sky(lit, direction);
    }
    return max(lit * lighting.tuning.x, vec3<f32>(0.0));
}
