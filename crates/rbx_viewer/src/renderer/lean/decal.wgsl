// The decals at the lowest quality levels, after textured.wgsl: the paint and
// the part under it stand in the same light, so it is worked out once.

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
    let base = select(
        pow((in.base + 0.055) / 1.055, vec3<f32>(2.4)),
        in.base / 12.92,
        in.base <= vec3<f32>(0.04045),
    );
    let kept = lean_lit(plastic(base, normal, in.world_position, 0.0), light);
    let encoded = mix(pow(kept, vec3<f32>(DECAL_GAMMA)), pow(painted, vec3<f32>(DECAL_GAMMA)), coverage);
    let lit = pow(encoded, vec3<f32>(1.0 / DECAL_GAMMA));
    return vec4<f32>(lit - (1.0 - coverage) * kept, coverage);
}
