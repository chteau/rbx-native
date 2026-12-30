// The resolve: everything that happens to the frame after the last triangle.
//
// The scene is drawn into an HDR target with nothing clamped, so this is where
// the range is closed: a BlurEffect (if enabled) replaces the sharp frame
// outright, the bloom is built from whatever cleared the effect's Threshold and
// added on top, a DepthOfFieldEffect mixes that same blurred copy back in by how
// far each pixel's reconstructed depth falls from the focus plane,
// SunRaysEffect's god-rays are marched in and added likewise, the result is
// tone mapped into the displayable range, and the ColorCorrectionEffect grades
// that displayable frame before an `*Srgb` target encodes it. Roblox orders
// bloom, tone map and colour correction the same way; its own tone map is a
// clamp and a square root into a gamma-2 target.

struct PostUniform {
    // x: BloomEffect.Intensity, y: its Threshold, z: the tent radius in texels
    // of the level being sampled (see renderer::post::bloom).
    bloom: vec4<f32>,
    // x: Brightness, y: Contrast, z: Saturation, w: 1 where a
    // ColorCorrectionEffect is enabled and 0 where the place has none.
    correction: vec4<f32>,
    // TintColor, as the raw components Studio shows: a gain, not a radiance.
    tint: vec4<f32>,
    // x: the tone curve: 0 a clamp (Default under Voxel or Compatibility, and
    // a ColorGradingEffect's TonemapperPreset.Retro under any), 2 `filmic`
    // (Default under ShadowMap or Future), up to 1 that share of it (Voxel or
    // Compatibility as night falls). y: 1 where a BlurEffect is enabled, 0
    // otherwise. z: the camera's near plane in studs, which is the whole of what
    // view_distance needs. w: 1 where a DepthOfFieldEffect is enabled.
    misc: vec4<f32>,
    // x/y: the sun's screen-space UV this frame (see
    // renderer::sun::sun_screen_position). z: SunRaysEffect.Intensity, 0 skips
    // the whole effect, whichever of "no effect", "moon lit" or "off-screen"
    // that came from. w: Spread.
    sun_rays: vec4<f32>,
    // DepthOfFieldEffect: x: FocusDistance and y: InFocusRadius, both in studs,
    // z: NearIntensity and w: FarIntensity, both 0-1 mixes. Whether any of it
    // applies at all is misc.w, not a zero in here.
    depth_of_field: vec4<f32>,
    // x: 1 on an orthographic frame, 0 on a perspective one, which
    // view_distance formula the depth buffer needs. y/z: the orthographic far
    // and near planes in studs (near is negative: the volume runs behind the
    // eye plane too, see camera::orthographic_range), meaningless when x is
    // 0. w unused.
    camera: vec4<f32>,
    // rgb: the sun rays' colour this hour, see lighting::sun::rays_at.
    sun_ray_color: vec4<f32>,
}

// What a ColorCorrectionEffect takes as the grey of a colour, on gamma-encoded
// values. Mirrors `LUMA` in `lighting::effects`.
const GRADE_LUMA: vec3<f32> = vec3<f32>(0.343, 0.535, 0.122);
// The `*Srgb` target's encode, near enough, so the grade below can work on the
// same values the screen shows and undo itself before the target re-encodes.
const DISPLAY_GAMMA: f32 = 2.2;

@group(0) @binding(0) var<uniform> post: PostUniform;
@group(1) @binding(0) var source: texture_2d<f32>;
@group(1) @binding(1) var source_sampler: sampler;
@group(2) @binding(0) var bloom: texture_2d<f32>;
@group(2) @binding(1) var bloom_sampler: sampler;
@group(3) @binding(0) var blur: texture_2d<f32>;
@group(3) @binding(1) var blur_sampler: sampler;
// The scene's own depth buffer, the one the opaque geometry was tested against,
// bound for reading now that the scene pass is over, in this group rather than a
// fifth one because a WebGPU device is only guaranteed four. Loaded, never
// sampled: a depth filtered across a silhouette is a depth no surface is at, and
// above one sample WGSL has no textureSample for a multisampled texture at all.
// That is also why `renderer::post` builds this shader twice, retyping this one
// line, see its DEPTH_BINDING.
@group(3) @binding(2) var scene_depth: texture_depth_2d;
// The depth-tested adornments, premultiplied, before the tone curve (see
// renderer::adornment and `composite_adornments`).
@group(3) @binding(3) var adornments: texture_2d<f32>;

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

/// The real client's tone curve under ShadowMap and Future, a rational
/// function fitted to its frames of a grey ramp lit at six known strengths
/// (see `crate::lighting`'s `FILMIC_SUN`). It lifts nothing below about 0.1,
/// rolls the highlights off and only reaches white near 2.
fn filmic(x: vec3<f32>) -> vec3<f32> {
    let curve = x * (FILMIC_A * x + FILMIC_B) / (x * (FILMIC_C * x + FILMIC_D) + FILMIC_E);
    return min(curve, vec3<f32>(1.0));
}

/// Where the real client's curve tops out, sRGB 253: in Studio 0.748
/// (Future) Neon greys 192 to 255 and plain white parts under a strong light
/// all read 253 with no glow (levels 1 to 5). A glow on top still lifts
/// them, to 254 with the reduced one and 255 with the full one, so the glow
/// is let past the cap, by [`GLOW_PAST_CAP`] times itself.
const TONE_CAP: f32 = 0.9823;
const GLOW_PAST_CAP: f32 = 0.016;

const FILMIC_A: f32 = 2.4536;
const FILMIC_B: f32 = 0.0353;
const FILMIC_C: f32 = 2.1029;
const FILMIC_D: f32 = 0.7171;
const FILMIC_E: f32 = 0.1414;

/// One oversized triangle rather than two: no vertex buffer, and no seam down
/// the diagonal where two triangles would meet.
@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOutput {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));

    var out: VertexOutput;
    out.clip_position = vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    out.uv = uv;
    return out;
}

fn source_texel() -> vec2<f32> {
    return 1.0 / vec2<f32>(textureDimensions(source));
}

/// The light of a texel of the scene (see `frame.wgsl`). Everything past the
/// scene here is in light.
fn light(texel: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(from_frame(texel.rgb), texel.a);
}

/// Four bilinear taps at the corners of one destination texel, i.e. a 4x4 box
/// of the source: what keeps a halved image from shimmering on the bright
/// pixels bloom exists to find.
fn box_sample(uv: vec2<f32>) -> vec3<f32> {
    let offset = source_texel();
    var sum = vec3<f32>(0.0);
    for (var y = -1; y <= 1; y += 2) {
        for (var x = -1; x <= 1; x += 2) {
            sum += textureSample(source, source_sampler, uv + vec2<f32>(f32(x), f32(y)) * offset).rgb;
        }
    }
    return sum * 0.25;
}

/// The brightest an opaque Neon part's colour goes into its glow, per
/// channel. Roblox writes a Neon part's glow into its own buffer with its
/// colour clamped, which is why the glow keeps the weaker channels the face
/// itself all but loses: (255, 140, 0) glows orange, not red, and
/// (0, 85, 255) glows a lighter blue than its own radiance would. Fitted in
/// Studio 0.748 (Future, `EditQualityLevel` 12 to 21, the template's Bloom
/// Intensity 1, Size 24, Threshold 2) on those two and a grey ramp: the
/// green of the orange glow sits at 0.28 of its red (radiance alone gives
/// 0.07), grey 192 glows as white does, grey 160 not at all, and Threshold
/// 0.95 doubles the glow. Here the glow shares the HDR target with the
/// colour, so the surface marks itself with alpha 0.
const NEON_CAP: f32 = 3.0;
/// The same in Studio's reduced glow (levels 6 to 11), where the glow is
/// all or nothing past the Threshold: grey 176 glows as brightly as white,
/// and orange's green sits at 0.56 of its red.
const NEON_CAP_REDUCED: f32 = 1.53;
/// How far past the Threshold the reduced glow reaches its full strength.
const NEON_RAMP_REDUCED: f32 = 0.3;
/// Overall strength of each tier against an ordinary bloom's, fitted with
/// the radii in `renderer::post::bloom` on Studio's glow averaged over its
/// pixel grid at four frame heights.
const NEON_GAIN: f32 = 1.35;
const NEON_GAIN_REDUCED: f32 = 0.63;

/// How much of the glow lands back on an opaque Neon part's own face, against
/// what lands just past its edge, in each tier. Studio's glow reaches the
/// face less than a blur of it does: in Studio 0.751 the green of a
/// (0, 85, 255) part's middle reads 99 with no glow, 170 to 188 with the full
/// one (rising with the frame height) and 136 to 163 with the reduced one,
/// with the halo off its edge as bright as the fitted glow makes it.
const NEON_FACE_GLOW: f32 = 1.15;
const NEON_FACE_GLOW_REDUCED: f32 = 0.75;

/// How much of each channel of the full Neon glow there is against its
/// brightest one, a little more of the weaker ones than the clamped colour
/// has (the reduced glow keeps the clamped colour's own mix): in
/// Studio the glow lifts the green in the middle of a (0, 85, 255) part from
/// 99 to 156 and of a (255, 140, 0) one from 231 to 250, 0.16 as much light
/// where the clamped colours have 0.12.
const NEON_HUE_POWER: f32 = 0.92;

fn hue(clamped: vec3<f32>, top: f32) -> vec3<f32> {
    return pow(clamped / max(top, 1e-4), vec3<f32>(NEON_HUE_POWER));
}

/// How everything but opaque Neon glows, against the Threshold. Studio 0.748
/// starts a plain surface glowing below its Threshold and stops it growing
/// not far above: with Threshold 2 and Intensity 1, a sky pushed up by
/// ExposureCompensation starts to glow at 1.5 (brightest channel near 1.3)
/// and its glow stops at 2.5 (near 4.2), where a cut at the Threshold
/// itself glowed only from 2 and kept growing. Fitted over 460 sky pixels at
/// ExposureCompensation 0.5 to 3, in linear light.
const PLAIN_KNEE: f32 = 0.75;
const PLAIN_SOFT: f32 = 0.9;
const PLAIN_GAIN: f32 = 1.256;

/// What of one texel glows: the part of it past the Threshold, its hue kept,
/// the cut on its brightest channel rather than on luma so a saturated neon
/// glows as readily as a white one. Opaque Neon (alpha 0) glows by Studio's
/// own rule instead, by `post.bloom.w`: 0 none (levels up to 5), 1 the
/// reduced glow, 2 the full one.
fn glows(texel: vec4<f32>) -> vec3<f32> {
    let brightest = max(texel.r, max(texel.g, texel.b));
    let excess = max(brightest - post.bloom.y, 0.0);
    let over = max(brightest - post.bloom.y * PLAIN_KNEE, 0.0);
    let cut = over / (1.0 + PLAIN_SOFT * over / max(post.bloom.y, 1e-4));
    let plain = texel.rgb * (cut / max(brightest, 1e-4)) * PLAIN_GAIN;
    var neon = vec3<f32>(0.0);
    if post.bloom.w > 1.5 {
        let clamped = min(texel.rgb, vec3<f32>(NEON_CAP));
        let top = max(clamped.r, max(clamped.g, clamped.b));
        neon = hue(clamped, top) * max(top - post.bloom.y, 0.0) * NEON_GAIN;
    } else if post.bloom.w > 0.5 {
        let clamped = min(texel.rgb, vec3<f32>(NEON_CAP_REDUCED));
        let top = max(clamped.r, max(clamped.g, clamped.b));
        neon = clamped / max(top, 1e-4) * min(excess / NEON_RAMP_REDUCED, 1.0) * NEON_GAIN_REDUCED;
    }
    return mix(neon, plain, texel.a);
}

/// The first bloom level, half the frame: each texel of the 4x4 block round
/// the destination texel cut on its own (a filtered tap would blend a Neon
/// face's unclamped radiance with what is beside it and glow past its rule
/// at every silhouette), weighted as the four bilinear taps of a box
/// downsample would have.
@fragment
fn fs_threshold(in: VertexOutput) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(source));
    let corner = vec2<i32>(floor(in.uv * vec2<f32>(size) - 2.0));
    var weights = array<f32, 4>(1.0, 3.0, 3.0, 1.0);
    var sum = vec3<f32>(0.0);
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 4; x++) {
            let at = clamp(corner + vec2<i32>(x, y), vec2<i32>(0), size - vec2<i32>(1));
            sum += glows(light(textureLoad(source, at, 0))) * weights[x] * weights[y];
        }
    }
    return vec4<f32>(sum / 64.0, 1.0);
}

/// The first level of the blurred frame: `box_sample`, of the scene's light.
@fragment
fn fs_blur_seed(in: VertexOutput) -> @location(0) vec4<f32> {
    let offset = source_texel();
    var sum = vec3<f32>(0.0);
    for (var y = -1; y <= 1; y += 2) {
        for (var x = -1; x <= 1; x += 2) {
            sum += light(textureSample(source, source_sampler, in.uv + vec2<f32>(f32(x), f32(y)) * offset)).rgb;
        }
    }
    return vec4<f32>(sum * 0.25, 1.0);
}

@fragment
fn fs_downsample(in: VertexOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(box_sample(in.uv), 1.0);
}

/// A 3x3 tent, spread by the radius the chain was sized for, added into the
/// level below. Repeated up the chain it is a very good Gaussian for a tenth of
/// the taps one would cost.
@fragment
fn fs_upsample(in: VertexOutput) -> @location(0) vec4<f32> {
    let offset = source_texel() * post.bloom.z;
    var sum = vec3<f32>(0.0);
    var total = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let weight = f32(2 - abs(x)) * f32(2 - abs(y));
            sum += textureSample(source, source_sampler, in.uv + vec2<f32>(f32(x), f32(y)) * offset).rgb * weight;
            total += weight;
        }
    }
    return vec4<f32>(sum / total, 1.0);
}

const SUN_RAY_TAPS: i32 = 24;

/// A glow round the sun, in the hour's own colour (`post.sun_ray_color`),
/// over everything alike: sky, ground and whatever stands in front. Fitted
/// on the real client, a row of posts filmed at 14 hours, 5 spreads and 4
/// intensities, each with the effect and without it. What it adds, in light
/// before the tone curve:
///
/// * grows straight with Intensity;
/// * falls with the distance to the sun on screen, `r` in frame heights, as
///   `strength / (r^2 + width^2)^1.5`. A wider Spread reaches further and is
///   dimmer in the middle;
/// * is cut by what stands on the straight line from the pixel to the sun.
///   Only sky counts as open, however far the ground is, and the line counts
///   for more the nearer it gets to the sun, from nothing at the pixel. So a
///   thin pole against the sky is washed as much as the sky beside it.
///
/// The sun's size and the sky's own picture change nothing. Each pixel
/// starts its march at its own fraction of a step (interleaved gradient
/// noise), so the taps' fixed spacing never lines up into bands.
fn sun_rays(uv: vec2<f32>) -> vec3<f32> {
    let size = vec2<f32>(textureDimensions(scene_depth));
    let to_sun = post.sun_rays.xy - uv;
    let across = to_sun * vec2<f32>(size.x / size.y, 1.0);
    let last = vec2<i32>(size) - vec2<i32>(1);

    let pixel = uv * size;
    let jitter = fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715))));
    var open = 0.0;
    var total = 0.0;
    for (var tap = 1; tap <= SUN_RAY_TAPS; tap++) {
        let along = (f32(tap) - jitter) / f32(SUN_RAY_TAPS);
        let texel = clamp(vec2<i32>((uv + to_sun * along) * size), vec2<i32>(0), last);
        open += select(0.0, along, view_distance(textureLoad(scene_depth, texel, 0)) >= BACKGROUND_DISTANCE);
        total += along;
    }
    let spread = post.sun_rays.w;
    let width = 0.045 + spread * (0.41 + 0.16 * spread);
    let strength = 0.01 + spread * (0.46 + 0.34 * spread);
    let fade = pow(dot(across, across) + width * width, -1.5);
    return post.sun_ray_color.rgb * strength * fade * (open / total);
}

/// Studs the depth-of-field blur ramps in over past the sharp zone's own edge, as
/// a multiple of InFocusRadius, and the floor on that length so an InFocusRadius
/// of 0 is a hard step rather than a division by zero. Both mirror
/// `lighting::effects`, which is where the choice is argued.
const DOF_FALLOFF_RADII: f32 = 1.0;
const DOF_MIN_FALLOFF: f32 = 1.0e-3;
/// What a pixel nothing was drawn into counts as, in studs: finite and absurdly
/// large rather than an infinity, since the ramp above subtracts distances and
/// inf - inf is a NaN. Mirrors BACKGROUND_DISTANCE in `camera`.
const BACKGROUND_DISTANCE: f32 = 1.0e9;

/// How far down the view axis the pixel at this depth stands, in studs.
///
/// Inverts the reversed-Z, infinite-far-plane projection the frame was drawn with
/// (`perspective_infinite_reverse`, see camera.rs): its only z terms are
/// clip.z = near and clip.w = -view_z, so depth is exactly near / distance and
/// the near plane in post.misc.z is the whole of what the inverse needs. Mirrors
/// `view_distance` in `camera`, where it is unit-tested against that very matrix.
fn view_distance(depth: f32) -> f32 {
    // Depth 0 is the clear value, i.e. a pixel no triangle was drawn into: the
    // sky, which sits behind everything. Reading it back as "at the eye" would
    // blur it as if it were in front of the focus plane.
    if depth <= 0.0 {
        return BACKGROUND_DISTANCE;
    }
    // Orthographic depth is linear in view-space Z (mirrors
    // camera.rs::orthographic_reversed_depth), not the hyperbolic perspective
    // mapping below, the two projections write depth by different formulas.
    // Its near plane is its own (negative) one, not post.misc.z: the answer
    // can legitimately come out negative for geometry behind the eye plane,
    // which dof_blur_factor already treats as "nearer than the focus plane".
    if post.camera.x > 0.5 {
        let far = post.camera.y;
        let near = post.camera.z;
        return far - depth * (far - near);
    }
    return post.misc.z / depth;
}

/// How much of the blurred frame a pixel `distance` studs out takes: 0 inside the
/// sharp zone, ramping to NearIntensity or FarIntensity either side of it.
///
/// Mirrors `DepthOfField::blur_factor` in `lighting::effects`, where the ramp is
/// unit-tested, Roblox publishes the four properties and nothing about the
/// falloff between them, so the ramp is this renderer's own (see
/// DOF_FALLOFF_RADII).
fn dof_blur_factor(distance: f32) -> f32 {
    let offset = distance - post.depth_of_field.x;
    // InFocusRadius is the sharp zone's extent on EACH side of FocusDistance
    // (Roblox's own docs: "the distance away from FocusDistance, on both
    // sides, where no blur is applied"), not a diameter to halve.
    let beyond = max(abs(offset) - post.depth_of_field.y, 0.0);
    let falloff = max(post.depth_of_field.y * DOF_FALLOFF_RADII, DOF_MIN_FALLOFF);
    let intensity = select(post.depth_of_field.w, post.depth_of_field.z, offset < 0.0);

    return min(beyond / falloff, 1.0) * intensity;
}

@fragment
fn fs_resolve(in: VertexOutput) -> @location(0) vec4<f32> {
    // A BlurEffect replaces the sharp frame outright, Roblox's own has no
    // partial-strength mix, so bloom (below) still adds its glow on top of
    // the now-blurred base rather than on top of the sharp geometry pass.
    // Read only where one of the two effects wants it: a full-screen read of
    // an HDR texture is worth sparing an old GPU.
    let scene = light(textureSample(source, source_sampler, in.uv));
    var blurred = scene.rgb;
    if post.misc.y > 0.5 || post.misc.w > 0.5 {
        blurred = textureSample(blur, blur_sampler, in.uv).rgb;
    }
    var color = select(scene.rgb, blurred, post.misc.y > 0.5);

    // DepthOfFieldEffect: the same single blurred copy of the frame, mixed back
    // in per pixel by how far the depth buffer says that pixel is from the focus
    // plane. One fixed radius rather than a per-pixel variable one (see
    // renderer::post's DOF_BLUR_SIZE), which is what makes it a mix instead of a
    // gather. Skipped where a BlurEffect already replaced the whole frame, since
    // mixing the blurred copy into itself cannot change a pixel.
    if post.misc.w > 0.5 && post.misc.y <= 0.5 {
        // clip_position is in pixels of this frame, which is exactly the depth
        // buffer's own resolution: no UV round trip to get half a texel wrong.
        let depth = textureLoad(scene_depth, vec2<i32>(in.clip_position.xy), 0);
        color = mix(color, blurred, dof_blur_factor(view_distance(depth)));
    }
    // Guarded, not just multiplied by zero: below quality level 5 the chain is
    // never drawn, and what that texture holds is then no business of ours.
    var glow = vec3<f32>(0.0);
    if post.bloom.x > 0.0 {
        glow = textureSample(bloom, bloom_sampler, in.uv).rgb * post.bloom.x;
        let face = select(NEON_FACE_GLOW_REDUCED, NEON_FACE_GLOW, post.bloom.w > 1.5);
        glow *= mix(face, 1.0, scene.a);
        color += glow;
    }

    // Zero here covers every reason the effect must not draw this frame at
    // once: no SunRaysEffect, the moon lit instead of the sun, or the
    // projection falling behind the camera or off-screen (see
    // renderer::sun::sun_screen_position), none of that is this shader's
    // business to re-derive.
    if post.sun_rays.z > 0.0 {
        color += sun_rays(in.uv) * post.sun_rays.z;
    }

    // A plain clamp under Voxel and Compatibility, and under Retro whatever
    // the Technology (the real client's Retro ramps match its Voxel ones to
    // the step); the fitted filmic curve under ShadowMap and Future, and under
    // Voxel at night.
    let hdr = max(color, vec3<f32>(0.0));
    var mapped = clamp(hdr, vec3<f32>(0.0), vec3<f32>(1.0));
    if post.misc.x > 1.5 {
        mapped = min(filmic(hdr), vec3<f32>(TONE_CAP) + glow * GLOW_PAST_CAP);
    } else if post.misc.x > 0.0 {
        mapped = mix(mapped, filmic(hdr), post.misc.x);
    }

    let layer = textureLoad(adornments, vec2<i32>(in.clip_position.xy), 0);
    if layer.a > 0.0 {
        mapped = composite_adornments(mapped, layer);
    }

    if post.correction.w > 0.5 {
        // Graded after the tone map, on gamma-encoded values: Roblox's grade
        // runs on the displayable frame, and a +0.1 Brightness has to lift
        // black by a tenth of the screen's range, done in linear light it
        // lifted it to sRGB 89 and greyed whole places out. The order and the
        // weights are filmed on the real client; `ColorCorrection::apply` is
        // the same grade in Rust, where it is unit-tested.
        var display = pow(mapped, vec3<f32>(1.0 / DISPLAY_GAMMA));
        display = mix(vec3<f32>(dot(display, GRADE_LUMA)), display, 1.0 + post.correction.z);
        display = (display - vec3<f32>(0.5)) * (1.0 + post.correction.y) + vec3<f32>(0.5);
        display = (display + vec3<f32>(post.correction.x)) * post.tint.rgb;
        mapped = pow(saturate(display), vec3<f32>(DISPLAY_GAMMA));
    }

    return vec4<f32>(mapped, 1.0);
}

// Studio's tone curve for an unlit depth-tested adornment, measured in Studio
// 2026-11-24 off a ramp of opaque grey `BoxHandleAdornment`s: Color3 k/14
// against the sRGB value on screen. White lands on 223, not 255. Past white
// it comes off `SelectionSphere` outlines, which are drawn at twice their
// colour (see `renderer::adornment`): 1.32 lands on 242 and 2 on 253. The
// last knot only carries that slope on to 255, so that every value on screen
// has an inverse.
const TONE_KNOTS: u32 = 18u;
const TONE_IN = array<f32, 18>(
    0.0, 0.0714286, 0.142857, 0.214286, 0.285714, 0.357143, 0.428571, 0.5,
    0.571429, 0.642857, 0.714286, 0.785714, 0.857143, 0.928571, 1.0, 1.321429,
    2.0, 2.125,
);
const TONE_OUT = array<f32, 18>(
    0.0, 4.0, 16.0, 35.0, 58.0, 82.0, 106.0, 130.0,
    150.0, 168.0, 183.0, 196.0, 207.0, 216.0, 223.0, 242.0,
    253.0, 255.0,
);

fn tone(g: f32) -> f32 {
    var x = TONE_IN;
    var y = TONE_OUT;
    for (var k = 1u; k < TONE_KNOTS; k++) {
        if g <= x[k] || k == TONE_KNOTS - 1u {
            let t = (g - x[k - 1u]) / (x[k] - x[k - 1u]);
            return mix(y[k - 1u], y[k], t) / 255.0;
        }
    }
    return 1.0;
}

fn untone(display: f32) -> f32 {
    var x = TONE_IN;
    var y = TONE_OUT;
    let d = display * 255.0;
    for (var k = 1u; k < TONE_KNOTS; k++) {
        if d <= y[k] || k == TONE_KNOTS - 1u {
            let t = (d - y[k - 1u]) / (y[k] - y[k - 1u]);
            return mix(x[k - 1u], x[k], t);
        }
    }
    return x[TONE_KNOTS - 1u];
}

fn encode_srgb(c: f32) -> f32 {
    return select(1.055 * pow(c, 1.0 / 2.4) - 0.055, c * 12.92, c <= 0.0031308);
}

fn decode_srgb(c: f32) -> f32 {
    return select(pow((c + 0.055) / 1.055, 2.4), c / 12.92, c <= 0.04045);
}

// Studio blends a depth-tested adornment over the scene in sRGB values
// *before* its tone curve, at exactly `1 - Transparency` (measured: 0.751,
// 0.500, 0.250, 0.098 for 0.25, 0.5, 0.75, 0.9, where blending on screen
// would scatter by 0.09). This frame was never through that curve, so the
// pixel under the layer is taken back through its inverse, the layer laid
// over it, and the result put through the curve again: exact where no
// adornment is, and Studio's own arithmetic where one is.
fn composite_adornments(mapped: vec3<f32>, layer: vec4<f32>) -> vec3<f32> {
    var out = mapped;
    for (var c = 0; c < 3; c++) {
        let under = untone(encode_srgb(clamp(mapped[c], 0.0, 1.0)));
        out[c] = decode_srgb(tone(layer[c] + (1.0 - layer.a) * under));
    }
    return out;
}
