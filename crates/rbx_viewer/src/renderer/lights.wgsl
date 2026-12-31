// The place's own PointLights, SpotLights and SurfaceLights, looped over per
// fragment by `shade` in lighting.wgsl, which this snippet is concatenated in
// front of (WGSL has no #include; see `renderer::pipeline`).
//
// Roblox splats these into a voxel light grid instead, so nothing here matches
// how the engine computes them: the falloff is analytic, and under every
// Technology but Future the only occlusion is the sky grid's lamp channel
// (`crate::lighting::skylight::lamps`), the share of the lights reaching the
// air in front of a surface.

// One PointLight, SpotLight or SurfaceLight, already in world space and linear
// radiance (see `crate::lighting::local`). A point light is spelled as a cone
// wider than any direction, so the loop below needs no branch for it.
struct LocalLight {
    // xyz: position. w: Range, where the falloff reaches zero.
    position_range: vec4<f32>,
    // rgb: radiance. w: half the emitting face along its second axis,
    // cross(direction_cone.xyz, cone_face.yzw).
    color_face: vec4<f32>,
    // xyz: cone axis. w: cosine of the cone's half-angle.
    direction_cone: vec4<f32>,
    // x: cosine of the inner half-angle, strictly above direction_cone.w.
    // yzw: half the emitting face along its first axis, as a vector. Zero,
    // with color_face.w, for anything but a SurfaceLight on a part.
    cone_face: vec4<f32>,
}

@group(0) @binding(6) var<storage, read> local_lights: array<LocalLight>;

// One local light's own shadow map, if `renderer::shadow::local::select` chose
// it this frame, a `LocalLight` and its `LightShadow` share an index, the way
// `local_lights` and `light_shadows` share a length.
struct LightShadow {
    // World space to this light's own clip space. A `PointLight` has six of
    // these instead, in `point_faces`: this one is then unused.
    view_projection: mat4x4<f32>,
    // x: which layer of `local_shadow_map` holds this cone light's map,
    // negative when it casts none this frame (not selected, or
    // `Shadows = false`).
    // y: which cube of `point_shadow_map` holds this point light's six
    // faces, negative the same way. At most one of the two is ever set: a
    // light is one kind or the other.
    layer: vec4<f32>,
}

// One array, sized to the quality level's own cap rather than to the place's
// light count (see `QualityProfile::local_shadow_lights_max`); read through
// `shadow_sampler` above, a `sampler` is not tied to any one texture, so the
// sun's own comparison sampler serves this array too.
@group(0) @binding(7) var local_shadow_map: texture_depth_2d_array;
@group(0) @binding(8) var<storage, read> light_shadows: array<LightShadow>;

// The `PointLight` cubes: six layers per cube, and the matrix each layer was
// drawn with, see `renderer::shadow::point`, which explains why these are
// six perspectives rather than a cube map.
@group(0) @binding(9) var point_shadow_map: texture_depth_2d_array;
@group(0) @binding(10) var<storage, read> point_faces: array<mat4x4<f32>>;

const POINT_FACES: i32 = 6;
// Reciprocal of `renderer::shadow::POINT_SIZE`.
const POINT_SHADOW_TEXEL: f32 = 1.0 / 512.0;

// 3x3, one texel step each way: enough to soften a nearby lantern's edge
// without the sun map's wider (and costlier) kernel, which a light this close
// to what it lights does not need.
const LOCAL_PCF_HALF: i32 = 1;
// Reciprocal of `renderer::shadow::LOCAL_SIZE`, which, unlike the sun's map,
// is not a quality knob: the light count the level allows a map at all is (see
// `local_shadow_lights_max`), so one fixed size covers every level.
const LOCAL_SHADOW_TEXEL: f32 = 1.0 / 1024.0;
// Depth-buffer units. Scaled up at grazing angles below, the same reasoning
// `lamp_visibility`'s own bias uses.
const LOCAL_DEPTH_BIAS: f32 = 0.0015;

/// Which of a cube's six faces a direction out of the light belongs to: the
/// major axis, negative side second, the order `renderer::shadow::point`'s
/// own `AXES` builds the matrices in.
fn point_shadow_face(direction: vec3<f32>) -> i32 {
    let absolute = abs(direction);
    if absolute.x >= absolute.y && absolute.x >= absolute.z {
        return select(0, 1, direction.x < 0.0);
    }
    if absolute.y >= absolute.z {
        return select(2, 3, direction.y < 0.0);
    }
    return select(4, 5, direction.z < 0.0);
}

/// How much of one local light reaches `world_position`, 0 (fully shadowed) to
/// 1. `facing` is `dot(normal, to_light)`, which the caller already has and
/// which the slope-scaled bias needs; every unselected light returns 1 before
/// touching the texture array at all.
fn local_light_visibility(world_position: vec3<f32>, facing: f32, index: u32) -> f32 {
    let record = light_shadows[index];
    var layer = record.layer.x;
    var view_projection = record.view_projection;
    var texel = LOCAL_SHADOW_TEXEL;
    var cube = false;

    if record.layer.y >= 0.0 {
        // A point light: the face the fragment sits on decides both the
        // layer and the matrix, and every face is the same size.
        let direction = world_position - local_lights[index].position_range.xyz;
        let face = point_shadow_face(direction);
        let slot = i32(record.layer.y) * POINT_FACES + face;
        layer = f32(slot);
        view_projection = point_faces[slot];
        texel = POINT_SHADOW_TEXEL;
        cube = true;
    } else if layer < 0.0 {
        return 1.0;
    }

    let clip = view_projection * vec4<f32>(world_position, 1.0);
    if clip.w <= 0.0 {
        return 1.0;
    }
    let ndc = clip.xyz / clip.w;
    let uv = vec2<f32>(ndc.x, -ndc.y) * 0.5 + vec2<f32>(0.5);
    if any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || ndc.z < 0.0 || ndc.z > 1.0 {
        return 1.0;
    }

    let depth = ndc.z - LOCAL_DEPTH_BIAS * (2.0 - facing);
    var lit = 0.0;
    for (var y = -LOCAL_PCF_HALF; y <= LOCAL_PCF_HALF; y++) {
        for (var x = -LOCAL_PCF_HALF; x <= LOCAL_PCF_HALF; x++) {
            let tap = uv + vec2<f32>(f32(x), f32(y)) * texel;
            if cube {
                lit += textureSampleCompareLevel(
                    point_shadow_map, shadow_sampler, tap, i32(layer), depth
                );
            } else {
                lit += textureSampleCompareLevel(
                    local_shadow_map, shadow_sampler, tap, i32(layer), depth
                );
            }
        }
    }
    let taps = f32(2 * LOCAL_PCF_HALF + 1);
    return lit / (taps * taps);
}

/// The surface one light is being evaluated against: what `Surface` in
/// lighting.wgsl carries that a light needs, and nothing else, this snippet
/// comes first, so `Surface` itself is not declared yet.
struct Receiver {
    position: vec3<f32>,
    normal: vec3<f32>,
    to_eye: vec3<f32>,
    shininess: f32,
    spec_strength: f32,
}

/// A voxel-lit light's strength over the radiance `crate::lighting::local`
/// packs (`RADIANCE_SCALE` a unit of Brightness): one unit lights a face just
/// as `FRAME_WHITE` does, whatever the class.
const VOXEL_LAMP: f32 = 1.03;
/// A surface reads the grid this far out in front of itself.
const VOXEL_LIFT: f32 = 6.3;

/// How much of a voxel-lit point light is left `distance` studs from it: all of
/// it out to three quarters of `Range`, less the grid's own blur, which takes
/// some sixteen studs to go from everything to nothing and leaves little of a
/// lamp that is smaller than that. Fitted to 1802 readings of a wall in the
/// real client (Range 16 to 60, Brightness 1 to 5, 3 to 16 studs off): 0.014
/// off on average. Ranges 2 to 8 are from a second film.
fn voxel_point(distance: f32, range: f32) -> f32 {
    let width = 16.0 + 0.057 * range;
    let out = saturate((distance - (0.4 + 0.776 * range)) / width + 0.5);
    return smoothstep(1.0, 12.0, range) * (1.0 - out * out * (3.0 - 2.0 * out));
}

/// How far a voxel-lit light goes, before the size of the face it is on:
/// `LocalLight::voxel_reach` is the same.
fn voxel_reach(range: f32, pointed: bool, faced: bool) -> f32 {
    return select(
        select(14.7 + 0.805 * range, 6.4 + 0.84 * range, pointed),
        18.3 + 0.583 * range,
        faced
    );
}

/// How much of a voxel-lit light reaches a surface.
///
/// A spot and a surface light are the same thing, a cone that starts at the
/// light's own size. The grid is too coarse for its thin end, so the light
/// builds up with the cone's width: a lamp six studs off barely shows and one
/// thirty off is twenty times as strong. Fitted to 1140 readings of walls and
/// floors in the real client (Angle 30 to 150, 4 to 30 studs off, faces of 1 to
/// 30 studs) and to `light_spot` and `light_surface`: 0.026 off on average,
/// most of it where in its voxel the lamp happens to be.
fn voxel_strength(light: LocalLight, position: vec3<f32>, normal: vec3<f32>) -> f32 {
    let axis = light.direction_cone.xyz;
    let range = light.position_range.w;
    let read = position - light.position_range.xyz + normal * VOXEL_LIFT;
    if dot(axis, axis) < 0.5 {
        return voxel_point(length(read), range);
    }
    let depth = dot(read, axis);
    if depth <= -VOXEL_LIFT {
        return 0.0;
    }
    let edge = clamp(light.direction_cone.w, 0.0175, 0.99995);
    let half_sine = sqrt(1.0 - edge * edge);
    let extent = vec2<f32>(length(light.cone_face.yzw), light.color_face.w);
    let beside = read - axis * depth;
    let across = dot(beside, light.cone_face.yzw) / max(extent.x, 1e-6);
    let off = vec2<f32>(abs(across), sqrt(max(dot(beside, beside) - across * across, 0.0)));

    let size = extent * (edge / half_sine) + vec2<f32>(max(depth + 3.06, 0.1));
    let slant = off / size;
    let along = inverseSqrt(1.0 + dot(slant, slant));
    let wide = sqrt(size.x * size.y);
    // The grid leaks a little past the cone's edge.
    let leak = 3.116 * half_sine * along / max(wide, 1.0) + 0.022;
    let inside = saturate((along - edge + leak) / (1.0 - edge + leak));
    let built = 1.0 - exp2(-pow(wide * half_sine / 6.566, 1.909));

    let near = length(vec3<f32>(max(off - extent, vec2<f32>(0.0)), max(depth, 0.0)));
    let left = select(
        (0.84 * range - near) / 32.8,
        (11.9 + 0.583 * range - near) / 15.2,
        extent.x > 0.0
    );
    return built * pow(inside, 1.34) * smoothstep(0.0, 1.0, left)
        * saturate((depth + VOXEL_LIFT) / 3.0);
}

/// How much a face turned straight away from a voxel-lit light loses of it.
/// Measured in Studio 0.751 (a white SmoothPlastic box beside a PointLight in
/// a closed room, ShadowMap, levels 1 to 21 alike): the box's far faces, 0.65
/// turned away, read 184 where this gives 183; a face side-on or toward the
/// light takes it whole.
const VOXEL_BACK: f32 = 0.86;

/// Under Future (the `light_*_future` fidelity scenes): the floor under a
/// point light, over its Lambert term, holds flat to 0.7 of `Range` and is
/// gone at `Range`, a third left at 0.88. A spot's cone is full out to 0.45 of
/// its half-angle and falls as a squared smoothstep to its edge, and each class
/// has its own strength over the packed radiance.
fn future_falloff(u: f32) -> f32 {
    return (1.0 - smoothstep(0.7, 1.0, u)) * (1.0 - 0.15 * u * u);
}

const FUTURE_CONE_INNER: f32 = 0.3;
const FUTURE_POINT: f32 = 0.95;
const FUTURE_SPOT: f32 = 0.8;
const FUTURE_SURFACE: f32 = 1.15;

/// Under Future a `SurfaceLight` also lights the face it's on, and whatever
/// else stands just in front of it within its outline, whichever way that
/// turns and whatever its Range and Angle: whole out to a stud, gone at two.
/// Measured in Studio 0.751 on white and black plates 0 to 8 studs out.
const OWN_FACE: f32 = 0.95;
const OWN_FACE_REACH: f32 = 2.0;
const OWN_FACE_POWER: f32 = 1.75;
/// How far behind the face, or past its edge, still counts as on it.
const OWN_FACE_SLACK: f32 = 0.01;

/// Its highlight, over what the same light would leave from further off.
const OWN_FACE_SPECULAR: f32 = 0.55;

/// How much of it a point takes: `out` is how far in front of the face it is,
/// `beside` how far past the face's outline.
fn own_face(out: f32, beside: f32) -> f32 {
    if out < -OWN_FACE_SLACK || beside > OWN_FACE_SLACK {
        return 0.0;
    }
    return OWN_FACE * pow(saturate(OWN_FACE_REACH - out), OWN_FACE_POWER);
}

/// What the place's own lights add to a surface, split the way `shade` uses it.
struct LocalTerms {
    diffuse: vec3<f32>,
    specular: vec3<f32>,
}

/// Future's curves were read off white plates as decoded light: the same on the
/// frame's own square, the lamp's colour kept.
fn squared_lamp(light: vec3<f32>) -> vec3<f32> {
    let peak = max(max(light.r, light.g), max(light.b, 1e-6));
    let written = to_frame(vec3<f32>(peak)).x;
    return light * (written * written * FRAME_WHITE / peak);
}

/// Every local light, summed. No clustering and no culling beyond the range
/// test: a place is expected to have tens of these, not thousands, and the
/// count is capped on the CPU (see `crate::lighting::local`).
///
/// Under `Future` (`lighting.locals.y` 0) every light is Lambertian from its
/// own position, with [`future_falloff`]. A `SurfaceLight` takes its cone from
/// its face's nearest point (the frustum its guide draws), so the floor right
/// under it is lit however wide its Angle.
///
/// Under every other `Technology` (`locals.y` 1) Roblox keeps local light in
/// its voxel grid, and the real client shows what that means: no Lambert term
/// at all (a floor eight studs out from under a point light two studs up is
/// as lit as the floor right below it), no highlight on anything, a face turned
/// away from the light still lit, only less ([`VOXEL_BACK`]), and only as much
/// of the light as the grid lets reach the air in front of the surface
/// (`light_share`: a wall keeps the far side dark). See [`voxel_strength`].
fn local_terms(receiver: Receiver, count: u32) -> LocalTerms {
    let voxel = lighting.locals.y > 0.5;
    var terms: LocalTerms;
    terms.diffuse = vec3<f32>(0.0);
    terms.specular = vec3<f32>(0.0);

    for (var index = 0u; index < count; index++) {
        // Most of a big place's lights are nowhere near this fragment, so
        // they are turned away on their position alone, before the rest of
        // the record is read. The face is at most its two half extents nearer
        // than the centre the distance is taken from.
        let position_range = local_lights[index].position_range;
        let apart = receiver.position - position_range.xyz;
        let cone_axis = local_lights[index].direction_cone.xyz;
        let pointed = dot(cone_axis, cone_axis) > 0.5;
        let extent = length(local_lights[index].cone_face.yzw);
        let reach_out = select(position_range.w, voxel_reach(position_range.w, pointed, extent > 0.0), voxel)
            + extent
            + local_lights[index].color_face.w;
        if dot(apart, apart) >= reach_out * reach_out {
            continue;
        }

        let light = local_lights[index];
        let extent_u = length(light.cone_face.yzw);
        let across_u = light.cone_face.yzw / max(extent_u, 1e-6);
        let across_v = cross(light.direction_cone.xyz, across_u);
        let from_centre = receiver.position - light.position_range.xyz;
        let source = light.position_range.xyz
            + across_u * clamp(dot(from_centre, across_u), -extent_u, extent_u)
            + across_v * clamp(dot(from_centre, across_v), -light.color_face.w, light.color_face.w);
        let to_source = source - receiver.position;
        if voxel {
            let toward = dot(receiver.normal, to_source) / max(length(to_source), 1e-4);
            terms.diffuse += light.color_face.rgb * (VOXEL_LAMP
                * voxel_strength(light, receiver.position, receiver.normal)
                * (1.0 - VOXEL_BACK * saturate(-toward)));
            continue;
        }
        // The distance, the falloff and the Lambert term are taken from the
        // light's own position, a surface light's included; only the cone is
        // the nearest point's (see `future_falloff`).
        let offset = light.position_range.xyz - receiver.position;
        let distance = length(offset);
        if distance >= light.position_range.w {
            continue;
        }
        let to_light = offset / max(distance, 1e-4);
        let facing = dot(receiver.normal, to_light);
        if extent_u > 0.0 && dot(receiver.normal, light.direction_cone.xyz) > 0.0 {
            let out = dot(from_centre, light.direction_cone.xyz);
            let beside = length(source + light.direction_cone.xyz * out - receiver.position);
            let near = light.color_face.rgb * own_face(out, beside);
            let half_vector = normalize(light.direction_cone.xyz + receiver.to_eye);
            terms.diffuse += squared_lamp(near);
            terms.specular += near * (OWN_FACE_SPECULAR * receiver.spec_strength
                * exp2(receiver.shininess * (dot(receiver.normal, half_vector) - 1.0)));
        }
        if facing <= 0.0 {
            continue;
        }

        let nearest = to_source / max(length(to_source), 1e-4);
        let along = dot(-nearest, light.direction_cone.xyz);
        var cone = smoothstep(light.direction_cone.w, light.cone_face.x, along);
        if pointed {
            let inner = cos(acos(clamp(light.direction_cone.w, -1.0, 1.0)) * FUTURE_CONE_INNER);
            cone = smoothstep(light.direction_cone.w, inner, along);
            cone *= cone;
        }
        let shadow = local_light_visibility(receiver.position, facing, index);
        let class_scale = select(FUTURE_POINT, select(FUTURE_SPOT, FUTURE_SURFACE, extent_u > 0.0), pointed);
        let radiance = light.color_face.rgb
            * (cone * shadow * class_scale * future_falloff(distance / light.position_range.w));
        terms.diffuse += squared_lamp(radiance * facing);
        let half_vector = normalize(to_light + receiver.to_eye);
        terms.specular += radiance
            * (receiver.spec_strength
                * exp2(receiver.shininess * (dot(receiver.normal, half_vector) - 1.0))
                * facing);
    }
    if voxel && count > 0u {
        terms.diffuse *= light_share(receiver.position, receiver.normal);
    }
    return terms;
}
