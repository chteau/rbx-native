// The frame every scene pass draws on holds what the real client's does: a
// colour as a place writes it (its sRGB value), with a white part nothing
// darkens at 1 and the square root of light past that. Everything see-through
// is mixed there: parts, guis, beams, clouds, the sun over the sky. Filmed on
// the client over eight greys, seven transparencies each; the scale is the one
// that puts those greys on `post.wgsl`'s `filmic` where the film has them.
const FRAME_WHITE: f32 = 0.72;

fn to_frame(light: vec3<f32>) -> vec3<f32> {
    let x = max(light, vec3<f32>(0.0)) / FRAME_WHITE;
    let written = select(
        1.055 * pow(x, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055),
        x * 12.92,
        x <= vec3<f32>(0.0031308),
    );
    return select(sqrt(x), written, x <= vec3<f32>(1.0));
}

/// A decoded sRGB colour as the client's lighting has it: what was written,
/// squared.
fn squared(color: vec3<f32>) -> vec3<f32> {
    let written = to_frame(color * FRAME_WHITE);
    return written * written;
}

/// Light in those units, the frame's own square, as the rest of a pass has it.
fn unsquared(light: vec3<f32>) -> vec3<f32> {
    return from_frame(sqrt(max(light, vec3<f32>(0.0)) / FRAME_WHITE));
}

fn from_frame(value: vec3<f32>) -> vec3<f32> {
    let v = max(value, vec3<f32>(0.0));
    let light = select(
        pow((v + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4)),
        v / 12.92,
        v <= vec3<f32>(0.04045),
    );
    return select(v * v, light, v <= vec3<f32>(1.0)) * FRAME_WHITE;
}
