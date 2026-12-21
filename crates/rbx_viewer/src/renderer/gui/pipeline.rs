//! The GPU-facing half of the GUI overlay pass: the vertex layout, the
//! viewport uniform, the shader module and the one pipeline every rectangle
//! draws through.

use bytemuck::{Pod, Zeroable};

const SHADER: &str = include_str!("../gui.wgsl");

/// The viewport, which is all the "camera" a screen-space pass has: the
/// `size` layout pixels from `origin` cover the whole target, `scale` target
/// pixels each (what a hard edge's one-pixel ramp is measured in).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(super) struct ViewportRaw {
    pub(super) size: [f32; 2],
    pub(super) origin: [f32; 2],
    pub(super) scale: f32,
    pub(super) padding: [f32; 3],
}

impl ViewportRaw {
    /// A whole `size` layout, one target pixel per layout pixel.
    pub(super) fn whole(size: (u32, u32)) -> Self {
        ViewportRaw {
            size: [size.0 as f32, size.1 as f32],
            origin: [0.0; 2],
            scale: 1.0,
            padding: [0.0; 3],
        }
    }
}

/// One corner of a rectangle, already in viewport pixels, plus what the
/// fragment needs to shape it: the rounded box it belongs to, described in
/// that box's own unrotated frame so `Rotation` never enters the maths, and
/// the gradient ramp multiplied into it.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(super) struct VertexRaw {
    pub(super) position: [f32; 2],
    pub(super) uv: [f32; 2],
    pub(super) color: [f32; 3],
    pub(super) alpha: f32,
    /// The vertex relative to the box centre, before `Rotation`.
    pub(super) local: [f32; 2],
    pub(super) half: [f32; 2],
    /// Top-left first, then clockwise.
    pub(super) radii: [f32; 4],
    /// The signed distances from the box outline the fragment is kept
    /// between, so one shader covers a fill (`[-∞, 0]`) and a stroke band.
    pub(super) band: [f32; 2],
    /// `Shape::soft`: how wide the band's edges fade.
    pub(super) soft: f32,
    /// `GuiGradient::origin` then `::axis`.
    pub(super) gradient: [f32; 4],
    /// The ramp's row in the gradient texture, negative for none.
    pub(super) gradient_row: f32,
    /// [`mode`]: the line join, gradient kind and tile mode packed together.
    pub(super) mode: u32,
    /// `GuiGradient::turn`.
    pub(super) gradient_turn: [f32; 2],
}

const VERTEX_ATTRIBUTES: [wgpu::VertexAttribute; 13] = wgpu::vertex_attr_array![
    0 => Float32x2,
    1 => Float32x2,
    2 => Float32x3,
    3 => Float32,
    4 => Float32x2,
    5 => Float32x2,
    6 => Float32x4,
    7 => Float32x2,
    8 => Float32,
    9 => Float32x4,
    10 => Float32,
    11 => Uint32,
    12 => Float32x2,
];

/// Bit 6 of [`mode`]'s attribute: the quad shows a `UIBlur`'s backdrop,
/// sampled under each pixel from a copy reduced by the factor its `uv.x`
/// carries instead of at `uv` (see `super::backdrop`).
pub(super) const BACKDROP: u32 = 1 << 6;

/// Three two-bit enum ordinals in one attribute: bits 0–1 the
/// `LineJoinMode`, 2–3 the `GradientType`, 4–5 the `GradientTileMode`: the
/// same ordinals the shader unpacks.
pub(super) fn mode(join: u32, kind: u32, tile: u32) -> u32 {
    (join & 3) | (kind & 3) << 2 | (tile & 3) << 4
}

/// The format the GUI pass renders through: the non-sRGB twin of whatever the
/// target really is. Roblox composites its 2D layer in the display's *encoded*
/// space, a frame at `BackgroundTransparency` 0.5 halves the encoded pixel
/// behind it, not the linear light it stands for, and the only way to stop
/// the hardware decoding, blending and re-encoding around that is to attach a
/// view that claims no encoding at all. The shader then emits the encoding
/// itself (`gui.wgsl`'s `linear_to_srgb`), the bytes in the texture are
/// unchanged, and anything that samples the target afterwards still decodes
/// correctly.
pub(super) fn encoded(format: wgpu::TextureFormat) -> wgpu::TextureFormat {
    format.remove_srgb_suffix()
}

/// The view [`encoded`] asks for. `texture` must have been created with that
/// format in its `view_formats` (a surface, with it in the configuration).
pub(super) fn encoded_view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        format: Some(encoded(texture.format())),
        ..Default::default()
    })
}

/// Straight alpha, unlike every other blended pass in this renderer: a GUI
/// rectangle is composited over a finished, opaque frame rather than added
/// into an HDR buffer, so there is no `LightEmission` to route through the
/// alpha channel and no premultiplication to undo.
const GUI_BLEND: wgpu::BlendState = wgpu::BlendState::ALPHA_BLENDING;

pub(super) fn viewport_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("rbxview gui viewport"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    })
}

/// Built for the *display* format and a single sample, not for the scene's HDR
/// target: the overlay is drawn after the resolve, so a quality level that
/// changes the scene's sample count never has to rebuild it.
///
/// `gradient_layout` is bind group 2, the baked `UIGradient` ramps.
pub(super) fn create_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    viewport_layout: &wgpu::BindGroupLayout,
    image_layout: &wgpu::BindGroupLayout,
    gradient_layout: &wgpu::BindGroupLayout,
) -> wgpu::RenderPipeline {
    let shader = crate::gpu::shader(device, "rbxview gui", SHADER);
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("rbxview gui"),
        bind_group_layouts: &[
            Some(viewport_layout),
            Some(image_layout),
            Some(gradient_layout),
        ],
        immediate_size: 0,
    });
    let buffers = [Some(wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<VertexRaw>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &VERTEX_ATTRIBUTES,
    })];

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("rbxview gui"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            // A rectangle is emitted corner by corner without regard for
            // winding, and nothing here is ever seen edge-on anyway.
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(GUI_BLEND),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}
