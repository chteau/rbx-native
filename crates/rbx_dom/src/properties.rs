//! An instance's property map. A running game reads properties hundreds of
//! thousands of times a second, and in an ordered tree each read was half a
//! dozen string comparisons at as many places in memory. An instance holds a
//! few dozen at most, so they stand in one block in name order, found by a
//! small tag of the name: a read scans a few cache lines of tags and
//! compares one string, and a copy is one block.

use std::fmt;

use crate::prop_name::PropName;
use crate::variant::Variant;

/// An instance's properties by name, in name order.
#[derive(Clone, Default)]
pub struct Properties {
    /// `tag` of each entry's name, in the entries' order.
    tags: Vec<u32>,
    entries: Vec<(PropName, Variant)>,
}

/// Tells most names apart from their length and both ends alone: names that
/// share a tag are told apart by comparing them.
#[inline]
fn tag(name: &str) -> u32 {
    let bytes = name.as_bytes();
    let len = bytes.len();
    let word = |at: usize| {
        u64::from(u32::from_le_bytes([
            bytes[at],
            bytes[at + 1],
            bytes[at + 2],
            bytes[at + 3],
        ]))
    };
    let mixed = if len >= 4 {
        word(0) | word(len - 4) << 32
    } else {
        bytes.iter().fold(0, |all, &b| all << 8 | u64::from(b))
    };
    // The middle tells `TopSurfaceInput` from `TopParamA` and the like.
    let middle = bytes.get(len / 2).copied().map_or(0, u64::from);
    let hash = (mixed ^ (len as u64) << 24 ^ middle << 56).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    (hash >> 32) as u32
}

type Pair = (PropName, Variant);
/// What [`Properties::iter`] walks.
pub type Iter<'a> =
    std::iter::Map<std::slice::Iter<'a, Pair>, fn(&'a Pair) -> (&'a PropName, &'a Variant)>;
/// What [`Properties::iter_mut`] walks.
pub type IterMut<'a> = std::iter::Map<
    std::slice::IterMut<'a, Pair>,
    fn(&'a mut Pair) -> (&'a PropName, &'a mut Variant),
>;

impl Properties {
    pub const fn new() -> Self {
        Properties {
            tags: Vec::new(),
            entries: Vec::new(),
        }
    }

    #[inline]
    fn find(&self, name: &str) -> Option<usize> {
        let wanted = tag(name);
        let mut from = 0;
        loop {
            let at = from + self.tags[from..].iter().position(|&tag| tag == wanted)?;
            if self.entries[at].0.as_str() == name {
                return Some(at);
            }
            from = at + 1;
        }
    }

    #[inline]
    pub fn get(&self, name: &str) -> Option<&Variant> {
        self.find(name).map(|at| &self.entries[at].1)
    }

    #[inline]
    pub fn get_mut(&mut self, name: &str) -> Option<&mut Variant> {
        self.find(name).map(|at| &mut self.entries[at].1)
    }

    pub fn get_key_value(&self, name: &str) -> Option<(&PropName, &Variant)> {
        self.find(name).map(|at| {
            let (name, value) = &self.entries[at];
            (name, value)
        })
    }

    #[inline]
    pub fn contains_key(&self, name: &str) -> bool {
        self.find(name).is_some()
    }

    /// Room for `more` properties to come, exactly.
    pub fn reserve(&mut self, more: usize) {
        self.tags.reserve_exact(more);
        self.entries.reserve_exact(more);
    }

    /// The value it replaces, if there was one.
    pub fn insert(&mut self, name: PropName, value: Variant) -> Option<Variant> {
        // A file and a copy both write them in order: one past the last isn't
        // here yet, and need not be looked for.
        let last = self.entries.last().is_none_or(|(last, _)| *last < name);
        let at = match last {
            true => self.entries.len(),
            false => match self.find(&name) {
                Some(at) => return Some(std::mem::replace(&mut self.entries[at].1, value)),
                None => self.entries.partition_point(|(held, _)| *held < name),
            },
        };
        self.tags.insert(at, tag(&name));
        self.entries.insert(at, (name, value));
        None
    }

    pub fn remove(&mut self, name: &str) -> Option<Variant> {
        let at = self.find(name)?;
        self.tags.remove(at);
        Some(self.entries.remove(at).1)
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&PropName, &mut Variant) -> bool) {
        self.entries.retain_mut(|(name, value)| keep(name, value));
        self.tags.clear();
        self.tags
            .extend(self.entries.iter().map(|(name, _)| tag(name)));
    }

    pub fn clear(&mut self) {
        self.tags.clear();
        self.entries.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> Iter<'_> {
        self.entries.iter().map(|(name, value)| (name, value))
    }

    pub fn iter_mut(&mut self) -> IterMut<'_> {
        self.entries.iter_mut().map(|(name, value)| (&*name, value))
    }

    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &PropName> + ExactSizeIterator + Clone {
        self.entries.iter().map(|(name, _)| name)
    }

    pub fn values(&self) -> impl DoubleEndedIterator<Item = &Variant> + ExactSizeIterator + Clone {
        self.entries.iter().map(|(_, value)| value)
    }
}

impl PartialEq for Properties {
    fn eq(&self, other: &Self) -> bool {
        self.tags == other.tags && self.entries == other.entries
    }
}

impl fmt::Debug for Properties {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

impl Extend<Pair> for Properties {
    fn extend<I: IntoIterator<Item = Pair>>(&mut self, pairs: I) {
        for (name, value) in pairs {
            self.insert(name, value);
        }
    }
}

impl FromIterator<Pair> for Properties {
    fn from_iter<I: IntoIterator<Item = Pair>>(pairs: I) -> Self {
        let mut all = Properties::new();
        all.extend(pairs);
        all
    }
}

impl<const N: usize> From<[Pair; N]> for Properties {
    fn from(pairs: [Pair; N]) -> Self {
        pairs.into_iter().collect()
    }
}

impl IntoIterator for Properties {
    type Item = Pair;
    type IntoIter = std::vec::IntoIter<Pair>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.into_iter()
    }
}

impl<'a> IntoIterator for &'a Properties {
    type Item = (&'a PropName, &'a Variant);
    type IntoIter = Iter<'a>;

    fn into_iter(self) -> Iter<'a> {
        self.iter()
    }
}

impl<'a> IntoIterator for &'a mut Properties {
    type Item = (&'a PropName, &'a mut Variant);
    type IntoIter = IterMut<'a>;

    fn into_iter(self) -> IterMut<'a> {
        self.iter_mut()
    }
}

impl std::ops::Index<&str> for Properties {
    type Output = Variant;

    fn index(&self, name: &str) -> &Variant {
        self.get(name).expect("no such property")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every name the API dump could file under one tag, and orders to
    /// write them in.
    #[test]
    fn it_reads_and_walks_as_an_ordered_map_does() {
        let names = [
            "size",
            "CFrame",
            "Color3uint8",
            "Anchored",
            "C0",
            "C1",
            "Part0",
            "Part1",
            "X",
            "",
            "TopSurface",
            "TopSurfaceInput",
            "Transform",
            "Name",
            "Material",
            "RotVelocity",
        ];
        let mut ours = Properties::new();
        let mut theirs = std::collections::BTreeMap::new();
        for (n, name) in names.iter().chain(&names[3..9]).enumerate() {
            let value = Variant::Int32(n as i32);
            assert_eq!(
                ours.insert((*name).into(), value.clone()),
                theirs.insert(name.to_string(), value)
            );
        }
        for name in ["C0", "Missing", "TopSurface"] {
            assert_eq!(ours.remove(name), theirs.remove(name));
        }
        ours.retain(|name, _| name != "X");
        theirs.remove("X");
        let walked: Vec<(String, Variant)> = (ours.iter())
            .map(|(name, value)| (name.to_string(), value.clone()))
            .collect();
        assert_eq!(walked, theirs.clone().into_iter().collect::<Vec<_>>());
        for name in names {
            assert_eq!(ours.get(name), theirs.get(name), "{name}");
        }
    }

    #[test]
    fn names_with_one_tag_are_told_apart() {
        // Same length, ends and middle.
        let (a, b) = ("AbcdeXfghij", "AbcdXXfghij");
        let (a, b) = match tag(a) == tag(b) {
            true => (a, b),
            false => ("AbcdQeXfZghij", "AbcdReXfYghij"),
        };
        assert_eq!(tag(a), tag(b));
        let props =
            Properties::from([(a.into(), Variant::Int32(1)), (b.into(), Variant::Int32(2))]);
        assert_eq!(props.get(a), Some(&Variant::Int32(1)));
        assert_eq!(props.get(b), Some(&Variant::Int32(2)));
    }
}
