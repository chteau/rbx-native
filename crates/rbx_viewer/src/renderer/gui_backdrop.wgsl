// A `UIBlur`'s backdrop (see `renderer::gui::backdrop`): a box-filtered
// copy at 1/`factor` resolution, then a separable Gaussian of sigma 5
// texels across it, every pass on the encoded bytes, the space Studio
// blurs in (a black/white edge blurs through 128, not linear grey's 188).

// Padded to 16 bytes by hand: a `vec3<u32>` would align to 16 and need 32.
struct Params {
    factor: u32,
    pad0: u32,
    pad1: u32,
    pad2: u32,
}

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var<uniform> params: Params;

const SIGMA: f32 = 5.0;
const RADIUS: i32 = 15;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

fn texel(p: vec2<i32>) -> vec4<f32> {
    let last = vec2<i32>(textureDimensions(source)) - vec2<i32>(1);
    return textureLoad(source, clamp(p, vec2<i32>(0), last), 0);
}

@fragment
fn fs_down(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let f = i32(params.factor);
    let origin = vec2<i32>(position.xy) * f;
    var sum = vec4<f32>(0.0);
    for (var y = 0; y < f; y++) {
        for (var x = 0; x < f; x++) {
            sum += texel(origin + vec2<i32>(x, y));
        }
    }
    return sum / f32(f * f);
}

fn gaussian(position: vec2<f32>, step: vec2<i32>) -> vec4<f32> {
    let p = vec2<i32>(position);
    var sum = vec4<f32>(0.0);
    var weights = 0.0;
    for (var k = -RADIUS; k <= RADIUS; k++) {
        let w = exp(-f32(k * k) / (2.0 * SIGMA * SIGMA));
        sum += texel(p + step * k) * w;
        weights += w;
    }
    return sum / weights;
}

@fragment
fn fs_horizontal(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    return gaussian(position.xy, vec2<i32>(1, 0));
}

@fragment
fn fs_vertical(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    return gaussian(position.xy, vec2<i32>(0, 1));
}
