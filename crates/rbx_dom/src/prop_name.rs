//! Property names, interned: every instance of a class holds the same few
//! dozen names, so each is kept once for the process and a property map's
//! keys are pointers to them. Copying an instance (a script's `Clone`, the
//! copy a write makes of an instance shared with a mirror) then copies no
//! name, and a big place doesn't hold a heap string per property per
//! instance.

use std::borrow::Borrow;
use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::ops::Deref;
use std::sync::{OnceLock, RwLock};

use crate::variant::Variant;

/// An instance's properties by name, in name order.
pub type Properties = BTreeMap<PropName, Variant>;

/// A property's name. Compares, orders and hashes as the `str` it is, so a
/// [`Properties`] is looked up by `&str`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PropName(&'static str);

impl PropName {
    pub fn as_str(&self) -> &'static str {
        self.0
    }
}

/// The one copy of `name`. Names are never let go: they are property
/// names, a set a place's classes bound, not data.
fn intern(name: &str) -> &'static str {
    static NAMES: OnceLock<RwLock<HashSet<&'static str>>> = OnceLock::new();
    let names = NAMES.get_or_init(Default::default);
    if let Some(known) = names.read().unwrap_or_else(|e| e.into_inner()).get(name) {
        return known;
    }
    let mut names = names.write().unwrap_or_else(|e| e.into_inner());
    if let Some(known) = names.get(name) {
        return known;
    }
    let kept: &'static str = Box::leak(name.into());
    names.insert(kept);
    kept
}

impl From<&str> for PropName {
    fn from(name: &str) -> Self {
        PropName(intern(name))
    }
}

impl From<String> for PropName {
    fn from(name: String) -> Self {
        PropName(intern(&name))
    }
}

impl From<&String> for PropName {
    fn from(name: &String) -> Self {
        PropName(intern(name))
    }
}

impl From<PropName> for String {
    fn from(name: PropName) -> Self {
        name.0.to_owned()
    }
}

impl Deref for PropName {
    type Target = str;
    fn deref(&self) -> &str {
        self.0
    }
}

impl Borrow<str> for PropName {
    fn borrow(&self) -> &str {
        self.0
    }
}

impl AsRef<str> for PropName {
    fn as_ref(&self) -> &str {
        self.0
    }
}

impl fmt::Debug for PropName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.0, f)
    }
}

impl fmt::Display for PropName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.0, f)
    }
}

impl PartialEq<str> for PropName {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl PartialEq<&str> for PropName {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

impl PartialEq<String> for PropName {
    fn eq(&self, other: &String) -> bool {
        self.0 == other
    }
}

impl PartialEq<PropName> for str {
    fn eq(&self, other: &PropName) -> bool {
        self == other.0
    }
}

impl PartialEq<PropName> for &str {
    fn eq(&self, other: &PropName) -> bool {
        *self == other.0
    }
}

impl PartialEq<PropName> for String {
    fn eq(&self, other: &PropName) -> bool {
        self == other.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_kept_once_and_looks_up_as_a_str() {
        let a = PropName::from("CFrame");
        let b = PropName::from(String::from("CFrame"));
        assert!(std::ptr::eq(a.as_str(), b.as_str()));
        let mut props = Properties::new();
        props.insert(a, Variant::Bool(true));
        assert_eq!(props.get("CFrame"), Some(&Variant::Bool(true)));
        assert_eq!(format!("{a:?} {a}"), "\"CFrame\" CFrame");
    }
}
