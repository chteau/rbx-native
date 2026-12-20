//! The sky grid on the GPU: [`crate::lighting::skylight`]'s two channels as a
//! 3D texture, kept centred on the camera and current with the parts, with a
//! third beside them, the share of the voxel-lit local lights each voxel
//! gets ([`crate::lighting::skylight::lamps`]), current with the lights too.
//!
//! 128 by 48 by 128 voxels at four bytes is 3 MiB on the GPU. The CPU keeps
//! the last fill's occupancy and both halves of the texels, 3 MiB more, so a
//! light that moves refills the lamp channel alone.
//!
//! The texture never changes size, so the bind groups pointing at it never go
//! stale; only its contents and where it sits move.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use glam::Vec3;

use crate::lighting::skylight::{self, lamps, Blocker, Occupancy, DIMS};
use crate::lighting::LocalLight;
use crate::scene::{Part, PartId, Scene};

/// r the sky, g the casting lamp, b the local lights; a is unused.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// How far the camera may wander from the grid's middle before it is moved:
/// a quarter of its width, and a third of its height.
const RECENTRE: Vec3 = Vec3::new(128.0, 64.0, 128.0);

/// Below this the lamp has turned enough that the old sun channel is off.
const LAMP_TURNED: f32 = 0.9995;

/// Frames a part or light edit waits before the grid is refilled for it. A
/// fill costs some 20 ms around a busy camera (a 14k-part city), so a part
/// being dragged, or a light a script moves, refills it a few times a second
/// rather than every frame, and off the frame's own thread: in a playtest
/// something always moves, a character at least, and a frame that waited on
/// those refills hitched several times a second.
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
    /// What the last fill found where the grid stands, and its sky and lamp
    /// bytes, two a voxel: what the lamp channel is refilled against.
    occupancy: Option<Occupancy>,
    sky: Vec<u8>,
    /// The voxel-lit lights the lamp channel holds, `None` while it is left
    /// unread (under `Future`) and so open everywhere.
    lights: Option<Vec<LocalLight>>,
    shares: Vec<u8>,
    /// A refill on its own thread, landing on a later frame.
    job: Option<Receiver<Filled>>,
}

/// What a refill worked out for the grid at `origin`, lit from `toward`.
struct Filled {
    origin: Vec3,
    toward: Vec3,
    occupancy: Occupancy,
    sky: Vec<u8>,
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
            occupancy: None,
            sky: Vec::new(),
            lights: None,
            shares: Vec::new(),
            job: None,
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
        self.job = None;
    }

    pub(super) fn sync(&mut self, part: &Part) {
        let new = blocker(part);
        let old = match new {
            Some(blocker) => self.blockers.insert(part.id, blocker),
            None => self.blockers.remove(&part.id),
        };
        if old != new {
            self.stale |= self.inside(old) || self.inside(new);
        }
    }

    pub(super) fn remove(&mut self, id: PartId) {
        let old = self.blockers.remove(&id);
        self.stale |= self.inside(old);
    }

    /// Whether `blocker` reaches into the grid where it stands: one that
    /// doesn't changes no voxel of it, so a part moving out past it costs
    /// no refill.
    fn inside(&self, blocker: Option<Blocker>) -> bool {
        match (blocker, self.placed) {
            (Some(blocker), Some((origin, _))) => {
                blocker.overlaps_box(origin, origin + skylight::extent())
            }
            _ => false,
        }
    }

    /// Moves and refills the grid if the camera at `eye` has left its middle,
    /// a part changed, the lamp `toward` points at has turned, or the
    /// voxel-lit `lights` (`None` under `Future`) changed, then answers what
    /// the lighting uniform carries for it: the corner, and one over the
    /// extent.
    pub(super) fn update(
        &mut self,
        queue: &wgpu::Queue,
        eye: Vec3,
        toward: Vec3,
        lights: Option<&[LocalLight]>,
    ) -> [[f32; 4]; 2] {
        let toward = toward.normalize_or(Vec3::Y);
        self.since_fill = self.since_fill.saturating_add(1);
        let settled = self.since_fill >= EDIT_REFILL_FRAMES;
        let landed = self.land();
        // Placing the grid (the first frame, or the camera leaving its
        // middle) fills it at once, the frame needs it where it looks; a
        // refill where it stands keeps the old one until the new one lands.
        let (origin, filled) = match self.placed {
            Some((origin, lamp)) if centred(origin, eye) => {
                if (self.stale && settled) || lamp.dot(toward) < LAMP_TURNED {
                    (origin, self.refill(origin, toward) || landed)
                } else {
                    (origin, landed)
                }
            }
            _ => {
                let origin = skylight::origin_for(eye);
                self.fill_sky(origin, toward);
                (origin, true)
            }
        };
        let relit = match lights {
            Some(lights) => {
                let changed = self.lights.as_deref() != Some(lights);
                if filled || (changed && (settled || self.lights.is_none())) {
                    self.fill_shares(origin, Some(lights));
                    true
                } else {
                    false
                }
            }
            None if self.lights.is_some() || filled => {
                self.fill_shares(origin, None);
                true
            }
            None => false,
        };
        if filled || relit {
            self.upload(queue);
        }
        let extent = skylight::extent();
        [
            [origin.x, origin.y, origin.z, 1.0],
            [1.0 / extent.x, 1.0 / extent.y, 1.0 / extent.z, 0.0],
        ]
    }

    fn fill_sky(&mut self, origin: Vec3, toward: Vec3) {
        let occupancy = Occupancy::build(origin, &self.overlapping(origin));
        let sky = skylight::texels(&occupancy, toward);
        self.take(Filled {
            origin,
            toward,
            occupancy,
            sky,
        });
        // Whatever was on its way is older than this.
        self.job = None;
        self.stale = false;
    }

    /// Starts a refill of the grid at `origin` on a thread of its own,
    /// unless one is already under way; `true` when it filled here and now
    /// instead, where no thread can be started (the browser build).
    fn refill(&mut self, origin: Vec3, toward: Vec3) -> bool {
        if self.job.is_some() {
            return false;
        }
        let blockers = self.overlapping(origin);
        let (send, job) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("rbxview sky grid".into())
            .spawn(move || {
                let occupancy = Occupancy::build(origin, &blockers);
                let sky = skylight::texels(&occupancy, toward);
                // A grid placed again since has hung up: nothing to do.
                let _ = send.send(Filled {
                    origin,
                    toward,
                    occupancy,
                    sky,
                });
            });
        if spawned.is_err() {
            self.fill_sky(origin, toward);
            return true;
        }
        self.job = Some(job);
        self.stale = false;
        false
    }

    /// Takes a refill that finished since the last frame; `true` if one did.
    fn land(&mut self) -> bool {
        let Some(job) = &self.job else {
            return false;
        };
        match job.try_recv() {
            Ok(filled) => {
                self.job = None;
                self.take(filled);
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.job = None;
                self.stale = true;
                false
            }
        }
    }

    fn take(&mut self, filled: Filled) {
        self.sky = filled.sky;
        self.occupancy = Some(filled.occupancy);
        self.placed = Some((filled.origin, filled.toward));
    }

    /// The blockers that reach into the grid at `origin`.
    fn overlapping(&self, origin: Vec3) -> Vec<Blocker> {
        let max = origin + skylight::extent();
        self.blockers
            .values()
            .filter(|blocker| blocker.overlaps_box(origin, max))
            .copied()
            .collect()
    }

    fn fill_shares(&mut self, origin: Vec3, lights: Option<&[LocalLight]>) {
        let voxels = DIMS[0] * DIMS[1] * DIMS[2];
        self.shares = match (lights, &self.occupancy) {
            (Some(lights), Some(occupancy)) => lamps::texels(occupancy, origin, lights),
            _ => vec![u8::MAX; voxels],
        };
        self.lights = lights.map(<[LocalLight]>::to_vec);
    }

    fn upload(&mut self, queue: &wgpu::Queue) {
        let texels: Vec<u8> = self
            .sky
            .as_chunks::<2>()
            .0
            .iter()
            .zip(&self.shares)
            .flat_map(|(sky, &share)| [sky[0], sky[1], share, 0])
            .collect();
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &texels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * DIMS[0] as u32),
                rows_per_image: Some(DIMS[1] as u32),
            },
            self.texture.size(),
        );
        self.since_fill = 0;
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

#[cfg(test)]
mod tests {
    use glam::Mat4;
    use rbx_reflection::ReflectionDatabase;

    use super::*;

    fn spawn() -> Part {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/tests/TestPlace.rbxl");
        let dom = rbx_binary::deserialize(&std::fs::read(path).expect("fixture")).expect("parses");
        let scene = Scene::from_dom(&dom, &ReflectionDatabase::embedded()).expect("scene");
        *scene
            .parts()
            .iter()
            .find(|part| blocker(part).is_some() && part.placement().size.max_element() < 100.0)
            .expect("a small part that blocks light")
    }

    // A part moving about a few thousand studs off, out past the grid, can
    // change none of its voxels: no refill for it. One moving inside does.
    #[test]
    fn only_a_part_moving_inside_the_grid_refills_it() {
        let Some((device, queue)) = crate::gpu::for_tests() else {
            return;
        };
        let empty = Scene::from_dom(&rbx_dom::WeakDom::new(), &ReflectionDatabase::embedded())
            .expect("scene");
        let mut grid = SkyGrid::new(&device, &empty);
        grid.update(&queue, Vec3::ZERO, Vec3::Y, None);

        let mut far = spawn();
        far.transform = Mat4::from_translation(Vec3::new(5000.0, 0.0, 0.0));
        grid.sync(&far);
        far.transform = Mat4::from_translation(Vec3::new(5000.0, 10.0, 0.0));
        grid.sync(&far);
        grid.remove(far.id);
        assert!(!grid.stale);

        let mut near = far;
        near.transform = Mat4::from_translation(Vec3::new(0.0, 10.0, 0.0));
        grid.sync(&near);
        assert!(grid.stale);
    }

    // A part moved inside the grid is refilled for on a thread of its own:
    // the frame that starts it goes on with the old grid, and a later one
    // takes the new.
    #[test]
    fn a_refill_lands_on_a_later_frame() {
        let Some((device, queue)) = crate::gpu::for_tests() else {
            return;
        };
        let empty = Scene::from_dom(&rbx_dom::WeakDom::new(), &ReflectionDatabase::embedded())
            .expect("scene");
        let mut grid = SkyGrid::new(&device, &empty);
        grid.update(&queue, Vec3::ZERO, Vec3::Y, None);
        let before = grid.sky.clone();

        let mut roof = spawn();
        roof.transform = Mat4::from_translation(Vec3::new(0.0, 20.0, 0.0));
        grid.sync(&roof);
        for _ in 0..EDIT_REFILL_FRAMES {
            grid.update(&queue, Vec3::ZERO, Vec3::Y, None);
        }
        assert!(grid.job.is_some(), "the refill runs off the frame");
        assert_eq!(grid.sky, before, "and the frame keeps the old grid");

        let waited = std::time::Instant::now();
        while grid.job.is_some() && waited.elapsed().as_secs() < 30 {
            std::thread::sleep(std::time::Duration::from_millis(5));
            grid.update(&queue, Vec3::ZERO, Vec3::Y, None);
        }
        assert_ne!(grid.sky, before, "the roof shades the grid once it lands");
    }
}
