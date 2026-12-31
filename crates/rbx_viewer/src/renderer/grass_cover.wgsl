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
// how much of the sun a stud down takes (more, by this power, the further the
// sun leans), and of the sky. These and the blades' own numbers in
// `grass.wgsl` are fitted together on the real client from 12 to 250 studs
// off, seen from straight above to along the ground, with the sun 9, 53 and
// 75 degrees up.
const GRASS_CLOSED: f32 = 0.45;
const GRASS_THICKNESS: f32 = 2.2;
const GRASS_SLANT_POWER: f32 = 1.5;
const GRASS_SKY_THICKNESS: f32 = 0.7;
// Far off only the lit tips are left to see: the distance, in studs, by which
// the shade between them is halfway gone, and the share of the sky they get.
const GRASS_SHADE_FADE: f32 = 270.0;
const GRASS_FAR_SKY: f32 = 0.5;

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
    let thickness = GRASS_THICKNESS * pow(slant, GRASS_SLANT_POWER);
    let shade = exp(-depth * vec2<f32>(thickness, GRASS_SKY_THICKNESS));
    let far = studs * studs / (studs * studs + GRASS_SHADE_FADE * GRASS_SHADE_FADE);
    return mix(shade, vec2<f32>(1.0, mix(1.0, GRASS_FAR_SKY, density)), far);
}
