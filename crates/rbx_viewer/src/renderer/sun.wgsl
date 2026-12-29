// The sun and the moon: one camera-facing quad each, built in the vertex shader
// from the light direction the lighting uniform already carries.
//
// `lighting.wgsl` is concatenated in front of this file, which is where the
// direction comes from, the bodies move with the time of day for free.

@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var image_sampler: sampler;

struct VertexInput {
    // Corner of the unit quad, in [-1, 1], with its image coordinate.
    @location(0) corner: vec2<f32>,
    @location(1) uv: vec2<f32>,
    // tan(angular radius) in x; +1 for the sun, -1 for the moon, in y.
    @location(2) extent: vec2<f32>,
}

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) direction: vec3<f32>,
}

/// How bright a texel is, in the square root of light, by the square root of
/// its own; and how much more a nearly white one is, which only the disc has.
const BODY_GLOW: f32 = 0.55;
const DISC_GLOW: f32 = 0.25;
/// How many times more the sun glows in an `Atmosphere`, whatever its
/// settings. Only a haze over 2 takes some of that back.
const ATMOSPHERE_GLOW: f32 = 10.0;
const HAZE_KEEPS: f32 = 0.57;

@vertex
fn vs_main(vertex: VertexInput) -> VertexOutput {
    // The moon is the sun with X and Y turned round (see `fill_direction`).
    let sun = normalize(lighting.sun_direction.xyz);
    let direction = select(vec3<f32>(-sun.x, -sun.y, sun.z), sun, vertex.extent.y > 0.0);
    // Any axis that is not the direction itself does: the quad is round-ish and
    // the image has no up. Y unless the body is overhead, where Y is useless.
    let aside = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(direction.y) > 0.99);
    let right = normalize(cross(aside, direction));
    let up = cross(direction, right);

    let offset = (right * vertex.corner.x + up * vertex.corner.y) * vertex.extent.x;
    let clip = uniforms.view_projection * vec4<f32>(direction + offset, 1.0);

    var out: VertexOutput;
    // z = 0 is the far plane under reversed-Z (see camera.rs), so the disc sits
    // behind every piece of geometry and the depth test hides it wherever
    // something has already been drawn.
    out.clip_position = vec4<f32>(clip.xy, 0.0, clip.w);
    out.uv = vertex.uv;
    out.direction = direction + offset;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let sample = textureSample(image, image_sampler, in.uv);
    // The real client adds the picture to the sky on its gamma-2 frame, not in
    // linear light: `sqrt(sky) + glow`, squared. That is what makes the dim rim
    // of the picture a wide soft halo. Read off its sky filmed with the sun and
    // without it, where red, green and blue give the same glow at every angle.
    // The blend adds, so what goes out is that less the sky already there.
    let bright = sample.rgb * sample.rgb;
    var glow = (BODY_GLOW * sqrt(sample.rgb) + DISC_GLOW * bright * bright) * sample.a;
    let direction = normalize(in.direction);
    var sky = env_sample(direction, 0.0);
    if lighting.fog_color.w > 0.5 {
        let is_sun = dot(direction, lighting.sun_direction.xyz) > 0.0;
        glow *= select(1.0, ATMOSPHERE_GLOW, is_sun);
        glow *= mix(1.0, HAZE_KEEPS, saturate(lighting.atmosphere_extra.y - 2.0));
        sky = hazed_sky(sky, direction);
    }
    sky *= lighting.tuning.x;
    return vec4<f32>(glow * (2.0 * sqrt(max(sky, vec3<f32>(0.0))) + glow), 1.0);
}
