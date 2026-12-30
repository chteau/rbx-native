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
    // Times the surface's own colour: the sun and the sky, which a metal has no
    // colour of its own under, and what lights everything.
    aimed: vec3<f32>,
    even: vec3<f32>,
    // Added, times the surface's strength and tint.
    specular: vec3<f32>,
    // What a reflective surface mirrors.
    environment: vec3<f32>,
    to_eye: vec3<f32>,
    distance: f32,
}

/// `sky_access` and `light_share` in one, with fewer reads of the grid: one for
/// a floor, one for anything else no lamp shines on (not `lit`, whose lamp
/// share is left at 1), and one or two more only for a face that needs them.
fn lean_access(world_position: vec3<f32>, normal: vec3<f32>, lit: bool) -> vec3<f32> {
    if lighting.sky_grid_min.w < 0.5 {
        return vec3<f32>(1.0);
    }
    let surface = world_position + normal * SKY_GRID_NUDGE;
    if normal.y > 0.99 {
        return layer_at(surface + normal * SKY_GRID_LIFT);
    }
    let beside = surface + vec3<f32>(normal.x, 0.0, normal.z) * SKY_GRID_LIFT;
    let below = surface + normal * mix(SKY_GRID_LIFT, SKY_ROOF_LIFT, saturate(-normal.y));
    let ahead = sky_grid_at(select(beside, below, normal.y < -0.01));
    var sun = 1.0;
    var lamps = ahead.y;
    let leans = abs(normal.y) > 0.01;
    if lit || (leans && lighting.locals.x > 0.5) {
        let near = layer_at(surface + normal * SKY_GRID_LIFT);
        sun = near.y;
        lamps = mix(lamps, near.z, normal.y * normal.y);
        if lit && leans && sun < 1.0 {
            sun = max(sun, layer_at(beside).y);
        }
    }
    return vec3<f32>(ahead.x, sun, lamps);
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

/// `local_terms` as voxel lighting has it, the only kind below level 13.
fn lean_locals(position: vec3<f32>, normal: vec3<f32>, count: u32) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    for (var index = 0u; index < count; index++) {
        let position_range = local_lights[index].position_range;
        let extent_v = local_lights[index].color_face.w;
        let axis = local_lights[index].direction_cone.xyz;
        let face = local_lights[index].cone_face.yzw;
        let offset = position - position_range.xyz;
        let extent_u = length(face);
        let reach_out = voxel_reach(position_range.w, dot(axis, axis) > 0.5, extent_u > 0.0)
            + extent_u + extent_v;
        if dot(offset, offset) >= reach_out * reach_out {
            continue;
        }
        var from_light = offset;
        if extent_u > 0.0 {
            let across_u = face / extent_u;
            let across_v = cross(axis, across_u);
            from_light -= across_u * clamp(dot(offset, across_u), -extent_u, extent_u)
                + across_v * clamp(dot(offset, across_v), -extent_v, extent_v);
        }
        let away = dot(normal, from_light) / max(length(from_light), 1e-4);
        let light = local_lights[index];
        sum += light.color_face.rgb
            * (VOXEL_LAMP * voxel_strength(light, position, normal) * (1.0 - VOXEL_BACK * saturate(away)));
    }
    return sum;
}

fn lean_light(world_position: vec3<f32>, normal: vec3<f32>, shininess: f32) -> LeanLight {
    let offset = lighting.camera.xyz - world_position;
    let distance = length(offset);
    let to_eye = offset / max(distance, 1e-4);
    let sun = lighting.lean_sun.xyz;
    let facing = saturate(dot(normal, sun));

    let direct = lighting.sun_color.rgb * facing
        + lighting.fill_color.rgb * saturate(dot(normal, lighting.lean_fill.xyz));

    let access = lean_access(world_position, normal, any(direct > vec3<f32>(0.0)));
    let lamp = mix(1.0, access.y, lighting.sky_grid_scale.w);
    let aimed = direct * lamp
        + lean_sky_ambient(normal) * access.x;
    var even = mix(lighting.indoor_ambient.rgb, lighting.ambient.rgb, access.x);
    let half_vector = normalize(sun + to_eye);
    let highlight = exp2(shininess * (dot(normal, half_vector) - 1.0))
        * lean_sun_fresnel(dot(to_eye, half_vector))
        * (facing * lamp * SUN_SPECULAR);
    let specular = lighting.sun_color.rgb * highlight;
    let count = u32(lighting.locals.x);
    if count > 0u {
        even += lean_locals(world_position, normal, count) * access.z;
    }
    return LeanLight(
        aimed,
        even,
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
    let metal = metal_share(surface.metalness);
    let own = squared(surface.albedo);
    let albedo = mirrored_albedo(own, surface.reflectance, light.environment);
    let color = albedo * (light.even + light.aimed * (1.0 - metal))
        + mix(vec3<f32>(1.0), own, metal) * light.specular * surface.spec_strength
        + light.environment * own * (metal * lighting.tuning.y);
    return max(lean_fade(unsquared(color * lighting.tuning.x), light.to_eye, light.distance), vec3<f32>(0.0));
}

fn shade(surface: Surface) -> vec3<f32> {
    let normal = normalize(surface.normal);
    return lean_lit(surface, lean_light(surface.world_position, normal, surface.shininess));
}
