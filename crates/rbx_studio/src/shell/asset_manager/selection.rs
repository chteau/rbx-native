//! Which assets are selected. Kept by asset rather than by place in the
//! list, so sorting, filtering and a fresh look at the place don't lose it.

use std::collections::HashSet;

use rbx_assets::AssetRef;

#[derive(Default)]
pub(super) struct Selection {
    picked: HashSet<AssetRef>,
    /// The one the keyboard is on, which the detail pane shows.
    cursor: Option<AssetRef>,
    /// Where a Shift range starts.
    anchor: Option<AssetRef>,
}

impl Selection {
    pub(super) fn has(&self, key: &AssetRef) -> bool {
        self.picked.contains(key)
    }

    pub(super) fn len(&self) -> usize {
        self.picked.len()
    }

    pub(super) fn cursor(&self) -> Option<&AssetRef> {
        self.cursor.as_ref()
    }

    pub(super) fn clear(&mut self) {
        *self = Selection::default();
    }

    /// Only `key`, as a plain click does.
    pub(super) fn only(&mut self, key: AssetRef) {
        self.picked.clear();
        self.picked.insert(key.clone());
        self.anchor = Some(key.clone());
        self.cursor = Some(key);
    }

    /// Adds or drops `key`, as a Ctrl click does.
    pub(super) fn toggle(&mut self, key: AssetRef) {
        if !self.picked.remove(&key) {
            self.picked.insert(key.clone());
        }
        self.anchor = Some(key.clone());
        self.cursor = Some(key);
    }

    /// Everything from the anchor to `to`, which is in `shown`.
    pub(super) fn range<'a>(&mut self, shown: impl Iterator<Item = &'a AssetRef>, to: &AssetRef) {
        let from = self.anchor.get_or_insert_with(|| to.clone()).clone();
        let mut picked = HashSet::new();
        let mut inside = false;
        let mut closed = false;
        for key in shown {
            let end = *key == from || key == to;
            if inside || end {
                picked.insert(key.clone());
            }
            if end {
                closed = inside || from == *to;
                inside = !closed;
            }
            if closed {
                break;
            }
        }
        if !closed {
            // The anchor was filtered away.
            return self.only(to.clone());
        }
        self.picked = picked;
        self.cursor = Some(to.clone());
    }

    pub(super) fn all<'a>(&mut self, shown: impl Iterator<Item = &'a AssetRef>) {
        self.picked = shown.cloned().collect();
        if self.cursor.is_none() {
            self.cursor = self.picked.iter().min().cloned();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys() -> Vec<AssetRef> {
        (1..=5).map(AssetRef::Id).collect()
    }

    fn picked(selection: &Selection) -> Vec<u64> {
        let mut ids: Vec<u64> = keys()
            .iter()
            .filter(|key| selection.has(key))
            .map(|key| match key {
                AssetRef::Id(id) => *id,
                _ => unreachable!(),
            })
            .collect();
        ids.sort_unstable();
        ids
    }

    #[test]
    fn a_range_runs_from_the_last_plain_pick_either_way() {
        let mut selection = Selection::default();
        selection.only(AssetRef::Id(3));
        selection.range(keys().iter(), &AssetRef::Id(5));
        assert_eq!(picked(&selection), [3, 4, 5]);
        selection.range(keys().iter(), &AssetRef::Id(2));
        assert_eq!(picked(&selection), [2, 3]);
        selection.range(keys().iter(), &AssetRef::Id(3));
        assert_eq!(picked(&selection), [3]);
        assert_eq!(selection.cursor(), Some(&AssetRef::Id(3)));
    }

    #[test]
    fn a_range_from_something_filtered_away_is_one_pick() {
        let mut selection = Selection::default();
        selection.only(AssetRef::Id(9));
        selection.range(keys().iter(), &AssetRef::Id(2));
        assert_eq!(picked(&selection), [2]);
        assert_eq!(selection.len(), 1);
    }

    #[test]
    fn toggling_adds_and_drops_one() {
        let mut selection = Selection::default();
        selection.only(AssetRef::Id(1));
        selection.toggle(AssetRef::Id(4));
        assert_eq!(picked(&selection), [1, 4]);
        selection.toggle(AssetRef::Id(1));
        assert_eq!(picked(&selection), [4]);
        selection.all(keys().iter());
        assert_eq!(selection.len(), 5);
    }
}
