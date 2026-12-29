//! The long texts both ends already have: the player's own copy of the game
//! holds every client script and most long strings, so the wire sends a
//! number for them. It is also what keeps a host from running code of its
//! own on a guest: a script's source only ever comes off this shelf.

use std::collections::BTreeSet;
use std::sync::Arc;

use rbx_dom::{Ref, Variant, WeakDom};
use rustc_hash::FxHashMap;

use crate::character;
use crate::session::view::servers_own;
use crate::session::SERVER_ONLY;

/// What the engine itself gives a player to run, whatever the place.
const ENGINES: [&str; 3] = [
    character::animate::SOURCE,
    character::CHARACTER_SOUNDS_SOURCE,
    character::PLAYER_MODULE_SOURCE,
];

/// Shorter strings cost about what a number does.
const LONG: usize = 96;

/// Takes out of `place` what only a server may have, for the copy players
/// get: everything in the services clients never see, and the source of
/// each script only servers run. Its [`Shelf`] stays the same.
pub fn keep_for_clients(place: &mut WeakDom) {
    let hidden = |place: &WeakDom, r: &Ref| {
        let class = place.get(*r).map(|i| i.class());
        class.is_some_and(|class| SERVER_ONLY.contains(&class))
    };
    let mut stack = Vec::new();
    for root in place.root_refs().to_vec() {
        match hidden(place, &root) {
            true => {
                let children = place.get(root).map(|i| i.children().to_vec());
                for child in children.unwrap_or_default() {
                    place.remove(child);
                }
            }
            false => stack.push(root),
        }
    }
    while let Some(r) = stack.pop() {
        let Some(instance) = place.get(r) else {
            continue;
        };
        stack.extend(instance.children());
        if servers_own(instance) {
            let _ = place.set_property(r, "Source", Variant::String(String::new()));
        }
    }
    place.take_changes();
}

/// Built from the place the game was exported with, before it runs. The
/// host's and a guest's are the same when their games are.
#[derive(Clone, Default)]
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
        let mut found: BTreeSet<&str> = ENGINES.into();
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

    /// Whether `other` holds the same texts: the two are copies of one
    /// game.
    pub fn same(&self, other: &Shelf) -> bool {
        self.digest == other.digest && self.texts.len() == other.texts.len()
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
