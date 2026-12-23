//! Following [`crate::scene::Scene::join`]: what landed uploaded and drawn,
//! with every other batch left as it is.

use std::sync::Arc;

use rbx_assets::AssetRef;

use super::{Renderer, World};
use crate::assets::Image;
use crate::scene::{Resolved, SceneJoined};

impl Renderer {
    /// `false` where only a rebuild draws what `joined` holds.
    pub(crate) fn join(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        resolved: &Resolved,
        joined: &SceneJoined,
    ) -> bool {
        self.filemesh.hold_appearances(device, queue, resolved);
        if !joined.reshaped.is_empty() {
            let meshes = &joined.reshaped;
            self.filemesh.reshape(device, resolved, meshes);
            self.shadows.reshape(device, resolved, meshes);
            self.highlights.reshape(device, resolved, meshes);
            self.cues.reshape(device, resolved, meshes);
            self.textured.forget_meshes(meshes);
        }
        for (part, sync) in &joined.parts {
            if !self.sync_part(device, queue, resolved, *part, sync) {
                return false;
            }
        }
        self.refresh_meshes(device, queue, resolved, &joined.posed);
        true
    }

    /// Uploads an image faces are about to be drawn with, see
    /// [`Renderer::sync_face`].
    pub(crate) fn hold_face_image(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        image: (&AssetRef, bool),
        pixels: &Arc<Image>,
    ) {
        self.textured
            .hold(device, queue, image, pixels, &self.quality);
    }

    #[cfg(test)]
    pub(crate) fn paints_face(&self, face: crate::textures::FaceId) -> bool {
        self.textured.holds(face)
    }

    /// The beams, trails, particles and adornments again, around the images
    /// `world` now has for them.
    pub(crate) fn refresh_effects(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world: World<'_>,
    ) {
        let (scene, images, quality) = (world.scene, world.images, self.quality);
        self.beams
            .rebuild(device, queue, &scene.drawn_beams(), images, &quality);
        self.trails
            .rebuild(device, queue, &scene.drawn_trails(), images, &quality);
        let emitters = scene.drawn_particle_emitters();
        self.particles
            .rebuild(device, queue, &emitters, images, &quality);
        self.adornments
            .replace(device, queue, scene.adornments(), images);
    }

    /// Lets go of the mesh batches nothing is drawn with any more.
    pub(crate) fn sweep_meshes(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        self.filemesh.sweep(device, queue);
        self.shadows.sweep();
    }
}
