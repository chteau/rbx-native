//! Images drawn pixel by pixel. Coordinates run from -1 to 1, right and
//! down, over the image.

use rbx_look::sky::Side;

const GREY: [f32; 3] = [0.47, 0.49, 0.53];

pub(super) fn describe(path: &str) -> Option<&'static str> {
    Some(match path {
        "sky/sun.jpg" => "RbxNative's own sun",
        "sky/moon.jpg" => "RbxNative's own moon",
        _ if of_the_sky(path).is_some() => "RbxNative's own daytime sky",
        "textures/face.png" => "a simple face drawn in code",
        "textures/spawnlocation.png" => "a ring drawn in code",
        "textures/particles/fire_main.dds"
        | "textures/particles/smoke_main.dds"
        | "textures/particles/sparkles_main.dds" => "a soft dot drawn in code",
        _ if is_scroll_bar(path) => "a flat scroll bar",
        _ => return None,
    })
}

/// The image standing in for the file at `path` (lower case).
pub(super) fn file(path: &str) -> Option<Vec<u8>> {
    match path {
        "textures/face.png" => draw(128, face),
        "textures/spawnlocation.png" => draw(128, |x, y| {
            let ring = disc(x, y, 0.8, 0.03) - disc(x, y, 0.62, 0.03);
            tint(ring + disc(x, y, 0.25, 0.03), [1.; 3])
        }),
        "textures/particles/fire_main.dds" | "textures/particles/smoke_main.dds" => {
            draw(64, |x, y| tint(0.7 * disc(x, y, 0.5, 0.5), [1.; 3]))
        }
        "textures/particles/sparkles_main.dds" => draw(64, |x, y| {
            // Four thin rays that fade outward.
            let ray = |along: f32, across: f32| {
                (1. - along.abs()).max(0.) * (1. - across.abs() * 12.).max(0.)
            };
            tint((ray(x, y) + ray(y, x)).min(1.), [1.; 3])
        }),
        _ if is_scroll_bar(path) => draw(16, |_, _| tint(1., GREY)),
        _ => look(&of_the_sky(path)?),
    }
}

/// Our own picture for the default sky's file at `path`.
fn of_the_sky(path: &str) -> Option<String> {
    match path.strip_prefix("sky/")? {
        "sun.jpg" => Some(rbx_look::sky::SUN.to_owned()),
        "moon.jpg" => Some(rbx_look::sky::MOON.to_owned()),
        panel => panel_named(panel.strip_prefix("sky512_")?.strip_suffix(".tex")?).map(Side::path),
    }
}

fn panel_named(name: &str) -> Option<Side> {
    Side::ALL.into_iter().find(|side| side.name() == name)
}

/// How wide a material comes as a file. The renderer doesn't ask for files:
/// it has `rbx_look` paint one as large as it needs.
const MATERIAL_SIDE: u32 = 512;

/// `rbx_look`'s picture at `path`, as the bytes of a file.
pub(super) fn look(path: &str) -> Option<Vec<u8>> {
    let name = path.strip_prefix(rbx_look::PREFIX)?;
    if let Some(panel) = name.strip_prefix("sky/").and_then(panel_named) {
        return Some(panel.jpeg().to_vec());
    }
    let picture = rbx_look::picture(name, MATERIAL_SIDE)?;
    encode(picture.width, &picture.rgba)
}

fn is_scroll_bar(path: &str) -> bool {
    path.starts_with("textures/ui/scroll/scroll-")
}

/// Two eyes and a smile.
fn face(x: f32, y: f32) -> [f32; 4] {
    let eye = |cx: f32| disc((x - cx) * 1.6, y + 0.25, 0.17, 0.03);
    let smile = match y > 0.12 {
        true => {
            let from = (x * x + (y - 0.05) * (y - 0.05)).sqrt();
            (1. - (from - 0.45).abs() * 14.).clamp(0., 1.)
        }
        false => 0.,
    };
    tint((eye(-0.3) + eye(0.3) + smile).min(1.), [0.1; 3])
}

/// How much of a disc of `radius` with an edge `soft` wide is at a point.
fn disc(x: f32, y: f32, radius: f32, soft: f32) -> f32 {
    let from = (x * x + y * y).sqrt();
    ((radius + soft - from) / soft).clamp(0., 1.)
}

fn tint(alpha: f32, [r, g, b]: [f32; 3]) -> [f32; 4] {
    [r, g, b, alpha]
}

/// A `side` pixel square image of what `color` says at each point.
pub(super) fn draw(side: u32, color: impl Fn(f32, f32) -> [f32; 4]) -> Option<Vec<u8>> {
    let at = |i: u32| (i as f32 + 0.5) / side as f32 * 2. - 1.;
    let mut pixels = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let rgba = color(at(x), at(y));
            pixels.extend(rgba.map(|c| (c.clamp(0., 1.) * 255.).round() as u8));
        }
    }
    encode(side, &pixels)
}

/// A square picture `side` pixels wide as a PNG.
fn encode(side: u32, pixels: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = ::png::Encoder::new(&mut out, side, side);
    encoder.set_color(::png::ColorType::Rgba);
    encoder.set_depth(::png::BitDepth::Eight);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(pixels).ok()?;
    writer.finish().ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_face_leaves_the_head_showing_through() {
        assert_eq!(face(0.95, 0.95)[3], 0.);
        assert_eq!(face(0.3, -0.25)[3], 1.);
    }
}
