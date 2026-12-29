// Camera-facing billboards for `ParticleEmitter` (see `crate::scene::particles`).
//
// Unlit here: `LightInfluence` is already in the colour each particle comes
// with, one light for the whole quad as in Studio. `LightEmission` lerps the blend equation itself between straight alpha and additive, see
// `fs_main`: by scaling the premultiplied output alpha down to zero as it
// approaches 1.

struct Camera {
    view_projection: mat4x4<f32>,
    eye: vec3<f32>,
    // How two depths turn into studs apart, see `pipeline::intersection_depth`.
    depth_scale: f32,
}

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var image_sampler: sampler;
// Studio's "ParticleEmitter Detail & Warp Effects" beta, see
// `scene::particles::layers`. A 1x1 stand-in sits here for an emitter
// without them, and its zero scales skip both.
@group(2) @binding(0) var detail_image: texture_2d<f32>;
@group(2) @binding(1) var warp_image: texture_2d<f32>;
@group(2) @binding(2) var layer_sampler: sampler;

struct VertexInput {
    // Unit quad corner in [-1, 1], shared by every instance (see `renderer::particles::QUAD_CORNERS`).
    @location(0) corner: vec2<f32>,
    @location(1) position: vec3<f32>,
    @location(2) extent: vec2<f32>,
    @location(3) color: vec3<f32>,
    @location(4) alpha: f32,
    @location(5) rotation: f32,
    @location(6) light_emission: f32,
    @location(7) detail: vec4<f32>,
    @location(8) warp: vec4<f32>,
    @location(9) turns: vec4<f32>,
    @location(10) erosion: f32,
    // The way it moves, and `ParticleOrientation` as a number.
    @location(11) facing: vec4<f32>,
    // The flipbook frame shown and the next: where each starts, how big one
    // is, how far between the two.
    @location(12) cells: vec4<f32>,
    @location(13) cell: vec3<f32>,
}

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec3<f32>,
    @location(2) alpha: f32,
    @location(3) light_emission: f32,
    @location(4) detail: vec4<f32>,
    @location(5) warp: vec4<f32>,
    @location(6) turns: vec4<f32>,
    @location(7) erosion: f32,
    @location(8) @interpolate(flat) cells: vec4<f32>,
    @location(9) @interpolate(flat) cell: vec3<f32>,
    @location(10) @interpolate(flat) size: f32,
}

// How much of a particle is left where it stands before something: all of it
// from its own size away, none where they meet. Filmed on the real client,
// particles of 5 and 10 studs at eight distances from a wall.
fn nearness(frag: vec4<f32>, size: f32) -> f32 {
    let scene = scene_depth(vec2<i32>(frag.xy));
    // 0 is the cleared far plane: nothing behind but sky.
    if scene <= 0.0 || camera.depth_scale == 0.0 {
        return 1.0;
    }
    var gap = (frag.z - scene) * -camera.depth_scale;
    if camera.depth_scale > 0.0 {
        gap = camera.depth_scale / scene - camera.depth_scale / frag.z;
    }
    return clamp(gap / max(size, 1e-3), 0.0, 1.0);
}

// The quad's own right and up in the world, `forward` towards the camera.
// Which side of the picture leads and which way it is mirrored were read off
// a lopsided texture in Studio 0.750, each mode seen from several sides.
fn quad_frame(forward: vec3<f32>, facing: vec4<f32>) -> mat2x3<f32> {
    let up_axis = vec3<f32>(0.0, 1.0, 0.0);
    let speed = length(facing.xyz);
    if (facing.w >= 2.0 && speed > 1e-4) {
        let along = facing.xyz / speed;
        if (facing.w < 2.5) {
            let across = cross(along, forward);
            if (dot(across, across) > 1e-8) {
                return mat2x3<f32>(along, normalize(across));
            }
        } else {
            let level = cross(along, up_axis);
            let right = select(vec3<f32>(-1.0, 0.0, 0.0), normalize(level), dot(level, level) > 1e-8);
            return mat2x3<f32>(right, cross(right, along));
        }
    }
    if (facing.w == 0.0) {
        // Flat to the screen, not turned to the eye: near the edges of a wide
        // view the two differ. The view projection's first two rows are the
        // camera's right and up, scaled.
        let m = camera.view_projection;
        return mat2x3<f32>(
            normalize(vec3<f32>(m[0][0], m[1][0], m[2][0])),
            normalize(vec3<f32>(m[0][1], m[1][1], m[2][1])),
        );
    }
    var right = cross(up_axis, forward);
    if (dot(right, right) < 1e-6) {
        // Looking straight down/up at the particle: world-up cannot build a
        // basis with `forward`, so fall back to world-right instead.
        right = cross(vec3<f32>(1.0, 0.0, 0.0), forward);
    }
    right = normalize(right);
    if (facing.w == 1.0) {
        return mat2x3<f32>(right, up_axis);
    }
    return mat2x3<f32>(right, cross(forward, right));
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    let to_camera = camera.eye - in.position;
    let distance = length(to_camera);
    // Degenerate only when the eye sits exactly on the particle, which a real
    // camera never does; the fallback just avoids a NaN from dividing by zero.
    let forward = select(vec3<f32>(0.0, 0.0, 1.0), to_camera / max(distance, 1e-4), distance > 1e-4);
    let frame = quad_frame(forward, in.facing);

    let c = cos(in.rotation);
    let s = sin(in.rotation);
    // Squashed first, then turned.
    let at = in.corner * in.extent * 0.5;
    let spun = vec2<f32>(at.x * c - at.y * s, at.x * s + at.y * c);
    let world_position = in.position + frame * spun;

    var out: VertexOutput;
    out.clip_position = camera.view_projection * vec4<f32>(world_position, 1.0);
    // Texture rows run down the screen, as in Studio: the top corner reads
    // the image's first row.
    out.uv = vec2<f32>(in.corner.x, -in.corner.y) * 0.5 + vec2<f32>(0.5, 0.5);
    out.color = in.color;
    out.alpha = in.alpha;
    out.light_emission = in.light_emission;
    out.detail = in.detail;
    out.warp = in.warp;
    out.turns = in.turns;
    out.erosion = in.erosion;
    out.cells = in.cells;
    out.cell = in.cell;
    out.size = max(in.extent.x, in.extent.y);
    return out;
}

// Where a layer reads at the particle's `uv`: turned and scaled about the
// particle's centre, then scrolled.
fn layer_uv(uv: vec2<f32>, frame: vec4<f32>, turn: f32) -> vec2<f32> {
    // UV rows run down the screen, so this turns the image the way Studio
    // 0.750 turns a positive DetailRotation/WarpRotation (side by side).
    let c = cos(turn);
    let s = -sin(turn);
    let centred = uv - vec2<f32>(0.5, 0.5);
    let turned = vec2<f32>(centred.x * c - centred.y * s, centred.x * s + centred.y * c);
    return turned * frame.xy + vec2<f32>(0.5, 0.5) + frame.zw;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    // Sampled unconditionally (uniform control flow); the zero scale of a
    // missing layer is what switches it off.
    let warp_on = any(in.warp.xy != vec2<f32>(0.0));
    let detail_on = any(in.detail.xy != vec2<f32>(0.0));
    let field = textureSample(warp_image, layer_sampler, layer_uv(in.uv, in.warp, in.turns.y)).rg * 2.0 - 1.0;
    let bend = select(vec2<f32>(0.0), field, warp_on);
    let detail = textureSample(
        detail_image,
        layer_sampler,
        layer_uv(in.uv, in.detail, in.turns.x) + bend * in.turns.w,
    );

    // Held inside its frame, as clamping holds a lone image inside its edge.
    let base = clamp(in.uv + bend * in.turns.z, vec2<f32>(0.0), vec2<f32>(1.0)) * in.cell.xy;
    let sampled = mix(
        textureSample(image, image_sampler, in.cells.xy + base),
        textureSample(image, image_sampler, in.cells.zw + base),
        in.cell.z,
    );
    // Erosion lifts the floor alpha has to clear: the faint edges go first,
    // the solid core holds until the very end.
    let eroded = clamp((sampled.a - in.erosion) / max(1.0 - in.erosion, 1e-4), 0.0, 1.0);

    let alpha = eroded * in.alpha * nearness(in.clip_position, in.size);

    // Premultiplied output with the pipeline's (One, OneMinusSrcAlpha) blend
    // state: at `light_emission` 0 this is exactly straight alpha blending
    // (`dst *= 1 - alpha`); at 1 the output alpha is zero, so `dst` passes
    // through untouched and the colour term alone adds on top of it, additive.
    // Anything between lerps continuously from one equation to the other.
    // Where the detail is opaque its colour stands in for the base's, where
    // it is clear the base shows; the base keeps the shape (its alpha) either
    // way. Studio 0.750: a grid detail over a grid base shows only the detail,
    // a white detail with a ramped alpha over a red-tinted square draws flat red.
    let surface = select(sampled.rgb, mix(sampled.rgb, detail.rgb, detail.a), detail_on);
    let color = unlit(as_written(surface) * in.color);
    return vec4<f32>(color * alpha, alpha * (1.0 - in.light_emission));
}
