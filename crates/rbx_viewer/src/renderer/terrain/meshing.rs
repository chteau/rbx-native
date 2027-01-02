//! Where chunk meshes are made. A few chunks are meshed on the spot, so a
//! brush draws what it did in the same frame. More than that (a game that
//! writes a whole map, an undo of one) is made on other threads, uploads
//! included, and each chunk swaps in as it lands: what is on screen stays
//! there until its replacement is ready, and no frame waits.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, PoisonError};

use glam::Vec3;
use rbx_terrain::mesh::mesh_chunk;
use rbx_terrain::{ChunkKey, Palette, VoxelGrid};

use super::{chunk_center, grass, upload, ChunkGpu};

/// Chunks meshed on the spot at most: one takes a millisecond or so.
const AT_ONCE: usize = 8;

/// A chunk ready to draw, `None` when nothing in it shows, and the triangles
/// its grass grows on, which need the voxels above them (for water).
pub(super) struct Made {
    pub(super) chunk: Option<ChunkGpu>,
    pub(super) patches: grass::Patches,
}

/// The voxels, what their slots are made of, and the ones grass grows on.
type Ground<'a> = (&'a VoxelGrid, &'a Palette, u64);

fn make(device: &wgpu::Device, (grid, palette, grassy): Ground<'_>, key: ChunkKey) -> Made {
    let mesh = mesh_chunk(grid, palette, key);
    Made {
        patches: grass::patches(&mesh, grid, grassy),
        chunk: (!mesh.is_empty()).then(|| upload(device, key, &mesh)),
    }
}

/// `keys` meshed before this returns, spread over the machine's cores: a
/// large map is thousands of independent chunks.
pub(super) fn now(
    device: &wgpu::Device,
    ground: Ground<'_>,
    keys: &BTreeSet<ChunkKey>,
) -> Vec<(ChunkKey, Made)> {
    let keys: Vec<ChunkKey> = keys.iter().copied().collect();
    let made = |part: &[ChunkKey]| -> Vec<(ChunkKey, Made)> {
        part.iter()
            .map(|key| (*key, make(device, ground, *key)))
            .collect()
    };
    let threads = cores().min(keys.len());
    if threads <= 1 || keys.len() < 4 {
        return made(&keys);
    }
    std::thread::scope(|scope| {
        let handles: Vec<_> = keys
            .chunks(keys.len().div_ceil(threads))
            .map(|part| scope.spawn(|| made(part)))
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    })
}

fn cores() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

/// The chunks being made on other threads.
#[derive(Default)]
pub(super) struct Meshing {
    /// Each chunk still to land, with the batch whose mesh of it counts: an
    /// earlier batch's was made from voxels edited since.
    owed: HashMap<ChunkKey, u64>,
    batch: u64,
    landing: Option<Landing>,
}

struct Landing {
    receive: Receiver<(u64, ChunkKey, Made)>,
    /// What the threads of the last batch have left to take. Emptied when a
    /// batch replaces it, or with this.
    work: Work,
}

type Work = Arc<Mutex<VecDeque<ChunkKey>>>;

fn next(work: &Work) -> Option<ChunkKey> {
    work.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .pop_front()
}

impl Drop for Landing {
    fn drop(&mut self) {
        self.work
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}

impl Meshing {
    /// Whether `keys` are few enough to be made on the spot.
    pub(super) fn is_small(keys: &BTreeSet<ChunkKey>) -> bool {
        keys.len() <= AT_ONCE || cfg!(target_arch = "wasm32")
    }

    pub(super) fn is_pending(&self) -> bool {
        !self.owed.is_empty()
    }

    /// Forgets what is under way.
    pub(super) fn cancel(&mut self) {
        self.owed.clear();
        self.landing = None;
    }

    /// `keys` were just made some other way.
    pub(super) fn settle(&mut self, keys: &BTreeSet<ChunkKey>) {
        for key in keys {
            self.owed.remove(key);
        }
    }

    /// Makes `keys` of `grid` on other threads, the nearest to `eye` first,
    /// along with whatever was still owed.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn start(
        &mut self,
        device: &wgpu::Device,
        (grid, palette, grassy): Ground<'_>,
        keys: &BTreeSet<ChunkKey>,
        eye: Vec3,
    ) {
        self.batch += 1;
        let batch = self.batch;
        for key in keys {
            self.owed.insert(*key, batch);
        }
        // The last batch's leftovers go in this one: their voxels are the
        // same in the newer grid, or `keys` would have had them.
        self.owed.values_mut().for_each(|owner| *owner = batch);
        let mut order: Vec<ChunkKey> = self.owed.keys().copied().collect();
        order.sort_by(|a, b| {
            let far = |key: &ChunkKey| chunk_center(*key).distance_squared(eye);
            far(a).total_cmp(&far(b)).then(a.cmp(b))
        });
        // Never all the cores: a game is running on the rest.
        let threads = (cores() / 2).clamp(1, 6).min(order.len());
        let work: Work = Arc::new(Mutex::new(order.into()));
        let (send, receive) = std::sync::mpsc::channel();
        // Cheap: chunks are shared until one of the two copies is edited.
        let ground = Arc::new((grid.clone(), palette.clone()));
        for _ in 0..threads {
            let (device, ground, work, send) =
                (device.clone(), ground.clone(), work.clone(), send.clone());
            let thread = std::thread::Builder::new().name("terrain meshes".to_owned());
            let run = move || {
                let (grid, palette) = &*ground;
                while let Some(key) = next(&work) {
                    if send
                        .send((batch, key, make(&device, (grid, palette, grassy), key)))
                        .is_err()
                    {
                        return;
                    }
                }
            };
            if let Err(err) = thread.spawn(run) {
                // The others take its share, and `finish` does without any.
                eprintln!("rbxview: no thread for terrain meshes: {err}");
            }
        }
        // Dropping the last batch's stops its threads.
        self.landing = Some(Landing { receive, work });
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn start(
        &mut self,
        _: &wgpu::Device,
        _: Ground<'_>,
        _: &BTreeSet<ChunkKey>,
        _: Vec3,
    ) {
        unreachable!("every batch is small here, see `is_small`");
    }

    /// What landed since the last call.
    pub(super) fn landed(&mut self) -> Vec<(ChunkKey, Made)> {
        let Some(landing) = &self.landing else {
            return Vec::new();
        };
        let mut landed = Vec::new();
        while let Ok((batch, key, made)) = landing.receive.try_recv() {
            if self.owed.get(&key) == Some(&batch) {
                self.owed.remove(&key);
                landed.push((key, made));
            }
        }
        if self.owed.is_empty() {
            self.landing = None;
        }
        landed
    }

    /// Everything still owed, made before this returns.
    pub(super) fn finish(
        &mut self,
        device: &wgpu::Device,
        ground: Ground<'_>,
    ) -> Vec<(ChunkKey, Made)> {
        let mut all = self.landed();
        let rest: BTreeSet<ChunkKey> = self.owed.keys().copied().collect();
        self.cancel();
        all.extend(now(device, ground, &rest));
        all
    }
}
