// Classic fog and Roblox's `Atmosphere`, split out of lighting.wgsl to keep that
// file under the 400-line limit (see `renderer::pipeline`, which concatenates
// this snippet wherever it concatenates lighting.wgsl). Reads the same
// `LightingUniform` and calls `sky_flat`, both declared there, WGSL compiles
// every concatenated snippet as one module, so the split is for readability
// only and changes nothing about how the shader resolves names.

// Every number here was read off Studio 0.751 with a `Sky` in `Lighting`
// (without one an Atmosphere does nothing, see `crate::lighting`), on white
// and black parts 50 to 800 studs away and on the bare sky from 0.5 to 85
// degrees up, with pure colours in `Color` and `Decay`. Roblox publishes no
// formula.

// How fast a part fades, as `Density` to this power: 0.2 barely touches
// anything at 800 studs, 0.45 has it nine tenths gone there, and 0.7 does
// that in 100. `Offset` changes neither the parts nor the sky.
const DENSITY_POWER: f32 = 4.25;
// The fade per stud at Density 1, over the default `lighting.calibration.x`
// of 0.0013, which the user can recalibrate (Studio Settings > Viewport >
// Advanced); red goes a little after the rest.
const DENSITY_FADE: f32 = 84.6;
const FADE_TINT: vec3<f32> = vec3<f32>(0.9, 1.0, 1.0);

// The sky fades by `Haze` alone: `HAZE_THIN / sin(elevation) ^ power`, the
// power growing with `Haze`, so 1 is a thin band along the horizon and 2 a
// deep one. Between 2 and 3 it closes in over the whole sky.
const HAZE_THIN: f32 = 0.016;
const HAZE_DENSE: f32 = 1.42;
// Below this a slider at 0, which clears the sky, eases in.
const HAZE_LEAST: f32 = 0.1;
const GLARE_STRENGTH: f32 = 0.88;

/// How much of the sky shows through the haze at this sine of elevation. None
/// at the horizon or under it.
fn sky_transmittance(up: f32) -> f32 {
    let haze = lighting.atmosphere_extra.y;
    if haze <= 0.0 {
        return 1.0;
    }
    let power = min(0.65 + 0.53 * haze, 2.0);
    let depth = HAZE_THIN * saturate(haze / HAZE_LEAST) + HAZE_DENSE * saturate(haze - 2.0);
    return exp(-depth / pow(max(up, 1.0e-3), power));
}

/// The sky seen along `direction` through the atmosphere, its panel colour
/// `color`: what the skybox draws, and what the environment probe hands a
/// reflection, so a floor mirroring the horizon at a grazing angle mirrors
/// its haze too.
///
/// The haze is `Color` lit by the whole sky, plus what `Glare` adds: a glow
/// round the sun that `Decay` spreads, each channel on its own, from the
/// tight one at 0 to the whole sky at 255 (`atmosphere_decay` holds the
/// falloffs, see `renderer::lighting`; within 8% of nine greys at every angle).
/// That light crosses the haze twice, so it goes with the square of how much
/// haze there is.
fn hazed_sky(color: vec3<f32>, direction: vec3<f32>) -> vec3<f32> {
    let clear = sky_transmittance(direction.y);
    let haze = 1.0 - clear;
    let toward_sun = 0.5 + 0.5 * dot(direction, normalize(lighting.sun_direction.xyz));
    let glare = pow(vec3<f32>(max(toward_sun, 1.0e-4)), lighting.atmosphere_decay.rgb);
    let lit = lighting.atmosphere_color.rgb * sky_flat() * haze
        + glare * (lighting.atmosphere_extra.x * GLARE_STRENGTH * haze * haze);
    return color * clear + lit * lighting.sky_tint.rgb;
}

/// What a far part `toward` the eye's far side fades to: the hazed sky
/// blurred until only a lean toward the sun is left of its glare. Haze covers
/// everything under the horizon, so at most half of it is still bare sky once
/// there is any.
fn distance_color(toward: vec3<f32>) -> vec3<f32> {
    let sky = sky_flat();
    if lighting.atmosphere_extra.y <= 0.0 {
        return sky * lighting.sky_tint.rgb;
    }
    let bare = 0.5 * sky_transmittance(0.14);
    let falloff = lighting.atmosphere_decay.rgb;
    let sunward = dot(toward, normalize(lighting.sun_direction.xyz));
    let glare = (1.0 + falloff / (falloff + 2.0) * sunward) / (falloff + 1.0);
    let haze = lighting.atmosphere_color.rgb * sky
        + glare * (lighting.atmosphere_extra.x * GLARE_STRENGTH);
    return mix(haze, sky, bare) * lighting.sky_tint.rgb;
}

/// What fraction of a part's colour survives `studs` of atmosphere.
fn transmittance(studs: f32) -> vec3<f32> {
    let density = pow(lighting.fog_range.z, DENSITY_POWER);
    return exp(-studs * density * DENSITY_FADE * lighting.calibration.x * FADE_TINT);
}

/// Classic fog is linear in view distance; an Atmosphere replaces it with an
/// exponential falloff toward the hazed sky.
///
/// The quality level's render distance is not faded in here: Roblox culls
/// whole parts past it (`cull.rs` does the same), so a baseplate reaching
/// past the distance is still drawn whole. Fading per pixel washed the far
/// half of one into the sky at the low levels.
fn fade(color: vec3<f32>, to_eye: vec3<f32>, distance: f32) -> vec3<f32> {
    var faded: vec3<f32>;
    if lighting.fog_color.w > 0.5 {
        // `Atmosphere.StartDistance` (`fog_range.x`) holds the haze back.
        let visible = transmittance(max(distance - lighting.fog_range.x, 0.0));
        faded = mix(distance_color(-to_eye), color, visible);
    } else {
        let water = lighting.fog_range.w > 0.5;
        // Murky water closes in at once: no stud of slack there.
        let span = max(lighting.fog_range.y - lighting.fog_range.x, select(1.0, 1.0e-3, water));
        let visible = saturate((lighting.fog_range.y - distance) / span);
        if water {
            // Under water the real client blends in gamma-encoded colour
            // (see `renderer::underwater`).
            let encoded = mix(sqrt(lighting.fog_color.rgb), sqrt(max(color, vec3<f32>(0.0))), visible);
            faded = encoded * encoded;
        } else {
            faded = mix(lighting.fog_color.rgb, color, visible);
        }
    }

    return faded;
}
