//! The game's icon as Apple's systems want it: square, with nothing to see
//! through, and drawn at each size.

use super::read_icon;

/// The catalog that comes beside the `.ipa`, for whoever signs it: the App
/// Store takes an icon only from one, and only Apple's own tools can put it
/// in an app.
pub(super) const CATALOG: &str = "Assets.xcassets";
pub(super) const ICON_SET: &str = "AppIcon.appiconset";
/// What the App Store shows, and all a catalog needs: Xcode makes the rest
/// out of it.
const STORE_SIDE: u32 = 1024;

const LIST: &str = r#"{
  "info" : { "author" : "xcode", "version" : 1 }
}
"#;
const ICON_LIST: &str = r#"{
  "images" : [
    {
      "filename" : "AppIcon.png",
      "idiom" : "universal",
      "platform" : "ios",
      "size" : "1024x1024"
    }
  ],
  "info" : { "author" : "xcode", "version" : 1 }
}
"#;

/// A picture without its transparency, which the App Store refuses and a
/// phone shows as black.
pub(super) struct Icon {
    /// Red, green and blue, 0 to 255.
    pixels: Vec<[f32; 3]>,
    width: u32,
    height: u32,
}

const BACKGROUND: f32 = 255.;

impl Icon {
    pub(super) fn read(png: &[u8]) -> Result<Icon, String> {
        let (rgba, width, height) = read_icon(png)?;
        let flat = |[r, g, b, a]: &[u8; 4]| {
            let seen = f32::from(*a) / 255.;
            [r, g, b].map(|part| f32::from(*part) * seen + BACKGROUND * (1. - seen))
        };
        Ok(Icon {
            pixels: rgba.as_chunks::<4>().0.iter().map(flat).collect(),
            width,
            height,
        })
    }

    /// A PNG of `side` by `side` pixels. A picture that isn't square is all
    /// there, with the background beside it.
    pub(super) fn png(&self, side: u32) -> Result<Vec<u8>, String> {
        let most = u64::from(self.width.max(self.height).max(1));
        let fit = |length: u32| ((u64::from(length) * u64::from(side) / most) as u32).max(1);
        let (width, height) = (fit(self.width), fit(self.height));
        let picture = self.scaled(width, height);
        let (left, top) = ((side - width) / 2, (side - height) / 2);

        let mut bytes = vec![BACKGROUND as u8; (side * side * 3) as usize];
        for (y, row) in picture.chunks_exact(width as usize).enumerate() {
            let at = ((top as usize + y) * side as usize + left as usize) * 3;
            let line = row.iter().flatten().map(|part| part.round() as u8);
            for (byte, part) in bytes[at..].iter_mut().zip(line) {
                *byte = part;
            }
        }
        write_png(&bytes, side).map_err(|err| format!("the icon can't be drawn: {err}"))
    }

    fn scaled(&self, width: u32, height: u32) -> Vec<[f32; 3]> {
        let across = shares(self.width, width);
        // First every row narrower, then all of it lower.
        let mut narrow = Vec::with_capacity((width * self.height) as usize);
        for row in self.pixels.chunks_exact(self.width as usize) {
            for (from, share) in &across {
                narrow.push(mix(row[*from..].iter().zip(share)));
            }
        }
        let width = width as usize;
        let mut out = Vec::with_capacity(width * height as usize);
        for (from, share) in shares(self.height, height) {
            for x in 0..width {
                let column = narrow[from * width + x..].iter().step_by(width);
                out.push(mix(column.zip(&share)));
            }
        }
        out
    }
}

fn mix<'a>(parts: impl Iterator<Item = (&'a [f32; 3], &'a f32)>) -> [f32; 3] {
    parts.fold([0.; 3], |sum, (pixel, share)| {
        std::array::from_fn(|i| sum[i] + pixel[i] * share)
    })
}

/// Which of `from` pixels in a line go into each of `to`, as the first one
/// and how much of it and of those after it. Smaller, a pixel is the mix of
/// all it covers; larger, of the two it lies between.
fn shares(from: u32, to: u32) -> Vec<(usize, Vec<f32>)> {
    let scale = from as f32 / to as f32;
    let reach = scale.max(1.);
    let last = from.saturating_sub(1) as f32;
    (0..to)
        .map(|at| {
            let middle = (at as f32 + 0.5) * scale - 0.5;
            let first = (middle - reach).ceil().clamp(0., last) as usize;
            let end = (middle + reach).floor().clamp(0., last) as usize;
            let mut share: Vec<f32> = (first..=end)
                .map(|pixel| (1. - (pixel as f32 - middle).abs() / reach).max(0.))
                .collect();
            let all: f32 = share.iter().sum();
            share.iter_mut().for_each(|part| *part /= all);
            (first, share)
        })
        .collect()
}

fn write_png(rgb: &[u8], side: u32) -> Result<Vec<u8>, png::EncodingError> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, side, side);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(rgb)?;
    writer.finish()?;
    Ok(out)
}

/// The files of [`CATALOG`], by where they go in it.
pub(super) fn catalog(icon: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let picture = Icon::read(icon)?.png(STORE_SIDE)?;
    Ok(vec![
        ("Contents.json".to_owned(), LIST.into()),
        (format!("{ICON_SET}/Contents.json"), ICON_LIST.into()),
        (format!("{ICON_SET}/AppIcon.png"), picture),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture of one colour a pixel: `at(x, y)`.
    fn picture(width: u32, height: u32, at: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let pixels: Vec<u8> = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| at(x, y))
            .collect();
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&pixels).unwrap();
        writer.finish().unwrap();
        out
    }

    /// The pixel at `x`, `y` of a square PNG.
    fn pixel(png: &[u8], x: u32, y: u32) -> [u8; 4] {
        let (rgba, width, _) = read_icon(png).unwrap();
        rgba.as_chunks::<4>().0[(y * width + x) as usize]
    }

    #[test]
    fn an_icon_is_drawn_at_the_size_asked_for() {
        let icon = Icon::read(&picture(64, 64, |_, _| [10, 200, 30, 255])).unwrap();
        for side in [40, 64, 180, 1024] {
            let png = icon.png(side).unwrap();
            let (_, width, height) = read_icon(&png).unwrap();
            assert_eq!((width, height), (side, side));
            for at in [0, side / 2, side - 1] {
                assert_eq!(pixel(&png, at, at), [10, 200, 30, 255], "{side}: {at}");
            }
        }
    }

    #[test]
    fn smaller_mixes_what_it_covers() {
        // Black and white columns, two to each new pixel.
        let stripes = picture(64, 64, |x, _| match x % 2 {
            0 => [0, 0, 0, 255],
            _ => [255; 4],
        });
        let png = Icon::read(&stripes).unwrap().png(32).unwrap();
        let [grey, ..] = pixel(&png, 16, 16);
        assert!((120..=135).contains(&grey), "{grey}");
    }

    #[test]
    fn nothing_of_an_icon_is_see_through() {
        let half = picture(8, 8, |_, y| [0, 0, 0, if y < 4 { 0 } else { 255 }]);
        let png = Icon::read(&half).unwrap().png(8).unwrap();
        let reader = png::Decoder::new(std::io::Cursor::new(&png))
            .read_info()
            .unwrap();
        assert_eq!(reader.info().color_type, png::ColorType::Rgb);
        assert_eq!(pixel(&png, 4, 0), [255; 4]);
        assert_eq!(pixel(&png, 4, 7), [0, 0, 0, 255]);
    }

    #[test]
    fn a_wide_picture_keeps_its_shape() {
        let wide = picture(80, 40, |_, _| [200, 0, 0, 255]);
        let png = Icon::read(&wide).unwrap().png(80).unwrap();
        assert_eq!(pixel(&png, 40, 5), [255; 4]);
        assert_eq!(pixel(&png, 40, 40), [200, 0, 0, 255]);
        assert_eq!(pixel(&png, 0, 40), [200, 0, 0, 255]);
        assert_eq!(pixel(&png, 40, 75), [255; 4]);
    }

    #[test]
    fn the_catalog_names_the_picture_in_it() {
        let files = catalog(&picture(16, 16, |_, _| [1, 2, 3, 255])).unwrap();
        let file = |name: &str| {
            let found = files.iter().find(|(known, _)| known == name);
            &found.unwrap_or_else(|| panic!("no {name}")).1
        };
        let read =
            |name: &str| -> serde_json::Value { serde_json::from_slice(file(name)).unwrap() };
        assert_eq!(read("Contents.json")["info"]["version"], 1);
        let set = read("AppIcon.appiconset/Contents.json");
        let image = &set["images"][0];
        let name = image["filename"].as_str().unwrap();
        let (_, width, height) = read_icon(file(&format!("AppIcon.appiconset/{name}"))).unwrap();
        assert_eq!(image["size"], format!("{width}x{height}"));
        assert_eq!(width, 1024);
    }
}
