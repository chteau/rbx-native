//! Knowing whether a change log is all that happened since the rows were
//! last right.
//!
//! The rows are patched from the log of each edit (see [`update`]), which is
//! only as good as the log: an edit whose changes were drained and never
//! shown to the Explorer would leave a row behind for good. So the rows
//! remember how many changes the DOM had logged when they last matched it,
//! and [`Explorer::catch_up`] counts: a log that accounts for every one of
//! them is enough, and anything else is looked for by comparing the rows
//! with the DOM, which walks the place but builds nothing.
//!
//! [`update`]: super::update

use rbx_dom::{Change, WeakDom};

use super::*;

/// A DOM as the rows last matched it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct Seen {
    mutations: u64,
    /// [`WeakDom::tree_version`]: moved by what reshapes a tree without a
    /// log too.
    tree: u64,
}

impl Seen {
    pub(super) fn of(dom: &WeakDom) -> Seen {
        Seen {
            mutations: dom.mutations(),
            tree: dom.tree_version(),
        }
    }
}

impl Explorer {
    /// Takes `dom` as what the rows show, but for what the caller has noted
    /// in the [`Stale`] it keeps: for a change that reaches `dom` around its
    /// log (a run's mirror, a plugin's own instances moved in and out).
    pub(crate) fn accept(&self, dom: &WeakDom) {
        self.rows.borrow_mut().seen = Seen::of(dom);
    }

    /// Notes in `stale` all that keeps the rows from showing `dom`.
    ///
    /// `changes` is a log drained from `dom`, or from another state of the
    /// same place that it turned into this one: an undo hands over the log
    /// of the step it takes back. What `dom` still has in its log is read
    /// too, so an edit not drained yet passes nothing.
    pub(crate) fn catch_up(&self, dom: &WeakDom, changes: &[Change], stale: &mut Stale) {
        let seen = self.rows.borrow().seen;
        let now = Seen::of(dom);
        if now == seen {
            return;
        }
        let missed = now.mutations.abs_diff(seen.mutations);
        let waiting = dom.changes();
        let logged = changes.iter().chain(waiting);
        // A tree that changed shape under a log that says it did not is a
        // log with something missing.
        let reshaped = logged
            .clone()
            .any(|change| !matches!(change, Change::Property { .. }));
        if missed <= logged.count() as u64 && (now.tree == seen.tree || reshaped) {
            stale.note(changes);
            stale.note(waiting);
        } else {
            self.compare(dom, stale);
        }
        self.accept(dom);
    }

    /// Notes every row that is not what `dom` holds, by looking at them all.
    fn compare(&self, dom: &WeakDom, stale: &mut Stale) {
        let rows = self.rows.borrow();
        rows.compare_list(dom, None, &rows.all_items, stale);
    }
}

impl Rows {
    fn compare_list(
        &self,
        dom: &WeakDom,
        parent: Option<Ref>,
        items: &[TreeItem],
        stale: &mut Stale,
    ) {
        let children = match parent {
            Some(parent) => (dom.get(parent)).map_or(&[][..], |parent| parent.children()),
            None => dom.root_refs(),
        };
        let mut listed: HashMap<Ref, (usize, &TreeItem)> = items
            .iter()
            .enumerate()
            .filter_map(|(at, item)| Some((item_ref(&item.id)?, (at, item))))
            .collect();
        // The rows still here, in the DOM's order, as the places they have
        // in the list: how rows that sort the same are told to be in order.
        let mut kept: Vec<(usize, i32, &str, &str)> = Vec::with_capacity(children.len());
        for &child in children {
            let Some(instance) = dom.get(child) else {
                continue;
            };
            let (class, name) = (instance.class(), instance.name());
            let same = listed.remove(&child).filter(|(_, item)| {
                item.label == *name
                    && self.class_at(child) == Some(class)
                    && self.custom_uris.get(&item.id).map(String::as_str) == icon_uri(instance)
            });
            match same {
                Some((at, item)) => {
                    kept.push((at, explorer_order(class), class, name));
                    if !(item.children.is_empty() && instance.children().is_empty()) {
                        self.compare_list(dom, Some(child), &item.children, stale);
                    }
                }
                None => stale.row(child),
            }
        }
        // What is left has gone, or hangs somewhere else.
        for gone in listed.into_keys() {
            stale.row(gone);
        }
        kept.sort_by(|left, right| match parent {
            Some(_) => child_order((left.1, left.3), (right.1, right.3)),
            None => root_order((left.2, left.3), (right.2, right.3)),
        });
        if !kept.is_sorted_by_key(|&(at, ..)| at) {
            for item in items {
                if let Some(row) = item_ref(&item.id) {
                    stale.row(row);
                }
            }
        }
    }
}

#[cfg(test)]
impl Explorer {
    /// Panics where these rows are not the ones a whole rebuild gives: every
    /// test that edits a place through the shell checks its rows with this.
    pub(crate) fn assert_as_rebuilt(
        &self,
        dom: &WeakDom,
        folder_colors: &FolderColors,
        place: &Path,
    ) {
        fn assert_same(items: &[TreeItem], rebuilt: &[TreeItem]) {
            let read = |items: &[TreeItem]| -> Vec<(SharedString, SharedString)> {
                (items.iter())
                    .map(|item| (item.id.clone(), item.label.clone()))
                    .collect()
            };
            assert_eq!(read(items), read(rebuilt), "a row was left behind");
            for (item, rebuilt) in items.iter().zip(rebuilt) {
                assert_same(&item.children, &rebuilt.children);
            }
        }
        let rows = self.rows.borrow();
        let rebuilt = Explorer::from_dom(dom, rows.pack, folder_colors, place);
        let rebuilt = rebuilt.rows.borrow();
        assert_same(&rows.all_items, &rebuilt.all_items);
        assert_eq!(rows.known.len(), rebuilt.known.len());
        for (row, known) in &rebuilt.known {
            assert_eq!(rows.known[row].parent, known.parent, "{row:?}");
            assert_eq!(rows.class_at(*row), rebuilt.class_at(*row), "{row:?}");
        }
        assert_eq!(rows.folder_paths, rebuilt.folder_paths);
        assert_eq!(rows.tints, rebuilt.tints);
        assert_eq!(rows.custom_uris, rebuilt.custom_uris);
    }
}

#[cfg(test)]
#[path = "follow_tests.rs"]
mod tests;
