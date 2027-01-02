
// Smooth terrain's solid surface, concatenated after `material.wgsl` (bind
// groups 0 and 1, `MaterialInput`, `material_mapped`, `mapped_shade`).
//
// Each vertex names up to three materials and its weight for each (see
// `rbx_terrain::mesh::Blend`); all three are projected and sampled, mixed
// by the weights, and shaded once. Roblox does not publish how it blends
// terrain materials; this follows the common height-blend technique, where
// the brighter texture wins near the border, which keeps the transition
// narrow and ragged rather than a wide linear smear across the 4-stud cell.

struct TerrainMaterial {
    // Linear tint in xyz, or for VARIANT_ALPHA_RECOLORED what
    // `recolored_albedo` takes; studs per tile in w.
    tint: vec4<f32>,
    // Texture-array layer of the top in x, of the sides in z and of the
    // underside in w, under TERRAIN_GRASSY; how it shades in y, packed as an
    // instance's.
    slot: vec4<u32>,
}

// One entry per terrain material slot, so a colour edit rewrites this table
// and never the chunks' vertices.
@group(2) @binding(0) var<uniform> terrain_materials: array<TerrainMaterial, 64>;
// The grass standing on it.
@group(2) @binding(1) var<uniform> grass: GrassLook;

struct TerrainVertex {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) materials: vec4<u32>,
    @location(3) weights: vec3<f32>,
}

struct TerrainOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    // The same on all three corners: a triangle never mixes blend lists.
    @location(2) @interpolate(flat) materials: vec3<u32>,
    @location(3) weights: vec3<f32>,
    // From the camera, which keeps its digits where `world_position` runs out
    // of them: the slope of this one is a triangle's. How much of the normal
    // is the triangle's own is in w.
    @location(4) facet: vec4<f32>,
}

// How far a texture's brightness can push its share up or down (0 to 1).
const TERRAIN_HEIGHT_INFLUENCE: f32 = 0.5;
// Set beside the underside's layer of a slot made of Grass.
const TERRAIN_GRASSY: u32 = 0x80000000u;
// The band, in weight, over which two materials cross-fade. Weights change
// by about 1/8 per stud across a border cell, so this is about a stud.
const TERRAIN_BLEND_DEPTH: f32 = 0.12;

@vertex
fn vs_main(vertex: TerrainVertex) -> TerrainOut {
    var out: TerrainOut;
    out.clip_position = uniforms.view_projection * vec4<f32>(vertex.position, 1.0);
    out.world_position = vertex.position;
    let faceted = f32(vertex.materials.w);
    // Left out where the triangle's own goes in (`ground_normal`).
    out.normal = vertex.normal * (1.0 - faceted);
    out.facet = vec4<f32>(vertex.position - lighting.camera.xyz, faceted);
    out.materials = vertex.materials.xyz;
    out.weights = vertex.weights;
    return out;
}

/// The normal to light the ground by: its corners', or the triangle's own for
/// the corners of a broken-up material. Worked out here, as the corners of
/// flat faces could not be shared otherwise, which takes six times as many.
fn ground_normal(in: TerrainOut) -> vec3<f32> {
    let face = cross(dpdx(in.facet.xyz), dpdy(in.facet.xyz));
    let size = length(face);
    // Towards the camera, as only the outside is drawn.
    let out = select(-1.0, 1.0, dot(face, in.facet.xyz) < 0.0);
    return normalize(in.normal + face * (out * in.facet.w / max(size, 1e-30)));
}

/// One of the vertex's materials as a surface input. The mesh is in world
/// studs, so world space is object space: the projection runs continuously
/// from chunk to chunk.
fn terrain_input(in: TerrainOut, slot: u32) -> MaterialInput {
    let material = terrain_materials[slot];
    var input: MaterialInput;
    input.object_studs = in.world_position;
    input.object_normal = normalize(in.normal);
    input.rotation = mat3x3<f32>(
        vec3<f32>(1.0, 0.0, 0.0),
        vec3<f32>(0.0, 1.0, 0.0),
        vec3<f32>(0.0, 0.0, 1.0),
    );
    input.world_normal = in.normal;
    input.world_position = in.world_position;
    input.albedo = material.tint.rgb;
    input.reflectance = 0.0;
    input.layer = material.slot.x;
    input.studs_per_tile = material.tint.w;
    input.kind = material.slot.y & KIND_MASK;
    input.organic = (material.slot.y & KIND_ORGANIC) != 0u;
    input.variant_alpha = material.slot.y >> VARIANT_ALPHA_SHIFT;
    input.faced = true;
    input.side_layer = material.slot.z;
    input.bottom_layer = material.slot.w & ~TERRAIN_GRASSY;
    return input;
}

/// The colour a material without maps lends the blend: its own, and of a
/// textured one what its map made of it, as the tint of a recoloured variant
/// is no colour (`recolored_albedo`).
fn terrain_base(mapped: Mapped) -> vec3<f32> {
    return select(mapped.base_albedo, mapped.albedo, mapped.kind == KIND_TEXTURED);
}

/// The colour map's brightness, independent of the tint.
fn terrain_height(mapped: Mapped) -> f32 {
    return clamp(mapped.brightness, 0.0, 1.0);
}

/// Narrows the interpolated weights to a height-driven border: each share is
/// scaled by its texture's brightness, and only shares within
/// `TERRAIN_BLEND_DEPTH` of the strongest survive.
fn terrain_sharpen(weights: vec3<f32>, heights: vec3<f32>) -> vec3<f32> {
    let scaled = weights
        * mix(vec3<f32>(1.0 - TERRAIN_HEIGHT_INFLUENCE), vec3<f32>(1.0 + TERRAIN_HEIGHT_INFLUENCE), heights);
    let top = max(scaled.x, max(scaled.y, scaled.z));
    let kept = max(scaled - vec3<f32>(top - TERRAIN_BLEND_DEPTH), vec3<f32>(0.0));
    return kept / max(kept.x + kept.y + kept.z, 0.0001);
}

@fragment
fn fs_main(drawn: TerrainOut) -> @location(0) vec4<f32> {
    var in = drawn;
    in.normal = ground_normal(drawn);
    // All three sampled whatever their weight: the samples must stay in
    // uniform control flow. An unused entry is Air's, at weight 0.
    let a = material_mapped(terrain_input(in, in.materials.x));
    let b = material_mapped(terrain_input(in, in.materials.y));
    let c = material_mapped(terrain_input(in, in.materials.z));
    let w = terrain_sharpen(
        in.weights,
        vec3<f32>(terrain_height(a), terrain_height(b), terrain_height(c)),
    );

    var mapped = a;
    mapped.base_albedo = terrain_base(a) * w.x + terrain_base(b) * w.y + terrain_base(c) * w.z;
    mapped.albedo = a.albedo * w.x + b.albedo * w.y + c.albedo * w.z;
    mapped.normal = normalize(a.normal * w.x + b.normal * w.y + c.normal * w.z);
    mapped.metalness = a.metalness * w.x + b.metalness * w.y + c.metalness * w.z;
    mapped.roughness = a.roughness * w.x + b.roughness * w.y + c.roughness * w.z;
    // One shading model per fragment: the strongest material's
    // (Plastic while a pack is still loading or for a variant without maps,
    // Neon for a slot with nothing in it).
    var own = a.base_albedo;
    if w.y > w.x && w.y >= w.z {
        mapped.kind = b.kind;
        own = b.base_albedo;
    } else if w.z > w.x && w.z > w.y {
        mapped.kind = c.kind;
        own = c.base_albedo;
    }
    // A glow isn't mixed with the ground beside it.
    mapped.base_albedo = select(mapped.base_albedo, own, mapped.kind == KIND_NEON);
    let under = vec3<u32>(
        terrain_materials[in.materials.x].slot.w,
        terrain_materials[in.materials.y].slot.w,
        terrain_materials[in.materials.z].slot.w,
    );
    let grassy = dot(w, vec3<f32>(under >= vec3<u32>(TERRAIN_GRASSY)));
    let studs = length(lighting.camera.xyz - in.world_position);
    mapped.hidden = vec3<f32>((1.0 - grass_cover(grass, 0.0, studs)) * grassy, 0.0);
    return framed(vec4<f32>(mapped_shade(mapped), 1.0));
}
