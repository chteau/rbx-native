//! Whether a client's GUI is still laid out as it stands. A frame rarely
//! changes any of it, and laying out a game's whole `PlayerGui` 60 times a
//! second costs more than the rest of a quiet client's step.

use std::collections::HashSet;

use rbx_dom::{Change, Ref, WeakDom};

use crate::journal::Journal;

/// What a layout reads besides the tree: the `PlayerGui`, the window, its
/// safe area and the faces text is measured in.
pub(super) type Given = (Ref, [f32; 2], [f32; 4], u64);

#[derive(Default)]
pub(super) struct Settled {
    given: Option<Given>,
    /// The `PlayerGui` and everything in it, as last laid out.
    inside: HashSet<Ref>,
    journal: Journal,
    stale: bool,
}

/// Properties a layout only writes, or that only colour what it placed:
/// a HUD fading in or a health bar changing colour moves nothing.
fn looks_only(name: &str) -> bool {
    name.ends_with("Color3")
        || name.ends_with("Transparency")
        || matches!(
            name,
            "AbsolutePosition"
                | "AbsoluteSize"
                | "AbsoluteRotation"
                | "AbsoluteContentSize"
                | "AbsoluteCanvasSize"
                | "TextBounds"
                | "TextFits"
                | "Color"
                | "Image"
        )
}

impl Settled {
    /// Takes note of `changes`, drained from the DOM's log (numbered from
    /// `first`).
    pub(super) fn note(&mut self, dom: &WeakDom, first: u64, changes: &[Change]) {
        let fresh = self.journal.fresh(first, changes);
        self.stale = self.stale || touches(dom, &self.inside, fresh);
    }

    /// Whether laying out with `given` would come out as it last did.
    pub(super) fn holds(&mut self, dom: &WeakDom, given: Given) -> bool {
        let log = self.journal.log(dom);
        self.stale = self.stale || touches(dom, &self.inside, log);
        !self.stale && self.journal.whole() && self.given == Some(given)
    }

    /// `given` was just laid out from `dom`. `follows`: it holds something
    /// placed by the world (a `BillboardGui`), so the next frame's differs.
    pub(super) fn laid(&mut self, dom: &WeakDom, given: Given, follows: bool) {
        self.inside.clear();
        let mut stack = vec![given.0];
        while let Some(at) = stack.pop() {
            if let Some(instance) = dom.get(at) {
                self.inside.insert(at);
                stack.extend(instance.children().iter().copied());
            }
        }
        self.journal.reset(dom);
        self.stale = follows;
        self.given = Some(given);
    }
}

/// Whether one of `changes` can move something in `inside`.
fn touches(dom: &WeakDom, inside: &HashSet<Ref>, changes: &[Change]) -> bool {
    changes.iter().any(|change| match change {
        Change::Property { referent, name } => inside.contains(referent) && !looks_only(name),
        Change::Parent { referent, new, .. } => {
            inside.contains(referent) || new.is_some_and(|new| inside.contains(&new))
        }
        // One moved out again since has a `Parent` change of its own.
        Change::Added(referent) => dom.parent(*referent).is_some_and(|p| inside.contains(&p)),
        Change::Removed(referent) | Change::Class(referent) => inside.contains(referent),
    })
}
