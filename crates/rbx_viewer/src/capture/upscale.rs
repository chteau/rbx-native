//! The scene drawn smaller than the viewport and stretched to fill it, what
//! the lowest quality levels do (see `QualityProfile::render_scale`): a half
//! or a quarter of the pixels to shade, for one bilinear pass at the viewport's size.

pub(super) struct Upscale {
    blitter: wgpu::util::TextureBlitter,
    format: wgpu::TextureFormat,
    texture: Option<wgpu::Texture>,
}

impl Upscale {
    /// For frames read back in `format`, the target texture's own.
    pub(super) fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        Upscale {
            blitter: wgpu::util::TextureBlitterBuilder::new(device, format)
                .sample_type(wgpu::FilterMode::Linear)
                .build(),
            format,
            texture: None,
        }
    }

    /// The texture the scene is drawn into at `size`, made like the target
    /// it is stretched onto (the same twin view format the GUI composites
    /// through), and kept while the size holds.
    pub(super) fn texture(&mut self, device: &wgpu::Device, size: (u32, u32)) -> &wgpu::Texture {
        let fits = self
            .texture
            .as_ref()
            .is_some_and(|texture| (texture.width(), texture.height()) == size);
        if !fits {
            self.texture = None;
        }
        let format = self.format;
        self.texture.get_or_insert_with(|| {
            let twins = [format.remove_srgb_suffix()];
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("rbxview scaled frame"),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: if crate::gpu::views_other_formats(device) {
                    &twins
                } else {
                    &[]
                },
            })
        })
    }

    /// Stretches what [`Upscale::texture`] holds over the whole of `target`.
    pub(super) fn onto(&self, device: &wgpu::Device, queue: &wgpu::Queue, target: &wgpu::Texture) {
        let Some(texture) = &self.texture else {
            return;
        };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("rbxview upscale"),
        });
        self.blitter.copy(
            device,
            &mut encoder,
            &texture.create_view(&wgpu::TextureViewDescriptor::default()),
            &target.create_view(&wgpu::TextureViewDescriptor::default()),
        );
        queue.submit(std::iter::once(encoder.finish()));
    }

    /// The size a frame of `size` is drawn at under `scale`.
    pub(super) fn scaled(size: (u32, u32), scale: f32) -> (u32, u32) {
        let side = |n: u32| ((n as f32 * scale).round() as u32).clamp(1, n);
        (side(size.0), side(size.1))
    }
}
