// A `BillboardGui`/`SurfaceGui` canvas placed in the world (see
// `crate::scene::gui::space`).
//
// The canvas itself was painted by `gui.wgsl` into an offscreen sRGB texture,
// each colour already times how solid it is there, so all that is left here is
// a textured quad: every vertex already sits at its final world position (a
// billboard's camera-facing corners are resolved on the CPU each frame, exactly
// like a beam's ribbon).

@group(1) @binding(0) var canvas: texture_2d<f32>;
@group(1) @binding(1) var canvas_sampler: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    // `Brightness` and `LightInfluence`.
    @location(2) light: vec2<f32>,
    @location(3) normal: vec3<f32>,
}

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) light: vec2<f32>,
    @location(2) @interpolate(flat) normal: vec3<f32>,
    @location(3) world_position: vec3<f32>,
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = uniforms.view_projection * vec4<f32>(in.position, 1.0);
    out.uv = in.uv;
    out.light = in.light;
    out.normal = in.normal;
    out.world_position = in.position;
    return out;
}

/// Onto the scene's frame, like everything else nothing lights (see
/// `unlit.wgsl`). The light scales the colour alone: the container's own
/// transparency is the tree's, not the light's. At `LightInfluence` 1 it is
/// what a part standing there would get, a billboard's turned to the camera,
/// and the influence counts as its square root: filmed on the real client under
/// eighteen lightings, beside a part of the same grey.
@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let sampled = textureSample(canvas, canvas_sampler, in.uv);
    let solid = max(sampled.a, 1e-4);
    var light = vec3<f32>(in.light.x);
    if in.light.y > 0.0 {
        light = mix(light, light_on(in.world_position, in.normal) / FRAME_WHITE, sqrt(in.light.y));
    }
    let color = as_written(sampled.rgb) / solid * sqrt(max(light, vec3<f32>(0.0)));
    return vec4<f32>(unlit(color) * sampled.a, sampled.a);
}
