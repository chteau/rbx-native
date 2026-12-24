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

/// How far past `Range` a voxel-lit light still reaches, as a multiple of it.
const VOXEL_REACH: f32 = 1.3;
/// Each class's strength under voxel lighting, relative to the radiance
/// `crate::lighting::local` packs (`RADIANCE_SCALE` a unit of Brightness):
/// measured 0.79 and 0.46 a unit of Brightness for a point and a surface light
/// on the real client. A spot has [`voxel_spot`].
const VOXEL_POINT: f32 = 1.13;
const VOXEL_SURFACE: f32 = 0.65;

/// The voxel falloff at `u`, the distance over the stretched range: flat
/// for the first quarter, then down to nothing, fitted to the real client's
/// floor under a point light to within 0.05 of its plateau.
fn voxel_falloff(u: f32) -> f32 {
    let open = saturate(1.0 - u * u);
    return min(1.0, 1.1 * open * open);
}

/// How much of a voxel-lit spot light reaches a point `distance` studs from
/// it, `along` the cosine of how far off its axis. The grid is too coarse for
/// the thin end of the cone, so the light builds up with the cone's width: a
/// lamp six studs up barely shows on the floor and one thirty up is ten times
/// as strong. Fitted to 1056 readings of a floor in Studio 0.751 (Angle 40 to
/// 120, Range 20 to 60, 3 to 34 studs up, 0 to 42 studs out): 2 levels of 255
/// off on average.
fn voxel_spot(distance: f32, along: f32, edge: f32, range: f32) -> f32 {
    let half_sine = sqrt(max(1.0 - edge * edge, 0.0));
    // The grid leaks a little past the cone's edge.
    let leak = 2.7 * half_sine / max(distance, 1.0) + 0.02;
    let inside = saturate((along - edge + leak) / (1.0 - edge + leak));
    let width = distance * max(along, 0.0) * pow(half_sine, 0.89);
    let built = 1.0 - exp2(-pow(width / 11.4, 2.66));
    let ends = smoothstep(0.0, 1.0, (voxel_spot_reach(range) - distance) / 18.0);
    return 0.672 * built * pow(inside, 2.68) * ends;
}

/// How far a voxel-lit spot light goes: it fades over the grid's own width,
/// whatever its `Range`.
fn voxel_spot_reach(range: f32) -> f32 {
    return 0.82 * range + 13.0;
}

const VOXEL_SURFACE_REACH: f32 = 0.8;
/// How much a face turned straight away from a voxel-lit light loses of it.
/// Measured in Studio 0.751 (a white SmoothPlastic box beside a PointLight in
/// a closed room, ShadowMap, levels 1 to 21 alike): the box's far faces, 0.65
/// turned away, read 184 where this gives 183; a face side-on or toward the
/// light takes it whole.
const VOXEL_BACK: f32 = 0.86;
/// How far out along its normal a face the surface light points along reads
/// it: one voxel of the grid, the lift `sky_access` reads with too.
const SURFACE_FACE_LIFT: f32 = 4.0;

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
/// its voxel grid, and the real client shows what that means (the `light_*`
/// fidelity scenes, a white floor at night under one light): no Lambert term
/// at all (a floor eight studs out from under a point light two studs up is
/// as lit as the floor right below it), a face turned away from the light
/// still lit, only less ([`VOXEL_BACK`]), only as much of
/// the light as the grid lets reach the air in front of the surface
/// ([`light_share`]: a wall keeps the far side dark), a falloff that holds
/// flat near the light and
/// reaches past `Range` ([`voxel_falloff`]), a spot that grows with its
/// cone's width ([`voxel_spot`]), a surface light as a glow out in front of its face, and very
/// different strengths per class ([`VOXEL_POINT`]).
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
        let reach_out = select(
            position_range.w,
            max(position_range.w * VOXEL_REACH, voxel_spot_reach(position_range.w)),
            voxel
        )
            + length(local_lights[index].cone_face.yzw)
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
        // Under Future the distance, the falloff and the Lambert term are
        // taken from the light's own position, a surface light's included;
        // only the cone is the nearest point's (see `future_falloff`).
        let to_source = source - receiver.position;
        let offset = select(light.position_range.xyz - receiver.position, to_source, voxel);
        let distance = length(offset);
        let pointed = dot(light.direction_cone.xyz, light.direction_cone.xyz) > 0.5;
        // A voxel-lit spot takes its cone from its own position; a surface
        // light keeps the nearest point.
        let centred = voxel && extent_u <= 0.0;
        var range = light.position_range.w * select(1.0, VOXEL_REACH, voxel);
        if centred && pointed {
            range = voxel_spot_reach(light.position_range.w);
        }
        if distance >= range {
            continue;
        }
        let to_light = offset / max(distance, 1e-4);
        let facing = dot(receiver.normal, to_light);
        if !voxel && extent_u > 0.0 && dot(receiver.normal, light.direction_cone.xyz) > 0.0 {
            let out = dot(from_centre, light.direction_cone.xyz);
            let beside = length(source + light.direction_cone.xyz * out - receiver.position);
            let near = light.color_face.rgb * own_face(out, beside);
            let half_vector = normalize(light.direction_cone.xyz + receiver.to_eye);
            terms.diffuse += near;
            terms.specular += near * (OWN_FACE_SPECULAR * receiver.spec_strength
                * exp2(receiver.shininess * (dot(receiver.normal, half_vector) - 1.0)));
        }
        if !voxel && facing <= 0.0 {
            continue;
        }

        let nearest = to_source / max(length(to_source), 1e-4);
        let cone_from = select(nearest, normalize(light.position_range.xyz - receiver.position), centred);
        let along = dot(-cone_from, light.direction_cone.xyz);
        var cone = smoothstep(light.direction_cone.w, light.cone_face.x, along);
        if !voxel && pointed {
            let inner = cos(acos(clamp(light.direction_cone.w, -1.0, 1.0)) * FUTURE_CONE_INNER);
            cone = smoothstep(light.direction_cone.w, inner, along);
            cone *= cone;
        }
        // The voxel grid's occlusion is four studs coarse: the real client
        // shows no crisp shadow from a block standing next to a voxel-lit
        // light, so none is drawn.
        var shadow = 1.0;
        if !voxel {
            shadow = local_light_visibility(receiver.position, facing, index);
        }
        var radiance = light.color_face.rgb * (cone * shadow);
        if centred && pointed {
            // Read a voxel out from the surface, but not along the beam: the
            // readings behind `voxel_spot` were taken square to it.
            let axis = light.direction_cone.xyz;
            let lift = receiver.normal - axis * dot(receiver.normal, axis);
            let read = from_centre + lift * SURFACE_FACE_LIFT;
            let away = length(read);
            radiance = light.color_face.rgb * voxel_spot(
                away,
                dot(read, axis) / max(away, 1e-4),
                light.direction_cone.w,
                light.position_range.w
            );
        }
        var diffuse = facing;
        let surface = extent_u > 0.0;
        if voxel {
            diffuse = 1.0 - VOXEL_BACK * saturate(-facing);
            let class_scale = select(VOXEL_POINT, VOXEL_SURFACE, surface);
            if surface || !pointed {
                radiance *= class_scale * voxel_falloff(distance / range);
            }
            if surface {
                // The grid keeps a surface light as a glow the shape of its face
                // standing half its Range out in front of it, reaching 0.8 of
                // it, with no cone: the floor in front of the wall peaks eight
                // studs out and fades evenly to either side (`light_surface`).
                let glow = source + light.direction_cone.xyz * (0.5 * light.position_range.w);
                let reach = VOXEL_SURFACE_REACH * light.position_range.w;
                // A receiver reads the grid a voxel out along its own
                // normal, so the lit face itself takes the glow that far in
                // front of it (`local_lights`, `light_surface`: the face is
                // nearly as bright as the floor a few studs out), and the
                // face behind it none. Only the part of the normal along the
                // light's own axis counts, so the floor in front is still
                // read where it lies, as the falloff was fitted on it.
                let toward = max(dot(receiver.normal, light.direction_cone.xyz), 0.0);
                let read = receiver.position + light.direction_cone.xyz * (toward * SURFACE_FACE_LIFT);
                let out = dot(read - light.position_range.xyz, light.direction_cone.xyz);
                radiance = light.color_face.rgb * class_scale
                    * voxel_falloff(length(read - glow) / reach)
                    * select(0.0, 1.0, out > 0.0);
            }
        } else {
            let class_scale = select(FUTURE_POINT, select(FUTURE_SPOT, FUTURE_SURFACE, surface), pointed);
            radiance *= class_scale * future_falloff(distance / range);
        }

        terms.diffuse += radiance * diffuse;
        let half_vector = normalize(to_light + receiver.to_eye);
        terms.specular += radiance
            * (receiver.spec_strength
                * exp2(receiver.shininess * (dot(receiver.normal, half_vector) - 1.0))
                * max(facing, 0.0));
    }
    if voxel && count > 0u {
        let share = light_share(receiver.position, receiver.normal);
        terms.diffuse *= share;
        terms.specular *= share;
    }
    return terms;
}
