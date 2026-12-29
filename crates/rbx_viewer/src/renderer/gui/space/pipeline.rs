//! The GPU-facing half of the in-world GUI pass: the vertex layout, the camera
//! uniform and the two pipelines a canvas quad draws through: one onto the
//! scene, depth tested, one for `AlwaysOnTop`, over the finished picture.

use bytemuck::{Pod, Zeroable};

use crate::renderer::lean::Look;
use crate::renderer::pipeline::{Target, DEPTH_FORMAT};

const SHADER: &str = concat!(
    include_str!("../../lights.wgsl"),
    include_str!("../../frame.wgsl"),
    include_str!("../../lighting.wgsl"),
    include_str!("../../atmosphere.wgsl"),
    include_str!("../../unlit.wgsl"),
    include_str!("../../gui_space.wgsl")
);
const ON_TOP_SHADER: &str = concat!(
    include_str!("../../unlit.wgsl"),
    include_str!("../../gui_space_top.wgsl")
);

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(super) struct CameraRaw {
    pub(super) view_projection: [[f32; 4]; 4],
}

/// One corner of a canvas quad, already at its final world position.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(super) struct VertexRaw {
    pub(super) position: [f32; 3],
    pub(super) uv: [f32; 2],
    /// `Brightness` and `LightInfluence`. Per vertex rather than in a uniform
    /// because every canvas of a pass shares one vertex buffer and one bind
    /// group slot.
    pub(super) light: [f32; 2],
    pub(super) normal: [f32; 3],
}

const VERTEX_ATTRIBUTES: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
    0 => Float32x3,
    1 => Float32x2,
    2 => Float32x2,
    3 => Float32x3,
];

/// The same depth bias decals carry, and for the same reason: a `SurfaceGui`
/// lies exactly on the part face it is pinned to, so without a nudge toward
/// the camera the two z-fight. Positive because reversed-Z (see `camera.rs`)
/// makes closer mean a *bigger* depth value.
const DEPTH_BIAS: wgpu::DepthBiasState = wgpu::DepthBiasState {
    constant: 16,
    slope_scale: 2.0,
    clamp: 0.0,
};

pub(super) fn camera_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("rbxview gui space camera"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    })
}

/// The canvases that stand in the scene, hidden by what is in front of them.
pub(super) fn depth_tested(
    device: &wgpu::Device,
    target: Target,
    frame_layout: &wgpu::BindGroupLayout,
    image_layout: &wgpu::BindGroupLayout,
) -> wgpu::RenderPipeline {
    let depth = wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        // Read-only, like every other blended pass: two canvases that
        // overlap must both blend rather than whichever drew first winning.
        depth_write_enabled: Some(false),
        depth_compare: Some(wgpu::CompareFunction::Greater),
        stencil: wgpu::StencilState::default(),
        bias: DEPTH_BIAS,
    };
    create_pipeline(
        device,
        target,
        (frame_layout, image_layout),
        SHADER,
        Some(depth),
    )
}

/// The `AlwaysOnTop` ones, never hidden by 3D content, over a finished picture
/// of the non-sRGB `format`.
pub(super) fn always_on_top(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    camera_layout: &wgpu::BindGroupLayout,
    image_layout: &wgpu::BindGroupLayout,
) -> wgpu::RenderPipeline {
    let target = Target {
        format,
        samples: 1,
        look: Look::FULL,
    };
    create_pipeline(
        device,
        target,
        (camera_layout, image_layout),
        ON_TOP_SHADER,
        None,
    )
}

fn create_pipeline(
    device: &wgpu::Device,
    target: Target,
    (first_layout, image_layout): (&wgpu::BindGroupLayout, &wgpu::BindGroupLayout),
    source: &str,
    depth_stencil: Option<wgpu::DepthStencilState>,
) -> wgpu::RenderPipeline {
    let shader = crate::gpu::shader(device, "rbxview gui space", source);
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("rbxview gui space"),
        bind_group_layouts: &[Some(first_layout), Some(image_layout)],
        immediate_size: 0,
    });
    let buffers = [Some(wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<VertexRaw>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &VERTEX_ATTRIBUTES,
    })];

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("rbxview gui space"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            // A `SurfaceGui` on a face the camera happens to be behind still
            // shows in Roblox, and a corner order is not a winding promise.
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil,
        multisample: target.multisample(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: target.format,
                // The canvas holds each colour already times how solid it is.
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}
