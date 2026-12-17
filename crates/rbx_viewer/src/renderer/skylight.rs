//! The sky grid on the GPU: [`crate::lighting::skylight`]'s two channels as a
//! 3D texture, kept centred on the camera and current with the parts.
//!
//! The texture never changes size, so the bind groups pointing at it never go
//! stale; only its contents and where it sits move.

use std::collections::HashMap;

use glam::Vec3;

use crate::lighting::skylight::{self, Blocker, Occupancy, DIMS};
use crate::scene::{Part, PartId, Scene};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg8Unorm;

/// How far the camera may wander from the grid's middle before it is moved:
/// a quarter of its width, and a third of its height.
const RECENTRE: Vec3 = Vec3::new(128.0, 64.0, 128.0);

/// Below this the lamp has turned enough that the old sun channel is off.
const LAMP_TURNED: f32 = 0.9995;

/// Frames a part edit waits before the grid is refilled for it. A fill costs
/// some 20 ms around a busy camera (a 14k-part city), so a part being dragged
/// refills it a few times a second rather than every frame.
const EDIT_REFILL_FRAMES: u32 = 8;

pub(super) struct SkyGrid {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    blockers: HashMap<PartId, Blocker>,
    /// The grid's corner and the lamp it was last filled for, `None` before
    /// the first fill.
    placed: Option<(Vec3, Vec3)>,
    /// Set by a part edit: the grid is refilled where it stands once
    /// [`EDIT_REFILL_FRAMES`] have gone by since the last fill.
    stale: bool,
    since_fill: u32,
}

impl SkyGrid {
    pub(super) fn new(device: &wgpu::Device, scene: &Scene) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rbxview sky grid"),
            size: wgpu::Extent3d {
                width: DIMS[0] as u32,
                height: DIMS[1] as u32,
                depth_or_array_layers: DIMS[2] as u32,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut grid = SkyGrid {
            texture,
            view,
            blockers: HashMap::new(),
            placed: None,
            stale: false,
            since_fill: 0,
        };
        grid.rebuild(scene);
        grid
    }

    pub(super) fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    pub(super) fn rebuild(&mut self, scene: &Scene) {
        self.blockers = scene
            .parts()
            .iter()
            .filter_map(|part| Some((part.id, blocker(part)?)))
            .collect();
        // A new scene is filled for on its first frame, not after the wait
        // an edit gets.
        self.placed = None;
    }

    pub(super) fn sync(&mut self, part: &Part) {
        let changed = match blocker(part) {
            Some(blocker) => self.blockers.insert(part.id, blocker) != Some(blocker),
            None => self.blockers.remove(&part.id).is_some(),
        };
        self.stale |= changed;
    }

    pub(super) fn remove(&mut self, id: PartId) {
        self.stale |= self.blockers.remove(&id).is_some();
    }

    /// Moves and refills the grid if the camera at `eye` has left its middle,
    /// a part changed, or the lamp `toward` points at has turned, then
    /// answers what the lighting uniform carries for it: the corner, and one
    /// over the extent.
    pub(super) fn update(&mut self, queue: &wgpu::Queue, eye: Vec3, toward: Vec3) -> [[f32; 4]; 2] {
        let toward = toward.normalize_or(Vec3::Y);
        self.since_fill = self.since_fill.saturating_add(1);
        let origin = match self.placed {
            Some((origin, lamp)) if centred(origin, eye) => {
                let edited = self.stale && self.since_fill >= EDIT_REFILL_FRAMES;
                if edited || lamp.dot(toward) < LAMP_TURNED {
                    self.fill(queue, origin, toward)
                } else {
                    origin
                }
            }
            _ => self.fill(queue, skylight::origin_for(eye), toward),
        };
        let extent = skylight::extent();
        [
            [origin.x, origin.y, origin.z, 1.0],
            [1.0 / extent.x, 1.0 / extent.y, 1.0 / extent.z, 0.0],
        ]
    }

    fn fill(&mut self, queue: &wgpu::Queue, origin: Vec3, toward: Vec3) -> Vec3 {
        let extent = skylight::extent();
        let max = origin + extent;
        let occupancy = Occupancy::build(
            origin,
            self.blockers
                .values()
                .filter(|blocker| blocker.overlaps_box(origin, max)),
        );
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &skylight::texels(&occupancy, toward),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(2 * DIMS[0] as u32),
                rows_per_image: Some(DIMS[1] as u32),
            },
            self.texture.size(),
        );
        self.placed = Some((origin, toward));
        self.stale = false;
        self.since_fill = 0;
        origin
    }
}

/// Whether a grid at `origin` still has the camera at `eye` near its middle.
fn centred(origin: Vec3, eye: Vec3) -> bool {
    ((origin + skylight::extent() * 0.5) - eye)
        .abs()
        .cmple(RECENTRE)
        .all()
}

/// What `part` blocks, if anything: a part that does not cast a shadow lets
/// the sky through too. A `MeshPart`'s box stands in for its mesh.
fn blocker(part: &Part) -> Option<Blocker> {
    if !part.blocks_light() {
        return None;
    }
    let placement = part.placement();
    Blocker::new(placement.model, placement.size, part.alpha)
}
