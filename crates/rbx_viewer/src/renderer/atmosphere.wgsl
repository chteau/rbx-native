// Classic fog and Roblox's `Atmosphere`, split out of lighting.wgsl to keep that
// file under the 400-line limit (see `renderer::pipeline`, which concatenates
// this snippet wherever it concatenates lighting.wgsl). Reads the same
// `LightingUniform` and calls `sky_flat`, both declared there, WGSL compiles
// every concatenated snippet as one module, so the split is for readability
// only and changes nothing about how the shader resolves names.

// Optical depth per stud per unit Density, split across RGB channels
// (770/1200/1980 stud half-distances in blue/green/red at Density 1) to match
// Roblox's blue-shifted distance haze. Empirical: Roblox publishes no formula.
// Quartered from the initial fit across three captures, and still a trade-off,
// a Density 0.2 canyon wants no haze at 200 studs while a Density 0.3 plate
// wants more at 300, which no linear-in-Density exponential can give both.
// The scale itself, 0.0013 as tuned, is `lighting.calibration.x`, which the
// user can recalibrate (Studio Settings › Viewport › Advanced).
const ATMOSPHERE_SCATTER: vec3<f32> = vec3<f32>(0.389, 0.641, 1.0);
// Offset is a 0-1 dial in Studio; this is the clear radius it buys at 1.
const ATMOSPHERE_OFFSET_STUDS: f32 = 400.0;

// How much of the haze is `Color` (tinted by `Decay`), the rest being the sky
// it scatters: the real client's horizon under a yellow `Color` stays a pale
// sky blue (the `atmosphere` fidelity scene).
const HAZE_COLOR_WEIGHT: f32 = 0.35;

/// Colour the haze scatters toward, for a ray travelling `direction`.
///
/// `Decay` is a hue rather than a radiance, Studio's haze away from the sun is
/// as bright as `Color`, not as dark as `Decay`, so it is normalized to its own
/// strongest channel before tinting, and fades out over the half of the sky
/// facing the sun.
fn haze_color(direction: vec3<f32>) -> vec3<f32> {
    let decay = lighting.atmosphere_decay.rgb;
    let tint = decay / max(max(decay.r, max(decay.g, decay.b)), 1e-3);
    let toward_sun = dot(direction, normalize(lighting.sun_direction.xyz));
    // Dimmed with the sky itself: the haze is lit by it, so a night horizon
    // fades to dark blue rather than to the daytime white.
    let lit = lighting.atmosphere_color.rgb
        * mix(tint, vec3<f32>(1.0), sqrt(saturate(toward_sun * 0.5 + 0.5)));
    return mix(sky_flat(), lit, HAZE_COLOR_WEIGHT) * lighting.sky_tint.rgb;
}

// The sky is hazed by the same atmosphere, on an air mass that thickens toward
// the horizon: `SKY_DEPTH / (sin(elevation) + SKY_FLOOR)` studs of travel.
// Fitted on the red channel of the same capture, the one Studio does not run
// out of headroom in: its sky is a third of the way to the haze colour two
// degrees up and barely a twentieth at twenty-six, which is a far steeper
// profile than the eye expects, the white band is narrow and the zenith keeps
// the panel's own blue.
const ATMOSPHERE_SKY_DEPTH: f32 = 42.0;
const ATMOSPHERE_SKY_FLOOR: f32 = 0.013;
// `Atmosphere.Haze`, approximated: Roblox thickens the white band along the
// horizon with it, which is what more air on the same view ray does, so it is
// applied as a multiplier on that air mass. Studio's slider stops at 10, where
// this leaves the band some six times deeper and the zenith still blue.
const HAZE_AIR_MASS_GAIN: f32 = 0.5;

/// The sky seen along `direction` through the atmosphere, its panel colour
/// `color`: what the skybox draws, and what the environment probe hands a
/// reflection, so a floor mirroring the horizon at a grazing angle mirrors
/// its haze too (`atmosphere_floor`: the far floor was 5 to 10 levels too
/// blue, reflecting the bare panel's blue).
fn hazed_sky(color: vec3<f32>, direction: vec3<f32>) -> vec3<f32> {
    let haze = 1.0 + lighting.atmosphere_extra.y * HAZE_AIR_MASS_GAIN;
    let air_mass = ATMOSPHERE_SKY_DEPTH * haze / (max(direction.y, 0.0) + ATMOSPHERE_SKY_FLOOR);
    return mix(haze_color(direction), color, transmittance(air_mass));
}

/// What fraction of a ray survives `studs` of atmosphere, per channel.
fn transmittance(studs: f32) -> vec3<f32> {
    return exp2(-studs * lighting.fog_range.z * lighting.calibration.x * ATMOSPHERE_SCATTER);
}

/// Classic fog is linear in view distance; an Atmosphere replaces it with an
/// exponential falloff whose colour leans toward the sun.
///
/// The quality level's render distance is not faded in here: Roblox culls
/// whole parts past it (`cull.rs` does the same), so a baseplate reaching
/// past the distance is still drawn whole. Fading per pixel washed the far
/// half of one into the sky at the low levels.
fn fade(color: vec3<f32>, to_eye: vec3<f32>, distance: f32) -> vec3<f32> {
    var faded: vec3<f32>;
    if lighting.fog_color.w > 0.5 {
        // `Atmosphere.StartDistance` (`fog_range.x`) holds the haze back
        // that many studs on top of what Offset clears.
        let clear = ATMOSPHERE_OFFSET_STUDS * lighting.fog_range.w + lighting.fog_range.x;
        let visible = transmittance(max(distance - clear, 0.0));
        faded = mix(haze_color(-to_eye), color, visible);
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
