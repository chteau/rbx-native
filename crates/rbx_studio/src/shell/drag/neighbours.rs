//! The boxes a handle drag can soft-snap onto: every drawn part in the
//! workspace except whichever the selection carries, a group drag carries
//! all of them together, so none should pull the others.
//!
//! Reading them walks the whole workspace, and only the press on a handle
//! looks at them (see `WorkspaceView::grab_guides`), so an edit or a new
//! selection just drops the list and the press reads it again, from the
//! place as it stands then.

use std::cell::RefCell;
use std::rc::Rc;

use glam::Mat4;
use gpui_kit::Context;
use rbx_dom::Ref;
use rbx_viewer::pick;

use crate::shell::Shell;

/// The list as last read, `None` once something it was read from changed.
#[derive(Default)]
pub(in crate::shell) struct SnapNeighbours(RefCell<Option<Rc<Vec<Mat4>>>>);

impl SnapNeighbours {
    fn forget(&self) {
        self.0.take();
    }

    fn get(&self, read: impl FnOnce() -> Vec<Mat4>) -> Rc<Vec<Mat4>> {
        self.0
            .borrow_mut()
            .get_or_insert_with(|| Rc::new(read()))
            .clone()
    }
}

impl Shell {
    /// Called when the selection changes, after an edit moved something
    /// other than it (see `Shell::reflect_changes`), and when the Animation
    /// Editor stages or unstages a rig.
    pub(in crate::shell) fn forget_snap_neighbours(&self) {
        self.snap_neighbours.forget();
    }

    /// Tells the viewport where to ask for the boxes, once, as the shell is
    /// built.
    pub(in crate::shell) fn offer_snap_neighbours(&self, cx: &mut Context<Self>) {
        let shell = cx.weak_entity();
        self.viewport.update(cx, |viewport, _| {
            viewport.set_neighbours(move |cx| {
                shell
                    .upgrade()
                    .map(|shell| shell.read(cx).snap_neighbours())
                    .unwrap_or_default()
            })
        });
    }

    /// While a rig is staged the rest of the place is hidden (see
    /// `Shell::stage_rig`), and a hidden part is no more a snap target than
    /// it is a click target (see `pick::parts_along`): only the rig's own
    /// parts are offered then.
    fn snap_neighbours(&self) -> Rc<Vec<Mat4>> {
        self.snap_neighbours.get(|| {
            let staged = self.anim.staged;
            let on_stage = |referent: Ref| {
                staged.is_none_or(|model| {
                    std::iter::successors(Some(referent), |&at| self.dom.parent(at))
                        .any(|at| at == model)
                })
            };
            // Everything the selection carries is left out, a selected
            // `Model`'s own parts included, which `covered` holds and the
            // selection itself does not.
            pick::drawable_parts(&self.dom, &self.database)
                .filter(|&referent| on_stage(referent))
                .filter(|referent| !self.covered.contains(referent))
                .filter_map(|referent| pick::model_of(&self.dom, referent))
                .collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use glam::{Mat4, Vec3};

    use super::SnapNeighbours;

    #[test]
    fn the_list_is_read_once_per_change_and_only_when_asked_for() {
        let reads = Cell::new(0);
        let at = Cell::new(1.0);
        let read = || {
            reads.set(reads.get() + 1);
            vec![Mat4::from_translation(Vec3::splat(at.get()))]
        };
        let list = SnapNeighbours::default();
        // A hundred edits and no drag read nothing.
        for _ in 0..100 {
            list.forget();
        }
        assert_eq!(reads.get(), 0);

        // The first press reads it, the next finds it.
        assert_eq!(list.get(read)[0].w_axis.x, 1.0);
        assert_eq!(list.get(read)[0].w_axis.x, 1.0);
        assert_eq!(reads.get(), 1);

        // Something moved: the press after it sees where it is now.
        at.set(2.0);
        list.forget();
        assert_eq!(list.get(read)[0].w_axis.x, 2.0);
        assert_eq!(reads.get(), 2);
    }
}
