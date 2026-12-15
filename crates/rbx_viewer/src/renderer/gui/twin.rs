//! A texture GUI is painted into in encoded space and sampled from decoded:
//! a `CanvasGroup`'s or a `SurfaceGui`'s canvas.
//!
//! Where a texture can be viewed as another format it is one sRGB texture,
//! painted through its non-sRGB twin (see `pipeline::encoded`). wgpu's
//! OpenGL backend has no such views, so there the painting lands in a
//! non-sRGB texture of its own and is converted into the sRGB one after:
//! decoded by the shader and encoded again by the attachment, the same bytes.

const SHADER: &str = "@group(0) @binding(0) var painted: texture_2d<f32>;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
}

fn decode(c: f32) -> f32 {
    return select(pow((c + 0.055) / 1.055, 2.4), c / 12.92, c <= 0.04045);
}

@fragment
fn fs_main(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let c = textureLoad(painted, vec2<i32>(position.xy), 0);
    return vec4<f32>(decode(c.r), decode(c.g), decode(c.b), c.a);
}
";

/// What converts a painted texture into its sampled one, built once per
/// painter where one is needed.
pub(super) struct Converter {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}

impl Converter {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rbxview gui twin"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let shader = crate::gpu::shader(device, "rbxview gui twin", SHADER);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rbxview gui twin"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("rbxview gui twin"),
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
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Converter { pipeline, layout }
    }
}

pub(super) struct Twin {
    /// What is sampled: sRGB, so a read decodes like every other image.
    texture: wgpu::Texture,
    /// Where the painting lands where it cannot be `texture`'s own twin view.
    painted: Option<wgpu::Texture>,
}

impl Twin {
    /// A texture of `size` in the sRGB form of `format`, to be sampled.
    pub(super) fn new(
        device: &wgpu::Device,
        label: &str,
        size: (u32, u32),
        format: wgpu::TextureFormat,
    ) -> Self {
        let format = format.add_srgb_suffix();
        let encoded = super::pipeline::encoded(format);
        let views = crate::gpu::views_other_formats(device);
        let texture = |format, view_formats: &[wgpu::TextureFormat]| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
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
                view_formats,
            })
        };
        if views {
            Twin {
                texture: texture(format, &[encoded]),
                painted: None,
            }
        } else {
            Twin {
                texture: texture(format, &[]),
                painted: Some(texture(encoded, &[])),
            }
        }
    }

    pub(super) fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }

    /// What a painter draws into, in encoded space.
    pub(super) fn paint_view(&self) -> wgpu::TextureView {
        match &self.painted {
            Some(painted) => painted.create_view(&wgpu::TextureViewDescriptor::default()),
            None => super::pipeline::encoded_view(&self.texture),
        }
    }

    /// Makes what was painted readable through [`Twin::texture`]: nothing to
    /// do where it was painted there directly. `converter` keeps the
    /// pipeline between calls.
    pub(super) fn finish(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        converter: &mut Option<Converter>,
    ) {
        let Some(painted) = &self.painted else {
            return;
        };
        let converter =
            converter.get_or_insert_with(|| Converter::new(device, self.texture.format()));
        let view = painted.create_view(&wgpu::TextureViewDescriptor::default());
        let source = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rbxview gui twin"),
            layout: &converter.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        });
        let target = self
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("rbxview gui twin"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&converter.pipeline);
        pass.set_bind_group(0, &source, &[]);
        pass.draw(0..3, 0..1);
    }
}
