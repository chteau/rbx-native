//! Putting a finished picture in the window. The renderer draws offscreen on
//! a device of its own and hands pixels over, so they go up to the graphics
//! card a second time here; drawing straight into the window would save that
//! trip.

use std::sync::Arc;

use wgpu::util::{TextureBlitter, TextureBlitterBuilder};
use wgpu::CurrentSurfaceTexture;
use winit::window::Window;

pub(super) struct Screen {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    blitter: TextureBlitter,
    picture: Option<wgpu::Texture>,
}

impl Screen {
    pub(super) fn open(window: Arc<Window>) -> Result<Screen, String> {
        let size = window.inner_size();
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let surface = instance
            .create_surface(window)
            .map_err(|err| format!("could not draw in the window: {err}"))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .map_err(|err| format!("no graphics card can draw in the window: {err}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("rbxplayer window"),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))
        .map_err(|err| format!("could not open the graphics card: {err}"))?;
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("the graphics card can't show this window")?;
        // Vsync: the picture never tears and nothing is drawn unseen.
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&device, &config);
        let blitter = TextureBlitterBuilder::new(&device, config.format)
            .sample_type(wgpu::FilterMode::Linear)
            .build();
        Ok(Screen {
            surface,
            config,
            device,
            queue,
            blitter,
            picture: None,
        })
    }

    pub(super) fn resize(&mut self, width: u32, height: u32) {
        (self.config.width, self.config.height) = (width.max(1), height.max(1));
        self.surface.configure(&self.device, &self.config);
    }

    /// Shows `pixels`, RGBA rows of the window's size, or without any the
    /// last ones again.
    pub(super) fn show(&mut self, pixels: Option<&[u8]>) -> Result<(), String> {
        if let Some(pixels) = pixels {
            self.load(pixels);
        }
        let Some(picture) = &self.picture else {
            return Ok(());
        };
        let frame = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(frame) | CurrentSurfaceTexture::Suboptimal(frame) => {
                frame
            }
            // A resize or the desktop made it stale: set up again, and the
            // next frame shows.
            CurrentSurfaceTexture::Outdated | CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.config);
                return Ok(());
            }
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => return Ok(()),
            CurrentSurfaceTexture::Validation => {
                return Err("the graphics card refused the window's picture".into())
            }
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        self.blitter.copy(
            &self.device,
            &mut encoder,
            &picture.create_view(&wgpu::TextureViewDescriptor::default()),
            &frame
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default()),
        );
        self.queue.submit(std::iter::once(encoder.finish()));
        self.queue.present(frame);
        Ok(())
    }

    fn load(&mut self, pixels: &[u8]) {
        let (width, height) = (self.config.width, self.config.height);
        if pixels.len() != width as usize * height as usize * 4 {
            return;
        }
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        if self.picture.as_ref().is_some_and(|p| p.size() != size) {
            self.picture = None;
        }
        // The pixels are sRGB already. An sRGB window encodes what is written
        // to it, so they are decoded on the way in; any other takes them as
        // they are.
        let format = match self.config.format.is_srgb() {
            true => wgpu::TextureFormat::Rgba8UnormSrgb,
            false => wgpu::TextureFormat::Rgba8Unorm,
        };
        let device = &self.device;
        let picture = self.picture.get_or_insert_with(|| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("rbxplayer picture"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        });
        self.queue.write_texture(
            picture.as_image_copy(),
            pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            size,
        );
    }
}
