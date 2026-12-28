//! `NoCollisionConstraint`: two parts that pass through each other.
//!
//! In Studio a block falls through the other part. Whether `Touched` fires
//! between the two isn't in Roblox's docs: here they don't touch, as the
//! parts of a socket or a hinge don't, and a touch going on when the
//! constraint comes ends.

use super::*;

/// The pairs kept apart, by part rather than by collider: they hold however
/// often either's assembly is built again.
#[derive(Default)]
pub(super) struct Apart {
    pairs: HashMap<Ref, (Ref, Ref)>,
    /// Each part's others, once per constraint.
    others: HashMap<Ref, Vec<Ref>>,
}

impl Apart {
    pub(super) fn has(&self, constraint: Ref) -> bool {
        self.pairs.contains_key(&constraint)
    }

    /// The parts `part` passes through.
    pub(super) fn others_of(&self, part: Ref) -> &[Ref] {
        self.others.get(&part).map_or(&[], Vec::as_slice)
    }

    /// The hooks `part`'s collider needs on top of the usual: only those of
    /// a part in a pair have theirs filtered.
    pub(super) fn hooks(&self, part: Ref) -> ActiveHooks {
        if self.others.contains_key(&part) {
            ActiveHooks::FILTER_CONTACT_PAIRS | ActiveHooks::FILTER_INTERSECTION_PAIR
        } else {
            ActiveHooks::empty()
        }
    }

    /// Sets the pair of `constraint`: the one it had, if that changed.
    fn set(&mut self, constraint: Ref, pair: Option<(Ref, Ref)>) -> Option<(Ref, Ref)> {
        let old = match pair {
            Some(pair) => self.pairs.insert(constraint, pair),
            None => self.pairs.remove(&constraint),
        };
        for (a, b) in old.into_iter().flat_map(|(a, b)| [(a, b), (b, a)]) {
            if let Some(others) = self.others.get_mut(&a) {
                if let Some(at) = others.iter().position(|&other| other == b) {
                    others.swap_remove(at);
                }
                if others.is_empty() {
                    self.others.remove(&a);
                }
            }
        }
        for (a, b) in pair.into_iter().flat_map(|(a, b)| [(a, b), (b, a)]) {
            self.others.entry(a).or_default().push(b);
        }
        old
    }
}

/// The two parts `constraint` keeps apart, when it is one that does.
fn pair(db: &ReflectionDatabase, constraint: &rbx_dom::Instance) -> Option<(Ref, Ref)> {
    let enabled = db.stored_or_default(constraint, "Enabled");
    if matches!(enabled, Some((_, Variant::Bool(false)))) {
        return None;
    }
    let part = |names: [&str; 2]| {
        names
            .iter()
            .find_map(|name| match constraint.properties().get(name) {
                Some(Variant::Ref(part)) => Some(*part),
                _ => None,
            })
    };
    Some((
        part(["Part0", "Part0Internal"])?,
        part(["Part1", "Part1Internal"])?,
    ))
}

pub(crate) fn is_no_collision(class: &str) -> bool {
    class == "NoCollisionConstraint"
}

impl World {
    /// Brings `constraint` in line with the DOM, `None` once it is gone.
    /// What lies on a part it no longer collides with wakes and falls, and
    /// what is inside one it collides with again is pushed out.
    pub(crate) fn keep_apart(
        &mut self,
        db: &ReflectionDatabase,
        constraint: Ref,
        instance: Option<&rbx_dom::Instance>,
    ) {
        match instance {
            Some(_) => self.joints.insert(constraint),
            None => self.joints.remove(&constraint),
        };
        let new = instance.and_then(|instance| pair(db, instance));
        let old = self.apart.set(constraint, new);
        if old == new {
            return;
        }
        let shared = self.shared.clone();
        let client = shared.borrow().players.client;
        for part in [old, new].into_iter().flatten().flat_map(|(a, b)| [a, b]) {
            let Some(placed) = self.parts.get(&part) else {
                continue;
            };
            let assembly = &self.assemblies[placed.assembly];
            let (handle, remote) = (assembly.body, assembly.remote);
            // One a script just moved is filtered for the step anyway.
            let moved = match self.moved_anchored.contains_key(&placed.collider) {
                true => ActiveHooks::FILTER_CONTACT_PAIRS,
                false => ActiveHooks::empty(),
            };
            let own = self.apart.hooks(part);
            if let Some(had) = self.moved_anchored.get_mut(&placed.collider) {
                *had = !own.is_empty() || remote && client;
            }
            if let Some(collider) = self.colliders.get_mut(placed.collider) {
                collider.set_active_hooks(hooks(remote, client) | own | moved);
            }
            self.thaw(handle);
            if let Some(body) = self.bodies.get_mut(handle) {
                body.wake_up(true);
            }
        }
    }
}

/// What the pair filter knows of the parts kept apart.
pub(super) struct Through<'a> {
    pub(super) apart: &'a Apart,
    pub(super) by_collider: &'a HashMap<ColliderHandle, Ref>,
}

impl Through<'_> {
    pub(super) fn passes(&self, a: ColliderHandle, b: ColliderHandle) -> bool {
        if self.apart.others.is_empty() {
            return false;
        }
        match (self.by_collider.get(&a), self.by_collider.get(&b)) {
            (Some(&a), Some(b)) => self.apart.others_of(a).contains(b),
            _ => false,
        }
    }
}
