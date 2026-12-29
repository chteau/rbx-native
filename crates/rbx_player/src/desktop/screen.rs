//! Putting the game's picture in the window. The renderer draws on the
//! window's own graphics device, so a frame goes from its texture to the
//! screen without leaving the card.

use std::sync::Arc;

use rbx_viewer::WindowGpu;
use wgpu::util::{TextureBlitter, TextureBlitterBuilder};
use wgpu::CurrentSurfaceTexture;
use winit::window::Window;

pub(super) struct Screen {
    gpu: WindowGpu,
    blitter: TextureBlitter,
    /// Whether there is a window to show pictures in right now.
    shown: bool,
}

impl Screen {
    pub(super) fn open(window: Arc<Window>) -> Result<Screen, String> {
        let size = window.inner_size();
        let mut gpu = WindowGpu::open(&window, (size.width, size.height))?;
        // Vsync: the picture never tears and nothing is drawn unseen.
        gpu.config.present_mode = wgpu::PresentMode::AutoVsync;
        gpu.surface.configure(&gpu.device, &gpu.config);
        let blitter = TextureBlitterBuilder::new(&gpu.device, gpu.config.format)
            .sample_type(wgpu::FilterMode::Linear)
            .build();
        Ok(Screen {
            gpu,
            blitter,
            shown: true,
        })
    }

    /// The app is put aside, and its window with it.
    pub(super) fn hide(&mut self) {
        self.shown = false;
    }

    /// The app is back, in `window` anew.
    pub(super) fn reopen(&mut self, window: &Arc<Window>) -> Result<(), String> {
        if !self.shown {
            self.gpu.reopen(window)?;
            self.shown = true;
        }
        Ok(())
    }

    /// The device the game is to be drawn on.
    pub(super) fn gpu(&self) -> &WindowGpu {
        &self.gpu
    }

    pub(super) fn resize(&mut self, width: u32, height: u32) {
        let gpu = &mut self.gpu;
        (gpu.config.width, gpu.config.height) = (width.max(1), height.max(1));
        if self.shown {
            gpu.surface.configure(&gpu.device, &gpu.config);
        }
    }

    /// Shows `picture`, a texture of this device holding encoded sRGB.
    pub(super) fn show(&mut self, picture: &wgpu::Texture) -> Result<(), String> {
        if !self.shown {
            return Ok(());
        }
        let WindowGpu {
            surface,
            config,
            device,
            queue,
            ..
        } = &self.gpu;
        let frame = match surface.get_current_texture() {
            CurrentSurfaceTexture::Success(frame) | CurrentSurfaceTexture::Suboptimal(frame) => {
                frame
            }
            // A resize or the desktop made it stale: set up again, and the
            // next frame shows.
            CurrentSurfaceTexture::Outdated | CurrentSurfaceTexture::Lost => {
                surface.configure(device, config);
                return Ok(());
            }
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => return Ok(()),
            CurrentSurfaceTexture::Validation => {
                return Err("the graphics card refused the window's picture".into())
            }
        };
        // An sRGB window encodes what is written to it, so the picture is
        // decoded on the way in; any other takes it as it is. A device
        // without such views made the picture in the plain format already.
        let format = match config.format.is_srgb() {
            true => picture.format(),
            false => picture.format().remove_srgb_suffix(),
        };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        self.blitter.copy(
            device,
            &mut encoder,
            &picture.create_view(&wgpu::TextureViewDescriptor {
                format: Some(format),
                // The plain format's view is only for reading here.
                usage: Some(wgpu::TextureUsages::TEXTURE_BINDING),
                ..Default::default()
            }),
            &frame
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default()),
        );
        queue.submit(std::iter::once(encoder.finish()));
        queue.present(frame);
        Ok(())
    }
}
