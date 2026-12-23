//! A plan's entries, found by the part they draw without reading the list:
//! an edit looks its part up a few times, and a big place holds tens of
//! thousands of mesh parts.

use std::collections::HashMap;
use std::ops::Deref;

use rbx_dom::Ref;

use super::Entry;

#[derive(Default, Clone)]
pub(super) struct Entries {
    list: Vec<Entry>,
    at: HashMap<Ref, usize>,
}

impl Deref for Entries {
    type Target = [Entry];

    fn deref(&self) -> &[Entry] {
        &self.list
    }
}

impl FromIterator<Entry> for Entries {
    fn from_iter<I: IntoIterator<Item = Entry>>(entries: I) -> Self {
        let mut all = Entries::default();
        for entry in entries {
            all.put(entry);
        }
        all
    }
}

impl Entries {
    pub(super) fn of(&self, referent: Ref) -> Option<&Entry> {
        self.at.get(&referent).map(|&at| &self.list[at])
    }

    pub(super) fn of_mut(&mut self, referent: Ref) -> Option<&mut Entry> {
        self.at.get(&referent).map(|&at| &mut self.list[at])
    }

    /// Puts `entry` where its part's old one stood, or last.
    pub(super) fn put(&mut self, entry: Entry) {
        match self.at.get(&entry.referent) {
            Some(&at) => self.list[at] = entry,
            None => {
                self.at.insert(entry.referent, self.list.len());
                self.list.push(entry);
            }
        }
    }

    /// The last entry takes the place of the one taken out: the order only
    /// decides which batch the renderer builds first.
    pub(super) fn take(&mut self, referent: Ref) {
        let Some(at) = self.at.remove(&referent) else {
            return;
        };
        self.list.swap_remove(at);
        if let Some(moved) = self.list.get(at) {
            self.at.insert(moved.referent, at);
        }
    }
}
