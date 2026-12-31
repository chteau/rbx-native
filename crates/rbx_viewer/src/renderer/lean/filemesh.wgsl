// The opaque textured meshes at the lowest quality levels, after
// filemesh.wgsl and `material.wgsl` beside this file.

@fragment
fn fs_lean(in: VertexOutput) -> @location(0) vec4<f32> {
    let sample = textureSample(image, image_sampler, in.uv);

    var surface: LeanSurface;
    surface.albedo = sample.rgb * in.color.rgb;
    surface.normal = normalize(in.normal);
    surface.world_position = in.world_position;
    surface.reflectance = in.reflectance;
    surface.layer = in.material.x;
    surface.kind = in.material.y & KIND_MASK;
    surface.variant_alpha = in.material.y >> VARIANT_ALPHA_SHIFT;
    if surface.kind != KIND_PLASTIC {
        surface.uv = lean_axis_uv(in.object_studs, in.object_normal, in.studs_per_tile);
    }
    return framed(lean_surface(surface));
}
