//! Clips scripts registered in this run: `RegisterKeyframeSequence` and
//! `RegisterAnimationClip` answer an id that plays like a published one,
//! without uploading anything. Measured in Studio 0.751's Play: the id is 32
//! hex digits that name the clip's contents (the same clip, or a copy of
//! it, twice is one id), it takes any instance, and the server and every
//! client can load what any of them registered.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use rbx_animation::animator::Prepared;
use rbx_animation::import::asset::clip_from_dom;
use rbx_dom::{Ref, WeakDom};

use crate::players::graft;

/// One session's, shared by its server and clients.
#[derive(Default)]
pub(crate) struct Registered(Mutex<HashMap<u64, Entry>>);

struct Entry {
    dom: WeakDom,
    root: Ref,
    clip: Option<Arc<Prepared>>,
}

/// Asset ids stop well short of this bit, so a registered clip can share
/// their map.
const MARK: u64 = 1 << 63;

/// The key of a registered clip's id, `None` for any other text.
pub(super) fn key(text: &str) -> Option<u64> {
    let hex = text.len() == 32 && text.bytes().all(|b| b.is_ascii_hexdigit());
    let half = hex.then(|| u64::from_str_radix(&text[..16], 16).ok())??;
    Some(half | MARK)
}

impl Registered {
    /// Keeps a copy of `clip` as it is now and answers its id.
    pub(super) fn add(&self, dom: &WeakDom, clip: Option<Ref>) -> String {
        let id = contents(dom, clip);
        let (Some(clip), Some(key)) = (clip, key(&id)) else {
            return id;
        };
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        held.entry(key).or_insert_with(|| {
            let mut copy = WeakDom::new();
            let root = graft(&mut copy, dom, clip, None);
            let read = clip_from_dom(&copy, &id).ok();
            Entry {
                dom: copy,
                root,
                clip: read.map(Arc::<Prepared>::from),
            }
        });
        id
    }

    /// The clip to play, `None` when nothing by that id can be.
    pub(super) fn clip(&self, key: u64) -> Option<Arc<Prepared>> {
        let held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        held.get(&key)?.clip.clone()
    }

    /// A copy of what was registered, unparented in `to`.
    pub(super) fn copy(&self, to: &mut WeakDom, key: u64, classes: &[&str]) -> Option<Ref> {
        let held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let entry = held.get(&key)?;
        let class = entry.dom.get(entry.root)?.class();
        classes
            .contains(&class)
            .then(|| graft(to, &entry.dom, entry.root, None))
    }
}

/// 32 hex digits for what the tree under `root` holds: FNV-1a, so a run
/// replayed or played again gives the same ids.
fn contents(dom: &WeakDom, root: Option<Ref>) -> String {
    const OFFSET: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    const PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;
    let mut hash = OFFSET;
    let mut eat = |text: &str| {
        // The end of each piece counts too: "ab", "c" isn't "a", "bc".
        for byte in text.bytes().chain([0xff]) {
            hash = (hash ^ u128::from(byte)).wrapping_mul(PRIME);
        }
    };
    let mut stack: Vec<Ref> = root.into_iter().collect();
    while let Some(instance) = stack.pop().and_then(|r| dom.get(r)) {
        eat(instance.class());
        eat(instance.name());
        eat(&instance.children().len().to_string());
        let mut properties: Vec<_> = instance.properties().iter().collect();
        properties.sort_by(|a, b| a.0.cmp(b.0));
        for (name, value) in properties {
            eat(name);
            eat(&format!("{value:?}"));
        }
        stack.extend(instance.children().iter().rev());
    }
    format!("{hash:032x}")
}
