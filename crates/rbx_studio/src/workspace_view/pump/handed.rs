//! The frames handed to the UI thread, as the images GPUI paints.
//!
//! Made here rather than on the UI thread, so all the UI thread does with a
//! frame is upload it. A frame identical to the one handed over last is not
//! handed over at all: a still picture redrawn (a clock-driven effect off
//! screen, a run whose character stands idle on a still map) would cost
//! the UI thread a whole upload for nothing. And an image the UI thread is
//! done with gives its buffer back to the viewer to read the next frame
//! into, instead of a fresh allocation per frame.
//!
//! # Why the picture still crosses the CPU
//!
//! The frame is drawn on the viewer's GPU device, read back (5 MB at
//! 1280x1024), and written into a texture of GPUI's device. Showing the
//! viewer's texture directly would save both copies: measured on a 644x354
//! view (0.9 MB), 0.1 ms for the readback's and 0.3 ms for the upload's.
//! What stands in the way:
//!
//! - **Two devices, and not always the same adapter.** The viewer opens its
//!   own (`rbx_viewer::gpu`: its own backend order, features, limits, and
//!   the rungs it steps down when video memory runs out), GPUI opens one
//!   picked by what its window's surface accepts, with `downlevel_defaults`
//!   limits. A texture belongs to one device. Sharing it across two needs
//!   external memory (a dma-buf on Vulkan), which wgpu 30 only reaches
//!   through `wgpu-hal`, per backend, and not at all on OpenGL, the
//!   fallback both sides have.
//! - **One device for both is a rewrite of who owns it.** The viewer drops
//!   its device to give video memory back while its tab is hidden
//!   (`Headless::park`) and rebuilds it after an out-of-memory; on GPUI's
//!   device either would take the window with it. Both threads would also
//!   submit to one queue.
//! - **GPUI has nothing to draw such a texture with.** Its scene holds
//!   sprites out of its own atlas; `PaintSurface` carries a macOS
//!   `CVPixelBuffer` and nothing else. It would take a new primitive in
//!   `gpui-pre`, a pipeline for it in `gpui-pre-wgpu`, the device handed out
//!   through `gpui-pre-linux` (not vendored today), and a swap of two or
//!   three textures between the threads.
//! - **Three renderers.** That is Linux alone: GPUI draws with Metal on
//!   macOS and Direct3D 11 on Windows, where the viewer is wgpu on Metal
//!   and on Direct3D 12, so each needs its own bridge (an `IOSurface`, a
//!   shared handle).
//!
//! So the copies stay, kept cheap: no allocation per frame (above), one
//! `write_texture` straight from the frame's bytes into a texture the atlas
//! keeps (see `vendor/README.md`), and the frame read back in the tick
//! that drew it rather than the one after (`rbx_viewer`'s
//! `capture::readback`).

use std::collections::VecDeque;
use std::sync::Arc;

use gpui_kit::RenderImage;
use image::{Frame, RgbaImage};
use rbx_viewer::Headless;

/// How many handed-over images wait for the UI thread to let go of them:
/// the one on screen and the one being swapped in, plus slack. Past that
/// they're left for the UI thread to free.
const RETIRED: usize = 3;

#[derive(Default)]
pub(super) struct Handed {
    /// The image handed over last, what a new frame is compared with.
    last: Option<Arc<RenderImage>>,
    /// Older ones, oldest first, until the UI thread drops its handle.
    retired: VecDeque<Arc<RenderImage>>,
}

impl Handed {
    /// `pixels` (BGRA, `size`) as the image to hand over, or `None` when
    /// it's the picture handed over last, or too short for `size`.
    pub(super) fn image(
        &mut self,
        pixels: Vec<u8>,
        size: (u32, u32),
        viewer: &mut Headless,
    ) -> Option<Arc<RenderImage>> {
        self.reclaim(viewer);
        if self
            .last
            .as_deref()
            .is_some_and(|last| same(last, &pixels, size))
        {
            viewer.recycle_frame(pixels);
            return None;
        }
        let buffer = RgbaImage::from_raw(size.0, size.1, pixels)?;
        let image = Arc::new(RenderImage::new(vec![Frame::new(buffer)]));
        if let Some(old) = self.last.replace(image.clone()) {
            self.retired.push_back(old);
            if self.retired.len() > RETIRED {
                self.retired.pop_front();
            }
        }
        Some(image)
    }

    /// Gives the viewer back the buffers of the images only this thread
    /// still holds.
    fn reclaim(&mut self, viewer: &mut Headless) {
        while self
            .retired
            .front()
            .is_some_and(|image| Arc::strong_count(image) == 1)
        {
            let image = self.retired.pop_front().and_then(Arc::into_inner);
            if let Some(frame) = image.and_then(|i| i.into_frames().into_iter().next()) {
                viewer.recycle_frame(frame.into_buffer().into_raw());
            }
        }
    }
}

fn same(image: &RenderImage, pixels: &[u8], (width, height): (u32, u32)) -> bool {
    let size = image.size(0);
    size.width.0 == width as i32
        && size.height.0 == height as i32
        && image.as_bytes(0) == Some(pixels)
}

#[cfg(test)]
mod tests {
    use super::same;
    use gpui_kit::RenderImage;
    use image::{Frame, RgbaImage};

    fn image(width: u32, height: u32, pixels: Vec<u8>) -> RenderImage {
        let buffer = RgbaImage::from_raw(width, height, pixels).unwrap();
        RenderImage::new(vec![Frame::new(buffer)])
    }

    #[test]
    fn the_same_picture_is_the_same_bytes_at_the_same_size() {
        let shown = image(2, 1, vec![1, 2, 3, 4, 5, 6, 7, 8]);
        assert!(same(&shown, &[1, 2, 3, 4, 5, 6, 7, 8], (2, 1)));
        assert!(!same(&shown, &[1, 2, 3, 4, 5, 6, 7, 9], (2, 1)));
        assert!(!same(&shown, &[1, 2, 3, 4, 5, 6, 7, 8], (1, 2)));
    }

    #[test]
    fn an_image_gives_its_buffer_back() {
        let pixels = vec![9u8; 16];
        let address = pixels.as_ptr();
        let frames = image(2, 2, pixels).into_frames();
        let back = frames.into_iter().next().unwrap().into_buffer().into_raw();
        assert_eq!(back.as_ptr(), address, "the same allocation, not a copy");
    }
}
