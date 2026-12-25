//! The faces a [`super::Plan`] holds, filed by the part they are pinned to.

use std::collections::BTreeMap;

use rbx_assets::AssetRef;
use rbx_dom::Ref;

use super::FaceInstance;
use crate::hash::FastMap;

/// One planned face: the part it is pinned to, the image it wants, and where
/// it lands on that part's unit mesh.
///
/// The part is carried alongside because a plan outlives the moment it was
/// made, see [`super::Decor::assemble`], which drops a face whose part has
/// stopped drawing its box, and [`super::Plan::replace_faces`], which
/// re-projects one part's faces after it moves.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Planned {
    pub(crate) part: Ref,
    pub(crate) reference: AssetRef,
    pub(crate) face: FaceInstance,
}

/// Every planned face, in the order the plan lists them, with one part's
/// found without reading the others: every limb of a crowd asks for its own
/// each frame it moves.
#[derive(Debug, Default)]
pub(super) struct Faces {
    /// Each part's faces, under the turn the part took. A turn is kept for
    /// as long as the part holds a face, so replacing them leaves them where
    /// they stood in the list, and nothing behind them has to be renumbered.
    runs: BTreeMap<u64, Vec<Planned>>,
    /// The turn of each part that holds a face.
    turns: FastMap<Ref, u64>,
    next: u64,
}

/// By the list alone: which turns led to it says nothing about the plan.
impl PartialEq for Faces {
    fn eq(&self, other: &Self) -> bool {
        self.iter().eq(other.iter())
    }
}

impl Faces {
    pub(super) fn iter(&self) -> impl Iterator<Item = &Planned> {
        self.runs.values().flatten()
    }

    pub(super) fn of(&self, part: Ref) -> &[Planned] {
        (self.turns.get(&part))
            .and_then(|turn| self.runs.get(turn))
            .map_or(&[], Vec::as_slice)
    }

    pub(super) fn of_mut(&mut self, part: Ref) -> &mut [Planned] {
        (self.turns.get(&part))
            .and_then(|turn| self.runs.get_mut(turn))
            .map_or(&mut [], Vec::as_mut_slice)
    }

    /// Swaps `part`'s faces for `faces`: where its old ones stood, or at the
    /// end where it had none.
    pub(super) fn replace(&mut self, part: Ref, faces: Vec<Planned>) {
        if faces.is_empty() {
            if let Some(turn) = self.turns.remove(&part) {
                self.runs.remove(&turn);
            }
            return;
        }
        let next = &mut self.next;
        let turn = *self.turns.entry(part).or_insert_with(|| {
            *next += 1;
            *next
        });
        self.runs.insert(turn, faces);
    }
}
