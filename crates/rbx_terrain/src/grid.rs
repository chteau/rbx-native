//! The sparse voxel grid: 32³-voxel chunks keyed by chunk coordinate, the
//! layout `SmoothGrid` serializes and Roblox keeps in memory.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use crate::{Cell, Material};

/// Voxels along one chunk edge (`SmoothGrid`'s header stores log2 of it: 5).
pub const CHUNK: i32 = 32;
pub(crate) const CHUNK_CELLS: usize = (CHUNK * CHUNK * CHUNK) as usize;
/// Studs along one voxel edge. Voxel `(0, 0, 0)` spans studs 0..4 on every
/// axis, so voxel `i`'s centre is at `4i + 2`.
pub const VOXEL_STUDS: f32 = 4.0;

/// A chunk's position in chunks. Ordering is X, then Y, then Z: the order
/// Roblox writes chunks in (a real place's `SmoothGrid` re-encodes byte for
/// byte with it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChunkKey {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl ChunkKey {
    pub fn containing(voxel: [i32; 3]) -> ChunkKey {
        ChunkKey {
            x: voxel[0].div_euclid(CHUNK),
            y: voxel[1].div_euclid(CHUNK),
            z: voxel[2].div_euclid(CHUNK),
        }
    }

    /// The chunk's lowest voxel.
    pub fn origin(self) -> [i32; 3] {
        [self.x * CHUNK, self.y * CHUNK, self.z * CHUNK]
    }
}

/// Index of a voxel inside its chunk: X fastest, then Z, then Y. The order is
/// what keeps a real place's terrain continuous across chunk seams on all
/// three axes; any other assignment tears it.
pub(crate) fn index_in_chunk(voxel: [i32; 3]) -> usize {
    let local = |v: i32| v.rem_euclid(CHUNK) as usize;
    local(voxel[0]) + local(voxel[2]) * CHUNK as usize + local(voxel[1]) * (CHUNK * CHUNK) as usize
}

/// The inverse of [`index_in_chunk`], as an offset from the chunk origin.
pub(crate) fn local_of_index(index: usize) -> [i32; 3] {
    let edge = CHUNK as usize;
    [
        (index % edge) as i32,
        (index / (edge * edge)) as i32,
        (index / edge % edge) as i32,
    ]
}

/// One stored chunk: its voxels, how many of them are not Air, are Water,
/// and hold any water (solid ones can share with some), so that asking
/// never scans 32³ cells, and a stamp unique across every grid in the
/// process that changes whenever the voxels do (what lets an encoder reuse
/// the bytes it wrote for a chunk nothing has touched since).
#[derive(Clone, Debug)]
struct Chunk {
    /// Shared by every grid read from the same place, and by chunks that
    /// are the same (open sea, solid ground), until one is written to.
    cells: Arc<[Cell]>,
    filled: u32,
    water: u32,
    wet: u32,
    revision: u64,
}

fn is_water(cell: Cell) -> bool {
    cell.material == Material::Water
}

fn is_wet(cell: Cell) -> bool {
    is_water(cell) || cell.liquid != 0
}

fn next_revision() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Chunk {
    fn new(cells: Arc<[Cell]>) -> Chunk {
        let (mut filled, mut water, mut wet) = (0, 0, 0);
        for &cell in &*cells {
            filled += u32::from(!cell.is_air());
            water += u32::from(is_water(cell));
            wet += u32::from(is_wet(cell));
        }
        Chunk {
            cells,
            filled,
            water,
            wet,
            revision: next_revision(),
        }
    }
}

/// A sparse grid of voxels. Chunks that are all Air are never kept, so an
/// empty grid is an empty map and serializes to the two header bytes.
///
/// Memory: a stored chunk is 32³ three-byte cells (96 KiB) whatever it holds,
/// one of them between every chunk read from the same bytes.
#[derive(Clone, Debug, Default)]
pub struct VoxelGrid {
    chunks: BTreeMap<ChunkKey, Chunk>,
    /// Chunks whose voxels changed since the last [`VoxelGrid::take_dirty`],
    /// so a mesher can rebuild only those (and their neighbours).
    dirty: BTreeSet<ChunkKey>,
    /// Water voxels in all of `chunks`: a run asks whether there are any
    /// several times a step.
    water: u64,
}

/// Read access to voxels: a grid, or a view of one (see [`Before`]).
pub trait Voxels {
    fn voxel(&self, voxel: [i32; 3]) -> Cell;
    /// A voxel box, `(min, max)` with `max` exclusive, outside which every
    /// voxel is Air; `None` when there are none at all.
    fn extent(&self) -> Option<([i32; 3], [i32; 3])>;
}

impl Voxels for VoxelGrid {
    fn voxel(&self, voxel: [i32; 3]) -> Cell {
        self.get(voxel)
    }

    fn extent(&self) -> Option<([i32; 3], [i32; 3])> {
        if self.is_empty() {
            None
        } else {
            self.chunk_bounds()
        }
    }
}

/// A grid as it stood before an edit in progress: `chunks` holds the
/// original of every chunk the edit has touched (`None` where there was
/// none), copied as the edit first reaches it, so an editor can keep
/// aiming at, or restore, the old terrain without copying the whole map.
pub struct Before<'a> {
    pub grid: &'a VoxelGrid,
    pub chunks: &'a std::collections::HashMap<ChunkKey, Option<Arc<[Cell]>>>,
}

impl Voxels for Before<'_> {
    fn voxel(&self, voxel: [i32; 3]) -> Cell {
        match self.chunks.get(&ChunkKey::containing(voxel)) {
            Some(original) => original
                .as_ref()
                .map_or(Cell::AIR, |cells| cells[index_in_chunk(voxel)]),
            None => self.grid.get(voxel),
        }
    }

    fn extent(&self) -> Option<([i32; 3], [i32; 3])> {
        let mut extent = self.grid.chunk_bounds();
        for (key, original) in self.chunks {
            if original.is_none() {
                continue;
            }
            let origin = key.origin();
            let (min, max) = extent.get_or_insert((origin, origin.map(|v| v + CHUNK)));
            for a in 0..3 {
                min[a] = min[a].min(origin[a]);
                max[a] = max[a].max(origin[a] + CHUNK);
            }
        }
        extent
    }
}

/// Two grids are equal when they hold the same voxels; pending dirty marks
/// are bookkeeping, not content.
impl PartialEq for VoxelGrid {
    fn eq(&self, other: &Self) -> bool {
        self.chunks().eq(other.chunks())
    }
}

impl Eq for VoxelGrid {}

impl VoxelGrid {
    pub fn new() -> VoxelGrid {
        VoxelGrid::default()
    }

    pub fn is_empty(&self) -> bool {
        self.chunks.values().all(|chunk| chunk.filled == 0)
    }

    /// Stored chunks, including any emptied since the last [`VoxelGrid::prune`].
    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    /// The voxel box the stored chunks span, `(min, max)` with `max`
    /// exclusive: a cheap, loose stand-in for [`VoxelGrid::bounds`].
    pub fn chunk_bounds(&self) -> Option<([i32; 3], [i32; 3])> {
        let mut keys = self.chunks.keys();
        let first = keys.next()?.origin();
        let mut min = first;
        let mut max = first.map(|v| v + CHUNK);
        for key in keys {
            let origin = key.origin();
            for a in 0..3 {
                min[a] = min[a].min(origin[a]);
                max[a] = max[a].max(origin[a] + CHUNK);
            }
        }
        Some((min, max))
    }

    pub fn get(&self, voxel: [i32; 3]) -> Cell {
        self.chunks
            .get(&ChunkKey::containing(voxel))
            .map_or(Cell::AIR, |chunk| chunk.cells[index_in_chunk(voxel)])
    }

    /// Emptying a chunk this way leaves it stored (checking every write for
    /// a newly empty chunk would cost a 32³ scan each); [`VoxelGrid::prune`]
    /// drops such chunks, and nothing that reads the grid tells them apart.
    pub fn set(&mut self, voxel: [i32; 3], cell: Cell) {
        let key = ChunkKey::containing(voxel);
        let index = index_in_chunk(voxel);
        match self.chunks.get_mut(&key) {
            Some(chunk) => {
                let old = chunk.cells[index];
                if old == cell {
                    return;
                }
                chunk.filled = chunk.filled + u32::from(!cell.is_air()) - u32::from(!old.is_air());
                let (was, is) = (u32::from(is_water(old)), u32::from(is_water(cell)));
                chunk.water = chunk.water + is - was;
                self.water = self.water + u64::from(is) - u64::from(was);
                chunk.wet = chunk.wet + u32::from(is_wet(cell)) - u32::from(is_wet(old));
                Arc::make_mut(&mut chunk.cells)[index] = cell;
                chunk.revision = next_revision();
            }
            None if cell.is_air() => return,
            None => {
                let mut cells = vec![Cell::AIR; CHUNK_CELLS].into_boxed_slice();
                cells[index] = cell;
                self.store(key, Some(Chunk::new(cells.into())));
            }
        }
        self.mark_dirty(key, voxel);
    }

    /// Marks `key`, and the neighbours whose surface meshes read `voxel`: a
    /// chunk's mesh depends on its own voxels and on the one-voxel layer
    /// around it, so a voxel on a chunk face (edge, corner) also dirties the
    /// chunk(s) across it.
    fn mark_dirty(&mut self, key: ChunkKey, voxel: [i32; 3]) {
        let reach = |v: i32| -> (i32, i32) {
            match v.rem_euclid(CHUNK) {
                0 => (-1, 0),
                l if l == CHUNK - 1 => (0, 1),
                _ => (0, 0),
            }
        };
        let (rx, ry, rz) = (reach(voxel[0]), reach(voxel[1]), reach(voxel[2]));
        for dx in rx.0..=rx.1 {
            for dy in ry.0..=ry.1 {
                for dz in rz.0..=rz.1 {
                    self.dirty.insert(ChunkKey {
                        x: key.x + dx,
                        y: key.y + dy,
                        z: key.z + dz,
                    });
                }
            }
        }
    }

    /// [`VoxelGrid::mark_dirty`] for every voxel of `key` that `changed`
    /// says so of. What one reaches only depends on whether it is first,
    /// last or in between on each axis, so the first of each of those 27
    /// kinds stands for the rest: a new chunk is thousands of voxels.
    fn mark_changed(&mut self, key: ChunkKey, changed: impl Fn(usize) -> bool) {
        const LAST: i32 = CHUNK - 1;
        let origin = key.origin();
        let kinds = [0..1, 1..LAST, LAST..CHUNK];
        for kind in 0..27 {
            let [xs, ys, zs] = [kind % 3, kind / 3 % 3, kind / 9].map(|k| kinds[k].clone());
            let found = ys
                .flat_map(|y| zs.clone().map(move |z| (y, z)))
                .find_map(|(y, z)| {
                    let row = index_in_chunk([0, y, z]);
                    let x = xs.clone().find(|&x| changed(row + x as usize))?;
                    Some([x, y, z])
                });
            if let Some(local) = found {
                self.mark_dirty(key, [0, 1, 2].map(|a| origin[a] + local[a]));
            }
        }
    }

    fn mark_with_neighbours(&mut self, key: ChunkKey) {
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    self.dirty.insert(ChunkKey {
                        x: key.x + dx,
                        y: key.y + dy,
                        z: key.z + dz,
                    });
                }
            }
        }
    }

    /// Drops stored chunks that edits have emptied.
    pub fn prune(&mut self) {
        self.chunks.retain(|_, chunk| chunk.filled > 0);
    }

    /// Stores a whole chunk read from a file. All-Air chunks are dropped, the
    /// same as an edit that empties one.
    pub(crate) fn insert_chunk(&mut self, key: ChunkKey, cells: impl Into<Arc<[Cell]>>) {
        let cells = cells.into();
        debug_assert_eq!(cells.len(), CHUNK_CELLS);
        self.store(key, Some(Chunk::new(cells)));
        self.mark_with_neighbours(key);
    }

    /// Puts `chunk` at `key`, or nothing when it is all Air, and answers
    /// what was there. Every whole chunk goes in and out through here, which
    /// keeps `water` right.
    fn store(&mut self, key: ChunkKey, chunk: Option<Chunk>) -> Option<Chunk> {
        let chunk = chunk.filter(|c| c.filled > 0);
        let added = chunk.as_ref().map_or(0, |c| u64::from(c.water));
        let old = match chunk {
            Some(chunk) => self.chunks.insert(key, chunk),
            None => self.chunks.remove(&key),
        };
        let removed = old.as_ref().map_or(0, |c| u64::from(c.water));
        self.water = self.water + added - removed;
        old
    }

    /// Puts `cells` (`None` for all Air) in place of a chunk, marking dirty
    /// exactly the chunks whose meshes read a voxel that changed, what a
    /// renderer holding a copy of a grid needs to follow an editor's edits
    /// one chunk at a time.
    pub fn replace_chunk(&mut self, key: ChunkKey, cells: Option<Arc<[Cell]>>) {
        let old = self.store(key, None);
        let before = |i: usize| old.as_ref().map_or(Cell::AIR, |c| c.cells[i]);
        let after = |i: usize| cells.as_ref().map_or(Cell::AIR, |c| c[i]);
        self.mark_changed(key, |i| before(i) != after(i));
        if let Some(cells) = cells {
            self.store(key, Some(Chunk::new(cells)));
        }
    }

    /// One chunk's voxels, in `SmoothGrid`'s order, if it is stored.
    pub fn chunk(&self, key: ChunkKey) -> Option<&[Cell]> {
        self.chunks.get(&key).map(|c| &c.cells[..])
    }

    /// A stamp that changes whenever the chunk's voxels do (see `Chunk`).
    pub fn chunk_revision(&self, key: ChunkKey) -> Option<u64> {
        self.chunks.get(&key).map(|c| c.revision)
    }

    pub fn chunk_keys(&self) -> impl Iterator<Item = ChunkKey> + '_ {
        self.chunks.keys().copied()
    }

    /// Stored chunks that hold any terrain.
    pub(crate) fn chunks(&self) -> impl Iterator<Item = (ChunkKey, &[Cell])> {
        self.chunks
            .iter()
            .filter(|(_, c)| c.filled > 0)
            .map(|(k, c)| (*k, &c.cells[..]))
    }

    /// [`VoxelGrid::chunks`] with each one's revision.
    pub(crate) fn revised_chunks(&self) -> impl Iterator<Item = (ChunkKey, &[Cell], u64)> {
        self.chunks
            .iter()
            .filter(|(_, c)| c.filled > 0)
            .map(|(k, c)| (*k, &c.cells[..], c.revision))
    }

    /// Whether any voxel is Water, without looking at them.
    pub fn has_water(&self) -> bool {
        self.water > 0
    }

    /// The voxels of the box of `size` from `min` up, X fastest, then Z,
    /// then Y: for reading a neighbourhood many times over without a chunk
    /// lookup for each voxel.
    pub fn copy_box(&self, min: [i32; 3], size: [i32; 3]) -> Vec<Cell> {
        let mut out = vec![Cell::AIR; size.iter().map(|s| (*s).max(0) as usize).product()];
        let end = [0, 1, 2].map(|a| min[a] + size[a]);
        if out.is_empty() {
            return out;
        }
        let (first, last) = (
            ChunkKey::containing(min),
            ChunkKey::containing(end.map(|v| v - 1)),
        );
        for x in first.x..=last.x {
            for y in first.y..=last.y {
                for z in first.z..=last.z {
                    let key = ChunkKey { x, y, z };
                    let Some(chunk) = self.chunks.get(&key) else {
                        continue;
                    };
                    let origin = key.origin();
                    let from = [0, 1, 2].map(|a| origin[a].max(min[a]));
                    let to = [0, 1, 2].map(|a| (origin[a] + CHUNK).min(end[a]));
                    let run = (to[0] - from[0]) as usize;
                    for vy in from[1]..to[1] {
                        for vz in from[2]..to[2] {
                            let source = index_in_chunk([from[0], vy, vz]);
                            let at = (from[0] - min[0])
                                + size[0] * ((vz - min[2]) + size[2] * (vy - min[1]));
                            out[at as usize..][..run]
                                .copy_from_slice(&chunk.cells[source..source + run]);
                        }
                    }
                }
            }
        }
        out
    }

    /// How much water there is at a point (in studs): the voxels' water
    /// fractions blended between their centres, 0.5 being the surface.
    pub fn water_at(&self, studs: [f64; 3]) -> f64 {
        let q = studs.map(|v| v / f64::from(VOXEL_STUDS) - 0.5);
        let base = q.map(f64::floor);
        let t = [0, 1, 2].map(|a| q[a] - base[a]);
        let mut sum = 0.0;
        // The eight are nearly always in one chunk, looked up once then, and
        // most chunks are dry.
        let low = base.map(|v| v as i32);
        let together = low.iter().all(|v| v.rem_euclid(CHUNK) < CHUNK - 1);
        let chunk = self.chunks.get(&ChunkKey::containing(low));
        if together && chunk.is_none_or(|c| c.wet == 0) {
            return 0.0;
        }
        for i in 0..8 {
            let d = [i & 1, (i >> 1) & 1, (i >> 2) & 1];
            let voxel = [0, 1, 2].map(|a| low[a] + d[a]);
            let cell = match chunk {
                Some(chunk) if together => chunk.cells[index_in_chunk(voxel)],
                _ => self.get(voxel),
            };
            let w = cell.water_fraction();
            if w == 0.0 {
                continue;
            }
            let weight: f64 = (0..3)
                .map(|a| if d[a] == 1 { t[a] } else { 1.0 - t[a] })
                .product();
            sum += weight * f64::from(w);
        }
        sum
    }

    /// Every non-Air voxel with its coordinate.
    pub fn voxels(&self) -> impl Iterator<Item = ([i32; 3], Cell)> + '_ {
        self.chunks.iter().flat_map(|(key, chunk)| {
            let origin = key.origin();
            chunk
                .cells
                .iter()
                .enumerate()
                .filter(|(_, c)| !c.is_air())
                .map(move |(index, cell)| {
                    let local = local_of_index(index);
                    (
                        [
                            origin[0] + local[0],
                            origin[1] + local[1],
                            origin[2] + local[2],
                        ],
                        *cell,
                    )
                })
        })
    }

    /// Which material slots appear among the voxels of `keys` (every stored
    /// chunk for `None`): what a renderer needs textures for, without
    /// walking the whole grid after an edit that touched a few chunks.
    pub fn materials_in(&self, keys: Option<&BTreeSet<ChunkKey>>) -> [bool; 23] {
        let mut present = [false; 23];
        let mut mark = |cells: &[Cell]| {
            for cell in cells {
                present[usize::from(cell.material.slot())] = true;
            }
        };
        match keys {
            None => self.chunks.values().for_each(|chunk| mark(&chunk.cells)),
            Some(keys) => keys
                .iter()
                .filter_map(|key| self.chunks.get(key))
                .for_each(|chunk| mark(&chunk.cells)),
        }
        present
    }

    /// The smallest voxel box holding every non-Air voxel, as `(min, max)`
    /// with `max` exclusive, or `None` for an empty grid.
    pub fn bounds(&self) -> Option<([i32; 3], [i32; 3])> {
        let mut bounds: Option<([i32; 3], [i32; 3])> = None;
        for (voxel, _) in self.voxels() {
            let (min, max) = bounds.get_or_insert((voxel, voxel.map(|v| v + 1)));
            for axis in 0..3 {
                min[axis] = min[axis].min(voxel[axis]);
                max[axis] = max[axis].max(voxel[axis] + 1);
            }
        }
        bounds
    }

    pub fn clear(&mut self) {
        let keys: Vec<ChunkKey> = self.chunks.keys().copied().collect();
        for key in keys {
            self.mark_with_neighbours(key);
        }
        self.chunks.clear();
        self.water = 0;
    }

    /// The chunks whose surface meshes differ between `self` and `other`:
    /// what a renderer holding meshes of one has to rebuild to show the
    /// other, without the edit history `take_dirty` keeps.
    pub fn changed_meshes(&self, other: &VoxelGrid) -> BTreeSet<ChunkKey> {
        let keys: BTreeSet<ChunkKey> = self
            .chunks
            .keys()
            .chain(other.chunks.keys())
            .copied()
            .collect();
        let mut marks = VoxelGrid::new();
        for key in keys {
            let (a, b) = (self.chunks.get(&key), other.chunks.get(&key));
            // Copies of one grid share most of their stamps.
            if a.map(|c| c.revision) == b.map(|c| c.revision) {
                continue;
            }
            let (a, b) = (a.map(|c| &c.cells[..]), b.map(|c| &c.cells[..]));
            if a == b {
                continue;
            }
            let cell = |cells: Option<&[Cell]>, i: usize| cells.map_or(Cell::AIR, |c| c[i]);
            marks.mark_changed(key, |i| cell(a, i) != cell(b, i));
        }
        marks.dirty
    }

    /// The chunks changed since the last call. A chunk emptied by an edit is
    /// included even though it is no longer stored.
    pub fn take_dirty(&mut self) -> BTreeSet<ChunkKey> {
        std::mem::take(&mut self.dirty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Material;

    #[test]
    fn index_is_x_then_z_then_y() {
        assert_eq!(index_in_chunk([1, 0, 0]), 1);
        assert_eq!(index_in_chunk([0, 0, 1]), 32);
        assert_eq!(index_in_chunk([0, 1, 0]), 1024);
        assert_eq!(index_in_chunk([-1, -1, -1]), 31 + 31 * 32 + 31 * 1024);
        for index in [0, 1, 33, 1057, CHUNK_CELLS - 1] {
            assert_eq!(index_in_chunk(local_of_index(index)), index);
        }
    }

    #[test]
    fn negative_voxels_land_in_negative_chunks() {
        assert_eq!(
            ChunkKey::containing([-1, 31, 32]),
            ChunkKey { x: -1, y: 0, z: 1 }
        );
        assert_eq!(ChunkKey { x: -1, y: 0, z: 1 }.origin(), [-32, 0, 32]);
    }

    #[test]
    fn emptying_a_chunk_empties_the_grid_and_marks_it_dirty() {
        let mut grid = VoxelGrid::new();
        grid.set([-5, 3, 40], Cell::full(Material::Rock));
        assert_eq!(grid.chunk_count(), 1);
        assert_eq!(grid.get([-5, 3, 40]), Cell::full(Material::Rock));
        assert_eq!(grid.bounds(), Some(([-5, 3, 40], [-4, 4, 41])));
        assert_eq!(grid.chunk_bounds(), Some(([-32, 0, 32], [0, 32, 64])));
        grid.take_dirty();
        grid.set([-5, 3, 40], Cell::AIR);
        assert!(grid.is_empty());
        assert_eq!(grid, VoxelGrid::new());
        assert_eq!(
            grid.take_dirty().into_iter().collect::<Vec<_>>(),
            vec![ChunkKey { x: -1, y: 0, z: 1 }]
        );
        grid.prune();
        assert_eq!(grid.chunk_count(), 0);
    }

    #[test]
    fn a_voxel_on_a_chunk_face_dirties_the_chunk_across_it() {
        let mut grid = VoxelGrid::new();
        grid.set([0, 5, 31], Cell::full(Material::Rock));
        let dirty: Vec<ChunkKey> = grid.take_dirty().into_iter().collect();
        assert_eq!(
            dirty,
            vec![
                ChunkKey { x: -1, y: 0, z: 0 },
                ChunkKey { x: -1, y: 0, z: 1 },
                ChunkKey { x: 0, y: 0, z: 0 },
                ChunkKey { x: 0, y: 0, z: 1 },
            ]
        );
    }

    #[test]
    fn changed_meshes_matches_what_the_edits_dirtied() {
        let mut before = VoxelGrid::new();
        before.set([3, 3, 3], Cell::full(Material::Rock));
        before.set([40, 3, 3], Cell::full(Material::Rock));
        let mut after = before.clone();
        after.take_dirty();
        after.set([0, 3, 3], Cell::full(Material::Sand));
        after.set([40, 3, 3], Cell::AIR);
        assert_eq!(before.changed_meshes(&after), after.take_dirty());
        assert!(before.changed_meshes(&before).is_empty());
    }

    #[test]
    fn replacing_a_chunk_dirties_what_its_changes_reach() {
        let mut grid = VoxelGrid::new();
        grid.set([3, 3, 3], Cell::full(Material::Rock));
        let mut copy = grid.clone();
        copy.take_dirty();
        let key = ChunkKey { x: 0, y: 0, z: 0 };
        // An edit on the chunk's face, shipped as the whole chunk.
        grid.set([0, 3, 3], Cell::full(Material::Sand));
        let expected = grid.take_dirty();
        copy.replace_chunk(key, grid.chunk(key).map(Arc::from));
        assert_eq!(copy.take_dirty(), expected);
        assert_eq!(copy, grid);
        copy.replace_chunk(key, None);
        assert!(copy.is_empty());
        assert_ne!(grid.chunk_revision(key), None);
    }

    #[test]
    fn has_water_follows_every_kind_of_write() {
        fn check(grid: &VoxelGrid, wet: bool) {
            assert_eq!(grid.has_water(), wet);
            assert_eq!(
                grid.materials_in(None)[usize::from(Material::Water.slot())],
                wet
            );
        }
        let (water, rock) = (Cell::full(Material::Water), Cell::full(Material::Rock));
        let mut grid = VoxelGrid::new();
        check(&grid, false);
        grid.set([1, 2, 3], rock);
        check(&grid, false);
        grid.set([1, 2, 3], water);
        grid.set([40, 2, 3], water);
        check(&grid, true);
        // Another fill of the same material, then over it and out of it.
        grid.set([1, 2, 3], Cell::new(Material::Water, 9, 0));
        grid.set([40, 2, 3], rock);
        check(&grid, true);
        let copy = grid.clone();
        grid.set([1, 2, 3], Cell::AIR);
        check(&grid, false);
        grid.prune();
        check(&grid, false);
        check(&copy, true);
        // Whole chunks: in, over themselves, out.
        let key = ChunkKey { x: 0, y: 0, z: 0 };
        for _ in 0..2 {
            grid.replace_chunk(key, copy.chunk(key).map(Arc::from));
            check(&grid, true);
        }
        grid.replace_chunk(key, None);
        check(&grid, false);
        for _ in 0..2 {
            grid.insert_chunk(key, copy.chunk(key).map(Box::from).unwrap());
            check(&grid, true);
        }
        grid.insert_chunk(key, vec![Cell::AIR; CHUNK_CELLS].into_boxed_slice());
        check(&grid, false);
        let mut cleared = copy;
        cleared.clear();
        check(&cleared, false);
        cleared.set([1, 2, 3], water);
        check(&cleared, true);
    }

    #[test]
    fn water_at_blends_the_eight_voxels_around() {
        let mut grid = VoxelGrid::new();
        // A water voxel, one solid sharing with water, and a dry chunk; the
        // first two against chunk seams.
        grid.set([31, 5, 0], Cell::full(Material::Water));
        grid.set([-40, 0, 0], Cell::new(Material::Sand, 127, 127));
        grid.set([70, 0, 0], Cell::full(Material::Rock));
        let mut wet = 0;
        for i in 0..2000 {
            let near = [[126.0, 22.0, 2.0], [-158.0, 2.0, 2.0], [282.0, 2.0, 2.0]][i % 3];
            let at = [0, 1, 2].map(|a| near[a] + ((i * [7, 11, 13][a]) % 97) as f64 / 10.0 - 4.8);
            let mut sum = 0.0;
            for (voxel, cell) in grid.voxels() {
                let weight: f64 = (0..3)
                    .map(|a| (1.0 - (at[a] / 4.0 - 0.5 - f64::from(voxel[a])).abs()).max(0.0))
                    .product();
                sum += weight * f64::from(cell.water_fraction());
            }
            assert!((grid.water_at(at) - sum).abs() < 1e-9, "{at:?}");
            wet += usize::from(sum > 0.0);
        }
        assert!(wet > 300, "{wet}");
        grid.set([-40, 0, 0], Cell::full(Material::Sand));
        assert_eq!(grid.water_at([-158.0, 2.0, 2.0]), 0.0);
    }

    #[test]
    fn a_copied_box_reads_like_the_grid() {
        let mut grid = VoxelGrid::new();
        for i in 0..400 {
            let voxel = [i * 7 % 71 - 35, i * 11 % 67 - 33, i * 13 % 73 - 36];
            let material = Material::ALL[2 + i as usize % 20];
            grid.set(voxel, Cell::new(material, i as u8, 0));
        }
        let (min, size) = ([-34, -33, -2], [36, 35, 37]);
        let cells = grid.copy_box(min, size);
        let mut read = cells.iter();
        for y in 0..size[1] {
            for z in 0..size[2] {
                for x in 0..size[0] {
                    let voxel = [min[0] + x, min[1] + y, min[2] + z];
                    assert_eq!(read.next(), Some(&grid.get(voxel)), "{voxel:?}");
                }
            }
        }
        assert_eq!(read.next(), None);
        assert!(grid.copy_box(min, [0, 4, 4]).is_empty());
    }

    #[test]
    fn a_replaced_chunk_dirties_what_its_voxels_would_one_by_one() {
        let key = ChunkKey { x: -1, y: 0, z: 2 };
        let origin = key.origin();
        for corner in 0..27 {
            let mut one_by_one = VoxelGrid::new();
            for offset in [0, 1] {
                let at = [corner % 3, corner / 3 % 3, corner / 9].map(|c| [0, 15, 31][c]);
                let voxel = [origin[0] + at[0], origin[1] + at[1], origin[2] + at[2]];
                // Another one inside the chunk, which adds nothing.
                let voxel = if offset == 0 {
                    voxel
                } else {
                    origin.map(|v| v + 9)
                };
                one_by_one.set(voxel, Cell::full(Material::Rock));
            }
            let mut replaced = VoxelGrid::new();
            replaced.replace_chunk(key, one_by_one.chunk(key).map(Arc::from));
            let meshes = VoxelGrid::new().changed_meshes(&one_by_one);
            let expected = one_by_one.take_dirty();
            assert_eq!(replaced.take_dirty(), expected, "{corner}");
            assert_eq!(meshes, expected, "{corner}");
        }
    }

    #[test]
    fn writing_the_same_cell_is_not_a_change() {
        let mut grid = VoxelGrid::new();
        grid.set([0, 0, 0], Cell::AIR);
        assert!(grid.take_dirty().is_empty());
        grid.set([0, 0, 0], Cell::full(Material::Sand));
        grid.take_dirty();
        grid.set([0, 0, 0], Cell::full(Material::Sand));
        assert!(grid.take_dirty().is_empty());
    }
}
