//! Bringing the rows in line with a few changes, at the cost of the changes.
//!
//! A running game adds and removes instances all the time, and building
//! every row again for each batch cost the whole place per step: on a place
//! of 430,000 instances, a second of the UI thread for every frame shown.
//! So the changes are only noted as they land ([`Stale`]), and
//! [`Explorer::refresh`] rebuilds the child lists they touched and the rows
//! on the way down to them; every other row is the one already there. What
//! comes out is what [`Explorer::from_dom`] would build.

use std::rc::Rc;

use rbx_dom::Change;

use super::*;

/// The most instances noted one by one. Past it the whole tree is stale: a
/// set that only grows while nothing reads it must not grow for ever.
const MOST_NOTED: usize = 50_000;

/// What changes have left out of date in an [`Explorer`]'s rows.
#[derive(Default)]
pub(crate) struct Stale {
    /// Instances whose child list gained, lost or re-sorted a row; `None`
    /// is the root level.
    lists: HashSet<Option<Ref>>,
    /// Instances whose own row reads differently (another name, class or
    /// place in the tree): built again with everything under them.
    rows: HashSet<Ref>,
    /// Too much to list: only a whole rebuild will do.
    whole: bool,
}

impl Stale {
    pub(crate) fn is_empty(&self) -> bool {
        !self.whole && self.lists.is_empty() && self.rows.is_empty()
    }

    /// Whether [`Explorer::refresh`] can no longer catch up, see
    /// [`MOST_NOTED`].
    pub(crate) fn whole(&self) -> bool {
        self.whole
    }

    /// Notes what `changes` leave out of date, read against `dom`. Asked
    /// twice per batch, before the changes reach `dom` and after: the
    /// parent an instance left is only there before, the one it came to
    /// only after.
    pub(crate) fn note(&mut self, dom: &WeakDom, changes: &[Change]) {
        if self.whole {
            return;
        }
        for change in changes {
            let referent = match change {
                Change::Property { referent, name } if name == "Name" || name == ICON_PROPERTY => {
                    *referent
                }
                Change::Property { .. } => continue,
                Change::Parent { referent, .. }
                | Change::Added(referent)
                | Change::Removed(referent)
                | Change::Class(referent) => *referent,
            };
            if dom.get(referent).is_some() {
                self.lists.insert(dom.parent(referent));
            }
            self.rows.insert(referent);
        }
        if self.lists.len() + self.rows.len() > MOST_NOTED {
            *self = Stale {
                whole: true,
                ..Stale::default()
            };
        }
    }
}

impl Explorer {
    /// Brings the rows in line with `dom` for what `stale` names, leaving
    /// them as [`Explorer::from_dom`] would build them: a row that stays
    /// keeps its `TreeItem`, and one built again is open if it was.
    ///
    /// Costs the child lists that changed (each re-read and re-sorted
    /// whole), the lists on the way down to them, and the subtrees that
    /// came or moved; nothing of the rest of the place. Not for a `stale`
    /// that is [`Stale::whole`].
    pub(crate) fn refresh(
        &self,
        dom: &WeakDom,
        stale: &Stale,
        folder_colors: &FolderColors,
        place: &Path,
    ) {
        let mut lists = stale.lists.clone();
        lists.extend(
            (stale.rows.iter())
                .filter(|row| dom.get(**row).is_some())
                .map(|row| dom.parent(*row)),
        );
        // Every row with a stale list somewhere under it.
        let mut above = HashSet::new();
        for list in &lists {
            let mut at = *list;
            while let Some(reference) = at.filter(|reference| above.insert(*reference)) {
                at = dom.parent(reference);
            }
        }
        let rows = &mut *self.rows.borrow_mut();
        let roots = std::mem::take(&mut rows.all_items);
        let mut pass = Pass {
            dom,
            lists: &lists,
            stale: &stale.rows,
            above: &above,
            rows,
            folder_colors,
            place,
            built: Vec::new(),
            dropped: Vec::new(),
        };
        let roots = pass.list(None, &roots);
        let Pass { built, dropped, .. } = pass;
        rows.all_items = roots;
        // A row built again (renamed, moved) is open if the one it
        // replaces was.
        let mut open = HashSet::new();
        expanded_ids(&dropped, &mut open);
        if !open.is_empty() {
            reopen(&built, &open);
        }
        rows.forget(dom, &dropped);
    }
}

/// One [`Explorer::refresh`].
struct Pass<'a> {
    dom: &'a WeakDom,
    lists: &'a HashSet<Option<Ref>>,
    stale: &'a HashSet<Ref>,
    above: &'a HashSet<Ref>,
    rows: &'a mut Rows,
    folder_colors: &'a FolderColors,
    place: &'a Path,
    /// Rows built from the DOM, and the old rows no list holds any more.
    built: Vec<TreeItem>,
    dropped: Vec<TreeItem>,
}

impl Pass<'_> {
    /// `parent`'s child rows as they are now, `old` being what they were.
    fn list(&mut self, parent: Option<Ref>, old: &[TreeItem]) -> Vec<TreeItem> {
        if !self.lists.contains(&parent) {
            // The same rows in the same order; some have a stale list
            // further down.
            return old.iter().map(|item| self.kept(item)).collect();
        }
        let dom = self.dom;
        let children = match parent {
            Some(parent) => dom.get(parent).map_or(&[][..], |parent| parent.children()),
            None => dom.root_refs(),
        };
        let mut was: HashMap<Ref, &TreeItem> = old
            .iter()
            .filter_map(|item| Some((item_ref(&item.id)?, item)))
            .collect();
        let mut parent_path = None;
        let mut now = Vec::with_capacity(children.len());
        for &child in children {
            let Some(instance) = dom.get(child) else {
                continue;
            };
            let item = match was.remove(&child) {
                Some(item) if !self.stale.contains(&child) => self.kept(item),
                replaced => {
                    self.dropped.extend(replaced.cloned());
                    let parent_path = parent_path.get_or_insert_with(|| {
                        parent
                            .and_then(|parent| crate::folder_colors::path_of(dom, parent))
                            .unwrap_or_default()
                    });
                    let Some(node) = node(dom, child, parent_path) else {
                        continue;
                    };
                    let built =
                        self.rows
                            .add(std::slice::from_ref(&node), self.folder_colors, self.place);
                    self.built.extend(built.iter().cloned());
                    let Some(item) = built.into_iter().next() else {
                        continue;
                    };
                    item
                }
            };
            now.push((instance, item));
        }
        self.dropped.extend(was.into_values().cloned());
        // The same stable sort over the same DOM order `roots` and `node`
        // make, so ties land where a whole rebuild puts them.
        match parent {
            Some(_) => {
                let mut keyed: Vec<_> = now
                    .into_iter()
                    .map(|(instance, item)| (explorer_order(instance.class()), instance, item))
                    .collect();
                keyed.sort_by(|left, right| {
                    child_order((left.0, left.1.name()), (right.0, right.1.name()))
                });
                keyed.into_iter().map(|(_, _, item)| item).collect()
            }
            None => {
                now.sort_by(|(left, _), (right, _)| {
                    root_order((left.class(), left.name()), (right.class(), right.name()))
                });
                now.into_iter().map(|(_, item)| item).collect()
            }
        }
    }

    /// A row that stays, with its child list brought up to date if a stale
    /// one sits at or under it.
    fn kept(&mut self, item: &TreeItem) -> TreeItem {
        let mut kept = item.clone();
        if let Some(reference) = item_ref(&item.id).filter(|r| self.above.contains(r)) {
            kept.children = Rc::new(self.list(Some(reference), &item.children));
        }
        kept
    }
}

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
