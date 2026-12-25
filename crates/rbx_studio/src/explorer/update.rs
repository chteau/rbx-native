//! Bringing the rows in line with a few changes, at the cost of the changes.
//!
//! An edit changes a handful of instances and a running game a few more
//! every frame, and building every row again for each cost the whole place:
//! on one of 430,000 instances, a second of the UI thread. So the changes
//! are only noted as they land ([`Stale`]), and [`Explorer::refresh`] edits
//! the child lists they touched and rebuilds the rows they name; every other
//! row is the one already there. What comes out is what
//! [`Explorer::from_dom`] would build.

use std::rc::Rc;

use rbx_dom::Change;

use super::*;

/// The most instances noted one by one. Past it the whole tree is stale: a
/// set that only grows while nothing reads it must not grow for ever.
const MOST_NOTED: usize = 50_000;

/// How many rows of one list are placed one at a time. Each looks through
/// the list for its place, so past this the list is sorted again instead.
const FEW: usize = 16;

/// What changes have left out of date in an [`Explorer`]'s rows.
#[derive(Debug, Default)]
pub(crate) struct Stale {
    /// Instances whose own row comes, goes, moves or reads differently
    /// (another name, class or icon): built again with everything under it.
    /// Which lists that touches is read from the rows, for the one an
    /// instance left, and from the DOM, for the one it is in.
    rows: HashSet<Ref>,
    /// Too much to list: only a whole rebuild will do.
    whole: bool,
}

impl Stale {
    pub(crate) fn is_empty(&self) -> bool {
        !self.whole && self.rows.is_empty()
    }

    /// Whether [`Explorer::refresh`] can no longer catch up, see
    /// [`MOST_NOTED`].
    pub(crate) fn whole(&self) -> bool {
        self.whole
    }

    /// Notes what `changes` leave out of date. The values are read when the
    /// rows are refreshed, so a log can be noted before or after it lands,
    /// and one the other way round (an undo) reads the same.
    pub(crate) fn note(&mut self, changes: &[Change]) {
        for change in changes {
            match change {
                Change::Property { referent, name } if name == "Name" || name == ICON_PROPERTY => {
                    self.row(*referent)
                }
                Change::Property { .. } => {}
                Change::Parent { referent, .. }
                | Change::Added(referent)
                | Change::Removed(referent)
                | Change::Class(referent) => self.row(*referent),
            }
        }
    }

    pub(super) fn row(&mut self, referent: Ref) {
        if self.whole {
            return;
        }
        self.rows.insert(referent);
        if self.rows.len() > MOST_NOTED {
            *self = Stale {
                whole: true,
                ..Stale::default()
            };
        }
    }

    /// Lets go of the instances that had no row and have none now: a plugin
    /// builds its windows out of instances parented to nil, and none of that
    /// is an edit the Explorer shows.
    pub(crate) fn retain_listed(&mut self, explorer: &Explorer, dom: &WeakDom) {
        let rows = explorer.rows.borrow();
        self.rows
            .retain(|row| rows.known.contains_key(row) || dom.in_tree(*row));
    }
}

impl Explorer {
    /// Brings the rows in line with `dom` for what `stale` names, leaving
    /// them as [`Explorer::from_dom`] would build them: a row that stays
    /// keeps its `TreeItem`, and one built again is open if it was.
    ///
    /// Costs a look through the child lists that changed and the ones on the
    /// way down to them, and the subtrees that came or moved; nothing of the
    /// rest of the place. Not for a `stale` that is [`Stale::whole`].
    pub(crate) fn refresh(
        &self,
        dom: &WeakDom,
        stale: &Stale,
        folder_colors: &FolderColors,
        place: &Path,
    ) {
        let rows = &mut *self.rows.borrow_mut();
        // Each list with a row that leaves, arrives or is built again.
        let mut lists: HashMap<Option<Ref>, HashSet<Ref>> = HashMap::new();
        for &row in &stale.rows {
            if let Some(known) = rows.known.get(&row) {
                lists.entry(known.parent).or_default().insert(row);
            }
            if dom.in_tree(row) {
                lists.entry(dom.parent(row)).or_default().insert(row);
            }
        }
        // And, for each list on the way down to one, the rows to go through.
        let mut below: HashMap<Option<Ref>, HashSet<Ref>> = HashMap::new();
        for list in lists.keys() {
            let mut at = *list;
            while let Some(reference) = at {
                at = dom.parent(reference);
                if !below.entry(at).or_default().insert(reference) {
                    break;
                }
            }
        }
        let mut roots = std::mem::take(&mut rows.all_items);
        let mut pass = Pass {
            dom,
            lists: &lists,
            stale: &stale.rows,
            below: &below,
            rows,
            folder_colors,
            place,
            built: Vec::new(),
            dropped: Vec::new(),
        };
        pass.list(None, &mut roots);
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
        rows.seen = follow::Seen::of(dom);
    }
}

/// One [`Explorer::refresh`].
struct Pass<'a> {
    dom: &'a WeakDom,
    lists: &'a HashMap<Option<Ref>, HashSet<Ref>>,
    stale: &'a HashSet<Ref>,
    below: &'a HashMap<Option<Ref>, HashSet<Ref>>,
    rows: &'a mut Rows,
    folder_colors: &'a FolderColors,
    place: &'a Path,
    /// Rows built from the DOM, and the old rows no list holds any more.
    built: Vec<TreeItem>,
    dropped: Vec<TreeItem>,
}

impl<'a> Pass<'a> {
    /// Makes `items`, `parent`'s child rows as they were, what they are now,
    /// and every stale list under them.
    fn list(&mut self, parent: Option<Ref>, items: &mut Vec<TreeItem>) {
        if let Some(stale) = self.lists.get(&parent) {
            if stale.len() <= FEW {
                self.patch(parent, items, stale);
            } else {
                self.sort_again(parent, items);
            }
        }
        let Some(below) = self.below.get(&parent) else {
            return;
        };
        // One built again above has its own children right already.
        let below: Vec<Ref> = (below.iter().copied())
            .filter(|row| !self.stale.contains(row))
            .collect();
        let at: Vec<(Ref, usize)> = if below.len() <= FEW {
            (below.into_iter())
                .filter_map(|row| Some((row, index_of(items, row)?)))
                .collect()
        } else {
            let below: HashSet<Ref> = below.into_iter().collect();
            (items.iter().enumerate())
                .filter_map(|(at, item)| Some((item_ref(&item.id)?, at)))
                .filter(|(row, _)| below.contains(row))
                .collect()
        };
        for (row, at) in at {
            self.list(Some(row), Rc::make_mut(&mut items[at].children));
        }
    }

    /// A few rows of a list, taken out and put back where they sort now.
    fn patch(&mut self, parent: Option<Ref>, items: &mut Vec<TreeItem>, stale: &HashSet<Ref>) {
        for &row in stale {
            if let Some(at) = index_of(items, row) {
                self.dropped.push(items.remove(at));
            }
        }
        let children = self.children(parent);
        let parent_path = self.parent_path(parent);
        for &row in stale {
            // Not under this parent any more, or not at all.
            if !self.dom.in_tree(row) || self.dom.parent(row) != parent {
                continue;
            }
            let Some(item) = self.build(row, parent, &parent_path) else {
                continue;
            };
            let at = self.place_for(row, parent, items, children);
            items.insert(at, item);
        }
    }

    /// Where `row`, one of `children`, goes among `items`, which are sorted.
    fn place_for(
        &self,
        row: Ref,
        parent: Option<Ref>,
        items: &[TreeItem],
        children: &[Ref],
    ) -> usize {
        let Some(instance) = self.dom.get(row) else {
            return items.len();
        };
        let order = explorer_order(instance.class());
        // Every other row here is one the changes left alone, so what it was
        // built from is what it is.
        let compare = |item: &TreeItem| {
            let class = self.rows.class_of(&item.id).unwrap_or_default();
            match parent {
                Some(_) => child_order(
                    (explorer_order(class), &item.label),
                    (order, instance.name()),
                ),
                None => root_order((class, &item.label), (instance.class(), instance.name())),
            }
        };
        let from = items.partition_point(|item| compare(item).is_lt());
        let ties = items[from..].partition_point(|item| compare(item).is_eq());
        // Rows that sort the same keep the DOM's order. What arrives mostly
        // arrives last, which needs no look at where the others are.
        if ties == 0 || children.last() == Some(&row) {
            return from + ties;
        }
        let position = |of: Ref| children.iter().position(|&child| child == of);
        let own = position(row);
        from + items[from..from + ties]
            .partition_point(|item| item_ref(&item.id).and_then(position) < own)
    }

    /// The whole of a list read and sorted again, for one much changed.
    fn sort_again(&mut self, parent: Option<Ref>, items: &mut Vec<TreeItem>) {
        let mut was: HashMap<Ref, TreeItem> = items
            .drain(..)
            .filter_map(|item| Some((item_ref(&item.id)?, item)))
            .collect();
        let dom = self.dom;
        let children = self.children(parent);
        let parent_path = self.parent_path(parent);
        let mut now = Vec::with_capacity(children.len());
        for &child in children {
            let Some(instance) = dom.get(child) else {
                continue;
            };
            let item = match was.remove(&child) {
                Some(item) if !self.stale.contains(&child) => Some(item),
                replaced => {
                    self.dropped.extend(replaced);
                    self.build(child, parent, &parent_path)
                }
            };
            if let Some(item) = item {
                now.push((explorer_order(instance.class()), instance, item));
            }
        }
        self.dropped.extend(was.into_values());
        // The same stable sort over the same DOM order `roots` and `node`
        // make, so ties land where a whole rebuild puts them.
        now.sort_by(|left, right| match parent {
            Some(_) => child_order((left.0, left.1.name()), (right.0, right.1.name())),
            None => root_order(
                (left.1.class(), left.1.name()),
                (right.1.class(), right.1.name()),
            ),
        });
        items.extend(now.into_iter().map(|(_, _, item)| item));
    }

    fn children(&self, parent: Option<Ref>) -> &'a [Ref] {
        match parent {
            Some(parent) => (self.dom.get(parent)).map_or(&[][..], |parent| parent.children()),
            None => self.dom.root_refs(),
        }
    }

    fn parent_path(&self, parent: Option<Ref>) -> String {
        parent
            .and_then(|parent| crate::folder_colors::path_of(self.dom, parent))
            .unwrap_or_default()
    }

    /// `row` and everything under it, from the DOM.
    fn build(&mut self, row: Ref, parent: Option<Ref>, parent_path: &str) -> Option<TreeItem> {
        let node = node(self.dom, row, parent_path)?;
        let item = self
            .rows
            .add(
                std::slice::from_ref(&node),
                parent,
                self.folder_colors,
                self.place,
            )
            .pop()?;
        self.built.push(item.clone());
        Some(item)
    }
}

fn index_of(items: &[TreeItem], row: Ref) -> Option<usize> {
    let id = item_id(row);
    items.iter().position(|item| item.id == id)
}

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
