//! `BillboardGui`/`SurfaceGui` presentation: each container's tree is painted
//! once into an offscreen canvas by the very same painter the screen overlay
//! uses, and that canvas is then drawn as a textured quad inside the scene.
//!
//! Baking happens in [`Space::new`] rather than per frame because almost
//! nothing in one of these trees moves; what does move is a billboard's quad,
//! which needs the eye and so is rebuilt every frame (see [`quad`]), and a
//! `ParticleEmitter2D`'s particles, so a canvas with one keeps a painter of
//! its own and is painted again every frame (see [`Space::animate`]).

mod budget;
mod kept;
mod pipeline;
mod quad;

use crate::hash::FastMap;
use std::ops::Range;
use std::sync::Arc;

use glam::{Mat4, Vec3};

use super::atlas::Atlas;
use super::paint::Painter;
use super::particles::Sims;
use super::text::Typesetter;
use super::twin::{Converter, Twin};
use super::viewport::Viewports;
use crate::renderer::pipeline::Target;
use crate::renderer::post::Targets;
use crate::renderer::texture;
use crate::scene::{gui_canvas_layout_with, GuiAnchor, GuiElement, SpaceGui};
use pipeline::{CameraRaw, VertexRaw};

/// Canvases are painted in this format rather than in the display's: the
/// in-world pass samples them into a linear HDR target, so the sRGB decode has
/// to be guaranteed whatever surface format the window happens to hand us.
const CANVAS_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// One baked canvas, kept alive beside the bind group that views it.
struct Canvas {
    bind_group: wgpu::BindGroup,
    twin: Twin,
    /// A canvas with particles: its own painter, still holding the tree, and
    /// the canvas' layout and texture sizes in pixels.
    live: Option<(Painter, Sizes)>,
}

struct Item {
    anchor: GuiAnchor,
    always_on_top: bool,
    /// `Brightness` and `LightInfluence`.
    light: (f32, f32),
    /// `MaxDistance`, the eye distance past which this canvas is not drawn.
    max_distance: f32,
    canvas: usize,
}

/// A canvas' layout size and the (no bigger) texture size it is baked at.
type Sizes = budget::Sizes;

pub(super) struct Space {
    /// What the canvases standing in the scene are drawn into, and the
    /// pipeline for it, once there is one.
    target: Target,
    depth_tested: Option<wgpu::RenderPipeline>,
    /// Built for the finished picture's own format, once a canvas needs it.
    always_on_top: Option<(wgpu::TextureFormat, wgpu::RenderPipeline)>,
    /// The `AlwaysOnTop` canvases [`Space::draw`] left for
    /// [`Space::draw_on_top`], and their vertices.
    on_top: Vec<(usize, Range<u32>)>,
    camera_layout: wgpu::BindGroupLayout,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    image_layout: wgpu::BindGroupLayout,
    /// The painter every canvas is baked with, built for [`CANVAS_FORMAT`].
    /// `None` until the first scene with a canvas to bake: a place without
    /// one never pays for its pipeline, and one that has some keeps it across
    /// every rebuild rather than compiling it again per reload.
    painter: Option<Painter>,
    /// Kept between bakes where one is needed, see `twin`.
    converter: Option<Converter>,
    canvases: Vec<Canvas>,
    /// What each of `canvases` was baked from, see [`kept`].
    baked: Vec<kept::Baked>,
    /// Each canvas' last layout and the planning it was laid out from (see
    /// `SpaceGui::stamp`): a rebuild follows an edit to any GUI, and lays
    /// out again only the canvases that edit planned again.
    layouts: FastMap<rbx_dom::Ref, (u64, Arc<[GuiElement]>)>,
    /// Nothing laid out or baked so far may be kept: a face landed, and
    /// text in it would measure and shape differently now.
    stale: bool,
    items: Vec<Item>,
    vertices: Option<wgpu::Buffer>,
    /// Grown, never shrunk, same reasoning as `renderer::beam::Beams`.
    vertex_capacity: usize,
}

impl Space {
    /// `shared` is what a bake draws with, the image atlas, the typesetter
    /// and the `ViewportFrame` pass, whose textures sample `materials`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: Target,
        viewport_layout: &wgpu::BindGroupLayout,
        shared: (&mut Atlas, &mut Typesetter, &mut Viewports),
        materials: &wgpu::BindGroup,
        spaces: &[SpaceGui],
    ) -> Self {
        let camera_layout = pipeline::camera_layout(device);
        let camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rbxview gui space camera"),
            size: std::mem::size_of::<CameraRaw>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rbxview gui space camera"),
            layout: &camera_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
        });
        let image_layout = texture::layout(device);

        let mut space = Space {
            target,
            depth_tested: None,
            always_on_top: None,
            on_top: Vec::new(),
            camera_layout,
            camera_buffer,
            camera_bind_group,
            image_layout,
            painter: None,
            converter: None,
            canvases: Vec::new(),
            baked: Vec::new(),
            layouts: FastMap::default(),
            stale: false,
            items: Vec::new(),
            vertices: None,
            vertex_capacity: 0,
        };
        space.rebuild(device, queue, viewport_layout, shared, materials, spaces);
        space
    }

    /// Bakes `spaces`' canvases afresh, keeping the pipelines and the painter.
    /// Nothing else is worth keeping: a canvas is the painted tree, and the
    /// tree is what a scene rebuild is for.
    pub(super) fn rebuild(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        viewport_layout: &wgpu::BindGroupLayout,
        (atlas, fonts, viewports): (&mut Atlas, &mut Typesetter, &mut Viewports),
        materials: &wgpu::BindGroup,
        spaces: &[SpaceGui],
    ) {
        let stale = std::mem::take(&mut self.stale);
        let layouts = std::mem::take(&mut self.layouts);
        let (mut kept, layouts) = match stale {
            true => (kept::Kept::default(), FastMap::default()),
            false => (
                kept::Kept::new(self.baked.drain(..).zip(self.canvases.drain(..))),
                layouts,
            ),
        };
        self.canvases.clear();
        self.baked.clear();
        self.items.clear();
        if spaces.is_empty() {
            return;
        }

        // Clamped, unlike the atlas' own sampler: a canvas is sampled over
        // exactly its 0..1 rectangle, so a repeat mode could only ever bleed
        // the opposite edge in along a seam.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("rbxview gui canvas"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let mut painter = self.painter.take().unwrap_or_else(|| {
            Painter::new(
                device,
                queue,
                CANVAS_FORMAT,
                viewport_layout,
                &atlas.image_layout,
            )
        });
        // Every canvas is laid out before any is baked: how many texels one
        // gets depends on all the others (see `budget`).
        let laid: Vec<Arc<[GuiElement]>> = spaces
            .iter()
            .enumerate()
            .map(|(index, gui)| {
                match layouts.get(&gui.referent) {
                    Some((stamp, elements)) if *stamp == gui.stamp => return Arc::clone(elements),
                    _ => {}
                }
                let mut elements = gui_canvas_layout_with(gui, fonts);
                viewports.bake_all(
                    device,
                    queue,
                    materials,
                    atlas,
                    &format!("canvas/{index}"),
                    &mut elements,
                );
                elements.into()
            })
            .collect();
        // A `ViewportFrame` draws a world its plan does not describe.
        self.layouts = spaces
            .iter()
            .zip(&laid)
            .filter(|(_, elements)| elements.iter().all(|element| element.viewport.is_none()))
            .map(|(gui, elements)| (gui.referent, (gui.stamp, Arc::clone(elements))))
            .collect();
        // Bytes a canvas texel costs: twice the four where the painting
        // lands in a texture of its own (see `twin`).
        let texel = match crate::gpu::views_other_formats(device) {
            true => 4,
            false => 8,
        };
        let plan = budget::plan(spaces, &laid, texel, budget::budget(crate::gpu::lean()));

        let images = atlas.generation();
        let mut canvas_of = vec![0; spaces.len()];
        for &(first, texture) in &plan.textures {
            let baked = kept::Baked {
                canvas: spaces[first].referent,
                elements: Arc::clone(&laid[first]),
                sizes: (plan.layouts[first], texture),
                images,
            };
            let canvas = kept.take(&baked).unwrap_or_else(|| {
                let (canvas, live) = bake(
                    device,
                    queue,
                    (&mut painter, viewport_layout, &mut self.converter),
                    (atlas, fonts),
                    &baked.elements,
                    baked.sizes,
                );
                Canvas {
                    bind_group: self.bind(device, canvas.texture(), &sampler),
                    twin: canvas,
                    live,
                }
            });
            canvas_of[first] = self.canvases.len();
            self.canvases.push(canvas);
            self.baked.push(baked);
        }
        for (index, gui) in spaces.iter().enumerate() {
            self.items.push(Item {
                anchor: gui.anchor,
                always_on_top: gui.always_on_top,
                light: (gui.brightness, gui.light_influence),
                max_distance: gui.max_distance,
                canvas: canvas_of[plan.shared[index]],
            });
        }
        self.painter = Some(painter);
    }

    /// Bakes nothing again from what earlier rebuilds baked.
    pub(super) fn forget_bakes(&mut self) {
        self.stale = true;
    }

    /// Each canvas hangs where `spaces`, the list it was baked from, now
    /// says; `false` for another list.
    pub(super) fn rehang(&mut self, spaces: &[SpaceGui]) -> bool {
        if self.items.len() != spaces.len() {
            return false;
        }
        for (item, gui) in self.items.iter_mut().zip(spaces) {
            item.anchor = gui.anchor;
        }
        true
    }

    /// Paints every canvas with particles again, its particles moved on to
    /// this frame. Before [`Space::draw`], outside any render pass.
    pub(super) fn animate(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        sims: &mut Sims,
        atlas: &Atlas,
    ) {
        let mut encoder = None;
        for canvas in &mut self.canvases {
            let Some((painter, sizes)) = &mut canvas.live else {
                continue;
            };
            painter.animate(device, queue, sims, atlas);
            let encoder = encoder.get_or_insert_with(|| {
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("rbxview gui canvas particles"),
                })
            });
            painter.draw_scaled(
                encoder,
                &canvas.twin.paint_view(),
                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                atlas.groups(),
                *sizes,
            );
            canvas.twin.finish(device, encoder, &mut self.converter);
        }
        if let Some(encoder) = encoder {
            queue.submit(std::iter::once(encoder.finish()));
        }
    }

    /// Has the scene's pipeline rebuilt for a new sample count, see
    /// `renderer::switch`.
    pub(super) fn set_target(&mut self, target: Target) {
        self.target = target;
        self.depth_tested = None;
    }

    /// Rebuilds every quad from `eye` and draws the ones that stand in the
    /// scene over `targets`'s existing colour and depth attachments. The
    /// `AlwaysOnTop` ones wait for [`Space::draw_on_top`].
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        (frame_layout, frame): (&wgpu::BindGroupLayout, &wgpu::BindGroup),
        eye: Vec3,
        view_projection: Mat4,
        screen_height: u32,
    ) {
        self.on_top.clear();
        if self.items.is_empty() {
            return;
        }
        queue.write_buffer(
            &self.camera_buffer,
            0,
            bytemuck::bytes_of(&CameraRaw {
                view_projection: view_projection.to_cols_array_2d(),
            }),
        );

        let (vertices, runs) =
            self.build(eye, quad::PixelScale::new(view_projection, screen_height));
        self.upload(device, queue, &vertices);
        let Some(buffer) = &self.vertices else {
            return;
        };

        let (above, runs): (Vec<_>, Vec<_>) = runs.into_iter().partition(|(_, on_top, _)| *on_top);
        self.on_top = above
            .into_iter()
            .map(|(canvas, _, range)| (canvas, range))
            .collect();
        if runs.is_empty() {
            return;
        }

        let depth_tested = self.depth_tested.get_or_insert_with(|| {
            pipeline::depth_tested(device, self.target, frame_layout, &self.image_layout)
        });
        let (view, resolve) = targets.color();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("rbxview gui space"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: resolve,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: targets.depth(),
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, frame, &[]);
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.set_pipeline(depth_tested);
        for (canvas, _, range) in runs {
            let Some(canvas) = self.canvases.get(canvas) else {
                continue;
            };
            pass.set_bind_group(1, &canvas.bind_group, &[]);
            pass.draw(range, 0..1);
        }
    }

    /// Lays the `AlwaysOnTop` canvases of the last [`Space::draw`] over the
    /// finished picture, blended in the values a display shows.
    pub(super) fn draw_on_top(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::Texture,
    ) {
        let Some(buffer) = &self.vertices else {
            return;
        };
        if self.on_top.is_empty() {
            return;
        }
        let format = target.format().remove_srgb_suffix();
        if self
            .always_on_top
            .as_ref()
            .is_none_or(|(f, _)| *f != format)
        {
            let pipeline =
                pipeline::always_on_top(device, format, &self.camera_layout, &self.image_layout);
            self.always_on_top = Some((format, pipeline));
        }
        let Some((_, pipeline)) = &self.always_on_top else {
            return;
        };
        let view = target.create_view(&wgpu::TextureViewDescriptor {
            format: Some(format),
            ..Default::default()
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("rbxview gui space on top"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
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
        pass.set_bind_group(0, &self.camera_bind_group, &[]);
        pass.set_vertex_buffer(0, buffer.slice(..));
        for (canvas, range) in &self.on_top {
            if let Some(canvas) = self.canvases.get(*canvas) {
                pass.set_bind_group(1, &canvas.bind_group, &[]);
                pass.draw(range.clone(), 0..1);
            }
        }
    }

    /// Every quad, depth-tested ones first. `AlwaysOnTop` is a paint order as
    /// much as a depth mode: a canvas that ignores the depth buffer still has
    /// to land over one that does not.
    #[allow(clippy::type_complexity)]
    fn build(
        &self,
        eye: Vec3,
        scale: quad::PixelScale,
    ) -> (Vec<VertexRaw>, Vec<(usize, bool, Range<u32>)>) {
        let mut vertices = Vec::new();
        let mut runs = Vec::new();
        for always_on_top in [false, true] {
            for item in self
                .items
                .iter()
                .filter(|item| item.always_on_top == always_on_top)
            {
                if !quad::within(&item.anchor, eye, item.max_distance) {
                    continue;
                }
                let start = vertices.len() as u32;
                quad::vertices(
                    quad::corners(&item.anchor, eye, scale),
                    item.light,
                    &mut vertices,
                );
                runs.push((item.canvas, always_on_top, start..vertices.len() as u32));
            }
        }
        (vertices, runs)
    }

    fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, vertices: &[VertexRaw]) {
        if vertices.is_empty() {
            return;
        }
        if vertices.len() > self.vertex_capacity {
            self.vertex_capacity = vertices.len();
            self.vertices = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("rbxview gui space vertices"),
                size: (self.vertex_capacity * std::mem::size_of::<VertexRaw>())
                    as wgpu::BufferAddress,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        if let Some(buffer) = &self.vertices {
            queue.write_buffer(buffer, 0, bytemuck::cast_slice(vertices));
        }
    }

    fn bind(
        &self,
        device: &wgpu::Device,
        texture: &wgpu::Texture,
        sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rbxview gui canvas"),
            layout: &self.image_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        })
    }
}

/// Paints one container's laid-out tree, made at `layout` pixels, scaled
/// into a texture `size` pixels across, with `shared`, or with a painter of
/// its own, handed back, when the tree has particles to paint again every
/// frame.
///
/// Submitted on the spot rather than folded into the frame encoder: the canvas
/// is a one-off, and `Renderer::new` has no encoder of its own to borrow.
#[allow(clippy::type_complexity)]
fn bake(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    (shared, viewport_layout, converter): (
        &mut Painter,
        &wgpu::BindGroupLayout,
        &mut Option<Converter>,
    ),
    (atlas, fonts): (&mut Atlas, &mut Typesetter),
    elements: &[GuiElement],
    (layout, size): Sizes,
) -> (Twin, Option<(Painter, Sizes)>) {
    // Painted in encoded space so the tree composites onto itself exactly as
    // the screen overlay does; the bytes that land are still the sRGB
    // encoding this format promises, so the in-world pass sampling the canvas
    // decodes them as before (see `twin`).
    let twin = Twin::new(device, "rbxview gui canvas", size, CANVAS_FORMAT);
    let view = twin.paint_view();

    let mut own = elements
        .iter()
        .any(|element| !element.particles.is_empty())
        .then(|| {
            Painter::new(
                device,
                queue,
                CANVAS_FORMAT,
                viewport_layout,
                &atlas.image_layout,
            )
        });
    let painter = own.as_mut().unwrap_or(shared);
    painter.prepare(device, queue, elements, atlas.slot_of(), layout, fonts);
    atlas.sync_glyphs(device, queue, &mut fonts.atlas);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("rbxview gui canvas"),
    });
    // Cleared to fully transparent, not to a colour: anything the tree leaves
    // uncovered must show the scene behind the canvas.
    painter.draw_scaled(
        &mut encoder,
        &view,
        wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
        atlas.groups(),
        (layout, size),
    );
    twin.finish(device, &mut encoder, converter);
    queue.submit(std::iter::once(encoder.finish()));
    (twin, own.map(|painter| (painter, (layout, size))))
}
