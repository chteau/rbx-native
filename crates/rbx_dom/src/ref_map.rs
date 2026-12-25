//! A map from referents. A run looks instances up by the hundred thousand a
//! frame, most of them not in the processor's caches, and a hash table reads
//! two places in memory to find one. Referents are handed out in order from
//! 0, so a page of them is found by dividing.

use std::fmt;

use rustc_hash::FxHashMap as HashMap;

use crate::reference::Ref;

const PAGE: usize = 64;
/// Referents from here up are hashed: a client numbers what it makes itself
/// from a billion, and a file may number things as it likes.
const PAGED: usize = 1 << 22;

#[derive(Clone)]
struct Page<T> {
    held: usize,
    slots: [Option<T>; PAGE],
}

/// `HashMap<Ref, T>`, as far as a DOM needs one.
#[derive(Clone)]
pub(crate) struct RefMap<T> {
    /// A page nobody is in isn't kept, so what a long game made and
    /// destroyed costs a pointer per page.
    pages: Vec<Option<Box<Page<T>>>>,
    far: HashMap<Ref, T>,
}

impl<T> Default for RefMap<T> {
    fn default() -> Self {
        RefMap {
            pages: Vec::new(),
            far: HashMap::default(),
        }
    }
}

impl<T> RefMap<T> {
    #[inline]
    pub(crate) fn get(&self, referent: &Ref) -> Option<&T> {
        let at = referent.value() as usize;
        if at >= PAGED {
            return self.far.get(referent);
        }
        self.pages.get(at / PAGE)?.as_ref()?.slots[at % PAGE].as_ref()
    }

    #[inline]
    pub(crate) fn get_mut(&mut self, referent: &Ref) -> Option<&mut T> {
        let at = referent.value() as usize;
        if at >= PAGED {
            return self.far.get_mut(referent);
        }
        self.pages.get_mut(at / PAGE)?.as_mut()?.slots[at % PAGE].as_mut()
    }

    pub(crate) fn contains_key(&self, referent: &Ref) -> bool {
        self.get(referent).is_some()
    }

    pub(crate) fn insert(&mut self, referent: Ref, value: T) -> Option<T> {
        let at = referent.value() as usize;
        if at >= PAGED {
            return self.far.insert(referent, value);
        }
        if self.pages.len() <= at / PAGE {
            self.pages.resize_with(at / PAGE + 1, || None);
        }
        let page = self.pages[at / PAGE].get_or_insert_with(|| {
            Box::new(Page {
                held: 0,
                slots: [const { None }; PAGE],
            })
        });
        let old = page.slots[at % PAGE].replace(value);
        page.held += usize::from(old.is_none());
        old
    }

    pub(crate) fn remove(&mut self, referent: &Ref) -> Option<T> {
        let at = referent.value() as usize;
        if at >= PAGED {
            return self.far.remove(referent);
        }
        let slot = self.pages.get_mut(at / PAGE)?;
        let page = slot.as_mut()?;
        let old = page.slots[at % PAGE].take()?;
        page.held -= 1;
        if page.held == 0 {
            *slot = None;
        }
        Some(old)
    }

    /// Everything held, those numbered from 0 first and in order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (Ref, &T)> {
        let paged = self.pages.iter().enumerate().flat_map(|(n, page)| {
            let slots = page.iter().flat_map(|page| page.slots.iter().enumerate());
            slots.filter_map(move |(i, slot)| {
                Some((Ref::new((n * PAGE + i) as u32), slot.as_ref()?))
            })
        });
        paged.chain(self.far.iter().map(|(r, value)| (*r, value)))
    }
}

impl<T: PartialEq> PartialEq for RefMap<T> {
    fn eq(&self, other: &Self) -> bool {
        self.iter().all(|(r, value)| other.get(&r) == Some(value))
            && other.iter().all(|(r, _)| self.contains_key(&r))
    }
}

impl<T: fmt::Debug> fmt::Debug for RefMap<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

impl<T> std::ops::Index<&Ref> for RefMap<T> {
    type Output = T;

    fn index(&self, referent: &Ref) -> &T {
        self.get(referent).expect("no such referent")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn it_holds_what_a_map_does() {
        let mut ours = RefMap::default();
        let mut theirs = BTreeMap::new();
        let mut dice = 5u64;
        for n in 0..20_000u32 {
            dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let roll = (dice >> 40) as u32;
            // Close together, around the end of the pages, and a client's.
            let referent = Ref::new(match roll % 4 {
                0 | 1 => roll % 700,
                2 => PAGED as u32 - 50 + roll % 100,
                _ => (1 << 30) + roll % 100,
            });
            match roll % 7 {
                0..=3 => assert_eq!(ours.insert(referent, n), theirs.insert(referent, n)),
                4 | 5 => assert_eq!(ours.remove(&referent), theirs.remove(&referent)),
                _ => assert_eq!(ours.get_mut(&referent), theirs.get_mut(&referent)),
            }
            assert_eq!(ours.get(&referent), theirs.get(&referent));
        }
        let mut walked: Vec<_> = ours.iter().map(|(r, n)| (r, *n)).collect();
        walked.sort_unstable();
        assert_eq!(walked, theirs.clone().into_iter().collect::<Vec<_>>());
        assert!(ours == ours.clone());

        for referent in theirs.keys() {
            assert!(ours.remove(referent).is_some());
        }
        assert!(ours.pages.iter().all(Option::is_none), "empty pages go");
        assert!(ours == RefMap::default());
    }
}
