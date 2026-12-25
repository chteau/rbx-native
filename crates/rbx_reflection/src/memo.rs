//! What a class's property comes down to, worked out once per class and
//! name and read without a lock: a run asks for hundreds of thousands a
//! second, and the threads that read a whole place at once spent their time
//! passing one lock's cache line around.

use std::sync::OnceLock;

use rbx_dom::{PropKey, Variant};

/// Slots, a power of two: a big place asks about a couple of thousand
/// pairs. One that finds no slot is only worked out again each time.
const SLOTS: usize = 8192;
/// Slots looked at before giving up on a pair.
const PROBES: usize = 16;

/// Where a class keeps one of its properties.
#[derive(Debug)]
pub(crate) struct Stored {
    /// Every name a file may hold it under, the saved one first.
    pub(crate) names: Box<[PropKey]>,
    /// The name Roblox saves it under, and the class default.
    pub(crate) default: Option<(Box<str>, Variant)>,
}

#[derive(Debug)]
struct Entry {
    class: Box<str>,
    name: Box<str>,
    stored: Stored,
}

/// Entries are added and never changed, so a reader holds one by reference.
#[derive(Debug, Default)]
pub(crate) struct Memo(OnceLock<Box<[OnceLock<Box<Entry>>]>>);

impl Memo {
    /// What `work_out` says of `class`'s `name`, asked the first time only;
    /// `None` when there is no room left to keep it.
    pub(crate) fn get(
        &self,
        class: &str,
        name: &str,
        work_out: impl FnOnce() -> Stored,
    ) -> Option<&Stored> {
        let slots = (self.0).get_or_init(|| (0..SLOTS).map(|_| OnceLock::new()).collect());
        let hash = (PropKey::tag_of(class).rotate_left(16) ^ PropKey::tag_of(name)) as usize;
        let mut work_out = Some(work_out);
        for probe in 0..PROBES {
            let entry = slots[(hash + probe) % SLOTS].get_or_init(|| {
                // Only ever called on the slot that ends the loop: it holds
                // this very pair.
                Box::new(Entry {
                    class: class.into(),
                    name: name.into(),
                    stored: work_out.take().expect("a pair fills one slot")(),
                })
            });
            if *entry.name == *name && *entry.class == *class {
                return Some(&entry.stored);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> Stored {
        Stored {
            names: [PropKey::new(name)].into(),
            default: None,
        }
    }

    #[test]
    fn a_pair_is_worked_out_once_and_never_taken_for_another() {
        let memo = Memo::default();
        // Far more than it has room for.
        let pairs: Vec<(String, String)> = (0..2 * SLOTS)
            .map(|n| (format!("Class{}", n % 97), format!("Property{n}")))
            .collect();
        let mut kept = Vec::new();
        for (class, name) in &pairs {
            let found = memo.get(class, name, || named(name));
            if let Some(found) = found {
                assert_eq!(found.names[0].as_str(), name);
                kept.push((class, name));
            }
        }
        assert!(kept.len() > SLOTS / 2);
        for (class, name) in kept {
            let again = memo.get(class, name, || panic!("asked twice"));
            assert_eq!(again.unwrap().names[0].as_str(), name);
        }
    }

    #[test]
    fn threads_asking_at_once_agree() {
        let memo = Memo::default();
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    for n in 0..500 {
                        let name = format!("P{n}");
                        let found = memo.get("Part", &name, || named(&name)).unwrap();
                        assert_eq!(found.names[0].as_str(), name);
                    }
                });
            }
        });
    }
}
