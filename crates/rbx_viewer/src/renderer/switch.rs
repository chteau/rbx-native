//! Moving a built renderer to another graphics quality level.
//!
//! Nothing in a scene depends on the level: the meshes, the instance buffers and
//! the decoded images are all the same whatever it is. So a switch re-views and
//! rebinds rather than rebuilding, the texture cap becomes a `base_mip_level`
//! (see `texture::Uploaded`), anisotropy a fresh sampler, the shadow map one
//! reallocated depth texture, and the rest of the table lands in the uniforms the
//! next frame writes anyway.

use super::lean::Look;
use super::pipeline::{self, Shared, Target};
use super::{filemesh, lighting, post, shadow, Renderer};
use crate::quality::QualityProfile;

/// One look's worth of surface pipelines, out of use.
pub(super) struct Surfaces {
    target: Target,
    shapes: [wgpu::RenderPipeline; 3],
    filemesh: [filemesh::Pipelines; 2],
    terrain: [wgpu::RenderPipeline; 2],
    decals: [wgpu::RenderPipeline; 2],
}

impl Renderer {
    /// Draws every following frame at `quality`.
    ///
    /// Costs a handful of bind groups and, where the level changes the sample
    /// count, the surface pipelines; nothing is decoded, uploaded or re-batched.
    /// Setting the level it is already at still does the work, so callers that
    /// step levels should compare first.
    pub(crate) fn set_quality(&mut self, device: &wgpu::Device, quality: &QualityProfile) {
        self.quality = *quality;

        self.materials
            .set_quality(device, &self.material_layout, quality);
        self.textured.set_quality(device, quality);
        self.filemesh.set_quality(device, quality);
        self.terrain.grass.set_quality(quality);
        if let Some(sky) = &mut self.sky {
            sky.set_quality(device, quality);
        }
        if let Some(bodies) = &mut self.bodies {
            bodies.set_quality(device, quality);
        }
        // Before the rebind below, which is what publishes the new views.
        self.env.set_quality(device, quality);
        self.shadows.set_quality(device, quality);
        self.cap_lights(device, quality);

        let samples = self.post.set_quality(device, quality);
        if samples != self.target.samples {
            self.target = Target {
                format: post::HDR_FORMAT,
                samples,
                look: self.look(),
            };
            self.other_look = None;
            self.rebuild_pipelines(device);
        }
        self.follow_look(device);
        self.rebind_frames(device);
    }

    /// What the surfaces are to be drawn with, by the level and the scene.
    fn look(&self) -> Look {
        Look::new(self.quality.lean, self.cutouts)
    }

    /// Moves the surface pipelines to the look the frame wants, where the
    /// level or an edit changed it. The set left behind is kept: Automatic
    /// may cross the last lean level more than once, on the very machines
    /// slowest to compile a set again.
    pub(super) fn follow_look(&mut self, device: &wgpu::Device) {
        let look = self.look();
        if look == self.target.look {
            return;
        }
        let left = self.surfaces();
        self.target.look = look;
        match self.other_look.take() {
            Some(kept) if kept.target == self.target => self.use_surfaces(kept),
            _ => self.build_surfaces(device),
        }
        self.other_look = Some(left);
    }

    fn surfaces(&self) -> Surfaces {
        Surfaces {
            target: self.target,
            shapes: [&self.opaque, &self.blended, &self.inside].map(Clone::clone),
            filemesh: self.filemesh.pipelines(),
            terrain: self.terrain.pipelines(),
            decals: self.textured.pipelines(),
        }
    }

    fn use_surfaces(&mut self, surfaces: Surfaces) {
        [self.opaque, self.blended, self.inside] = surfaces.shapes;
        self.filemesh.use_pipelines(surfaces.filemesh);
        self.terrain.use_pipelines(surfaces.terrain);
        self.textured.use_pipelines(surfaces.decals);
    }

    /// Rebuilds every pipeline that draws into the HDR target, which is the whole
    /// cost of crossing the level where multisampling starts.
    ///
    /// Both counts are not cached: a second set of nine pipelines doubles what
    /// opening a place compiles, to save a switch that happens at most once or
    /// twice a session.
    fn rebuild_pipelines(&mut self, device: &wgpu::Device) {
        self.build_surfaces(device);
        let target = self.target;
        if let Some(sky) = &mut self.sky {
            sky.set_target(device, target, &self.frame_layout);
        }
        if let Some(stars) = &mut self.stars {
            stars.set_target(device, target, &self.frame_layout);
        }
        if let Some(bodies) = &mut self.bodies {
            bodies.set_target(device, target, &self.frame_layout);
        }
        self.expect_sky_again(device);
        self.highlights
            .set_target(device, target, &self.frame_layout);
        self.cues.set_target(device, target, &self.frame_layout);
        self.preview = super::preview::Preview::new(device, target, &self.frame_layout);
        self.selection.set_target(device, target);
        self.hover.set_target(device, target);
        self.draggers.set_target(device, target, &self.frame_layout);
        self.particles.set_target(device, target);
        self.beams.set_target(device, target);
        self.trails.set_target(device, target);
        self.gui.set_target(device, target);
    }

    /// The pipelines the place's own surfaces draw through, the only ones a
    /// [`Look`] changes.
    fn build_surfaces(&mut self, device: &wgpu::Device) {
        let target = self.target;
        let (opaque, blended) = pipeline::shape_pipelines(
            device,
            target,
            &self.frame_layout,
            &self.material_layout,
            true,
        );
        self.opaque = opaque;
        self.blended = blended;
        self.inside =
            pipeline::inside_pipeline(device, target, &self.frame_layout, &self.material_layout);
        self.textured.set_target(device, target, &self.frame_layout);
        self.filemesh
            .set_target(device, target, (&self.frame_layout, &self.material_layout));
        self.terrain
            .set_target(device, target, (&self.frame_layout, &self.material_layout));
    }

    /// Rewrites the local light buffer where the level allows a different number
    /// of them. A light the level does not allow is not uploaded at all, so it
    /// costs neither memory nor a loop step in the shader.
    fn cap_lights(&mut self, device: &wgpu::Device, quality: &QualityProfile) {
        let allowed = self.all_lights.len().min(quality.local_lights_max);
        if allowed == self.lights {
            return;
        }

        self.lights_buffer = lighting::local_lights_buffer(device, &self.all_lights[..allowed]);
        // Sized to match: `Renderer::draw` rewrites its contents every frame,
        // but the buffer itself has to exist at the new length before then.
        self.light_shadows_buffer = shadow::local::buffer(device, allowed);
        self.lights = allowed;
        self.shown = self.all_lights[..allowed].to_vec();
        self.shadows.forget_points();
    }

    /// Rebuilds bind group 0 for every pass that has one: the probe's view, the
    /// shadow map and the light buffer have all just been replaced (or may
    /// have been, after a scene rebuild, see `renderer::rebuild`), and a bind
    /// group is immutable once created.
    pub(super) fn rebind_frames(&mut self, device: &wgpu::Device) {
        let shared = Shared {
            lighting: &self.lighting_buffer,
            lights: &self.lights_buffer,
            env: &self.env,
            shadow_map: self.shadows.view(),
            shadow_sampler: self.shadows.sampler(),
            local_shadow_map: self.shadows.local_view(),
            light_shadows: &self.light_shadows_buffer,
            point_shadow_map: self.shadows.point_view(),
            point_faces: self.shadows.point_faces(),
            refraction: self.post.refraction(),
            sky_grid: self.sky_grid.view(),
        };

        self.frame.rebind(device, &self.frame_layout, shared);
        if let Some(sky) = &mut self.sky {
            sky.camera.rebind(device, &self.frame_layout, shared);
        }
        if let Some(stars) = &mut self.stars {
            stars.camera.rebind(device, &self.frame_layout, shared);
        }
        if let Some(bodies) = &mut self.bodies {
            bodies.camera.rebind(device, &self.frame_layout, shared);
        }
    }
}
