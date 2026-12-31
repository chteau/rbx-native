// The opaque parts at the lowest quality levels, after shader.wgsl and
// `material.wgsl` beside this file.

struct LeanOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec3<f32>,
    @location(2) world_position: vec3<f32>,
    // Where a flat face samples its material: the projection is linear
    // across a face, so its corners are all that need working out.
    @location(3) uv: vec2<f32>,
    @location(4) object_studs: vec3<f32>,
    @location(5) object_normal: vec3<f32>,
    @location(6) @interpolate(flat) material: vec3<u32>,
    // x: reflectance, y: studs per tile.
    @location(7) @interpolate(flat) look: vec2<f32>,
    // Read by the few faces with a stud pattern and by the round shapes.
    @location(8) @interpolate(flat) extent: vec3<f32>,
    @location(9) @interpolate(flat) axis_x: vec3<f32>,
    @location(10) @interpolate(flat) axis_y: vec3<f32>,
}

fn lean_input(object_studs: vec3<f32>, object_normal: vec3<f32>, extent: vec3<f32>, kind: u32, studs_per_tile: f32) -> MaterialInput {
    var input: MaterialInput;
    input.object_studs = object_studs;
    input.object_normal = object_normal;
    input.extent = extent;
    input.curved = (kind & FACE_CURVED) != 0u;
    input.studs_per_tile = studs_per_tile;
    return input;
}

/// A flat face of a block or a wedge: anchored, and not round.
fn lean_flat_face(kind: u32) -> bool {
    return (kind & (FACE_ANCHORED | FACE_CURVED)) == FACE_ANCHORED;
}

@vertex
fn vs_lean(vertex: VertexInput, instance: InstanceInput) -> LeanOutput {
    let model = mat4x4<f32>(
        instance.model_0,
        instance.model_1,
        instance.model_2,
        instance.model_3,
    );
    let world = model * vec4<f32>(vertex.position, 1.0);

    var out: LeanOutput;
    out.clip_position = uniforms.view_projection * world;
    out.normal = (model * vec4<f32>(vertex.normal, 0.0)).xyz;
    out.color = instance.color.rgb * vertex_tint(vertex.color.rgb);
    out.world_position = world.xyz;
    out.extent = model_extent(model);
    out.object_studs = vertex.position * out.extent;
    out.object_normal = vertex.normal;
    let kind = instance.material_kind & ((1u << SURFACES_SHIFT) - 1u);
    if lean_flat_face(kind) {
        out.uv = anchored_uv(
            lean_input(out.object_studs, vertex.normal, out.extent, kind, instance.studs_per_tile)
        );
    }
    out.material = vec3<u32>(instance.material_layer, kind, instance.material_kind >> SURFACES_SHIFT);
    out.look = vec2<f32>(instance.reflectance, instance.studs_per_tile);
    out.axis_x = normalize(model[0].xyz);
    out.axis_y = normalize(model[1].xyz);
    return out;
}

@fragment
fn fs_lean(in: LeanOutput) -> @location(0) vec4<f32> {
    let kind = in.material.y;
    var surface: LeanSurface;
    surface.albedo = in.color;
    surface.normal = normalize(in.normal);
    surface.world_position = in.world_position;
    surface.reflectance = in.look.x;
    surface.layer = in.material.x;
    surface.kind = kind & KIND_MASK;
    surface.variant_alpha = (kind >> VARIANT_ALPHA_SHIFT) & VARIANT_ALPHA_MASK;
    surface.uv = in.uv;
    if !lean_flat_face(kind) && surface.kind != KIND_PLASTIC {
        if (kind & FACE_CURVED) != 0u {
            surface.uv = anchored_uv(
                lean_input(in.object_studs, in.object_normal, in.extent, kind, in.look.y)
            );
        } else {
            surface.uv = lean_axis_uv(in.object_studs, in.object_normal, in.look.y);
        }
    }
    if in.material.z != 0u {
        var relief = lean_input(in.object_studs, in.object_normal, in.extent, kind, in.look.y);
        relief.rotation = mat3x3<f32>(in.axis_x, in.axis_y, cross(in.axis_x, in.axis_y));
        relief.world_normal = surface.normal;
        relief.albedo = surface.albedo;
        surface_relief(&relief, in.material.z, in.extent);
        surface.normal = relief.world_normal;
        surface.albedo = relief.albedo;
    }
    return framed(lean_surface(surface));
}
