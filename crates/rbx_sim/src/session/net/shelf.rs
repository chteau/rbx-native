//! The long texts both ends already have: the player's own copy of the game
//! holds every client script and most long strings, so the wire sends a
//! number for them. It is also what keeps a host from running code of its
//! own on a guest: a script's source only ever comes off this shelf.

use std::collections::BTreeSet;
use std::sync::Arc;

use rbx_dom::{Variant, WeakDom};
use rustc_hash::FxHashMap;

use crate::session::view::servers_own;
use crate::session::SERVER_ONLY;

/// Shorter strings cost about what a number does.
const LONG: usize = 96;

/// Built from the place the game was exported with, before it runs. The
/// host's and a guest's are the same when their games are.
#[derive(Default)]
pub struct Shelf {
    texts: Vec<Arc<str>>,
    at: FxHashMap<Arc<str>, u32>,
    digest: u64,
}

impl Shelf {
    /// The texts of `place` a client gets: nothing from the services only
    /// the server has, no source of a script only it runs. So a client's
    /// copy of the place, which lacks those, gives the same shelf.
    pub fn of(place: &WeakDom) -> Shelf {
        let mut found: BTreeSet<&str> = BTreeSet::new();
        let mut stack: Vec<_> = place.root_refs().to_vec();
        while let Some(r) = stack.pop() {
            let Some(instance) = place.get(r) else {
                continue;
            };
            if place.parent(r).is_none() && SERVER_ONLY.contains(&instance.class()) {
                continue;
            }
            stack.extend(instance.children());
            for (name, value) in instance.properties() {
                let Variant::String(text) = value else {
                    continue;
                };
                let source = name.as_str() == "Source";
                if (source && !text.is_empty() && !servers_own(instance))
                    || (!source && text.len() >= LONG)
                {
                    found.insert(text);
                }
            }
        }
        let texts: Vec<Arc<str>> = found.into_iter().map(Arc::from).collect();
        // FNV-1a: only to notice two different games, not to prove one.
        let mut digest = 0xCBF2_9CE4_8422_2325u64;
        for text in &texts {
            for byte in (text.len() as u64)
                .to_le_bytes()
                .iter()
                .chain(text.as_bytes())
            {
                digest = (digest ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01B3);
            }
        }
        let at = (texts.iter().enumerate())
            .map(|(i, text)| (Arc::clone(text), i as u32))
            .collect();
        Shelf { texts, at, digest }
    }

    pub(super) fn digest(&self) -> u64 {
        self.digest
    }

    pub(super) fn find(&self, text: &str) -> Option<u32> {
        self.at.get(text).copied()
    }

    pub(super) fn get(&self, at: u64) -> Option<&str> {
        (self.texts.get(usize::try_from(at).ok()?)).map(|text| &**text)
    }
}
