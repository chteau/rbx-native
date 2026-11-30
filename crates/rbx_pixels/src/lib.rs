//! The editor's per-frame pixel loops: the viewport's readback, its frosted
//! copy, the UI canvas and plugin widget mattes, the blurred backdrop.
//!
//! They live here rather than in `rbx_studio` so the workspace's dev profile
//! can build this crate optimised while the editor itself builds at
//! opt-level 0: unoptimised, a full-HD frame through these loops costs tens
//! of milliseconds, every frame. Generic `image` code counts too: it is
//! compiled at the opt-level of the crate that calls it, which is why
//! [`blur`] is a wrapper.

use image::RgbaImage;

/// Swaps the red and blue channels of tightly-packed 4-byte pixels in place:
/// RGBA to BGRA (GPUI's texture order) or back.
pub fn swap_red_blue(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
}

/// How much [`blur_pixels`] shrinks a frame before blurring it: GPUI's
/// sampler scales it back up, which is most of the softening for free.
const BLUR_STEP: usize = 8;

/// The size [`blur_pixels`] shrinks a `width` by `height` frame to.
pub fn shrunk(width: usize, height: usize) -> (usize, usize) {
    ((width / BLUR_STEP).max(1), (height / BLUR_STEP).max(1))
}

/// `bytes` (4 per pixel, row-major) shrunk to [`shrunk`]'s size by
/// averaging, then three box-blur passes, as 4-byte pixels. `None` if
/// `bytes` is too short for the size.
pub fn blur_pixels(bytes: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || bytes.len() < width * height * 4 {
        return None;
    }
    let (w, h) = shrunk(width, height);
    let mut small = vec![0f32; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0f32; 4];
            let mut count = 0f32;
            for sy in y * BLUR_STEP..((y + 1) * BLUR_STEP).min(height) {
                for sx in x * BLUR_STEP..((x + 1) * BLUR_STEP).min(width) {
                    let at = (sy * width + sx) * 4;
                    for (channel, total) in sum.iter_mut().enumerate() {
                        *total += f32::from(bytes[at + channel]);
                    }
                    count += 1.0;
                }
            }
            let at = (y * w + x) * 4;
            for (channel, total) in sum.into_iter().enumerate() {
                small[at + channel] = total / count.max(1.0);
            }
        }
    }
    for _ in 0..3 {
        small = box_pass(&small, w, h, true);
        small = box_pass(&small, w, h, false);
    }
    Some(
        small
            .into_iter()
            .map(|v| v.round().clamp(0.0, 255.0) as u8)
            .collect(),
    )
}

/// One box-blur pass of radius 2 along rows (`horizontal`) or columns,
/// clamping at the edges.
fn box_pass(pixels: &[f32], w: usize, h: usize, horizontal: bool) -> Vec<f32> {
    const RADIUS: isize = 2;
    let mut out = vec![0f32; pixels.len()];
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0f32; 4];
            for d in -RADIUS..=RADIUS {
                let (sx, sy) = match horizontal {
                    true => ((x as isize + d).clamp(0, w as isize - 1) as usize, y),
                    false => (x, (y as isize + d).clamp(0, h as isize - 1) as usize),
                };
                let at = (sy * w + sx) * 4;
                for (channel, total) in sum.iter_mut().enumerate() {
                    *total += pixels[at + channel];
                }
            }
            let at = (y * w + x) * 4;
            for (channel, total) in sum.into_iter().enumerate() {
                out[at + channel] = total / (2 * RADIUS + 1) as f32;
            }
        }
    }
    out
}

/// Recovers a straight-alpha picture from the same canvas drawn over black
/// (`black`, rewritten in place) and over white. Every GUI blend is
/// `c·a + under·(1−a)` in encoded sRGB (see `rbx_viewer`'s
/// `renderer::gui::pipeline::encoded`), so a whole stack of them is affine
/// in what lies under it: `white − black = 255·(1−a)`, `black = c·a`.
pub fn unblend(black: &mut [u8], white: &[u8]) {
    for (b, w) in black
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(white.as_chunks::<4>().0)
    {
        let gap: u32 = (0..3).map(|i| u32::from(w[i].saturating_sub(b[i]))).sum();
        let alpha = 255 - (gap / 3).min(255);
        for channel in &mut b[..3] {
            *channel = match alpha {
                0 => 0,
                _ => (u32::from(*channel) * 255 / alpha).min(255) as u8,
            };
        }
        b[3] = alpha as u8;
    }
}

/// Recovers straight-alpha RGBA from the same frame drawn over black and
/// over white: a pixel's alpha is how little the backdrop shows through.
pub fn matte(black: &[u8], white: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(black.len());
    for (b, w) in black
        .as_chunks::<4>()
        .0
        .iter()
        .zip(white.as_chunks::<4>().0.iter())
    {
        let spread = (0..3)
            .map(|i| (f32::from(w[i]) - f32::from(b[i])) / 255.0)
            .fold(0.0_f32, f32::max);
        let alpha = (1.0 - spread).clamp(0.0, 1.0);
        for &channel in &b[..3] {
            let value = if alpha > 0.0 {
                (f32::from(channel) / alpha).round().clamp(0.0, 255.0)
            } else {
                0.0
            };
            out.push(value as u8);
        }
        out.push((alpha * 255.0).round() as u8);
    }
    out
}

/// Premultiplied BGRA `top` over the opaque `under`, in place.
pub fn over(under: &mut [u8], top: &[u8]) {
    for (dst, src) in under
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(top.as_chunks::<4>().0)
    {
        let keep = 255 - src[3] as u32;
        for channel in 0..3 {
            dst[channel] =
                (src[channel] as u32 + (dst[channel] as u32 * keep + 127) / 255).min(255) as u8;
        }
        dst[3] = 255;
    }
}

/// `image`'s Gaussian blur of `image` at `sigma`, instantiated here (see the
/// crate docs) rather than in the editor.
pub fn blur(image: &RgbaImage, sigma: f32) -> RgbaImage {
    image::imageops::fast_blur(image, sigma)
}

#[cfg(test)]
mod tests;
