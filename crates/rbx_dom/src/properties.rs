//! An instance's property map. A running game reads properties hundreds of
//! thousands of times a second, and in an ordered tree each read was half a
//! dozen string comparisons at as many places in memory. An instance holds a
//! few dozen at most, so they stand in one block in name order, found by a
//! small tag of the name: a read scans a few cache lines of tags and
//! compares one string, and a copy is one block.
//!
//! A place's instances mostly hold what the rest of their class do: those
//! read from a file ([`read_columns`]) keep only what is their own
//! ([`shape::Shape`]).

mod shape;

use std::fmt;

use crate::prop_name::PropName;
use crate::variant::Variant;

use shape::{identical, Shape, Shared};

/// An instance's properties by name, in name order.
#[derive(Clone)]
pub struct Properties(Held);

#[derive(Clone)]
enum Held {
    Plain(Plain),
    Shared(Shared),
}

/// Every name and value in the instance's own memory.
#[derive(Clone, Default)]
struct Plain {
    /// `tag` of each entry's name, in the entries' order.
    tags: Vec<u32>,
    entries: Vec<Pair>,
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

/// Whether two names are the same. They are short, and a call to the
/// system's compare costs more than reading them does.
#[inline]
fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let len = a.len();
    if len != b.len() {
        return false;
    }
    if len < 8 {
        return a.iter().zip(b).all(|(a, b)| a == b);
    }
    let word = |of: &[u8], at: usize| {
        let mut word = [0; 8];
        word.copy_from_slice(&of[at..at + 8]);
        u64::from_le_bytes(word)
    };
    let last = len - 8;
    let mut at = 0;
    while at < last {
        if word(a, at) != word(b, at) {
            return false;
        }
        at += 8;
    }
    word(a, last) == word(b, last)
}

/// A property's name with its tag worked out: for a reader that looks the
/// same name up on instance after instance ([`Properties::find_key`]).
#[derive(Clone, Copy, Debug)]
pub struct PropKey {
    name: PropName,
    tag: u32,
}

impl PropKey {
    pub fn new(name: &str) -> Self {
        PropKey {
            name: name.into(),
            tag: tag(name),
        }
    }

    pub fn as_str(&self) -> &'static str {
        self.name.as_str()
    }

    /// The hash names are told apart by first, for a caller keeping a table
    /// of its own.
    #[inline]
    pub fn tag_of(name: &str) -> u32 {
        tag(name)
    }
}

type Pair = (PropName, Variant);
/// What [`Properties::iter_mut`] walks.
pub type IterMut<'a> = std::iter::Map<
    std::slice::IterMut<'a, Pair>,
    fn(&'a mut Pair) -> (&'a PropName, &'a mut Variant),
>;

/// What [`Properties::iter`] walks.
#[derive(Clone)]
pub struct Iter<'a> {
    of: &'a Properties,
    at: std::ops::Range<usize>,
}

impl<'a> Iter<'a> {
    #[inline]
    fn pair(&self, at: usize) -> (&'a PropName, &'a Variant) {
        self.of.at(at)
    }
}

impl<'a> Iterator for Iter<'a> {
    type Item = (&'a PropName, &'a Variant);

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.at.next().map(|at| self.pair(at))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.at.size_hint()
    }
}

impl DoubleEndedIterator for Iter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.at.next_back().map(|at| self.pair(at))
    }
}

impl ExactSizeIterator for Iter<'_> {}

/// The first `wanted` in `tags`, eight looked at together: an instance's
/// few dozen are a handful of comparisons.
#[inline]
fn position(tags: &[u32], wanted: u32) -> Option<usize> {
    let (eights, _) = tags.as_chunks::<8>();
    let mut before = 0;
    for eight in eights {
        if eight.iter().fold(false, |any, &tag| any | (tag == wanted)) {
            break;
        }
        before += 8;
    }
    let rest = &tags[before..];
    Some(before + rest.iter().position(|&tag| tag == wanted)?)
}

impl Plain {
    #[inline(always)]
    fn tagged(&self, wanted: u32, is: impl Fn(&PropName) -> bool) -> Option<usize> {
        let mut from = 0;
        loop {
            let at = from + position(&self.tags[from..], wanted)?;
            if is(&self.entries[at].0) {
                return Some(at);
            }
            from = at + 1;
        }
    }

    fn of(entries: Vec<Pair>) -> Plain {
        Plain {
            tags: entries.iter().map(|(name, _)| tag(name)).collect(),
            entries,
        }
    }
}

impl Properties {
    pub const fn new() -> Self {
        Properties(Held::Plain(Plain {
            tags: Vec::new(),
            entries: Vec::new(),
        }))
    }

    #[inline]
    fn at(&self, at: usize) -> (&PropName, &Variant) {
        match &self.0 {
            Held::Plain(plain) => {
                let (name, value) = &plain.entries[at];
                (name, value)
            }
            Held::Shared(shared) => (&shared.shape.names[at], shared.value(at)),
        }
    }

    // Inlined into every reader: most look up a name written in the source,
    // whose tag is then worked out as it is compiled.
    #[inline(always)]
    fn find(&self, name: &str) -> Option<usize> {
        self.tagged(tag(name), |held| same(held.as_str(), name))
    }

    /// The entry `key` names: [`Properties::get_key_value`] without reading
    /// the name.
    #[inline]
    pub fn find_key(&self, key: &PropKey) -> Option<(&PropName, &Variant)> {
        // Every name is kept once, so the same name is the same pointer.
        let kept = key.as_str().as_ptr();
        let at = self.tagged(key.tag, |held| held.as_str().as_ptr() == kept)?;
        Some(self.at(at))
    }

    #[inline(always)]
    fn tagged(&self, wanted: u32, is: impl Fn(&PropName) -> bool) -> Option<usize> {
        match &self.0 {
            Held::Plain(plain) => plain.tagged(wanted, is),
            Held::Shared(shared) => shared.tagged(wanted, is),
        }
    }

    #[inline]
    pub fn get(&self, name: &str) -> Option<&Variant> {
        self.find(name).map(|at| self.at(at).1)
    }

    #[inline]
    pub fn get_mut(&mut self, name: &str) -> Option<&mut Variant> {
        let at = self.find(name)?;
        Some(match &mut self.0 {
            Held::Plain(plain) => &mut plain.entries[at].1,
            Held::Shared(shared) => shared.value_mut(at),
        })
    }

    pub fn get_key_value(&self, name: &str) -> Option<(&PropName, &Variant)> {
        self.find(name).map(|at| self.at(at))
    }

    #[inline]
    pub fn contains_key(&self, name: &str) -> bool {
        self.find(name).is_some()
    }

    /// The entries in memory of their own, for what a shape can't hold.
    fn plain(&mut self) -> &mut Plain {
        if let Held::Shared(shared) = &self.0 {
            self.0 = Held::Plain(Plain::of(shared.pairs().collect()));
        }
        match &mut self.0 {
            Held::Plain(plain) => plain,
            Held::Shared(_) => unreachable!("made plain above"),
        }
    }

    /// Room for `more` properties to come, exactly.
    pub fn reserve(&mut self, more: usize) {
        if let Held::Plain(plain) = &mut self.0 {
            plain.tags.reserve_exact(more);
            plain.entries.reserve_exact(more);
        }
    }

    /// The value it replaces, if there was one.
    pub fn insert(&mut self, name: PropName, value: Variant) -> Option<Variant> {
        // A file and a copy both write them in order: one past the last isn't
        // here yet, and need not be looked for.
        let last = (self.len().checked_sub(1)).is_none_or(|last| *self.at(last).0 < name);
        if !last {
            if let Some(at) = self.find(&name) {
                return Some(self.replace(at, value));
            }
        }
        let value = match &mut self.0 {
            Held::Shared(shared) => match shared.add(name, value) {
                Ok(()) => return None,
                Err(value) => value,
            },
            Held::Plain(_) => value,
        };
        let plain = self.plain();
        let at = match last {
            true => plain.entries.len(),
            false => plain.entries.partition_point(|(held, _)| *held < name),
        };
        plain.tags.insert(at, tag(&name));
        plain.entries.insert(at, (name, value));
        None
    }

    fn replace(&mut self, at: usize, value: Variant) -> Variant {
        match &mut self.0 {
            Held::Plain(plain) => std::mem::replace(&mut plain.entries[at].1, value),
            Held::Shared(shared) => shared.replace(at, value),
        }
    }

    /// [`Properties::insert`] by a name not looked up yet, which a property
    /// already there never needs.
    pub fn set(&mut self, name: &str, value: Variant) -> Option<Variant> {
        match self.find(name) {
            Some(at) => Some(self.replace(at, value)),
            None => self.insert(name.into(), value),
        }
    }

    pub fn remove(&mut self, name: &str) -> Option<Variant> {
        let at = self.find(name)?;
        if let Held::Shared(shared) = &mut self.0 {
            if let Some(gone) = shared.take(at) {
                return Some(gone);
            }
        }
        let plain = self.plain();
        plain.tags.remove(at);
        Some(plain.entries.remove(at).1)
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&PropName, &mut Variant) -> bool) {
        let plain = self.plain();
        plain.entries.retain_mut(|(name, value)| keep(name, value));
        plain.tags.clear();
        plain
            .tags
            .extend(plain.entries.iter().map(|(name, _)| tag(name)));
    }

    pub fn clear(&mut self) {
        *self = Properties::new();
    }

    pub fn len(&self) -> usize {
        match &self.0 {
            Held::Plain(plain) => plain.entries.len(),
            Held::Shared(shared) => shared.shape.names.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn iter(&self) -> Iter<'_> {
        Iter {
            of: self,
            at: 0..self.len(),
        }
    }

    pub fn iter_mut(&mut self) -> IterMut<'_> {
        self.plain()
            .entries
            .iter_mut()
            .map(|(name, value)| (&*name, value))
    }

    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &PropName> + ExactSizeIterator + Clone {
        self.iter().map(|(name, _)| name)
    }

    pub fn values(&self) -> impl DoubleEndedIterator<Item = &Variant> + ExactSizeIterator + Clone {
        self.iter().map(|(_, value)| value)
    }
}

/// The properties of `count` instances of one class, whose usual values are
/// kept once between them. `column` gives the values of each of `names` in
/// turn, one for every instance; a name it can't do that for comes back, as
/// do those there is no room for.
pub fn read_columns(
    count: usize,
    mut names: Vec<PropName>,
    mut column: impl FnMut(PropName) -> Option<Vec<Variant>>,
) -> (Vec<Properties>, Vec<PropName>) {
    names.sort_unstable();
    names.dedup();
    let mut left = names.split_off(names.len().min(shape::MOST));
    let mut usual = Vec::with_capacity(names.len());
    // By place in the class: the values that aren't the usual one.
    let mut own: Vec<Vec<(u8, Variant)>> = vec![Vec::new(); count];
    for name in names {
        let Some(values) = column(name).filter(|values| values.len() == count) else {
            left.push(name);
            continue;
        };
        let Some(most) = usual_of(&values).cloned() else {
            left.push(name);
            continue;
        };
        for (own, value) in own.iter_mut().zip(values) {
            if !identical(&most, &value) {
                own.push((usual.len() as u8, value));
            }
        }
        usual.push((name, most));
    }
    let Some(shape) = Shape::new(usual) else {
        return (vec![Properties::new(); count], left);
    };
    let made = (own.into_iter())
        .map(|own| {
            let mut shared = Shared::new(shape.clone());
            shared.values.reserve_exact(own.len());
            for (at, value) in own {
                shared.push(at.into(), value);
            }
            Properties(Held::Shared(shared))
        })
        .collect();
    (made, left)
}

/// The value more than half of `values` are, or any one when there is none
/// (Boyer and Moore's majority vote).
fn usual_of(values: &[Variant]) -> Option<&Variant> {
    let mut most = values.first()?;
    let mut votes = 0usize;
    for value in values {
        if identical(most, value) {
            votes += 1;
        } else if votes == 0 {
            (most, votes) = (value, 1);
        } else {
            votes -= 1;
        }
    }
    Some(most)
}

impl Default for Properties {
    fn default() -> Self {
        Properties::new()
    }
}

impl PartialEq for Properties {
    fn eq(&self, other: &Self) -> bool {
        if let (Held::Shared(a), Held::Shared(b)) = (&self.0, &other.0) {
            if let Some(same) = a.same_shape(b) {
                return same;
            }
        }
        self.len() == other.len() && self.iter().eq(other.iter())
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
        match self.0 {
            Held::Plain(plain) => plain.entries.into_iter(),
            Held::Shared(shared) => shared.pairs().collect::<Vec<_>>().into_iter(),
        }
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

    /// Ten instances of a class: `Same` alike in all, `Most` in all but the
    /// third, `Each` in none.
    fn read() -> Vec<Properties> {
        let names = ["Same", "Each", "Most", "Gone"].map(PropName::from);
        let (made, left) = read_columns(10, names.to_vec(), |name| {
            let value = |n: i32| match name.as_str() {
                "Same" => Some(Variant::Float32(0.)),
                "Each" => Some(Variant::Int32(n)),
                "Most" => Some(Variant::Bool(n == 3)),
                _ => None,
            };
            (0..10).map(value).collect()
        });
        assert_eq!(left, [PropName::from("Gone")]);
        made
    }

    #[test]
    fn a_class_read_together_reads_as_it_would_alone() {
        for (n, props) in read().into_iter().enumerate() {
            let alone = Properties::from([
                ("Most".into(), Variant::Bool(n == 3)),
                ("Same".into(), Variant::Float32(0.)),
                ("Each".into(), Variant::Int32(n as i32)),
            ]);
            assert_eq!(props, alone);
            assert_eq!(alone, props);
            assert_eq!(format!("{props:?}"), format!("{alone:?}"));
            assert!(props.iter().rev().eq(alone.iter().rev()));
            assert_eq!(props.get("Each"), Some(&Variant::Int32(n as i32)));
            assert_eq!(props.get("Gone"), None);
            assert!(props.into_iter().eq(alone));
        }
    }

    /// The same edits to properties read together and to a map, in an order
    /// that takes the shared ones past what shapes are kept for.
    #[test]
    fn a_class_read_together_is_edited_one_by_one() {
        let mut all = read();
        let before = all.clone();
        let mut theirs: std::collections::BTreeMap<String, Variant> = (all[3].iter())
            .map(|(name, value)| (name.to_string(), value.clone()))
            .collect();
        let ours = &mut all[3];
        let mut dice = 7u32;
        for step in 0..4000 {
            dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let name = format!("P{}", dice >> 8 & 63);
            let value = Variant::Int32((dice >> 16 & 1) as i32);
            match dice >> 24 & 3 {
                0 => assert_eq!(ours.remove(&name), theirs.remove(&name)),
                1 => assert_eq!(ours.get_mut(&name), theirs.get_mut(&name)),
                2 => assert_eq!(ours.set(&name, value.clone()), theirs.insert(name, value)),
                _ => assert_eq!(
                    ours.insert(name.as_str().into(), value.clone()),
                    theirs.insert(name, value)
                ),
            }
            assert_eq!(ours.len(), theirs.len(), "step {step}");
            let walked = ours.iter().map(|(name, value)| (name.as_str(), value));
            assert!(walked.eq(theirs.iter().map(|(name, value)| (name.as_str(), value))));
        }
        for (n, (now, before)) in all.iter().zip(&before).enumerate() {
            assert!(n == 3 || now == before);
        }
    }

    #[test]
    fn minus_zero_is_kept() {
        let mut props = read().swap_remove(0);
        for zero in [-0.0f32, 0.0] {
            props.set("Same", Variant::Float32(zero));
            let Some(Variant::Float32(kept)) = props.get("Same") else {
                panic!("gone")
            };
            assert_eq!(kept.to_bits(), zero.to_bits());
        }
        let turned = |x: f32| Variant::Vector3(crate::Vector3Data { x, y: 0., z: 1. });
        assert!(!identical(&turned(0.), &turned(-0.)));
        assert!(identical(&turned(-0.), &turned(-0.)));
    }

    #[test]
    fn a_class_with_more_names_than_a_shape_has_is_read_all_the_same() {
        let names: Vec<PropName> = (0..200).map(|n| format!("P{n:03}").into()).collect();
        let (made, left) = read_columns(2, names.clone(), |_| Some(vec![Variant::Bool(true); 2]));
        assert_eq!(made[0].len() + left.len(), 200);
        let mut last = made[1].clone();
        for name in left {
            last.insert(name, Variant::Bool(true));
        }
        assert!(last.keys().eq(&names));
    }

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
    fn a_key_finds_what_its_name_does() {
        let names: Vec<String> = (0..40).map(|n| format!("{}{n}", "P".repeat(n))).collect();
        let props: Properties = (names.iter().skip(1).enumerate())
            .map(|(n, name)| (name.into(), Variant::Int32(n as i32)))
            .collect();
        for name in &names {
            assert_eq!(
                props.find_key(&PropKey::new(name)),
                props.get_key_value(name)
            );
            assert_eq!(props.contains_key(name), *name != names[0]);
        }
    }

    #[test]
    fn set_is_insert_by_name() {
        let (mut set, mut inserted) = (Properties::new(), Properties::new());
        for (n, name) in ["Size", "CFrame", "Size", "Anchored", "CFrame"]
            .iter()
            .enumerate()
        {
            let value = Variant::Int32(n as i32);
            assert_eq!(
                set.set(name, value.clone()),
                inserted.insert((*name).into(), value)
            );
            assert_eq!(set, inserted);
        }
    }

    #[test]
    fn names_compare_as_strings_do() {
        let base = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
        for len in 0..base.len() {
            let name = &base[..len];
            // The same text somewhere else in memory.
            let elsewhere = String::from(name);
            assert!(same(name, &elsewhere));
            assert!(!same(name, &base[..len + 1]));
            for at in 0..len {
                let mut other = name.to_owned();
                other.replace_range(at..at + 1, "_");
                assert!(!same(name, &other), "{name} {other}");
            }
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
