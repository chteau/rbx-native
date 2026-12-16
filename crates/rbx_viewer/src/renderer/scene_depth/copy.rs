//! The scene's depth copied out for the blended surfaces to read, where the
//! depth buffer cannot be read in the very pass that tests against it.
//!
//! WebGPU allows that with the attachment held read-only, but wgpu's OpenGL
//! backend has no read-only depth attachment
//! (`DownlevelFlags::READ_ONLY_DEPTH_STENCIL`): a texture both attached and
//! sampled is a feedback loop there, and the pass is rejected. So there the
//! depth is copied into a plain single-channel float target once the opaque
//! pass ends, which nothing after it writes.

const SHADER: &str = "@group(0) @binding(0) var depth: texture_depth_2d;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) position: vec4<f32>) -> @location(0) f32 {
    return textureLoad(depth, vec2<i32>(position.xy), 0);
}
";

/// The copy's own target, unfilterable and single-channel like the depth.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;

/// The pipeline that makes copies, built once where one is needed.
pub(in crate::renderer) struct Copier {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}

impl Copier {
    /// `None` where the depth buffer can be read while attached read-only.
    pub(in crate::renderer) fn new(device: &wgpu::Device) -> Option<Self> {
        if crate::gpu::reads_attached_depth(device) {
            return None;
        }
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rbxview depth copy"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: crate::gpu::depth_read_sample_type(device),
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let shader = crate::gpu::shader(device, "rbxview depth copy", SHADER);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rbxview depth copy"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("rbxview depth copy"),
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
                    format: FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Some(Copier { pipeline, layout })
    }

    /// A copy target for `depth`, a frame of `size`.
    pub(in crate::renderer) fn target(
        &self,
        device: &wgpu::Device,
        depth: &wgpu::TextureView,
        size: (u32, u32),
    ) -> DepthCopy {
        let view = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("rbxview depth copy"),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        let source = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rbxview depth copy"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(depth),
            }],
        });
        DepthCopy {
            pipeline: self.pipeline.clone(),
            source,
            view,
        }
    }
}

/// One frame size's copy of the depth buffer.
pub(in crate::renderer) struct DepthCopy {
    pipeline: wgpu::RenderPipeline,
    source: wgpu::BindGroup,
    view: wgpu::TextureView,
}

impl DepthCopy {
    /// What the blended surfaces bind in place of the depth buffer.
    pub(in crate::renderer) fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    /// Copies the depth buffer as it stands. Between passes, like the
    /// refraction copy.
    pub(in crate::renderer) fn run(&self, encoder: &mut wgpu::CommandEncoder) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("rbxview depth copy"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.view,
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
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.source, &[]);
        pass.draw(0..3, 0..1);
    }
}
