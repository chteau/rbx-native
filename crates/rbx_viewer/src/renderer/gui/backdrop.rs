//! What a `UIBlur` shows: the target as painted so far, blurred.
//!
//! Each preset is the same Gaussian (sigma 5 texels) run over a copy at
//! full, half or quarter resolution, which makes the 5, 10 and 20 pixel
//! sigmas measured in Studio, and the quad that shows it samples that copy
//! back up bilinearly, as Studio's pixel-smooth edges are.
//! Every pass works on the encoded bytes (a non-sRGB view), as Studio's
//! blur does.

use super::pipeline::encoded;
use super::quads::{backdrop_factor, Backdrop, Scissor};

const SHADER: &str = include_str!("../gui_backdrop.wgsl");

/// The Gaussian's reach in texels either side, `RADIUS` in the shader.
const RADIUS: u32 = 15;

/// The presets, `Enum.UIBlurStrength` order.
const STRENGTHS: usize = 3;

pub(super) struct Blurs {
    format: wgpu::TextureFormat,
    layout: wgpu::BindGroupLayout,
    image_layout: wgpu::BindGroupLayout,
    down: wgpu::RenderPipeline,
    horizontal: wgpu::RenderPipeline,
    vertical: wgpu::RenderPipeline,
    params: [wgpu::Buffer; STRENGTHS],
    sampler: wgpu::Sampler,
    sized: Option<Sized>,
}

/// Everything that depends on the target's size.
struct Sized {
    size: (u32, u32),
    source: wgpu::Texture,
    levels: [Level; STRENGTHS],
}

/// One preset's pair of reduced textures and the bind groups between them:
/// `down` holds the reduced copy and, after both passes, the blur.
struct Level {
    down: wgpu::TextureView,
    across: wgpu::TextureView,
    reduce: wgpu::BindGroup,
    horizontal: wgpu::BindGroup,
    vertical: wgpu::BindGroup,
    /// Bind group 1 of the GUI pipeline: the finished blur, decoded on load.
    shown: wgpu::BindGroup,
    size: (u32, u32),
}

impl Blurs {
    pub(super) fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        image_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rbxview gui backdrop"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let shader = crate::gpu::shader(device, "rbxview gui backdrop", SHADER);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rbxview gui backdrop"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |entry: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("rbxview gui backdrop"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: encoded(format),
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let params = std::array::from_fn(|strength| {
            use crate::gpu::BufferInit;
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("rbxview gui backdrop params"),
                contents: bytemuck::cast_slice(&[backdrop_factor(strength), 0, 0, 0]),
                usage: wgpu::BufferUsages::UNIFORM,
            })
        });
        Blurs {
            format,
            down: pipeline("fs_down"),
            horizontal: pipeline("fs_horizontal"),
            vertical: pipeline("fs_vertical"),
            layout,
            image_layout: image_layout.clone(),
            params,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("rbxview gui backdrop"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            sized: None,
        }
    }

    /// Whether `target` can be blurred at all: it has to be copied from, and
    /// be the format the passes were built for.
    pub(super) fn can_read(&self, target: &wgpu::Texture) -> bool {
        target.usage().contains(wgpu::TextureUsages::COPY_SRC) && target.format() == self.format
    }

    /// Sizes the copies for a target of `size` pixels, once per size.
    pub(super) fn fit(&mut self, device: &wgpu::Device, size: (u32, u32)) {
        if self.sized.as_ref().is_some_and(|sized| sized.size == size) {
            return;
        }
        let texture = |label, (width, height): (u32, u32), usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: width.max(1),
                    height: height.max(1),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: usage | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[encoded(self.format)],
            })
        };
        let raw = |texture: &wgpu::Texture| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                format: Some(encoded(self.format)),
                ..Default::default()
            })
        };
        let pass = |view: &wgpu::TextureView, params: &wgpu::Buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("rbxview gui backdrop"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: params.as_entire_binding(),
                    },
                ],
            })
        };
        let source = texture(
            "rbxview gui backdrop source",
            size,
            wgpu::TextureUsages::COPY_DST,
        );
        let source_view = raw(&source);
        let levels = std::array::from_fn(|strength| {
            let factor = backdrop_factor(strength);
            let reduced = (size.0.div_ceil(factor), size.1.div_ceil(factor));
            let usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
            let down = texture("rbxview gui backdrop", reduced, usage);
            let across = texture("rbxview gui backdrop", reduced, usage);
            let (down_view, across_view) = (raw(&down), raw(&across));
            let params = &self.params[strength];
            let shown = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("rbxview gui backdrop shown"),
                layout: &self.image_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(
                            &down.create_view(&wgpu::TextureViewDescriptor::default()),
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            Level {
                reduce: pass(&source_view, params),
                horizontal: pass(&down_view, params),
                vertical: pass(&across_view, params),
                down: down_view,
                across: across_view,
                shown,
                size: reduced,
            }
        });
        self.sized = Some(Sized {
            size,
            source,
            levels,
        });
    }

    /// Blurs what `target` holds under `backdrop.region` (target pixels) into
    /// the preset's copy and returns the bind group that shows it. Outside
    /// any render pass. `None` before [`Blurs::fit`].
    pub(super) fn blur(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::Texture,
        backdrop: Backdrop,
    ) -> Option<&wgpu::BindGroup> {
        let sized = self.sized.as_ref()?;
        let level = sized.levels.get(backdrop.strength)?;
        let factor = backdrop_factor(backdrop.strength);
        let region = backdrop.region;
        // In the reduced copy: the texels the quad reads, then the ones
        // the vertical pass reads around them, then the horizontal's.
        let shown = Area::reduced(region, factor).within(level.size);
        let vertical = shown.grown(RADIUS).within(level.size);
        let horizontal = vertical.grown(RADIUS).within(level.size);
        let copied = horizontal.scaled(factor).within(sized.size);
        if copied.is_empty() {
            return None;
        }

        let origin = wgpu::Origin3d {
            x: copied.x0,
            y: copied.y0,
            z: 0,
        };
        encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: target,
                mip_level: 0,
                origin,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyTextureInfo {
                texture: &sized.source,
                mip_level: 0,
                origin,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d {
                width: copied.x1 - copied.x0,
                height: copied.y1 - copied.y0,
                depth_or_array_layers: 1,
            },
        );
        self.pass(encoder, &self.down, &level.reduce, &level.down, horizontal);
        self.pass(
            encoder,
            &self.horizontal,
            &level.horizontal,
            &level.across,
            vertical,
        );
        self.pass(encoder, &self.vertical, &level.vertical, &level.down, shown);
        Some(&level.shown)
    }

    fn pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        bind_group: &wgpu::BindGroup,
        view: &wgpu::TextureView,
        area: Area,
    ) {
        if area.is_empty() {
            return;
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("rbxview gui backdrop"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        pass.set_scissor_rect(area.x0, area.y0, area.x1 - area.x0, area.y1 - area.y0);
        pass.draw(0..3, 0..1);
    }
}

/// A half-open box of whole texels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Area {
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
}

impl Area {
    /// The texels of a 1/`factor` copy that cover `region`.
    fn reduced(region: Scissor, factor: u32) -> Self {
        Area {
            x0: region.x / factor,
            y0: region.y / factor,
            x1: (region.x + region.width).div_ceil(factor),
            y1: (region.y + region.height).div_ceil(factor),
        }
    }

    fn grown(self, by: u32) -> Self {
        Area {
            x0: self.x0.saturating_sub(by),
            y0: self.y0.saturating_sub(by),
            x1: self.x1 + by,
            y1: self.y1 + by,
        }
    }

    fn scaled(self, factor: u32) -> Self {
        Area {
            x0: self.x0 * factor,
            y0: self.y0 * factor,
            x1: self.x1 * factor,
            y1: self.y1 * factor,
        }
    }

    fn within(self, (width, height): (u32, u32)) -> Self {
        let x1 = self.x1.min(width);
        let y1 = self.y1.min(height);
        Area {
            x0: self.x0.min(x1),
            y0: self.y0.min(y1),
            x1,
            y1,
        }
    }

    fn is_empty(self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }
}

#[cfg(test)]
mod tests;
