// What the opaque surfaces of the lowest quality levels share, after
// `shade.wgsl` beside it: `mapped_shade` for a fragment whose texture
// coordinates are already known, with no normal map.

struct LeanSurface {
    albedo: vec3<f32>,
    // Unit length, world space.
    normal: vec3<f32>,
    world_position: vec3<f32>,
    reflectance: f32,
    layer: u32,
    uv: vec2<f32>,
    kind: u32,
    variant_alpha: u32,
}

/// `kind` is the same over a whole triangle, so a branch on it never splits
/// the quad a texture's mip level is chosen over.
fn lean_surface(in: LeanSurface) -> vec4<f32> {
    if in.kind == KIND_NEON {
        return vec4<f32>(in.albedo * in.albedo * NEON_EMISSIVE * lighting.tuning.x, uniforms.glow.x);
    }

    var surface = plastic(in.albedo, in.normal, in.world_position, in.reflectance);
    if in.kind == KIND_TEXTURED || in.kind == KIND_GLASS {
        let color = textureSample(material_color, material_sampler, in.uv, in.layer);
        if CUTOUTS && in.variant_alpha == VARIANT_ALPHA_TRANSPARENCY && color.a < VARIANT_ALPHA_CUTOFF {
            discard;
        }
        surface.albedo = variant_albedo(in.albedo, color, in.variant_alpha);
        let metalness = textureSample(material_metalness, material_sampler, in.uv, in.layer).r;
        let roughness = textureSample(material_roughness, material_sampler, in.uv, in.layer).r;
        let glossy = 1.0 - roughness;
        surface.shininess = exp2(mix(SHININESS_MAX, SHININESS_MIN, roughness));
        surface.spec_strength *= glossy;
        surface.spec_tint = mix(vec3<f32>(1.0), surface.albedo, metalness);
        surface.reflectance = max(surface.reflectance, metalness * glossy);
        if in.kind == KIND_GLASS {
            surface.reflectance = max(surface.reflectance, GLASS_REFLECTANCE);
        }
    }
    let light = lean_light(in.world_position, in.normal, surface.shininess);
    return vec4<f32>(lean_lit(surface, light), 1.0);
}

/// Where a material projected along the axis `normal` leans on most is
/// sampled, as `sample_axis` has it.
fn lean_axis_uv(object_studs: vec3<f32>, normal: vec3<f32>, studs_per_tile: f32) -> vec2<f32> {
    let frame = face_frame(dominant_axis(normal));
    return vec2<f32>(dot(object_studs, frame.u), dot(object_studs, frame.v))
        / max(studs_per_tile, 0.001);
}

/// The same on a part's face, which tiles from a corner (`anchored_face`).
fn anchored_uv(input: MaterialInput) -> vec2<f32> {
    let anchored = anchored_frame(input);
    return (vec2<f32>(dot(anchored.studs, anchored.frame.u), dot(anchored.studs, anchored.frame.v))
        + anchored.corner) / max(input.studs_per_tile, 0.001);
}
