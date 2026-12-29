//! One chunk's voxels, a row of 32 along X kept once however many times it is
//! there. Ground is solid below its surface and air above: a chunk's 1024
//! rows are mostly the same few, and a big map's terrain takes a seventh of
//! the memory its voxels one by one do.

use std::collections::HashMap;

use crate::grid::{CHUNK, CHUNK_CELLS};
use crate::Cell;

const ROW: usize = CHUNK as usize;
const ROWS: usize = CHUNK_CELLS / ROW;

type Row = [Cell; ROW];

/// 32³ voxels, in [`crate::smooth_grid`]'s order: X fastest, then Z, then Y.
#[derive(Clone, Debug)]
pub struct Cells {
    /// Which of `rows` each row is.
    at: Box<[u16; ROWS]>,
    rows: Vec<Row>,
    /// Rows written to since the chunk was read, which stand in `rows` for
    /// themselves alone.
    single: [u64; ROWS / 64],
}

impl Cells {
    /// `None` unless there is one for each voxel of a chunk.
    pub fn new(cells: &[Cell]) -> Option<Cells> {
        let (all, rest) = cells.as_chunks::<ROW>();
        if all.len() != ROWS || !rest.is_empty() {
            return None;
        }
        let mut at = Box::new([0u16; ROWS]);
        let mut rows: Vec<Row> = Vec::new();
        let mut known: HashMap<&Row, u16> = HashMap::new();
        for (n, row) in all.iter().enumerate() {
            // Most are the row before over again.
            if n > 0 && *row == all[n - 1] {
                at[n] = at[n - 1];
                continue;
            }
            at[n] = *known.entry(row).or_insert_with(|| {
                rows.push(*row);
                (rows.len() - 1) as u16
            });
        }
        rows.shrink_to_fit();
        Some(Cells {
            at,
            rows,
            single: [0; ROWS / 64],
        })
    }

    /// All of them `cell`.
    pub(crate) fn full_of(cell: Cell) -> Cells {
        Cells {
            at: Box::new([0; ROWS]),
            rows: vec![[cell; ROW]],
            single: [0; ROWS / 64],
        }
    }

    #[inline]
    pub fn get(&self, index: usize) -> Cell {
        self.row(index / ROW)[index % ROW]
    }

    #[inline]
    fn row(&self, row: usize) -> &Row {
        &self.rows[usize::from(self.at[row])]
    }

    /// The `len` voxels along X from `index`, which are in one row.
    /// The voxel `local` (0 to 31 on each axis) from the chunk's lowest one.
    pub fn at(&self, local: [i32; 3]) -> Cell {
        self.get(crate::grid::index_in_chunk(local))
    }

    pub(crate) fn run(&self, index: usize, len: usize) -> &[Cell] {
        &self.row(index / ROW)[index % ROW..][..len]
    }

    pub(crate) fn set(&mut self, index: usize, cell: Cell) {
        let row = index / ROW;
        if self.single[row / 64] >> (row % 64) & 1 == 0 {
            self.single[row / 64] |= 1 << (row % 64);
            self.rows.push(*self.row(row));
            self.at[row] = (self.rows.len() - 1) as u16;
        }
        self.rows[usize::from(self.at[row])][index % ROW] = cell;
    }

    pub fn iter(&self) -> impl Iterator<Item = Cell> + '_ {
        (0..ROWS).flat_map(|row| self.row(row).iter().copied())
    }

    /// Every row there is, each with how many times over.
    pub(crate) fn counted(&self) -> impl Iterator<Item = (&Row, u32)> {
        let mut times = vec![0u32; self.rows.len()];
        for at in self.at.iter() {
            times[usize::from(*at)] += 1;
        }
        self.rows.iter().zip(times).filter(|(_, times)| *times > 0)
    }

    pub fn to_vec(&self) -> Vec<Cell> {
        self.iter().collect()
    }
}

impl PartialEq for Cells {
    fn eq(&self, other: &Cells) -> bool {
        (0..ROWS).all(|row| self.row(row) == other.row(row))
    }
}

impl Eq for Cells {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Material;

    fn hill() -> Vec<Cell> {
        (0..CHUNK_CELLS)
            .map(|i| match i / (ROW * ROW) < 10 + i % ROW / 4 {
                true => Cell::full(Material::Grass),
                false => Cell::AIR,
            })
            .collect()
    }

    #[test]
    fn a_chunk_reads_back_as_it_was_and_repeats_no_row() {
        let cells = hill();
        let kept = Cells::new(&cells).unwrap();
        assert_eq!(kept.to_vec(), cells);
        assert!((0..CHUNK_CELLS).all(|i| kept.get(i) == cells[i]));
        assert!(kept.rows.len() < 12, "{} rows", kept.rows.len());
        assert_eq!(kept.counted().map(|(_, n)| n).sum::<u32>(), ROWS as u32);
        assert_eq!(Cells::new(&cells[1..]), None);
    }

    #[test]
    fn a_write_changes_one_voxel_and_no_other() {
        let mut plain = hill();
        let mut kept = Cells::new(&plain).unwrap();
        let mut dice = 1usize;
        for _ in 0..20_000 {
            dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let at = dice >> 8 & (CHUNK_CELLS - 1);
            let cell = Cell::new(Material::Rock, (dice >> 24) as u8, 0);
            plain[at] = cell;
            kept.set(at, cell);
        }
        assert_eq!(kept.to_vec(), plain);
        assert_eq!(kept, Cells::new(&plain).unwrap());
        // What was read and no longer stands anywhere isn't counted.
        let counted: u32 = kept.counted().map(|(_, n)| n).sum();
        assert_eq!(counted, ROWS as u32);
        assert!(kept.rows.len() <= ROWS + 12);
    }
}
