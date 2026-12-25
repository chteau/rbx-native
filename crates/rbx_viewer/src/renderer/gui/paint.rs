//! Painting a resolved GUI tree onto *a* target of *a* pixel size.
//!
//! The screen overlay and a `BillboardGui`/`SurfaceGui` canvas differ only in
//! those two arguments and in whether the target is loaded or cleared first,
//! so both go through this one painter rather than through two copies of the
//! same quad build and the same render pass.

use std::collections::HashMap;

use rbx_assets::AssetRef;

use super::atlas::Slot;
use super::backdrop::Blurs;
use super::gradient::Table;
use super::particles::{Layer, Sims};
use super::pipeline::{self, encoded_view, VertexRaw, ViewportRaw};
use super::quads::{self, Run, Scissor};
use super::text::Typesetter;
use crate::scene::GuiElement;

pub(super) struct Painter {
    pipeline: wgpu::RenderPipeline,
    viewport_buffer: wgpu::Buffer,
    viewport_bind_group: wgpu::BindGroup,
    vertices: Option<wgpu::Buffer>,
    /// Grown, never shrunk, same reasoning as `renderer::trail::Trails`.
    vertex_capacity: usize,
    runs: Vec<Run>,
    /// Bind group 2: the `UIGradient` ramps the last build baked.
    gradients: Table,
    /// The `ParticleEmitter2D`s the runs mark, refilled every frame.
    particles: Layer,
    /// What draws a `UIBlur`, for the painters that honour one.
    blurs: Option<Blurs>,
}

impl Painter {
    pub(super) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        viewport_layout: &wgpu::BindGroupLayout,
        image_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        let gradients = Table::new(device, queue);
        let viewport_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rbxview gui viewport"),
            size: std::mem::size_of::<ViewportRaw>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let viewport_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rbxview gui viewport"),
            layout: viewport_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: viewport_buffer.as_entire_binding(),
            }],
        });

        Painter {
            pipeline: pipeline::create_pipeline(
                device,
                // Not `format` itself: the pass is attached through a
                // non-sRGB view of it so the blend happens on encoded values
                // (see `pipeline::encoded`).
                pipeline::encoded(format),
                viewport_layout,
                image_layout,
                &gradients.layout,
            ),
            viewport_buffer,
            viewport_bind_group,
            vertices: None,
            vertex_capacity: 0,
            runs: Vec::new(),
            gradients,
            particles: Layer::new(
                device,
                pipeline::encoded(format),
                viewport_layout,
                image_layout,
            ),
            blurs: None,
        }
    }

    /// Whether the last [`Painter::prepare`] has any `ParticleEmitter2D`.
    pub(super) fn has_particles(&self) -> bool {
        self.runs.iter().any(|run| run.particles.is_some())
    }

    /// Steps the emitters the last [`Painter::prepare`] laid out and uploads
    /// their particles for the next [`Painter::draw`]. Once a frame, outside
    /// any render pass.
    pub(super) fn animate(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        sims: &mut Sims,
        atlas: &super::atlas::Atlas,
    ) {
        let slots: Vec<_> = self
            .runs
            .iter()
            .filter_map(|run| run.particles.as_deref().cloned())
            .collect();
        let built = sims.build(&slots, atlas.slot_of(), atlas.upload_of());
        self.particles.upload(device, queue, built, atlas);
    }

    /// Turns `elements` into the quads a target of `size` pixels wants, and
    /// uploads them. Must not run inside a render pass: it writes the very
    /// buffers [`Painter::draw`] reads.
    ///
    /// The glyphs the text quads sample land in `fonts`' atlas, which the
    /// caller uploads afterwards (see `Atlas::sync_glyphs`).
    pub(super) fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        elements: &[GuiElement],
        slot_of: &HashMap<AssetRef, Slot>,
        size: (u32, u32),
        fonts: &mut Typesetter,
    ) {
        queue.write_buffer(
            &self.viewport_buffer,
            0,
            bytemuck::bytes_of(&ViewportRaw::whole(size)),
        );

        let (vertices, runs, rows) = quads::build(elements, slot_of, size, fonts);
        self.runs = runs;
        self.gradients.upload(device, queue, &rows);
        if vertices.is_empty() {
            return;
        }
        if vertices.len() > self.vertex_capacity {
            self.vertex_capacity = vertices.len();
            self.vertices = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("rbxview gui vertices"),
                size: (self.vertex_capacity * std::mem::size_of::<VertexRaw>())
                    as wgpu::BufferAddress,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        if let Some(buffer) = &self.vertices {
            queue.write_buffer(buffer, 0, bytemuck::cast_slice(&vertices));
        }
    }

    /// Points the next draw at `raster`'s region of a `layout`-pixel layout,
    /// shaded `raster.scale` target pixels per layout pixel, in place of the
    /// whole layout [`Painter::prepare`] set. Outside any render pass.
    pub(super) fn set_view(
        &self,
        queue: &wgpu::Queue,
        raster: &super::GuiRaster,
        layout: (u32, u32),
    ) {
        let [x, y, w, h] = raster.region;
        let viewport = match (x, y, w, h) == (0, 0, layout.0, layout.1) && raster.scale == 1.0 {
            true => ViewportRaw::whole(layout),
            false => ViewportRaw {
                size: [w as f32, h as f32],
                origin: [x as f32, y as f32],
                scale: raster.scale,
                padding: [0.0; 3],
            },
        };
        queue.write_buffer(&self.viewport_buffer, 0, bytemuck::bytes_of(&viewport));
    }

    /// Lets this painter draw `UIBlur`s, which the screen overlay and the UI
    /// Editor's canvas do and a `BillboardGui`/`SurfaceGui` canvas or a
    /// `CanvasGroup`'s bake never do (Studio: no effect on either).
    pub(super) fn with_backdrops(mut self, blurs: Blurs) -> Self {
        self.blurs = Some(blurs);
        self
    }

    /// Draws whatever [`Painter::prepare`] last built over `target`. `load`
    /// is what separates the two callers: the screen overlay composites over
    /// a finished frame, a canvas starts from nothing.
    ///
    /// The pass is begun even with nothing to draw, so that a `load` of
    /// `Clear` still leaves the target defined.
    pub(super) fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        load: wgpu::LoadOp<wgpu::Color>,
        textures: &[wgpu::BindGroup],
        size: (u32, u32),
    ) {
        self.draw_scaled(encoder, target, load, textures, (size, size));
    }

    /// [`Painter::draw`] for a layout made at `sizes.0` pixels onto a target
    /// `sizes.1` pixels across, what a canvas baked smaller than its
    /// `CanvasSize` is painted with (see [`Painter::draw_over`]).
    pub(super) fn draw_scaled(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        load: wgpu::LoadOp<wgpu::Color>,
        textures: &[wgpu::BindGroup],
        (layout, size): ((u32, u32), (u32, u32)),
    ) {
        let mapping = Mapping::stretch(layout, size);
        self.paint(encoder, (target, None), load, textures, &mapping);
    }

    /// [`Painter::draw`] onto the texture itself, which a `UIBlur` has to
    /// copy from, through `mapping`: a layout drawn whole onto a target of
    /// another size (a screen emulated in a smaller view), or a canvas's
    /// region at its zoom. The vertices need nothing: the viewport uniform
    /// ([`Painter::prepare`], [`Painter::set_view`]) maps the layout onto the
    /// target. The clip rectangles are in the layout's pixels, and are taken
    /// to the target's here.
    pub(super) fn draw_over(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::Texture,
        load: wgpu::LoadOp<wgpu::Color>,
        textures: &[wgpu::BindGroup],
        mapping: Mapping,
    ) {
        let readable = match &mut self.blurs {
            Some(blurs) if blurs.can_read(target) => {
                blurs.fit(device, mapping.target);
                Some(target)
            }
            _ => None,
        };
        let view = encoded_view(target);
        self.paint(encoder, (&view, readable), load, textures, &mapping);
    }

    /// One pass over the runs, ended and begun again around each `UIBlur`,
    /// whose blur needs everything before it finished. Without `readable`
    /// a `UIBlur` draws nothing.
    fn paint(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        (target, readable): (&wgpu::TextureView, Option<&wgpu::Texture>),
        mut load: wgpu::LoadOp<wgpu::Color>,
        textures: &[wgpu::BindGroup],
        mapping: &Mapping,
    ) {
        let size = mapping.target;
        let mut runs = self.runs.iter().peekable();
        let mut emitter = 0;
        let mut backdrop = None;
        loop {
            let mut pass = begin(encoder, target, load);
            load = wgpu::LoadOp::Load;
            // Particles alone (an emitter on a frame with no background) leave
            // no static vertices, and nothing of their own to bind.
            let bind = |pass: &mut wgpu::RenderPass<'_>| {
                if let Some(buffer) = &self.vertices {
                    pass.set_pipeline(&self.pipeline);
                    pass.set_bind_group(0, &self.viewport_bind_group, &[]);
                    pass.set_bind_group(2, self.gradients.bind_group(), &[]);
                    pass.set_vertex_buffer(0, buffer.slice(..));
                }
            };
            bind(&mut pass);
            while let Some(run) = runs.next_if(|run| run.backdrop.is_none() || backdrop.is_some()) {
                let group = match backdrop.take() {
                    Some(blurred) => blurred,
                    None => match textures.get(run.texture) {
                        Some(group) => group,
                        None => continue,
                    },
                };
                match run.scissor.map(|scissor| mapping.scissor(scissor)) {
                    Some(Some(scissor)) => {
                        pass.set_scissor_rect(scissor.x, scissor.y, scissor.width, scissor.height)
                    }
                    // Clipped to outside the region drawn: nothing of it shows,
                    // but an emitter still counts towards the next one's index.
                    Some(None) => {
                        emitter += usize::from(run.particles.is_some());
                        continue;
                    }
                    // Back to the whole target: a scissor set for one run would
                    // otherwise still be in force for the next.
                    None => pass.set_scissor_rect(0, 0, size.0, size.1),
                }
                if run.particles.is_some() {
                    let drew = self.particles.draw(
                        &mut pass,
                        emitter,
                        &self.viewport_bind_group,
                        textures,
                    );
                    emitter += 1;
                    if drew {
                        bind(&mut pass);
                    }
                    continue;
                }
                if self.vertices.is_some() && !run.range.is_empty() {
                    pass.set_bind_group(1, group, &[]);
                    pass.draw(run.range.clone(), 0..1);
                }
            }
            drop(pass);
            // The next run is a `UIBlur` (or there is none): blur what the
            // pass just finished, then draw it in the next one.
            let Some(run) = runs.peek() else {
                return;
            };
            let blurred = match (&self.blurs, readable, run.backdrop) {
                (Some(blurs), Some(texture), Some(mut wanted)) => {
                    match mapping.scissor(wanted.region) {
                        Some(region) => {
                            wanted.region = region;
                            blurs.blur(encoder, texture, wanted)
                        }
                        None => None,
                    }
                }
                _ => None,
            };
            match blurred {
                Some(group) => backdrop = Some(group),
                None => {
                    runs.next();
                }
            }
        }
    }
}

fn begin<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("rbxview gui"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

/// How a layout's pixels land on the target: layout pixel `p` is target
/// pixel `(p - origin) * scale`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Mapping {
    origin: [f64; 2],
    scale: [f64; 2],
    pub(super) target: (u32, u32),
}

impl Mapping {
    /// A whole `layout` stretched over a `target`-pixel target.
    pub(super) fn stretch(layout: (u32, u32), target: (u32, u32)) -> Self {
        let scale = |to: u32, from: u32| to as f64 / from.max(1) as f64;
        Mapping {
            origin: [0.0; 2],
            scale: [scale(target.0, layout.0), scale(target.1, layout.1)],
            target,
        }
    }

    /// A canvas's `raster` region, see [`super::GuiRaster`].
    pub(super) fn raster(raster: &super::GuiRaster) -> Self {
        let [x, y, ..] = raster.region;
        let scale = f64::from(raster.scale);
        Mapping {
            origin: [f64::from(x), f64::from(y)],
            scale: [scale; 2],
            target: raster.target(),
        }
    }

    /// `scissor`, cut in the layout's pixels, on the target: moved and
    /// scaled, widened outwards to whole pixels so no clipped edge loses a
    /// row, and kept inside the target, which wgpu requires of a scissor.
    /// `None` when none of it is on the target.
    pub(super) fn scissor(&self, scissor: Scissor) -> Option<Scissor> {
        let on =
            |value: u32, axis: usize| (f64::from(value) - self.origin[axis]) * self.scale[axis];
        let (width, height) = self.target;
        let x0 = (on(scissor.x, 0).floor().max(0.0) as u32).min(width);
        let y0 = (on(scissor.y, 1).floor().max(0.0) as u32).min(height);
        let x1 = (on(scissor.x + scissor.width, 0).ceil().max(0.0) as u32).min(width);
        let y1 = (on(scissor.y + scissor.height, 1).ceil().max(0.0) as u32).min(height);
        (x1 > x0 && y1 > y0).then(|| Scissor {
            x: x0,
            y: y0,
            width: x1 - x0,
            height: y1 - y0,
        })
    }
}

#[cfg(test)]
pub(super) mod tests;
