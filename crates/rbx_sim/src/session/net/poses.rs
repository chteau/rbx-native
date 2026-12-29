//! When a part's pose goes out: while it moves, in every beat's datagrams,
//! and once more, reliably, when it has come to rest.

use rbx_dom::Ref;
use rustc_hash::FxHashMap;

use crate::sim::Placed;

/// Poses waiting for the next beat, newest per part.
#[derive(Default)]
pub(super) struct Outbox {
    /// Per part: the frame it last moved on, and where to.
    moving: FxHashMap<Ref, (u64, Placed)>,
    /// The last beat's frame.
    beat: Option<u64>,
}

/// One beat: the poses still changing, and those that stopped.
#[derive(Default)]
pub(super) struct Beat {
    pub moving: Vec<Placed>,
    pub settled: Vec<Placed>,
}

impl Outbox {
    pub(super) fn note(&mut self, frame: u64, poses: impl IntoIterator<Item = Placed>) {
        for placed in poses {
            self.moving.insert(placed.part, (frame, placed));
        }
    }

    /// What goes out on `frame`, once `every` frames passed since the last
    /// time.
    pub(super) fn beat(&mut self, frame: u64, every: u64) -> Option<Beat> {
        let last = self.beat;
        if last.is_some_and(|last| frame < last + every) {
            return None;
        }
        self.beat = Some(frame);
        let mut beat = Beat::default();
        self.moving.retain(|_, (at, placed)| {
            let moved = last.is_none_or(|last| *at > last);
            if moved {
                beat.moving.push(*placed);
            } else {
                beat.settled.push(*placed);
            }
            moved
        });
        // The same order each time, whatever the map's.
        beat.moving.sort_unstable_by_key(|p| p.part);
        beat.settled.sort_unstable_by_key(|p| p.part);
        Some(beat)
    }

    pub(super) fn forget(&mut self, part: Ref) {
        self.moving.remove(&part);
    }
}
