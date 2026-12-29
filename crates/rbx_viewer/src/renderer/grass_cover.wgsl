// What `Terrain.Decoration`'s grass keeps out of itself and off the ground it
// stands on, shared by `grass.wgsl` and `terrain.wgsl`. Roblox's blades cast
// real shadows on each other; a field of them is far too many for the shadow
// map, so this is the share of light that finds a way between them.

struct GrassLook {
    // Linear colour in xyz, the longest blade in studs in w.
    tint: vec4<f32>,
    // The wind's unit direction in xz, how far it leans the blades in w.
    wind: vec4<f32>,
    // x: the reach in studs, y: whole flutter cycles per shimmer period,
    // z: whole gust cycles per period, w: the quality level's density (0 to
    // 1). Whole cycles, so the loop has no seam.
    params: vec4<f32>,
}

// How much of the longest blade's height the carpet is about closed up to,
// how much of the sun a stud across it takes, and of the sky a stud down.
const GRASS_CLOSED: f32 = 0.62;
const GRASS_THICKNESS: f32 = 1.6;
const GRASS_SKY_THICKNESS: f32 = 0.75;
// From far off the tips and the gaps between them run into one tone: the
// distance, in studs, by which they are halfway there, and that tone.
const GRASS_SHADE_FADE: f32 = 60.0;
const GRASS_EVENED: vec2<f32> = vec2<f32>(0.36, 0.6);

// `scatter::density_at`, per blade.
fn grass_density(look: GrassLook, studs: f32) -> f32 {
    let reach = look.params.x;
    if reach <= 0.0 {
        return 0.0;
    }
    return look.params.w * clamp((reach - studs) / (reach * (2.0 / 3.0)), 0.0, 1.0);
}

/// How much of the sun (x) and of the sky (y) gets down to `height` studs
/// over the roots, `studs` from the eye. The blades stand upright, so a sun
/// straight above shines down between them and a low one is soon caught.
fn grass_cover(look: GrassLook, height: f32, studs: f32) -> vec2<f32> {
    let density = grass_density(look, studs);
    let depth = max(look.tint.w * GRASS_CLOSED - height, 0.0) * density;
    let light = normalize(lighting.sun_direction.xyz);
    let slant = length(light.xz) / max(abs(light.y), 0.1);
    let shade = exp(-depth * vec2<f32>(GRASS_THICKNESS * slant, GRASS_SKY_THICKNESS));
    let far = studs * studs / (studs * studs + GRASS_SHADE_FADE * GRASS_SHADE_FADE);
    return mix(shade, mix(vec2<f32>(1.0), GRASS_EVENED, density), far);
}
