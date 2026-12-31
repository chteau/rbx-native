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
//!
//! Only a grid's very first fill runs on the frame's own thread: every later
//! one, for a camera that wandered off, a lamp that turned or a part that
//! moved, runs on a thread of its own while the frame keeps the old grid. A
//! fill costs some 20 ms around a busy camera, which on the render thread
//! was most of a playtest's frame.

use crate::hash::FastMap;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use crate::lighting::skylight::{self, lamps, Blocker, Ground, Occupancy, DIMS};
use crate::lighting::LocalLight;
use crate::scene::terrain::Terrain;
use crate::scene::{Part, PartId, Scene};
use glam::Vec3;
use web_time::Instant;

/// r the sky, g the casting lamp, b the local lights; a is unused.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// How far the camera may wander from where a fresh grid would put it
/// before it is moved: a quarter of its width, and a quarter of its height
/// up or down alike.
const RECENTRE: Vec3 = Vec3::new(128.0, 48.0, 128.0);

/// Below this the lamp has turned enough that the old sun channel is off.
const LAMP_TURNED: f32 = 0.9995;

/// The least time between two refills for edits. A fill costs some 20 ms of
/// a core around a busy camera (a 14k-part city), so parts or lights a
/// script keeps moving refill it twice a second at most, not every frame.
const REFILL_GAP: Duration = Duration::from_millis(500);

/// A part changed again within this of its last change is moving: it is left
/// out of the grid until it has kept still this long. In a playtest
/// something always moves, a character at least, and refilling a 128 by 48
/// by 128 grid for limbs a few voxels across cost a fifth of a core.
const SETTLE: Duration = Duration::from_secs(1);

pub(super) struct SkyGrid {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    blockers: FastMap<PartId, Blocker>,
    /// The ground's chunks, shared with the terrain they are of.
    ground: Vec<Ground>,
    /// The grid's corner and the lamp it was last filled for, `None` before
    /// the first fill.
    placed: Option<(Vec3, Vec3)>,
    /// Set by a part edit: the grid is refilled where it stands once
    /// [`REFILL_GAP`] has gone by since the last fill.
    stale: bool,
    /// Off at the low-end level: an edit no longer refills the grid, which
    /// keeps what it last saw until the camera carries it somewhere else.
    follows_edits: bool,
    last_fill: Option<Instant>,
    /// When the parts changed since the last frame did: one reading of the
    /// clock for all of them.
    changed_at: Option<Instant>,
    /// Parts changed lately, by when they last changed, and whether they
    /// have been changing long enough to be left out of the grid.
    moving: FastMap<PartId, (Instant, bool)>,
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
            blockers: FastMap::default(),
            ground: Vec::new(),
            placed: None,
            stale: false,
            follows_edits: true,
            last_fill: None,
            changed_at: None,
            moving: FastMap::default(),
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

    /// Takes `scene`'s blockers. The grid already filled keeps drawing: a
    /// renderer is rebuilt for a garment or a landed asset as well as for a
    /// new place, and only blockers that really changed refill it, at once
    /// and in the background.
    pub(super) fn rebuild(&mut self, scene: &Scene) {
        let blockers: FastMap<PartId, Blocker> = scene
            .parts()
            .iter()
            .filter_map(|part| Some((part.id, blocker(part)?)))
            .collect();
        let changed = blockers.len() != self.blockers.len()
            || blockers
                .iter()
                .any(|(id, blocker)| !self.left_out(id) && self.blockers.get(id) != Some(blocker));
        self.blockers = blockers;
        self.moving.retain(|id, _| self.blockers.contains_key(id));
        if changed {
            self.stale = true;
            self.last_fill = None;
        }
        self.set_ground(scene.terrain());
    }

    /// Takes the ground as `terrain` has it now. Only a chunk that changed
    /// inside the grid refills it.
    pub(super) fn set_ground(&mut self, terrain: Option<&Terrain>) {
        let ground: Vec<Ground> = terrain
            .map(|terrain| {
                let keys = terrain.grid.chunk_keys();
                keys.filter_map(|key| Some((key, terrain.grid.chunk(key)?.clone())))
                    .collect()
            })
            .unwrap_or_default();
        let same = |a: &Ground, b: &Ground| a.0 == b.0 && std::sync::Arc::ptr_eq(&a.1, &b.1);
        let unchanged = ground.len() == self.ground.len()
            && ground.iter().zip(&self.ground).all(|(a, b)| same(a, b));
        if !unchanged {
            self.stale = true;
        }
        self.ground = ground;
    }

    /// The chunks that reach into the grid at `origin`.
    fn ground_in(&self, origin: Vec3) -> Vec<Ground> {
        let max = origin + skylight::extent();
        let reaches = |key| {
            let (low, high) = skylight::chunk_box(key);
            low.cmplt(max).all() && high.cmpgt(origin).all()
        };
        (self.ground.iter())
            .filter(|(key, _)| reaches(*key))
            .cloned()
            .collect()
    }

    pub(super) fn sync(&mut self, part: &Part) {
        let new = blocker(part);
        let old = match new {
            Some(blocker) => self.blockers.insert(part.id, blocker),
            None => self.blockers.remove(&part.id),
        };
        if old == new {
            return;
        }
        let now = *self.changed_at.get_or_insert_with(Instant::now);
        let was_out = self.left_out(&part.id);
        // Changed again before it settled: it is moving, and leaves the
        // grid with one last refill.
        let out = was_out
            || self
                .moving
                .get(&part.id)
                .is_some_and(|&(at, _)| now.duration_since(at) < SETTLE);
        if !was_out {
            self.stale |= self.inside(old) || self.inside(new);
        }
        self.moving.insert(part.id, (now, out));
    }

    pub(super) fn remove(&mut self, id: PartId) {
        let old = self.blockers.remove(&id);
        if self
            .moving
            .remove(&id)
            .is_none_or(|(_, left_out)| !left_out)
        {
            self.stale |= self.inside(old);
        }
    }

    /// Whether `id` is moving and so left out of the grid.
    fn left_out(&self, id: &PartId) -> bool {
        self.moving.get(id).is_some_and(|&(_, left_out)| left_out)
    }

    /// Lets the parts that have kept still for [`SETTLE`] back into the grid.
    fn settle(&mut self, now: Instant) {
        let mut back = Vec::new();
        self.moving.retain(|id, &mut (at, left_out)| {
            let still = now.duration_since(at) >= SETTLE;
            if still && left_out {
                back.push(*id);
            }
            !still
        });
        for id in back {
            let blocker = self.blockers.get(&id).copied();
            self.stale |= self.inside(blocker);
        }
    }

    /// Whether the grid has a refill under way or owed: a host that only
    /// draws on change keeps drawing until it lands. A moving part waiting
    /// to settle is not counted: in a playtest one always is, and frames
    /// drawn only to watch it would be the same frame again at the cap.
    pub(super) fn pending(&self) -> bool {
        self.job.is_some() || (self.stale && self.follows_edits)
    }

    /// Whether part edits and voxel-lit light changes refill the grid, see
    /// `QualityProfile::low_end`.
    pub(super) fn follow_edits(&mut self, on: bool) {
        self.follows_edits = on;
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
        let now = Instant::now();
        self.changed_at = None;
        self.settle(now);
        let settled = self.follows_edits
            && self
                .last_fill
                .is_none_or(|at| now.duration_since(at) >= REFILL_GAP);
        let mut filled = self.land();
        // Only the very first frame fills here and now: it has no grid at
        // all to draw with. Every later fill, the camera leaving the middle
        // included, keeps the old grid until the new one lands.
        match self.placed {
            None => {
                self.fill_sky(skylight::origin_for(eye), toward);
                filled = true;
            }
            Some((origin, lamp)) => {
                let wanted = if centred(origin, eye) {
                    origin
                } else {
                    skylight::origin_for(eye)
                };
                if wanted != origin || (self.stale && settled) || lamp.dot(toward) < LAMP_TURNED {
                    filled |= self.refill(wanted, toward);
                }
            }
        }
        let origin = self.placed.map_or(Vec3::ZERO, |(origin, _)| origin);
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
        let mut occupancy = Occupancy::build(origin, &self.overlapping(origin));
        occupancy.add_ground(origin, &self.ground_in(origin));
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
        let ground = self.ground_in(origin);
        self.last_fill = Some(Instant::now());
        let (send, job) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("rbxview sky grid".into())
            .spawn(move || {
                let mut occupancy = Occupancy::build(origin, &blockers);
                occupancy.add_ground(origin, &ground);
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

    /// The blockers that reach into the grid at `origin`, moving parts left
    /// out.
    fn overlapping(&self, origin: Vec3) -> Vec<Blocker> {
        let max = origin + skylight::extent();
        self.blockers
            .iter()
            .filter(|(id, blocker)| !self.left_out(id) && blocker.overlaps_box(origin, max))
            .map(|(_, blocker)| *blocker)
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
        self.last_fill = Some(Instant::now());
    }
}

/// Whether a grid at `origin` is still near where a fresh one for the camera
/// at `eye` would go. Measured from that spot rather than from the grid's
/// middle, which sits above the eye: the camera may go as far down as up.
fn centred(origin: Vec3, eye: Vec3) -> bool {
    (skylight::origin_for(eye) - origin)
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
#[path = "skylight/tests.rs"]
mod tests;
