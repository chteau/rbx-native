//! What the loading screen shows of the experience: its name, creator and
//! icon, the icon drawn tilted ahead of time (the GPU draws images
//! upright only).

use std::sync::{Arc, OnceLock};

use gpui_kit::RenderImage;

use super::{ICON, ICON_RADIUS, TILT};

/// The tilted icon's square, wide enough for the icon at [`TILT`] degrees.
pub(super) const CANVAS: f32 = 194.;

/// What the screen says of the experience, and its pictures.
pub(crate) struct Card {
    pub(crate) name: String,
    /// The creator's name and whether they carry the verified badge.
    pub(crate) creator: Option<(String, bool)>,
    /// The icon on a [`CANVAS`] square, tilted 0, 1, ... [`TILT`] degrees
    /// clockwise; the last one, where it rests, at twice the resolution.
    tilts: Vec<Arc<RenderImage>>,
}

impl Card {
    /// `icon` is the experience's own icon, encoded; RbxNative's logo
    /// stands in when there is none or it doesn't decode.
    pub(crate) fn new(name: String, creator: Option<(String, bool)>, icon: Option<&[u8]>) -> Self {
        let decoded = icon
            .and_then(|bytes| image::load_from_memory(bytes).ok())
            .or_else(|| logo().cloned().map(image::DynamicImage::ImageRgba8));
        let last = TILT as u32;
        let tilts = decoded
            .map(|icon| {
                (0..=last)
                    .filter_map(|degrees| {
                        let scale = if degrees == last { 2 } else { 1 };
                        let tilted = tilted(&icon, degrees as f32, scale);
                        let (w, h) = tilted.dimensions();
                        crate::render_image::to_render_image(tilted.into_raw(), w, h)
                    })
                    .collect()
            })
            .unwrap_or_default();
        Card {
            name,
            creator,
            tilts,
        }
    }

    /// Every picture the screen may have drawn.
    pub(super) fn images(&self) -> &[Arc<RenderImage>] {
        &self.tilts
    }

    /// The icon tilted as near `degrees` as there is a picture for.
    pub(super) fn tilt(&self, degrees: f32) -> Option<Arc<RenderImage>> {
        let index = degrees.round().clamp(0., TILT) as usize;
        self.tilts.get(index).cloned()
    }
}

/// The app's logo on its dark tile, as the app icon has it but square to
/// the edges: the icon's corners are rounded where it's drawn.
pub(super) fn logo() -> Option<&'static image::RgbaImage> {
    const SIDE: u32 = 512;
    static LOGO: OnceLock<Option<image::RgbaImage>> = OnceLock::new();
    LOGO.get_or_init(|| {
        let mark = include_str!("../../../../../../assets/icons/brand/rbxnative-logo.svg");
        let paths = &mark[mark.find("<path")?..mark.rfind("</g>")?];
        // The app icon's (packaging/flatpak) mark placement, less its 4 px
        // margin.
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="120" viewBox="0 0 120 120"><rect width="120" height="120" fill="#121213"/><g transform="translate(17.16 29.40) scale(3.6)">{paths}</g></svg>"##
        );
        let rgba = crate::class_icons::rasterize_rgba(svg.as_bytes(), SIDE)?;
        image::RgbaImage::from_raw(SIDE, SIDE, rgba)
    })
    .as_ref()
}

/// `icon` as an [`ICON`] tile with [`ICON_RADIUS`] corners, turned
/// `degrees` clockwise about the middle of a [`CANVAS`] square, at `scale`
/// pixels per point. Edges are anti-aliased off the tile's exact outline.
pub(super) fn tilted(icon: &image::DynamicImage, degrees: f32, scale: u32) -> image::RgbaImage {
    let k = scale as f32;
    let side = (ICON * k).round() as u32;
    let source = icon
        .resize_exact(side, side, image::imageops::FilterType::CatmullRom)
        .to_rgba8();
    let canvas = (CANVAS * k).round() as u32;
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (half, radius, middle) = (ICON * k / 2., ICON_RADIUS * k, canvas as f32 / 2.);
    image::RgbaImage::from_fn(canvas, canvas, |x, y| {
        let (dx, dy) = (x as f32 + 0.5 - middle, y as f32 + 0.5 - middle);
        // Back into the tile's own (unturned) frame.
        let (u, v) = (dx * cos + dy * sin, -dx * sin + dy * cos);
        let (qx, qy) = (u.abs() - half + radius, v.abs() - half + radius);
        let outside = qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.) - radius;
        let cover = (0.5 - outside).clamp(0., 1.);
        if cover == 0. {
            return image::Rgba([0; 4]);
        }
        let mut px = sample(&source, u + half - 0.5, v + half - 0.5);
        px[3] = (f32::from(px[3]) * cover).round() as u8;
        image::Rgba(px)
    })
}

/// `image` at (`x`, `y`) between its pixels, clamped to its edges.
fn sample(image: &image::RgbaImage, x: f32, y: f32) -> [u8; 4] {
    let (w, h) = (image.width() as f32 - 1., image.height() as f32 - 1.);
    let (x, y) = (x.clamp(0., w), y.clamp(0., h));
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let at = |x: f32, y: f32| image.get_pixel(x.min(w) as u32, y.min(h) as u32).0;
    let (a, b, c, d) = (
        at(x0, y0),
        at(x0 + 1., y0),
        at(x0, y0 + 1.),
        at(x0 + 1., y0 + 1.),
    );
    std::array::from_fn(|i| {
        let top = f32::from(a[i]) * (1. - fx) + f32::from(b[i]) * fx;
        let bottom = f32::from(c[i]) * (1. - fx) + f32::from(d[i]) * fx;
        (top * (1. - fy) + bottom * fy).round() as u8
    })
}
