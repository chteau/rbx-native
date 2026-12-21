// A `ScreenGui`'s rectangles (see `crate::scene::gui`), drawn straight over the
// finished frame.
//
// Every vertex arrives in viewport pixels with the origin at the top-left
// corner, the frame `UDim2` is written in, so the only transform here is the
// orthographic flip into clip space. There is no camera and no depth: the pass
// is a painter's-algorithm overlay, ordered entirely on the CPU.
//
// The fragment shapes each pixel by a signed distance to the element's
// rounded outline (`UICorner`), evaluated in the element's own unrotated
// frame carried per vertex, keeps only the band of distances the quad asked
// for (a fill or a `UIStroke`), and multiplies in the `UIGradient` ramp baked
// into bind group 2.

struct Viewport {
    // The `size` layout pixels from `origin` fill the whole target, `scale`
    // target pixels each: a zoomed canvas draws one region of its layout,
    // sharp. The trailing fields only pad to the 16-byte uniform alignment.
    size: vec2<f32>,
    origin: vec2<f32>,
    scale: f32,
    padding0: f32,
    padding1: vec2<f32>,
}

@group(0) @binding(0) var<uniform> viewport: Viewport;
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var image_sampler: sampler;
@group(2) @binding(0) var gradients: texture_2d<f32>;
@group(2) @binding(1) var gradient_sampler: sampler;

struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec3<f32>,
    @location(3) alpha: f32,
    @location(4) local: vec2<f32>,
    @location(5) half: vec2<f32>,
    @location(6) radii: vec4<f32>,
    @location(7) band: vec2<f32>,
    @location(8) soft: f32,
    @location(9) gradient: vec4<f32>,
    @location(10) gradient_row: f32,
    @location(11) mode: u32,
    @location(12) gradient_turn: vec2<f32>,
}

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec3<f32>,
    @location(2) alpha: f32,
    @location(3) local: vec2<f32>,
    @location(4) @interpolate(flat) half: vec2<f32>,
    @location(5) @interpolate(flat) radii: vec4<f32>,
    @location(6) @interpolate(flat) band: vec2<f32>,
    @location(7) @interpolate(flat) gradient: vec4<f32>,
    @location(8) @interpolate(flat) gradient_row: f32,
    @location(9) @interpolate(flat) mode: u32,
    @location(10) @interpolate(flat) soft: f32,
    @location(11) @interpolate(flat) gradient_turn: vec2<f32>,
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    let normalized = (in.position - viewport.origin) / viewport.size;
    out.clip_position = vec4<f32>(
        normalized.x * 2.0 - 1.0,
        1.0 - normalized.y * 2.0,
        0.0,
        1.0,
    );
    out.uv = in.uv;
    out.color = in.color;
    out.alpha = in.alpha;
    out.local = in.local;
    out.half = in.half;
    out.radii = in.radii;
    out.band = in.band;
    out.gradient = in.gradient;
    out.gradient_row = in.gradient_row;
    out.mode = in.mode;
    out.soft = in.soft;
    out.gradient_turn = in.gradient_turn;
    return out;
}

const TAU: f32 = 6.283185307;
const RAMP_WIDTH: f32 = 256.0;

// The radius of whichever corner `p` (relative to the centre, y down) is
// nearest: `radii` runs top-left, top-right, bottom-right, bottom-left.
fn corner_radius(p: vec2<f32>, radii: vec4<f32>) -> f32 {
    if p.x >= 0.0 {
        return select(radii.y, radii.z, p.y >= 0.0);
    }
    return select(radii.x, radii.w, p.y >= 0.0);
}

// Signed distance from `p` to a box of `half` extents whose corner has
// radius `r`, negative inside. Outside a *sharp* corner the metric follows
// `LineJoinMode` (0 round, 1 bevel, 2 miter), which is what shapes a stroke
// band's outer corner; a rounded corner is round whatever the join.
fn box_distance(p: vec2<f32>, half: vec2<f32>, r: f32, join: u32) -> f32 {
    let q = abs(p) - half + vec2<f32>(r);
    let inside = min(max(q.x, q.y), 0.0);
    let o = max(q, vec2<f32>(0.0));
    var outside = length(o);
    if r <= 0.0 {
        if join == 2u {
            outside = max(o.x, o.y);
        } else if join == 1u {
            outside = max(max(o.x, o.y), (o.x + o.y) * 0.70710678);
        }
    }
    return inside + outside - r;
}

// Where `p` falls along the ramp, per `GradientType` (0 linear, 1 radial,
// 2 conical, 3 elliptical); see `scene::gui::layout::GradientPx` for what `g`
// and `turn` hold.
fn ramp_position(p: vec2<f32>, g: vec4<f32>, turn: vec2<f32>, kind: u32) -> f32 {
    let d = p - g.xy;
    if kind == 3u {
        // Rotate by -Rotation into the ellipse's own axes.
        let local = vec2<f32>(
            d.x * turn.x + d.y * turn.y,
            d.y * turn.x - d.x * turn.y,
        );
        return length(local * g.zw);
    }
    if kind == 1u {
        return length(d) * g.z;
    }
    if kind == 2u {
        // y down makes a growing angle a clockwise sweep, as the docs say.
        let angle = atan2(d.y, d.x) - g.z;
        return fract(angle / TAU) * g.w;
    }
    return 0.5 + dot(d, g.zw);
}

// The exact inverse of `scene::srgb_to_linear`.
//
// The pass renders through a *non-sRGB* view of the display target (see
// `pipeline::encoded`), so the hardware neither decodes the destination nor
// re-encodes what is written: the fixed-function blend runs on whatever this
// returns. Encoding here is therefore what makes a `BackgroundTransparency`
// of 0.5 halve the *encoded* pixel behind it, which is how Roblox composites
// its 2D layer, blending in linear light leaves every translucent frame
// visibly lighter than Studio's.
fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let low = c * 12.92;
    let high = 1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, c <= vec3<f32>(0.04045 / 12.92));
}

// Coverage `x` layout pixels inside one edge of a band. A hard edge is one
// *target* pixel of linear ramp, landing on half coverage at the edge itself
// so a pixel-aligned sharp box stays crisp at any zoom; a soft one (a
// `UIShadow`'s blur) eases over `soft` layout pixels either side of it
// instead.
fn edge(x: f32, soft: f32) -> f32 {
    if soft > 0.0 {
        return smoothstep(-soft, soft, x);
    }
    return clamp(x * viewport.scale + 0.5, 0.0, 1.0);
}

// `GradientTileMode`: 0 clamp, 1 repeat, 2 mirror.
fn tiled(t: f32, tile: u32) -> f32 {
    if tile == 1u {
        return fract(t);
    }
    if tile == 2u {
        return 1.0 - abs(fract(t * 0.5) * 2.0 - 1.0);
    }
    return clamp(t, 0.0, 1.0);
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let join = in.mode & 3u;
    let kind = (in.mode >> 2u) & 3u;
    let tile = (in.mode >> 4u) & 3u;

    let r = corner_radius(in.local, in.radii);
    let d = box_distance(in.local, in.half, r, join);
    let coverage = edge(d - in.band.x, in.soft) * edge(in.band.y - d, in.soft);

    var color = in.color;
    var alpha = in.alpha * coverage;
    if in.gradient_row >= 0.0 {
        let t = tiled(ramp_position(in.local, in.gradient, in.gradient_turn, kind), tile);
        // Texel centres: the first and last texel are the ramp's exact ends.
        let u = (t * (RAMP_WIDTH - 1.0) + 0.5) / RAMP_WIDTH;
        let rows = f32(textureDimensions(gradients).y);
        let v = (in.gradient_row + 0.5) / rows;
        // `textureSampleLevel` rather than `textureSample`: inside a branch,
        // which forbids the implicit derivatives the latter needs.
        let ramp = textureSampleLevel(gradients, gradient_sampler, vec2<f32>(u, v), 0.0);
        color *= ramp.rgb;
        alpha *= ramp.a;
    }

    // A `UIBlur` (mode bit 6) reads its blurred copy under this very pixel,
    // a copy at 1/`uv.x` of the screen's size, filtered back up the way
    // Studio's smooth edges show it, opaque.
    let backdrop = (in.mode & 64u) != 0u;
    let reduced = max(in.uv.x, 1.0) * vec2<f32>(textureDimensions(image));
    let uv = select(in.uv, in.clip_position.xy / reduced, backdrop);
    let filtered = textureSample(image, image_sampler, uv);
    let sampled = select(filtered, vec4<f32>(filtered.rgb, 1.0), backdrop);
    // Straight (non-premultiplied) alpha: the pipeline's blend state is
    // (SrcAlpha, OneMinusSrcAlpha), which is what Roblox's own
    // `BackgroundTransparency`/`ImageTransparency` compose as.
    //
    // The tint, the ramp and the image sample all meet in linear light
    // (vertex colours are linearized by `scene::gui::plan`, and both textures
    // are `*Srgb` formats the sampler decodes); only the result is encoded,
    // once, for the blend. Alpha is untouched, coverage and transparency are
    // already the linear quantities the blend wants.
    return vec4<f32>(linear_to_srgb(sampled.rgb * color), sampled.a * alpha);
}
