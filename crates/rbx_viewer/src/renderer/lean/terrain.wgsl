// The terrain at the lowest quality levels, after terrain.wgsl and
// `material.wgsl` beside this file: the three materials' colours blended as
// ever, everything else the strongest one's.

/// `Material::Air`'s slot, which fills the entries a triangle has no material
/// for.
const TERRAIN_NONE: u32 = 0u;

/// One share's colour, and its brightness against the tint alone in w.
fn lean_ground(slot: u32, studs: vec2<f32>) -> vec4<f32> {
    // The same over the whole triangle, so this branch never splits the quad
    // the mip level is chosen over.
    if slot == TERRAIN_NONE {
        return vec4<f32>(0.0);
    }
    let luma = vec3<f32>(0.2126, 0.7152, 0.0722);
    let tint = terrain_materials[slot].tint;
    let map = textureSample(
        material_color, material_sampler, studs / max(tint.w, 0.001), terrain_materials[slot].slot.x
    ).rgb;
    let color = tint.rgb * map;
    return vec4<f32>(color, clamp(dot(color, luma) / max(dot(tint.rgb, luma), 0.001), 0.0, 1.0));
}

@fragment
fn fs_lean(in: TerrainOut) -> @location(0) vec4<f32> {
    let normal = normalize(in.normal);
    let frame = face_frame(dominant_axis(normal));
    let studs = vec2<f32>(dot(in.world_position, frame.u), dot(in.world_position, frame.v));
    let a = lean_ground(in.materials.x, studs);
    let b = lean_ground(in.materials.y, studs);
    let c = lean_ground(in.materials.z, studs);
    let w = terrain_sharpen(in.weights, vec3<f32>(a.w, b.w, c.w));

    var top = in.materials.x;
    if w.y > w.x && w.y >= w.z {
        top = in.materials.y;
    } else if w.z > w.x && w.z > w.y {
        top = in.materials.z;
    }
    let strongest = terrain_materials[top];
    let albedo = a.rgb * w.x + b.rgb * w.y + c.rgb * w.z;
    var surface = plastic(albedo, normal, in.world_position, 0.0);
    // Sampled for every fragment: the strongest material changes within a
    // triangle.
    let roughness = textureSample(
        material_roughness, material_sampler, studs / max(strongest.tint.w, 0.001), strongest.slot.x
    ).r;
    if strongest.slot.y == KIND_TEXTURED {
        surface.shininess = exp2(mix(SHININESS_MAX, SHININESS_MIN, roughness));
        surface.spec_strength *= 1.0 - roughness;
    }
    let light = lean_light(in.world_position, normal, surface.shininess);
    return vec4<f32>(lean_lit(surface, light), 1.0);
}
