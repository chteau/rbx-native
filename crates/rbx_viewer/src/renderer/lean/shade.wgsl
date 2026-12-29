// The shading of the lowest quality levels (`QualityProfile::lean`), appended
// to a surface shader whose own `shade` was renamed out of the way (see
// `pipeline::Target::source`).
//
// The same terms and constants as lighting.wgsl, so the colours and the
// brightness hold when Automatic moves across the switch. What is gone is what
// these levels never show (shadow maps, the sky probe, Future's local lights)
// and what is the same for every fragment of a frame, which
// `renderer::lighting::lean` works out once instead.

/// What the light at a point does to whatever surface is there.
struct LeanLight {
    // Times the surface's own colour.
    diffuse: vec3<f32>,
    // Added, times the surface's strength and tint.
    specular: vec3<f32>,
    // What a reflective surface mirrors.
    environment: vec3<f32>,
    to_eye: vec3<f32>,
    distance: f32,
}

/// `sky_access` and `light_share` in one: the lamp channel comes with the
/// other two, and in the open the second read cannot find any more light.
fn lean_access(world_position: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    if lighting.sky_grid_min.w < 0.5 {
        return vec3<f32>(1.0);
    }
    let surface = world_position + normal * SKY_GRID_NUDGE;
    let near = sky_grid_at(surface + normal * SKY_GRID_LIFT);
    if near.x >= 1.0 && near.y >= 1.0 && (near.z >= 1.0 || lighting.locals.x < 0.5) {
        return near;
    }
    let level = vec3<f32>(normal.x, 0.0, normal.z);
    return max(near, sky_grid_at(surface + level * SKY_GRID_LIFT));
}

fn lean_sky_ambient(normal: vec3<f32>) -> vec3<f32> {
    let weight = normal * normal;
    let x = select(lighting.lean_sky[1], lighting.lean_sky[0], normal.x >= 0.0);
    let y = select(lighting.lean_sky[3], lighting.lean_sky[2], normal.y >= 0.0);
    let z = select(lighting.lean_sky[5], lighting.lean_sky[4], normal.z >= 0.0);
    return x.rgb * weight.x + y.rgb * weight.y + z.rgb * weight.z;
}

/// `sun_fresnel` by multiplications.
fn lean_sun_fresnel(v_dot_h: f32) -> f32 {
    let away = 1.0 - saturate(v_dot_h);
    let away2 = away * away;
    let away4 = away2 * away2;
    return 1.0 + away4 * (SUN_FRESNEL_GAIN * away + GLINT_GAIN * away4);
}

struct LeanLocals {
    diffuse: vec3<f32>,
    specular: vec3<f32>,
}

/// What one lamp shining `radiance` from `to_light` adds.
fn lean_lamp(sum: ptr<function, LeanLocals>, receiver: Receiver, to_light: vec3<f32>, radiance: vec3<f32>) {
    let facing = dot(receiver.normal, to_light);
    (*sum).diffuse += radiance * (1.0 - VOXEL_BACK * saturate(-facing));
    let half_vector = normalize(to_light + receiver.to_eye);
    (*sum).specular += radiance * (saturate(facing)
        * exp2(receiver.shininess * (dot(receiver.normal, half_vector) - 1.0)));
}

/// `local_terms` as voxel lighting has it, the only kind below level 13.
fn lean_locals(receiver: Receiver, count: u32) -> LeanLocals {
    let position = receiver.position;
    let normal = receiver.normal;
    var sum: LeanLocals;
    for (var index = 0u; index < count; index++) {
        let position_range = local_lights[index].position_range;
        let color_face = local_lights[index].color_face;
        let face = local_lights[index].cone_face;
        let from_centre = position - position_range.xyz;
        let axis = local_lights[index].direction_cone;
        let pointed = dot(axis.xyz, axis.xyz) > 0.5;
        let extent_u = length(face.yzw);
        let spot = pointed && extent_u <= 0.0;
        var range = position_range.w * VOXEL_REACH;
        if spot {
            range = voxel_spot_reach(position_range.w);
        }
        let reach_out = range + extent_u + color_face.w;
        if dot(from_centre, from_centre) >= reach_out * reach_out {
            continue;
        }

        if extent_u > 0.0 {
            let across_u = face.yzw / extent_u;
            let across_v = cross(axis.xyz, across_u);
            let source = position_range.xyz
                + across_u * clamp(dot(from_centre, across_u), -extent_u, extent_u)
                + across_v * clamp(dot(from_centre, across_v), -color_face.w, color_face.w);
            let offset = source - position;
            let distance = length(offset);
            let toward = max(dot(normal, axis.xyz), 0.0);
            let read = position + axis.xyz * (toward * SURFACE_FACE_LIFT);
            if distance >= range || dot(read - position_range.xyz, axis.xyz) <= 0.0 {
                continue;
            }
            let glow = source + axis.xyz * (0.5 * position_range.w);
            let class_scale = select(VOXEL_POINT, VOXEL_SURFACE, pointed);
            lean_lamp(&sum, receiver, offset / max(distance, 1e-4), color_face.rgb
                * (class_scale * voxel_falloff(length(read - glow) / (VOXEL_SURFACE_REACH * position_range.w))));
            continue;
        }

        let distance = length(from_centre);
        if distance >= range {
            continue;
        }
        let from_light = from_centre / max(distance, 1e-4);
        var strength: f32;
        if spot {
            // Read a voxel out from the surface but not along the beam, as
            // `local_terms` does.
            let lift = normal - axis.xyz * dot(normal, axis.xyz);
            let read = from_centre + lift * SURFACE_FACE_LIFT;
            let away = length(read);
            strength = voxel_spot(away, dot(read, axis.xyz) / max(away, 1e-4), axis.w, position_range.w);
        } else {
            strength = VOXEL_POINT * voxel_falloff(distance / range);
        }
        lean_lamp(&sum, receiver, -from_light, color_face.rgb * strength);
    }
    return sum;
}

fn lean_light(world_position: vec3<f32>, normal: vec3<f32>, shininess: f32) -> LeanLight {
    let offset = lighting.camera.xyz - world_position;
    let distance = length(offset);
    let to_eye = offset / max(distance, 1e-4);
    let sun = lighting.lean_sun.xyz;
    let facing = saturate(dot(normal, sun));

    let access = lean_access(world_position, normal);
    let lamp = mix(1.0, access.y, lighting.sky_grid_scale.w);
    var diffuse = (lighting.sun_color.rgb * facing
        + lighting.fill_color.rgb * saturate(dot(normal, lighting.lean_fill.xyz))) * lamp
        + mix(lighting.indoor_ambient.rgb, lighting.ambient.rgb, access.x)
        + lean_sky_ambient(normal) * access.x;
    let half_vector = normalize(sun + to_eye);
    let highlight = exp2(shininess * (dot(normal, half_vector) - 1.0))
        * lean_sun_fresnel(dot(to_eye, half_vector))
        * (facing * lamp * SUN_SPECULAR);
    var specular = lighting.sun_color.rgb * highlight;
    let count = u32(lighting.locals.x);
    if count > 0u {
        var receiver: Receiver;
        receiver.position = world_position;
        receiver.normal = normal;
        receiver.to_eye = to_eye;
        receiver.shininess = shininess;
        let lamps = lean_locals(receiver, count);
        diffuse += lamps.diffuse * access.z;
        specular += lamps.specular * access.z;
    }
    return LeanLight(
        diffuse,
        specular,
        mix(lighting.indoor_ambient.rgb, lighting.lean_env.rgb, access.x),
        to_eye,
        distance,
    );
}

/// `fade`, with everything but the distance and the view angle worked out
/// ahead.
fn lean_fade(color: vec3<f32>, to_eye: vec3<f32>, distance: f32) -> vec3<f32> {
    let past = distance - lighting.lean_far.w;
    if lighting.fog_color.w > 0.5 {
        let far = lighting.lean_far.rgb - lighting.lean_far_sun.rgb * dot(to_eye, lighting.lean_sun.xyz);
        return mix(far, color, exp(lighting.lean_fade.rgb * max(past, 0.0)));
    }
    if lighting.fog_range.w > 0.5 {
        return fade(color, to_eye, distance);
    }
    return mix(color, lighting.fog_color.rgb, saturate(past * lighting.lean_fade.w));
}

/// `shade` with the light already worked out.
fn lean_lit(surface: Surface, light: LeanLight) -> vec3<f32> {
    var color = surface.albedo * light.diffuse
        + surface.spec_tint * light.specular * surface.spec_strength;
    color = mix(
        color,
        light.environment * lighting.tuning.y * surface.spec_tint,
        saturate(surface.reflectance)
    );
    return max(lean_fade(color * lighting.tuning.x, light.to_eye, light.distance), vec3<f32>(0.0));
}

fn shade(surface: Surface) -> vec3<f32> {
    let normal = normalize(surface.normal);
    return lean_lit(surface, lean_light(surface.world_position, normal, surface.shininess));
}
