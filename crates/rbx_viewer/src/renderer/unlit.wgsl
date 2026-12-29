// What a colour nothing lights writes to the frame: a `Beam`, a `Trail`, a
// particle or a gui in the world. The frame holds colours as they are written
// (see `frame.wgsl`), and the real client puts these there
// times the square root of `Brightness`, up to 2. Filmed on it: eight greys
// behind seven transparencies, emissions and brightnesses.
const UNLIT_MOST: f32 = 2.0;

fn as_written(linear: vec3<f32>) -> vec3<f32> {
    let low = linear * 12.92;
    let high = 1.055 * pow(max(linear, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055);
    return select(high, low, linear <= vec3<f32>(0.0031308));
}

/// `color` as written, times the square root of the light on it.
fn unlit(color: vec3<f32>) -> vec3<f32> {
    return min(color, vec3<f32>(UNLIT_MOST));
}
