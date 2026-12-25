// `ParticleEmitter2D` particles, drawn inside the GUI pass at their parent's
// place in the paint order (see `renderer::gui::particles`).
//
// Same viewport pixels and encoded-space compositing as `gui.wgsl`. What
// differs is the blend, measured in Studio: `Brightness` multiplies the
// encoded colour, and `Blend` slides from normal (0) to additive (1), the
// result being `colour * alpha + under * (1 - alpha * (1 - Blend))`, which
// a premultiplied source with `alpha * (1 - Blend)` in its alpha gives.

// `gui.wgsl`'s viewport: `size` layout pixels from `origin` fill the target.
struct Viewport {
    size: vec2<f32>,
    origin: vec2<f32>,
    scale: f32,
    padding0: f32,
    padding1: vec2<f32>,
}

@group(0) @binding(0) var<uniform> viewport: Viewport;
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var image_sampler: sampler;
// The detail and warp layers, as in `particles.wgsl`.
@group(2) @binding(0) var detail_image: texture_2d<f32>;
@group(2) @binding(1) var warp_image: texture_2d<f32>;
@group(2) @binding(2) var layer_sampler: sampler;

struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) uv_next: vec2<f32>,
    @location(3) between: f32,
    @location(4) color: vec3<f32>,
    @location(5) alpha: f32,
    @location(6) brightness: f32,
    @location(7) blend: f32,
    @location(8) local: vec4<f32>,
    @location(9) detail: vec4<f32>,
    @location(10) warp: vec4<f32>,
    @location(11) turns: vec4<f32>,
    @location(12) erosion: f32,
}

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) uv_next: vec2<f32>,
    @location(2) between: f32,
    @location(3) color: vec3<f32>,
    @location(4) alpha: f32,
    @location(5) brightness: f32,
    @location(6) blend: f32,
    @location(7) local: vec4<f32>,
    @location(8) detail: vec4<f32>,
    @location(9) warp: vec4<f32>,
    @location(10) turns: vec4<f32>,
    @location(11) erosion: f32,
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    let normalized = (in.position - viewport.origin) / viewport.size;
    out.clip_position = vec4<f32>(normalized.x * 2.0 - 1.0, 1.0 - normalized.y * 2.0, 0.0, 1.0);
    out.uv = in.uv;
    out.uv_next = in.uv_next;
    out.between = in.between;
    out.color = in.color;
    out.alpha = in.alpha;
    out.brightness = in.brightness;
    out.blend = in.blend;
    out.local = in.local;
    out.detail = in.detail;
    out.warp = in.warp;
    out.turns = in.turns;
    out.erosion = in.erosion;
    return out;
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let low = c * 12.92;
    let high = 1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, c <= vec3<f32>(0.04045 / 12.92));
}

fn layer_uv(uv: vec2<f32>, frame: vec4<f32>, turn: f32) -> vec2<f32> {
    // UV rows run down the screen, so this turns the image the way Studio
    // 0.750 turns a positive DetailRotation/WarpRotation (side by side).
    let c = cos(turn);
    let s = -sin(turn);
    let centred = uv - vec2<f32>(0.5, 0.5);
    let turned = vec2<f32>(centred.x * c - centred.y * s, centred.x * s + centred.y * c);
    return turned * frame.xy + vec2<f32>(0.5, 0.5) + frame.zw;
}

// `uv` moved by the warp's `shift`, held inside its flipbook cell: a warp
// pushing past the edge repeats the edge texel, as Studio 0.750 does, where
// the GUI sampler would otherwise wrap round to the far side (it repeats for
// `ScaleType.Tile`).
fn warped(uv: vec2<f32>, local: vec4<f32>, shift: vec2<f32>) -> vec2<f32> {
    let origin = uv - local.xy * local.zw;
    let texel = 0.5 / vec2<f32>(textureDimensions(image));
    return clamp(uv + shift, origin + texel, origin + local.zw - texel);
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let warp_on = any(in.warp.xy != vec2<f32>(0.0));
    let detail_on = any(in.detail.xy != vec2<f32>(0.0));
    let field = textureSample(warp_image, layer_sampler, layer_uv(in.local.xy, in.warp, in.turns.y)).rg * 2.0 - 1.0;
    let bend = select(vec2<f32>(0.0), field, warp_on);
    let detail = textureSample(
        detail_image,
        layer_sampler,
        layer_uv(in.local.xy, in.detail, in.turns.x) + bend * in.turns.w,
    );
    // The bend is in UVs of the whole particle, so a flipbook cell's share.
    let shift = bend * in.turns.z * in.local.zw;
    // A flipbook crossfading from one frame to the next.
    let sampled = mix(
        textureSample(image, image_sampler, warped(in.uv, in.local, shift)),
        textureSample(image, image_sampler, warped(in.uv_next, in.local, shift)),
        in.between,
    );
    let eroded = clamp((sampled.a - in.erosion) / max(1.0 - in.erosion, 1e-4), 0.0, 1.0);

    // Where the detail is opaque its colour stands in for the base's, where
    // it is clear the base shows; the base keeps the shape (its alpha) either
    // way. Studio 0.750: a grid detail over a grid base shows only the detail,
    // a white detail with a ramped alpha over a red-tinted square draws flat red.
    let surface = select(sampled.rgb, mix(sampled.rgb, detail.rgb, detail.a), detail_on);
    let color = min(linear_to_srgb(surface * in.color) * in.brightness, vec3<f32>(1.0));
    let alpha = eroded * in.alpha;
    return vec4<f32>(color * alpha, alpha * (1.0 - in.blend));
}
