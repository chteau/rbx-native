// The decals at the lowest quality levels, after textured.wgsl.

@fragment
fn fs_lean(in: VertexOutput) -> @location(0) vec4<f32> {
    if dot(face_axis(in.object_normal, in.wedge), in.face_normal) < 0.5 {
        discard;
    }
    let projected = vec2<f32>(
        dot(in.object_position, in.u_axis),
        dot(in.object_position, in.v_axis),
    );
    let uv = (projected + 0.5) * in.uv_transform.xy + in.uv_transform.zw;
    let sample = textureSample(image, image_sampler, uv);
    let coverage = sample.a * in.tint.a;

    let normal = normalize(in.world_normal);
    let light = lean_light(in.world_position, normal, PLASTIC_SHININESS);
    let painted = lean_lit(plastic(sample.rgb * in.tint.rgb, normal, in.world_position, 0.0), light);
    return vec4<f32>(framed(vec4<f32>(painted, 1.0)).rgb * coverage, coverage);
}
