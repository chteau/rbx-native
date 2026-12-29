//! Images drawn pixel by pixel. Coordinates run from -1 to 1, right and
//! down, over the image.

const GREY: [f32; 3] = [0.47, 0.49, 0.53];
const ZENITH: [f32; 3] = [0.22, 0.42, 0.72];
const HORIZON: [f32; 3] = [0.76, 0.85, 0.93];

pub(super) fn describe(path: &str) -> Option<&'static str> {
    Some(match path {
        _ if path.starts_with("sky/sky512_") => "a plain gradient sky",
        "sky/sun.jpg" | "sky/moon.jpg" => "a plain disc",
        "textures/face.png" => "a simple face drawn in code",
        "textures/spawnlocation.png" => "a ring drawn in code",
        "textures/particles/fire_main.dds"
        | "textures/particles/smoke_main.dds"
        | "textures/particles/sparkles_main.dds" => "a soft dot drawn in code",
        _ if is_scroll_bar(path) => "a flat scroll bar",
        _ => return None,
    })
}

/// The image standing in for the file at `path` (lower case), as a PNG.
pub(super) fn png(path: &str) -> Option<Vec<u8>> {
    match path {
        "sky/sun.jpg" => draw(128, |x, y| tint(disc(x, y, 0.55, 0.12), [1., 0.97, 0.86])),
        "sky/moon.jpg" => draw(128, |x, y| tint(disc(x, y, 0.6, 0.04), [0.86, 0.88, 0.92])),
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
        _ => sky(path),
    }
}

fn is_scroll_bar(path: &str) -> bool {
    path.starts_with("textures/ui/scroll/scroll-")
}

/// A panel of the default sky. The colour only depends on how high a
/// direction points, so panels meet without a seam whichever way each one
/// is turned.
fn sky(path: &str) -> Option<Vec<u8>> {
    let side = path.strip_prefix("sky/sky512_")?.strip_suffix(".tex")?;
    let height = |x: f32, y: f32| {
        let length = (x * x + y * y + 1.).sqrt();
        match side {
            "up" => 1. / length,
            "dn" => -1. / length,
            _ => -y / length,
        }
    };
    draw(256, |x, y| {
        let up = height(x, y);
        let color = match up >= 0. {
            // Most of the change happens low in the sky.
            true => mix(HORIZON, ZENITH, up.sqrt()),
            false => mix(HORIZON, GREY, (-up * 6.).min(1.)),
        };
        tint(1., color)
    })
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

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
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
    let mut out = Vec::new();
    let mut encoder = ::png::Encoder::new(&mut out, side, side);
    encoder.set_color(::png::ColorType::Rgba);
    encoder.set_depth(::png::BitDepth::Eight);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&pixels).ok()?;
    writer.finish().ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sky_panels_meet_at_the_horizon_and_overhead() {
        let height = |side: &str| sky(&format!("sky/sky512_{side}.tex")).unwrap();
        assert_eq!(height("lf"), height("ft"), "all four sides are alike");
        assert_ne!(height("up"), height("dn"));
        assert!(sky("sky/other.png").is_none());
    }

    #[test]
    fn the_face_leaves_the_head_showing_through() {
        assert_eq!(face(0.95, 0.95)[3], 0.);
        assert_eq!(face(0.3, -0.25)[3], 1.);
    }
}
