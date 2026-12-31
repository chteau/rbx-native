// Roblox's shading model, concatenated into every surface shader (WGSL has no
// #include). Owns bind group 0; passes only need to declare vertex data and call
// `shade`. Two directional lamps, ambient term, Blinn-Phong specular, environment
// probe and fog on linear values; HDR output survives bloom.

struct Uniforms {
    view_projection: mat4x4<f32>,
    // xy: the frame's pixel size, which is what turns a fragment's own
    // `@builtin(position)` into the screen UV a refracting surface samples
    // the scene behind itself at (see `material.wgsl`). The outline passes
    // declare the same pair under their own `Frame` struct. z: where the
    // `ForceField` pattern window is in its cycle, 0 to 1 (`pipeline::shimmer_phase`).
    viewport: vec4<f32>,
    // x: the alpha an opaque Neon surface writes: 0 where the bloom threshold
    // reads it (see `post.wgsl`'s `NEON_CAP`), 1 in a pass with no bloom
    // after it, a `ViewportFrame` bake, whose alpha is coverage.
    glow: vec4<f32>,
}

struct LightingUniform {
    // xyz: unit vector pointing at the sun. The second lamp is opposite it by
    // day and the moon by night (`fill_direction`).
    sun_direction: vec4<f32>,
    sun_color: vec4<f32>,
    fill_color: vec4<f32>,
    ambient: vec4<f32>,
    // xyz: classic fog colour. w: 0 for classic fog, 1 for an Atmosphere.
    fog_color: vec4<f32>,
    // x: fog start, y: fog end, z: atmosphere density, w: 1 under water.
    fog_range: vec4<f32>,
    atmosphere_color: vec4<f32>,
    // How fast the glare falls off round the sun, per channel, from `Decay`.
    atmosphere_decay: vec4<f32>,
    // xyz: the eye, in world space.
    camera: vec4<f32>,
    // x: exp2(ExposureCompensation), y: EnvironmentSpecularScale,
    // z: EnvironmentDiffuseScale, already weighted (see renderer::lighting),
    // w: highest mip level of the cube map.
    tuning: vec4<f32>,
    // xyz: what the sky, its bounce and its haze are multiplied by at this time
    // of day, white by day, a dim blue at night. w: how much of the star field
    // shows, 0 by day to 1 at night.
    sky_tint: vec4<f32>,
    // x: Atmosphere.Glare, y: Atmosphere.Haze.
    atmosphere_extra: vec4<f32>,
    // Cosine-weighted sky irradiance at +X, -X, +Y, -Y, +Z, -Z, which is what
    // the diffuse environment term is rebuilt from.
    sky_irradiance: array<vec4<f32>, 6>,
    // World space to the shadow map's own clip space.
    light_view_projection: mat4x4<f32>,
    // x: PCF kernel radius in texels, y: one texel in UV, z: one texel in studs,
    // w: the receiver's constant depth bias, already in [0, 1] depth units.
    shadow_params: vec4<f32>,
    // x: 0 with GlobalShadows off, +1 when the sun casts, -1 when the moon does
    // (which is the fill lamp at -L, see `crate::lighting`).
    shadow_lamp: vec4<f32>,
    // x: how many entries of `local_lights` are real. The buffer always holds at
    // least one, so this count is the only thing that says a scene has none.
    // y: 1 where local lights live in the voxel grid (every Technology but
    // Future, see `lights.wgsl`).
    locals: vec4<f32>,
    // x: 1 at the lean levels, where a material samples one projection
    // and no normal map (`material.wgsl`).
    // y: 1 where the environment terms sample the probe, 0 where they fall back
    // to one flat sky colour. z: 1 where terrain water ripples, w: 1 where it
    // reflects the scene (`water.wgsl`). They come from the graphics
    // quality level (see `crate::quality`), not from the place.
    quality: vec4<f32>,
    // `Clouds.Color`, as written.
    clouds_color: vec4<f32>,
    // x: Cover, 0 drawing nothing. y: Density.
    clouds_extra: vec4<f32>,
    // The user's renderer calibration (`crate::lighting::Calibration`), its
    // defaults the tuned values described where each is read. x: atmosphere
    // density scale (`atmosphere.wgsl`), y: Plastic's specular strength.
    calibration: vec4<f32>,
    // x: the quality level's share of the environment's specular on a
    // surface, 0 up to level 5 (`crate::quality`). Reflectance keeps it all.
    env_specular: vec4<f32>,
    // `Lighting.Ambient`, what a surface the sky grid finds closed in gets
    // instead of `ambient`.
    indoor_ambient: vec4<f32>,
    // The sky grid (`renderer::skylight`): xyz its lowest corner, w 1 while
    // it is in use; then xyz one over its extent in studs, w 1 where its lamp
    // channel shades (GlobalShadows on).
    sky_grid_min: vec4<f32>,
    sky_grid_scale: vec4<f32>,
    // What the lowest levels read instead of working it out per fragment, see
    // `renderer::lighting::lean` for what each stands for.
    lean_sun: vec4<f32>,
    lean_fill: vec4<f32>,
    lean_sky: array<vec4<f32>, 6>,
    lean_env: vec4<f32>,
    lean_far: vec4<f32>,
    lean_far_sun: vec4<f32>,
    lean_fade: vec4<f32>,
}

@group(0) @binding(0) var<uniform> uniforms: Uniforms;
@group(0) @binding(1) var<uniform> lighting: LightingUniform;
@group(0) @binding(2) var env_cube: texture_cube<f32>;
@group(0) @binding(3) var env_sampler: sampler;
@group(0) @binding(4) var shadow_map: texture_depth_2d;
@group(0) @binding(5) var shadow_sampler: sampler_comparison;
// r: how much of the sky the air around a point sees, g: how much of the
// lamp casting shadows (see `crate::lighting::skylight`), b: the share of the
// voxel-lit local lights it gets (`skylight::lamps`).
@group(0) @binding(12) var sky_grid: texture_3d<f32>;

// Plastic, the default part material. Roblox derives the exponent from one
// per-material parameter `p` as `p * 0.5036`; `PLASTIC_SHININESS` is that at
// the `p` near 60 a plain plastic part lands on. The strength has no such
// primary-source derivation, Roblox publishes no formula for it, so it is
// empirically tuned instead: low enough that an upward face reflecting the
// sky never reads as a mirror, high enough that a curved part shows a real
// highlight against the sun the way Studio's does. This is the highlight's
// strength at full EnvironmentSpecularScale; the term is scaled by that dial
// in `shade`, so a place that sets it to 0 is matte here whatever this value
// is (see `shade` for why). Verified against the material-sample fixture
// (scale 1, glossy) and marked.rbxl (scale 0, matte).
const PLASTIC_SHININESS: f32 = 15.0;
// How much of `spec_strength` the sun's own highlight takes. Fitted on the
// stage and material fidelity scenes (M9): the real client's sun highlight is
// broad and about half as strong as the reflection's dial. It does not follow
// EnvironmentSpecularScale: in Studio the stage floor near the camera, looking
// toward the sun, reads 145 at scale 1 and still 138 at scale 0 (`v_env0`),
// where a highlight cut to half of this left it at 114.
const SUN_SPECULAR: f32 = 0.35;
// The strength itself is `lighting.calibration.y`, 0.28 unless the user has
// recalibrated it (Studio Settings › Viewport › Advanced).
const PLASTIC_ROUGHNESS: f32 = 0.62;
// SmoothPlastic is glossier: read off a floor of it on the real client, from
// its reflection of the sky and from its sun highlight alike. Plastic's is the
// one value that fits every plain scene the client was captured in.
const SMOOTH_PLASTIC_ROUGHNESS: f32 = 0.45;
// What a `Reflectance` part shows of the sky is sharper than its gloss.
const MIRROR_ROUGHNESS: f32 = 0.25;

// Roblox samples its environment probe at `(0.089 + roughness * 0.911) * 5`,
// the 5 being the top mip of its own probe. That fraction is only meaningful
// alongside the size the probe starts from: Studio's reflections are famously
// soft, a Reflectance 1 plastic part shows a sky gradient blurred over some
// ten degrees, not a mirror, which puts its base face at about 32 texels.
// Reading the curve as an absolute resolution instead of a fraction of *our*
// chain is what keeps a 1024-texel sky from turning every reflective part into
// a mirror.
const ENV_LOD_BIAS: f32 = 0.089;
const ENV_LOD_SLOPE: f32 = 0.911;
const PROBE_TOP_MIP: f32 = 5.0;
const PROBE_LOG2_FACE: f32 = 5.0;

// Half-width of the PCF grid: 5x5 taps, each already hardware-filtered over
// 2x2 texels, which is as far as a kernel can be stretched before the gaps in it
// start showing up as banding along a shadow edge.
const PCF_HALF: i32 = 2;

// Below this the kernel is narrower than the bilinear footprint of a single tap,
// so the other twenty-four would return exactly the same value: ShadowSoftness 0
// is a hard edge and costs one tap.
const PCF_MIN_RADIUS: f32 = 0.5;

struct Surface {
    albedo: vec3<f32>,
    normal: vec3<f32>,
    world_position: vec3<f32>,
    /// `BasePart.Reflectance`: how much of the surface's own colour is the
    /// sky's in it instead.
    reflectance: f32,
    /// 1 on a metal, see `metal_share`.
    metalness: f32,
    /// What the sun's highlight and the sky's gloss are worked out from.
    roughness: f32,
    /// How much of both it gets, 0 on what never shines.
    gloss: f32,
    /// The same highlight for the place's own lights, as Blinn-Phong.
    shininess: f32,
    spec_strength: f32,
    /// How much of the lamps (x) and of the ambient and the sky (y) whatever
    /// stands around it takes, and of the sky's own light on top (z): nothing
    /// but in a carpet of grass. Below 0 is more than a face would get.
    hidden: vec3<f32>,
}

/// A surface with Plastic's material constants, which is also what every
/// material without a texture pack falls back to.
fn plastic(
    albedo: vec3<f32>,
    normal: vec3<f32>,
    world_position: vec3<f32>,
    reflectance: f32,
) -> Surface {
    var surface: Surface;
    surface.albedo = albedo;
    surface.normal = normal;
    surface.world_position = world_position;
    surface.reflectance = reflectance;
    surface.metalness = 0.0;
    surface.roughness = PLASTIC_ROUGHNESS;
    surface.gloss = 1.0;
    surface.shininess = PLASTIC_SHININESS;
    surface.spec_strength = lighting.calibration.y;
    return surface;
}

// sign() answers 0 for 0, which would leave a flat component belonging to no
// face at all; the positive face claims it, as it does on the CPU.
fn sign_of(component: f32) -> f32 {
    return select(-1.0, 1.0, component >= 0.0);
}

// The face a surface point belongs to, as the signed unit axis its normal leans
// on most: what wraps a decal round a cylinder instead of leaving it standing
// out as a flat plate, and what picks the plane a material is projected along.
// Ties go to Y, then X, so a wedge's 45-degree slope reads as Top, which is the
// plane its material is projected along; `textured.wgsl` sends a wedge's decals
// to Front instead, the face Roblox paints a slope with.
//
// Mirrors `dominant` in `textures/face.rs`, where the rule is unit-tested; the
// two must agree or a decal lands on the wrong face.
fn dominant_axis(normal: vec3<f32>) -> vec3<f32> {
    let axis = abs(normal);
    if axis.y >= axis.x && axis.y >= axis.z {
        return vec3<f32>(0.0, sign_of(normal.y), 0.0);
    }
    if axis.x >= axis.z {
        return vec3<f32>(sign_of(normal.x), 0.0, 0.0);
    }
    return vec3<f32>(0.0, 0.0, sign_of(normal.z));
}

// The sky as one colour: the mean of the six cardinal irradiance values, which
// for a sky of uniform radiance is exactly that radiance.
fn sky_flat() -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    for (var face = 0; face < 6; face++) {
        sum += lighting.sky_irradiance[face].rgb;
    }
    return sum / 6.0;
}

// Tinted like the sky it is: the probe holds one set of daylight panels, so
// without this a night scene would still show a bright blue reflection.
//
// Below quality level 6 the probe is not sampled at all: a `Reflectance` part
// takes the flat sky colour instead (a surface's own environment specular is
// gone there anyway, see `lighting.env_specular`).
fn env_sample(direction: vec3<f32>, level: f32) -> vec3<f32> {
    if lighting.quality.y < 0.5 {
        return sky_flat() * lighting.sky_tint.rgb;
    }
    let sky = textureSampleLevel(env_cube, env_sampler, direction, level).rgb * lighting.sky_tint.rgb;
    if lighting.fog_color.w > 0.5 {
        return hazed_sky(sky, direction);
    }
    return sky;
}

/// Mip level a surface of this roughness reflects from, as the level whose
/// texels are as coarse as Roblox's own probe would be.
fn env_level(roughness: f32) -> f32 {
    let top_mip = lighting.tuning.w;
    let probe = PROBE_TOP_MIP * (ENV_LOD_BIAS + roughness * ENV_LOD_SLOPE);
    return clamp(top_mip - PROBE_LOG2_FACE + probe, 0.0, top_mip);
}

const SKY_UP_GAIN: f32 = 1.1;

/// The sky's own irradiance on a surface, rebuilt from the six cardinal values
/// the uniform carries: an ambient cube, whose squared weights sum to one for
/// any unit normal and are exact on the axes themselves.
///
/// The light from straight above is lifted by [`SKY_UP_GAIN`] once the sun
/// is up: the real client lights a floor in shadow by day that much more
/// than the sky's integral gives, and no more at dusk (`evening`).
fn sky_ambient(normal: vec3<f32>) -> vec3<f32> {
    let weight = normal * normal;
    let x = select(lighting.sky_irradiance[1], lighting.sky_irradiance[0], normal.x >= 0.0);
    let high = saturate((normalize(lighting.sun_direction.xyz).y - 0.05) / 0.2);
    let up = lighting.sky_irradiance[2].rgb * mix(1.0, SKY_UP_GAIN, high);
    let y = select(lighting.sky_irradiance[3].rgb, up, normal.y >= 0.0);
    let z = select(lighting.sky_irradiance[5], lighting.sky_irradiance[4], normal.z >= 0.0);
    let irradiance = x.rgb * weight.x + y * weight.y + z.rgb * weight.z;
    return irradiance * lighting.tuning.z * lighting.sky_tint.rgb;
}

// How far along its normal a surface reads the sky grid: a whole voxel, so a
// wall reads the air on its own side rather than the voxel its part shares
// with the other side.
const SKY_GRID_LIFT: f32 = 4.0;
// The same for a wall's sky alone, which the real client reads a little
// further out: walls at every half stud of the grid agree on it.
const SKY_WALL_LIFT: f32 = 6.3;
// And for a face turned down, which reads the middle of the layer under it:
// the darkest there is, right under a roof.
const SKY_ROOF_LIFT: f32 = 2.0;
// How far out of a surface that lift starts, in studs. Most ceilings and floors
// sit exactly on a line of the grid, where rounding alone would pick the layer
// above for one pixel and the one below for the next: from here all of them
// read the one the surface faces.
const SKY_GRID_NUDGE: f32 = 0.05;
// Over how many studs the grid fades to open sky at its edges, so moving it
// with the camera never shows a seam.
const SKY_GRID_FADE: f32 = 16.0;

/// How much of the sky (x) and of the casting lamp (y) reach this surface,
/// read from the camera's sky grid. Roblox's shaders read their own grid the
/// same way (`LightGridSkylightTexture`): the first channel scales
/// `OutdoorAmbient` and every sky term, the second the sun on top of its
/// shadow map, and outside the grid both are 1.
fn sky_access(world_position: vec3<f32>, normal: vec3<f32>) -> vec2<f32> {
    if lighting.sky_grid_min.w < 0.5 {
        return vec2<f32>(1.0);
    }
    let level = vec3<f32>(normal.x, 0.0, normal.z);
    let surface = world_position + normal * SKY_GRID_NUDGE;
    let lamp = max(
        layer_at(surface + normal * SKY_GRID_LIFT).y,
        layer_at(surface + level * SKY_GRID_LIFT).y,
    );
    let ahead = sky_before(surface, normal);
    let upright = dot(level, level);
    if upright < 0.01 {
        return vec2<f32>(ahead, lamp);
    }
    let far = sky_grid_at(surface + level * SKY_WALL_LIFT).x;
    return vec2<f32>(mix(ahead, far, upright), lamp);
}

/// The sky in front of a surface along its normal.
fn sky_before(surface: vec3<f32>, normal: vec3<f32>) -> f32 {
    let lift = mix(SKY_GRID_LIFT, SKY_ROOF_LIFT, saturate(-normal.y));
    return sky_grid_at(surface + normal * lift).x;
}

/// How much of the voxel-lit local lights reaches this surface, read from the
/// air in front of it the way `sky_access` reads the sky: a face turned away
/// from a lamp reads air the lamp still reaches, a wall's far side the air
/// past it, which the wall keeps dark. A wall's is blended up it, or it would
/// have a step every four studs; a floor's comes from one layer, or it would
/// take in the shade of what stands higher (`local_lights`).
fn light_share(world_position: vec3<f32>, normal: vec3<f32>) -> f32 {
    if lighting.sky_grid_min.w < 0.5 {
        return 1.0;
    }
    let level = vec3<f32>(normal.x, 0.0, normal.z);
    let surface = world_position + normal * SKY_GRID_NUDGE;
    let ahead = surface + normal * SKY_GRID_LIFT;
    if normal.y > 0.99 {
        return layer_at(ahead).z;
    }
    let share = max(sky_grid_at(ahead).y, sky_grid_at(surface + level * SKY_GRID_LIFT).y);
    let up = max(normal.y, 0.0);
    return mix(share, layer_at(ahead).z, up * up);
}

/// The sky (x) and the local lights (y) at a point, filtered all three ways as
/// the real client has them: read from one layer at a time, walls had a step
/// every four studs.
fn sky_grid_at(point: vec3<f32>) -> vec2<f32> {
    let uvw = (point - lighting.sky_grid_min.xyz) * lighting.sky_grid_scale.xyz;
    let inside = in_grid(uvw);
    if inside <= 0.0 {
        return vec2<f32>(1.0);
    }
    return mix(vec2<f32>(1.0), textureSampleLevel(sky_grid, env_sampler, uvw, 0.0).rb, inside);
}

/// The sky (x), the casting lamp (y) and the local lights (z) at a point,
/// filtered across, but read from the one layer the point is in. With the
/// lamp blended up and down, the bottom two studs of every part would take in
/// the dark of the baseplate's own layer under it.
fn layer_at(point: vec3<f32>) -> vec3<f32> {
    let uvw = (point - lighting.sky_grid_min.xyz) * lighting.sky_grid_scale.xyz;
    let inside = in_grid(uvw);
    if inside <= 0.0 {
        return vec3<f32>(1.0);
    }
    let layers = f32(textureDimensions(sky_grid).y);
    let layer = (floor(uvw.y * layers) + 0.5) / layers;
    let access = textureSampleLevel(sky_grid, env_sampler, vec3<f32>(uvw.x, layer, uvw.z), 0.0).rgb;
    return mix(vec3<f32>(1.0), access, inside);
}

/// How much the grid counts at `uvw`: 1 well inside, 0 at its edges and out.
fn in_grid(uvw: vec3<f32>) -> f32 {
    let edge = min(uvw, vec3<f32>(1.0) - uvw) / (SKY_GRID_FADE * lighting.sky_grid_scale.xyz);
    return saturate(min(edge.x, min(edge.y, edge.z)));
}

/// How much of the casting lamp reaches this point, 0 (fully shadowed) to 1.
///
/// The receiver is pushed along its own normal before being projected, by about
/// the world width of the kernel and only where the lamp grazes it. That offset
/// is what keeps a surface from shadowing itself once the kernel reaches into
/// neighbouring texels, and, unlike a bigger depth bias, it slides the lookup
/// *along* the surface instead of lifting the shadow off the foot of its caster.
fn lamp_visibility(world_position: vec3<f32>, normal: vec3<f32>, facing: f32) -> f32 {
    if abs(lighting.shadow_lamp.x) < 0.5 {
        return 1.0;
    }

    let radius = lighting.shadow_params.x;
    let grazing = saturate(1.0 - abs(facing));
    let offset = normal * lighting.shadow_params.z * (1.0 + radius) * grazing;
    let clip = lighting.light_view_projection * vec4<f32>(world_position + offset, 1.0);
    let ndc = clip.xyz / clip.w;
    // Outside the map is lit, not shadowed: the map only covers the near few
    // hundred studs, and anything past it has no caster on record.
    let uv = vec2<f32>(ndc.x, -ndc.y) * 0.5 + vec2<f32>(0.5);
    if any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || ndc.z < 0.0 || ndc.z > 1.0 {
        return 1.0;
    }

    let depth = ndc.z - lighting.shadow_params.w;
    if radius < PCF_MIN_RADIUS {
        return textureSampleCompareLevel(shadow_map, shadow_sampler, uv, depth);
    }

    // A plain grid rather than a rotated disc: the taps are already spread over
    // whole texels by the comparison sampler's own bilinear filter, so the
    // banding a disc is meant to break up never forms.
    let step = radius * lighting.shadow_params.y / f32(PCF_HALF);
    var lit = 0.0;
    for (var y = -PCF_HALF; y <= PCF_HALF; y++) {
        for (var x = -PCF_HALF; x <= PCF_HALF; x++) {
            let tap = uv + vec2<f32>(f32(x), f32(y)) * step;
            lit += textureSampleCompareLevel(shadow_map, shadow_sampler, tap, depth);
        }
    }
    let taps = f32(2 * PCF_HALF + 1);
    return lit / (taps * taps);
}

/// The sky as light on the frame's own square.
fn squared_sky(sky: vec3<f32>) -> vec3<f32> {
    return squared(sky / FRAME_WHITE) * FRAME_WHITE;
}

/// How much of a metal a surface is. The real client only makes one as far as
/// `EnvironmentSpecularScale` (`tuning.y`) says: at 0 polished Metal is paint.
fn metal_share(metalness: f32) -> f32 {
    return saturate(metalness * lighting.tuning.y);
}

/// The surface's own colour, some of it the sky's where it has `Reflectance`.
/// Whatever lights the surface lights that too, so a mirror in the dark is
/// dark, and `EnvironmentSpecularScale` has no say (the real client, at five
/// scales, in ambient light and in the sun).
fn mirrored_albedo(albedo: vec3<f32>, reflectance: f32, sky: vec3<f32>) -> vec3<f32> {
    return mix(albedo, sky / FRAME_WHITE, saturate(reflectance));
}

/// How much of the sky a face of this roughness shows at this angle, looked at
/// straight on it shows `f0`: Karis' analytic fit of the split-sum BRDF
/// ("Physically Based Shading on Mobile"). The real client's plain floor in
/// shade follows it to a few hundredths at every angle from 2 to 30 degrees,
/// at the roughness its sun highlight has too: a fifth of the sky from ten
/// degrees down, a fifteenth at thirty.
fn env_brdf(f0: vec3<f32>, roughness: f32, n_dot_v: f32) -> vec3<f32> {
    let r = roughness * vec4<f32>(-1.0, -0.0275, -0.572, 0.022) + vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let a004 = min(r.x * r.x, exp2(-9.28 * n_dot_v)) * r.x + r.y;
    let gain = 1.0 + ROUGH_SHEEN * max(roughness - PLASTIC_ROUGHNESS, 0.0);
    return max(f0 * (r.z - 1.04 * a004) + 1.04 * a004 + r.w, vec3<f32>(0.0)) * gain;
}

const DIELECTRIC_F0: f32 = 0.04;
/// What materials rougher than Plastic show over that: Concrete shines nearly as
/// much as Marble on the real client.
const ROUGH_SHEEN: f32 = 4.2;

/// The sun's highlight per unit of light falling on the face: GGX with
/// Smith's shadowing and Schlick's Fresnel. Fitted on the same floor filmed
/// with the sun 7 to 52 degrees up, where it takes [`SUN_HIGHLIGHT`] of what
/// the formula gives.
fn sun_highlight(
    f0: vec3<f32>,
    roughness: f32,
    n_dot_l: f32,
    n_dot_v: f32,
    n_dot_h: f32,
    v_dot_h: f32,
) -> vec3<f32> {
    // A mirror's highlight would be a point no pixel holds.
    let rough = max(roughness, 0.1);
    let alpha2 = rough * rough * rough * rough;
    let lobe = n_dot_h * n_dot_h * (alpha2 - 1.0) + 1.0;
    let k = (rough + 1.0) * (rough + 1.0) / 8.0;
    let shadowing = (n_dot_l * (1.0 - k) + k) * (n_dot_v * (1.0 - k) + k);
    let fresnel = f0 + (1.0 - f0) * pow(1.0 - v_dot_h, 5.0);
    return fresnel * (SUN_HIGHLIGHT * alpha2 / (lobe * lobe) / (4.0 * shadowing));
}

const SUN_HIGHLIGHT: f32 = 0.74;
/// The user's own dial for gloss (`lighting.calibration.y`) at rest.
const SPEC_STRENGTH_AT_REST: f32 = 0.28;

/// How `lean/shade.wgsl` lifts its cheaper highlight toward a low sun.
const SUN_FRESNEL_GAIN: f32 = 24.0;
const GLINT_GAIN: f32 = 60.0;

/// The fill lamp's direction: opposite the sun by day, the moon by night,
/// which the real client puts at the sun's direction with X and Y turned round
/// and Z kept. `crate::lighting::Lighting::fill_direction` is the same.
fn fill_direction() -> vec3<f32> {
    let sun = normalize(lighting.sun_direction.xyz);
    let day = saturate((sun.y + TWILIGHT_BAND) / (2.0 * TWILIGHT_BAND));
    let moon = vec3<f32>(-sun.x, -sun.y, sun.z);
    return normalize(mix(moon, -sun, day));
}

const TWILIGHT_BAND: f32 = 0.1;

// Whether this pass draws on the frame (see `frame.wgsl`). `lean::source` turns it off where a
// picture is drawn straight to what a display shows (a `ViewportFrame`).
const GAMMA_FRAME: bool = true;

fn framed(color: vec4<f32>) -> vec4<f32> {
    if !GAMMA_FRAME {
        return color;
    }
    return vec4<f32>(to_frame(color.rgb), color.a);
}

/// The light on a matte white face, with nothing on the way to the eye: what
/// `shade` gives its albedo.
fn light_on(position: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    let light = normalize(lighting.sun_direction.xyz);
    let facing = dot(normal, light);
    let fill_facing = dot(normal, fill_direction());
    let lamp = lighting.shadow_lamp.x;
    let visibility = lamp_visibility(position, normal, select(fill_facing, facing, lamp > 0.0));
    let access = sky_access(position, normal);
    let grid_lamp = mix(1.0, access.y, lighting.sky_grid_scale.w);
    let direct = lighting.sun_color.rgb * saturate(facing) * select(grid_lamp, visibility, lamp > 0.5)
        + lighting.fill_color.rgb * saturate(fill_facing) * select(grid_lamp, visibility, lamp < -0.5);
    let ambient = mix(lighting.indoor_ambient.rgb, lighting.ambient.rgb, access.x)
        + sky_ambient(normal) * access.x;
    let locals = local_terms(
        Receiver(position, normal, normal, 1.0, 0.0),
        u32(max(lighting.locals.x, 0.0))
    );
    return (direct + ambient + locals.diffuse) * lighting.tuning.x;
}

/// The whole model, per fragment: two lamps, ambient, specular, environment,
/// exposure and fog. Returns linear colour clamped to the displayable range,
/// Roblox squares it down into a gamma-2 target here, which an `*Srgb` render
/// target does for us on write.
fn shade(surface: Surface) -> vec3<f32> {
    let normal = normalize(surface.normal);
    let light = normalize(lighting.sun_direction.xyz);
    let offset = lighting.camera.xyz - surface.world_position;
    let distance = length(offset);
    let to_eye = offset / max(distance, 1e-4);

    // Two lamps, the sun and a dim fill: what stops a face turned away from
    // the sun reading as a flat silhouette, and the moon at night.
    let facing = dot(normal, light);
    let fill_facing = dot(normal, fill_direction());
    // Only the lamp above the horizon is occluded, and only its own term.
    // Ambient and sky irradiance stay whole, which is what makes a Studio
    // shadow on a grey baseplate read as pure blue sky rather than as black.
    let lamp = lighting.shadow_lamp.x;
    let toward_lamp = select(fill_facing, facing, lamp > 0.0);
    let visibility = lamp_visibility(surface.world_position, normal, toward_lamp);
    // The grid shades a lamp the shadow map doesn't: the fill by day, and
    // both at a level with no shadow map, where it is all the shadow a
    // surface gets. Where the map does shade a lamp it is the sharper of the
    // two, and the grid's 4-stud cells would only smudge a dark rim around
    // the foot of every part on top. `GlobalShadows` off turns it off.
    let access = sky_access(surface.world_position, normal) * vec2<f32>(1.0 - surface.hidden.y, 1.0);
    let grid_lamp = mix(1.0, access.y, lighting.sky_grid_scale.w);
    let sun_lit = select(grid_lamp, visibility, lamp > 0.5) * (1.0 - surface.hidden.x);
    let fill_lit = select(grid_lamp, visibility, lamp < -0.5) * (1.0 - surface.hidden.x);
    let direct = lighting.sun_color.rgb * saturate(facing) * sun_lit
        + lighting.fill_color.rgb * saturate(fill_facing) * fill_lit;

    // Indoor `Ambient` everywhere, `OutdoorAmbient` above it and the sky's own
    // light only as far as the grid sees the sky.
    let ambient = mix(lighting.indoor_ambient.rgb, lighting.ambient.rgb, access.x);
    let sky = sky_ambient(normal) * (access.x * (1.0 - surface.hidden.z));
    let metal = metal_share(surface.metalness);
    let own = squared(surface.albedo);
    let f0 = mix(vec3<f32>(DIELECTRIC_F0), own, metal);

    let half_vector = normalize(light + to_eye);
    let n_dot_v = saturate(dot(normal, to_eye));
    let gloss = surface.gloss * lighting.calibration.y / SPEC_STRENGTH_AT_REST;
    let specular = gloss
        * sun_highlight(
            f0,
            surface.roughness,
            saturate(facing),
            n_dot_v,
            saturate(dot(normal, half_vector)),
            saturate(dot(to_eye, half_vector))
        )
        * saturate(facing)
        * sun_lit;

    // A closed-in surface mirrors the room, which is no brighter than its
    // ambient, not the sky.
    let mirrored = reflect(-to_eye, normal);
    let environment = mix(
        lighting.indoor_ambient.rgb,
        squared_sky(env_sample(mirrored, env_level(surface.roughness))),
        access.x
    );

    // The place's own lights, which reach every surface pass this file is
    // concatenated in front of.
    let locals = local_terms(
        Receiver(
            surface.world_position,
            normal,
            to_eye,
            surface.shininess,
            surface.spec_strength
        ),
        u32(max(lighting.locals.x, 0.0))
    );

    var albedo = own;
    if surface.reflectance > 0.0 {
        albedo = mirrored_albedo(
            albedo,
            surface.reflectance,
            squared_sky(env_sample(mirrored, env_level(MIRROR_ROUGHNESS))),
        );
    }
    // A metal has no colour of its own under the sun and the sky, only what it
    // mirrors of them. Ambient light, and lamps in the voxel grid, light it like
    // anything else.
    let aimed = direct + sky + locals.diffuse * (1.0 - lighting.locals.y);
    let even = ambient + locals.diffuse * lighting.locals.y;
    // Only the environment reflection follows EnvironmentSpecularScale
    // (`tuning.y`); the sun's own highlight stays whole at every value.
    var color = albedo * (even + aimed * (1.0 - metal))
        + (specular * lighting.sun_color.rgb
            + locals.specular * mix(vec3<f32>(1.0), own, metal)
            + environment * (lighting.tuning.y * lighting.env_specular.x * gloss)
                * env_brdf(f0, surface.roughness, n_dot_v));
    color = unsquared(color * lighting.tuning.x);

    return max(fade(color, to_eye, distance), vec3<f32>(0.0));
}
