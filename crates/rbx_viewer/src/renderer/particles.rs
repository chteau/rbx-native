//! GPU presentation of `crate::scene::particles`: one CPU [`Simulation`] per
//! emitter, advanced with wall-clock `dt` and drawn as camera-facing billboards
//! in their own pass, after opaque geometry and depth-tested against it.
//!
//! The pipeline, shader and vertex layouts live in [`pipeline`]; this file is
//! the emitter bookkeeping and the per-frame simulate/sort/upload/draw.

mod patch;
mod pipeline;

use std::collections::HashMap;
use web_time::Instant;

use glam::{Mat4, Vec3};
use rbx_assets::AssetRef;
use rbx_dom::Ref;

use super::cull::MainCull;
use super::pipeline::Target;
use super::post::Targets;
use super::rebuild::untried;
use super::texture;
use crate::assets::Image;
use crate::gpu::BufferInit;
use crate::load::Answered;
use crate::quality::QualityProfile;
use crate::scene::{Emitter, Simulation};
use bytemuck::Zeroable;
use pipeline::{CameraRaw, ParticleRaw, QUAD_CORNERS};

/// `LightInfluence` counts as its square root, 0.5 already over two thirds of
/// the way: filmed on the real client at five values under four lightings, on
/// beams, particles and guis alike.
pub(super) const INFLUENCE_GAMMA: f32 = 0.5;

/// One [`Emitter`]'s live GPU state: its own simulation, and which uploaded
/// image it draws through.
struct Live {
    emitter: Emitter,
    simulation: Simulation,
    /// `None` while its image is on its way: it runs unseen until then, so a
    /// burst asked for before the image landed is not lost.
    texture: Option<usize>,
    layers: LayerKey,
}

impl Live {
    /// Its simulation, for the same emitter as `now` has it.
    fn carried_on(mut self, now: &Emitter) -> Simulation {
        if self.emitter != *now {
            self.simulation.changed(&self.emitter);
        }
        self.simulation
    }
}

/// The texture slots of an emitter's detail and warp images, `None` where
/// it has no such layer (or its image failed). Which group-2 bind group its
/// particles draw through.
type LayerKey = (Option<usize>, Option<usize>);

/// `emitter`'s [`LayerKey`], each image looked up through `slot`.
fn layer_key(emitter: &Emitter, slot: impl Fn(&AssetRef) -> Option<usize>) -> LayerKey {
    let Some(layers) = emitter.layers.as_deref() else {
        return (None, None);
    };
    let of = |layer: &Option<crate::scene::ParticleLayer>| {
        layer.as_ref().and_then(|layer| slot(&layer.texture))
    };
    (of(&layers.detail), of(&layers.warp))
}

/// One distinct texture's upload, kept alive beside the bind group that views
/// it (see [`texture::Uploaded`]).
struct Slot {
    bind_group: wgpu::BindGroup,
    #[allow(dead_code)]
    uploaded: texture::Uploaded,
}

/// One particle already placed in the sorted draw order, with the texture slot
/// its run belongs to.
struct Item {
    texture: usize,
    layers: LayerKey,
    distance: f32,
    raw: ParticleRaw,
}

pub(super) struct Particles {
    pipeline: wgpu::RenderPipeline,
    camera_layout: wgpu::BindGroupLayout,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    image_layout: wgpu::BindGroupLayout,
    layers_layout: wgpu::BindGroupLayout,
    /// Wraps, as the layers scroll through their images.
    layer_sampler: wgpu::Sampler,
    /// The 1x1 white an emitter without a detail or warp image binds instead.
    blank: texture::Uploaded,
    /// One group-2 bind group per pair of layer images in use.
    layer_sets: HashMap<LayerKey, wgpu::BindGroup>,
    /// The quality's `texture_max_size`, which layer views are cut at.
    max_size: u32,
    textures: Vec<Slot>,
    live: Vec<Live>,
    /// Whether the quality profile draws particles at all, `false` keeps
    /// `live` empty, [`Particles::replace`] included. Re-read from the
    /// profile by every [`Particles::rebuild`], so a level switched between
    /// two scenes takes.
    enabled: bool,
    /// What [`Particles::rebuild`] learned about every texture it was asked
    /// for: `Some(slot)` uploaded into `textures`, `None` tried and failed. A
    /// reference missing here was never attempted, which is the one case
    /// [`Particles::replace`] cannot serve without a download.
    slots: HashMap<AssetRef, Option<usize>>,
    quad: wgpu::Buffer,
    /// Grown, never shrunk: a place whose emitters settle at a smaller steady
    /// state after a burst does not need the buffer downsized again.
    instances: Option<wgpu::Buffer>,
    instance_capacity: usize,
    /// `None` until the first [`Particles::draw`]: that call's `dt` would
    /// otherwise be however long GPU setup took, which is not a simulation
    /// step and would make a `--screenshot` non-deterministic.
    last_tick: Option<Instant>,
}

impl Particles {
    /// Builds the GPU pipeline, uploads every emitter's texture the loader
    /// has decoded and pre-warms each emitter to a steady state, see
    /// [`Particles::rebuild`], which is the whole of the second half.
    ///
    /// An emitter whose texture failed to resolve is dropped outright: there is
    /// no bare fallback for a particle, unlike a `Decal` with no image. One
    /// whose texture has not arrived *yet* is not dropped for good, see
    /// [`Particles::rebuild`].
    pub(super) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: Target,
        emitters: &[Emitter],
        images: &Answered,
        quality: &QualityProfile,
    ) -> Self {
        let camera_layout = pipeline::camera_layout(device);
        let camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rbxview particle camera"),
            size: std::mem::size_of::<CameraRaw>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rbxview particle camera"),
            layout: &camera_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
        });
        let image_layout = texture::layout(device);
        let quad = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("rbxview particle quad"),
            contents: bytemuck::cast_slice(&QUAD_CORNERS),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let layers_layout = texture::layers_layout(device);
        let render_pipeline = pipeline::create_pipeline(
            device,
            target,
            &camera_layout,
            &image_layout,
            &layers_layout,
        );
        let blank = texture::Uploaded::color(
            device,
            queue,
            &Image {
                width: 1,
                height: 1,
                pixels: vec![255; 4],
            },
        );

        let mut particles = Particles {
            pipeline: render_pipeline,
            camera_layout,
            camera_buffer,
            camera_bind_group,
            image_layout,
            // No anisotropy: Studio blurs a squashed layer the way plain
            // trilinear filtering does.
            layer_sampler: texture::sampler(device, wgpu::AddressMode::Repeat, 1),
            layers_layout,
            blank,
            layer_sets: HashMap::new(),
            max_size: quality.texture_max_size,
            textures: Vec::new(),
            live: Vec::new(),
            enabled: quality.particles,
            slots: HashMap::new(),
            quad,
            instances: None,
            instance_capacity: 0,
            last_tick: None,
        };
        particles.rebuild(device, queue, emitters, images, quality);
        particles
    }

    /// Starts every emitter of `emitters` that isn't running yet, pre-warmed,
    /// as at load, keeping the pipeline and every texture this pass ever uploaded: only a
    /// texture no emitter named before is uploaded, and one that was tried
    /// and failed keeps dropping its emitter rather than being asked for again
    /// (see [`Particles::slots`]). A texture the loader has not answered for
    /// yet is left unrecorded, so the rebuild that follows its landing picks
    /// it up. The simulation clock starts over with the
    /// emitters, so the first frame after a rebuild steps by nothing, the
    /// same as the first frame after a load.
    pub(super) fn rebuild(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        emitters: &[Emitter],
        images: &Answered,
        quality: &QualityProfile,
    ) {
        // One already running carries on: a scene is rebuilt for a mesh that
        // landed, too, and a burst in the air can't be asked for again.
        let mut running: HashMap<_, _> = std::mem::take(&mut self.live)
            .into_iter()
            .map(|live| (live.emitter.id(), live))
            .collect();
        self.layer_sets.clear();
        self.max_size = quality.texture_max_size;
        self.last_tick = None;
        self.enabled = quality.particles;
        if !self.enabled || emitters.is_empty() {
            return;
        }

        self.take_images(device, queue, emitters, images, quality);
        self.live = emitters
            .iter()
            .filter_map(|emitter| {
                let texture = self.texture_of(&emitter.texture)?;
                let simulation = match running.remove(&emitter.id()) {
                    Some(live) => live.carried_on(emitter),
                    None => {
                        let mut simulation = Simulation::new(emitter.seed);
                        simulation.prewarm(emitter);
                        simulation
                    }
                };
                Some(Live {
                    emitter: emitter.clone(),
                    simulation,
                    texture,
                    layers: layer_key(emitter, |reference| {
                        self.slots.get(reference).copied().flatten()
                    }),
                })
            })
            .collect();
    }

    /// The slot `reference` was uploaded to, `Some(None)` while the loader
    /// has yet to answer for it, `None` where it failed.
    fn texture_of(&self, reference: &AssetRef) -> Option<Option<usize>> {
        match self.slots.get(reference) {
            Some(tried) => tried.map(Some),
            None => Some(None),
        }
    }

    /// Uploads every image `emitters` name that `images` has an answer for
    /// and this pass has not tried yet.
    fn take_images(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        emitters: &[Emitter],
        images: &Answered,
        quality: &QualityProfile,
    ) {
        let references = untried(&self.slots, texture_refs(emitters));
        if !references.is_empty() {
            let sampler =
                texture::sampler(device, wgpu::AddressMode::ClampToEdge, quality.anisotropy);
            for reference in references {
                // No answer yet: the fetch is still running, and leaving this
                // reference out of `slots` is what brings the emitter back for
                // it on the rebuild that follows its landing (see
                // `renderer::rebuild::untried`). `Some(None)` is the other
                // thing entirely, tried and failed for good.
                let Some(answer) = images.get(&reference) else {
                    continue;
                };
                let slot = answer.as_ref().map(|image| {
                    let uploaded = texture::Uploaded::color(device, queue, image);
                    let bind_group = uploaded.bind(
                        device,
                        &self.image_layout,
                        &sampler,
                        quality.texture_max_size,
                    );
                    self.textures.push(Slot {
                        bind_group,
                        uploaded,
                    });
                    self.textures.len() - 1
                });
                self.slots.insert(reference, slot);
            }
        }
    }

    /// Gives every live emitter's [`LayerKey`] its group-2 bind group, the
    /// first time it is drawn through.
    fn layer_sets(&mut self, device: &wgpu::Device) {
        let keys: Vec<LayerKey> = self.live.iter().map(|live| live.layers).collect();
        for key in keys {
            if !self.layer_sets.contains_key(&key) {
                self.layer_set(device, key);
            }
        }
    }

    fn layer_set(&mut self, device: &wgpu::Device, key: LayerKey) {
        let max_size = self.max_size;
        let view = |slot: Option<usize>| {
            slot.and_then(|slot| self.textures.get(slot))
                .map_or(&self.blank, |slot| &slot.uploaded)
                .view(max_size)
        };
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rbxview particle layers"),
            layout: &self.layers_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view(key.0)),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view(key.1)),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.layer_sampler),
                },
            ],
        });
        self.layer_sets.insert(key, bind_group);
    }

    /// Rebuilds the pipeline for a new sample count, the one thing about the
    /// target a quality change can alter.
    pub(super) fn set_target(&mut self, device: &wgpu::Device, target: Target) {
        self.pipeline = pipeline::create_pipeline(
            device,
            target,
            &self.camera_layout,
            &self.image_layout,
            &self.layers_layout,
        );
    }

    /// Whether anything is drawn at all, every live one moves with the
    /// clock, so a host that only draws on change has to keep drawing.
    pub(super) fn is_live(&self) -> bool {
        !self.live.is_empty()
    }

    /// Advances every emitter by wall-clock `dt`, sorts every alive particle
    /// back-to-front, and draws them in one pass over `targets`'s existing
    /// colour and depth attachments (loaded, not cleared, so this always runs
    /// after the opaque scene pass).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw(
        &mut self,
        queue: &wgpu::Queue,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        eye: Vec3,
        view_projection: Mat4,
        env_light: Vec3,
        depth_scale: f32,
        cull: &MainCull<'_>,
    ) {
        let dt = super::effect_clock::tick(&mut self.last_tick);
        let bursts = take_bursts();
        for live in &mut self.live {
            for (_, burst) in bursts.iter().filter(|(r, _)| *r == live.emitter.id().0) {
                live.simulation.catch_up(&live.emitter);
                match burst {
                    Some(count) => live.simulation.burst(&live.emitter, *count),
                    None => live.simulation.clear(),
                }
            }
            // `TimeScale` is documented as the speed of the whole effect, so
            // it scales the step rather than any one property: 0 freezes it.
            let (center, radius) = live.emitter.reach();
            live.simulation.pass(
                &live.emitter,
                dt * live.emitter.time_scale,
                cull.in_view(center, radius),
            );
        }

        self.layer_sets(device);
        let items = self.collect(eye, env_light);
        self.upload(device, queue, &items);
        queue.write_buffer(
            &self.camera_buffer,
            0,
            bytemuck::bytes_of(&CameraRaw {
                view_projection: view_projection.to_cols_array_2d(),
                eye: eye.to_array(),
                depth_scale,
            }),
        );

        if items.is_empty() {
            return;
        }
        let Some(instances) = &self.instances else {
            return;
        };

        let (view, resolve) = targets.color();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("rbxview particles"),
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
                // `None` is read-only, which lets the same texture be bound for
                // a particle to fade before what it is close to.
                depth_ops: None,
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.camera_bind_group, &[]);
        pass.set_bind_group(3, targets.scene_depth(), &[]);
        pass.set_vertex_buffer(0, self.quad.slice(..));
        pass.set_vertex_buffer(1, instances.slice(..));

        let mut start = 0usize;
        let mut current = (items[0].texture, items[0].layers);
        for (index, item) in items.iter().enumerate() {
            if (item.texture, item.layers) != current {
                self.draw_run(&mut pass, current, start..index);
                start = index;
                current = (item.texture, item.layers);
            }
        }
        self.draw_run(&mut pass, current, start..items.len());
    }

    fn draw_run(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        (texture, layers): (usize, LayerKey),
        range: std::ops::Range<usize>,
    ) {
        let (Some(slot), Some(layers)) = (self.textures.get(texture), self.layer_sets.get(&layers))
        else {
            return;
        };
        pass.set_bind_group(1, &slot.bind_group, &[]);
        pass.set_bind_group(2, layers, &[]);
        pass.draw(0..4, range.start as u32..range.end as u32);
    }

    /// Snapshots every alive particle across every emitter, in back-to-front
    /// order: farthest from the eye first, so nearer particles blend on top.
    /// `env_light` is what the place lights a `LightInfluence` 1 one with.
    fn collect(&self, eye: Vec3, env_light: Vec3) -> Vec<Item> {
        let mut items: Vec<Item> = self
            .live
            .iter()
            .filter(|live| !live.simulation.is_behind())
            .filter_map(|live| Some((live, live.texture?)))
            .flat_map(|(live, texture)| {
                let layers = live.layers;
                let z_offset = live.emitter.z_offset;
                let manner = &live.emitter.manner;
                // `Brightness` and the place's light are the two ends of
                // `LightInfluence`: at 1 the first has no say (Studio 0.750).
                let influence = manner.light_influence.max(0.0).powf(INFLUENCE_GAMMA);
                let light = Vec3::splat(live.emitter.gain)
                    .lerp(env_light, influence)
                    .max(Vec3::ZERO)
                    .powf(0.5);
                let facing = manner.facing as u32 as f32;
                let flipbook = manner.flipbook;
                live.simulation
                    .particles(&live.emitter)
                    .filter_map(move |particle| {
                        if particle.alpha <= 0.0 || particle.extent.min_element() <= 0.0 {
                            return None;
                        }
                        let position = if z_offset != 0.0 {
                            particle.position
                                + (eye - particle.position).normalize_or_zero() * z_offset
                        } else {
                            particle.position
                        };
                        let mut raw = ParticleRaw {
                            position: position.to_array(),
                            extent: particle.extent.to_array(),
                            color: (Vec3::from(particle.color) * light).to_array(),
                            alpha: particle.alpha,
                            rotation: particle.rotation,
                            light_emission: live.emitter.light_emission,
                            facing: particle.velocity.extend(facing).to_array(),
                            ..ParticleRaw::zeroed()
                        };
                        raw.set_layers(&particle.layers);
                        let (frame, next, between) = particle.frames;
                        let ([x, y], [width, height]) = flipbook.cell(frame);
                        let ([next_x, next_y], _) = flipbook.cell(next);
                        raw.cells = [x, y, next_x, next_y];
                        raw.cell = [width, height, between];
                        Some(Item {
                            texture,
                            layers,
                            distance: (position - eye).length_squared(),
                            raw,
                        })
                    })
            })
            .collect();
        items.sort_by(|a, b| b.distance.total_cmp(&a.distance));
        items
    }

    fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, items: &[Item]) {
        if items.is_empty() {
            return;
        }
        if items.len() > self.instance_capacity {
            self.instance_capacity = items.len();
            self.instances = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("rbxview particle instances"),
                size: (self.instance_capacity * std::mem::size_of::<ParticleRaw>())
                    as wgpu::BufferAddress,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        let Some(buffer) = &self.instances else {
            return;
        };
        let raw: Vec<ParticleRaw> = items.iter().map(|item| item.raw).collect();
        queue.write_buffer(buffer, 0, bytemuck::cast_slice(&raw));
    }
}

/// Every distinct texture the given emitters need, in first-seen order, kept
/// stable so re-running the same file draws the same texture-to-slot mapping.
fn texture_refs(emitters: &[Emitter]) -> Vec<AssetRef> {
    let mut seen = Vec::new();
    let images = emitters.iter().flat_map(|emitter| {
        std::iter::once(&emitter.texture)
            .chain(emitter.layers.iter().flat_map(|layers| layers.textures()))
    });
    for image in images {
        if *image != AssetRef::Empty && !seen.contains(image) {
            seen.push(image.clone());
        }
    }
    seen
}

#[cfg(test)]
#[path = "particles/tests.rs"]
mod tests;

thread_local! {
    /// Per thread, as each editor viewport draws on its own.
    static BURSTS: std::cell::RefCell<Vec<(Ref, Option<u32>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// A running game's `ParticleEmitter:Emit(count)` (`Some`) or `Clear()`
/// (`None`), for the next frame drawn on this thread.
pub fn particle_burst(emitter: Ref, burst: Option<u32>) {
    BURSTS.with_borrow_mut(|queue| queue.push((emitter, burst)));
}

fn take_bursts() -> Vec<(Ref, Option<u32>)> {
    BURSTS.with_borrow_mut(std::mem::take)
}
