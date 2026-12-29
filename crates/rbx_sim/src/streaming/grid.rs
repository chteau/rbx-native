//! Where a client's streaming units are, for a look to measure only the
//! ones near.

use std::collections::BTreeSet;

use rustc_hash::FxHashMap;

use super::{Unit, CELL};

/// The units bucketed by where their cubes are, coarser than the cubes:
/// a look measures the ones near an area rather than all of them (a city's
/// 100k units took a look 35 ms).
#[derive(Default)]
pub(crate) struct Grid {
    buckets: FxHashMap<[i32; 3], Vec<usize>>,
    /// Each unit's span of buckets, `None` when it has no box.
    spans: Vec<Option<([i32; 3], [i32; 3])>>,
    /// Units spanning too many buckets to file: always measured.
    wide: Vec<usize>,
    /// Units with no box, which are nowhere.
    nowhere: BTreeSet<usize>,
}

/// Studs a bucket of the [`Grid`] is wide: four cubes.
const BUCKET: f32 = CELL * 4.0;
/// A unit spanning more buckets than this is kept in [`Grid::wide`].
const MOST_BUCKETS: i64 = 64;

fn bucket(v: f32) -> i32 {
    (v / BUCKET).floor() as i32
}

impl Grid {
    pub(super) fn span(unit: &Unit) -> Option<([i32; 3], [i32; 3])> {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for (c, h) in &unit.boxes {
            for i in 0..3 {
                lo[i] = lo[i].min(((c[i] - h[i]) / CELL).floor() * CELL);
                hi[i] = hi[i].max(((c[i] + h[i]) / CELL).floor() * CELL + CELL);
            }
        }
        (lo[0] <= hi[0] && lo[1] <= hi[1] && lo[2] <= hi[2])
            .then(|| (lo.map(bucket), hi.map(bucket)))
    }

    fn each(lo: [i32; 3], hi: [i32; 3], mut f: impl FnMut([i32; 3])) {
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    f([x, y, z]);
                }
            }
        }
    }

    fn count(lo: [i32; 3], hi: [i32; 3]) -> i64 {
        (0..3)
            .map(|i| i64::from(hi[i]) - i64::from(lo[i]) + 1)
            .product()
    }

    pub(super) fn file(&mut self, at: usize, span: Option<([i32; 3], [i32; 3])>) {
        if at >= self.spans.len() {
            self.spans.resize(at + 1, None);
        }
        self.spans[at] = span;
        let Some((lo, hi)) = span else {
            self.nowhere.insert(at);
            return;
        };
        if Grid::count(lo, hi) > MOST_BUCKETS {
            self.wide.push(at);
            return;
        }
        Grid::each(lo, hi, |key| self.buckets.entry(key).or_default().push(at));
    }

    pub(super) fn refile(&mut self, at: usize, unit: &Unit) {
        let span = Grid::span(unit);
        if span == self.spans[at] {
            return;
        }
        self.unfile(at);
        self.file(at, span);
    }

    /// Takes unit `at` out.
    pub(super) fn unfile(&mut self, at: usize) {
        self.nowhere.remove(&at);
        if let Some((lo, hi)) = self.spans[at].take() {
            if Grid::count(lo, hi) > MOST_BUCKETS {
                self.wide.retain(|&w| w != at);
            } else {
                Grid::each(lo, hi, |key| {
                    if let Some(list) = self.buckets.get_mut(&key) {
                        list.retain(|&u| u != at);
                    }
                });
            }
        }
    }

    /// The units `wants` takes that may be within an area (a centre and a
    /// radius), in list order: one left out is surely not. `wants` is asked
    /// first: a client mostly has what is around it, and putting a city in
    /// order to drop it all again took a look 10 ms.
    pub(crate) fn near(
        &self,
        areas: &[([f32; 3], f32)],
        wants: impl Fn(usize) -> bool,
    ) -> Vec<usize> {
        let wanted = |list: &[usize]| {
            list.iter()
                .copied()
                .filter(|&at| wants(at))
                .collect::<Vec<_>>()
        };
        let mut out = wanted(&self.wide);
        for (c, radius) in areas {
            let lo = c.map(|v| bucket(v - radius));
            let hi = c.map(|v| bucket(v + radius));
            if Grid::count(lo, hi) > self.buckets.len() as i64 {
                for (key, list) in &self.buckets {
                    if (0..3).all(|i| lo[i] <= key[i] && key[i] <= hi[i]) {
                        out.extend(wanted(list));
                    }
                }
            } else {
                Grid::each(lo, hi, |key| {
                    if let Some(list) = self.buckets.get(&key) {
                        out.extend(wanted(list));
                    }
                });
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The units `wants` takes that may be further than `radius` from every
    /// one of `foci`, in no order and some of them twice: one left out is
    /// surely within it. A client has the whole city around it, and measuring
    /// all of that at every look only to keep it took 80 ms.
    pub(crate) fn beyond(
        &self,
        foci: &[[f32; 3]],
        radius: f32,
        wants: impl Fn(usize) -> bool,
    ) -> Vec<usize> {
        let within = |key: &[i32; 3]| {
            foci.iter().any(|focus| {
                (0..3).all(|i| {
                    let lo = key[i] as f32 * BUCKET;
                    focus[i] - lo <= radius && lo + BUCKET - focus[i] <= radius
                })
            })
        };
        let near_the_edge = self.buckets.iter().filter(|(key, _)| !within(key));
        near_the_edge
            .flat_map(|(_, list)| list)
            .chain(&self.wide)
            .chain(&self.nowhere)
            .copied()
            .filter(|&at| wants(at))
            .collect()
    }
}
