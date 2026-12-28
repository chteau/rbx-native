//! `NoCollisionConstraint`: two parts that pass through each other.
//!
//! As in Studio, the two still touch, like a part that doesn't collide:
//! `Touched` once as they overlap and `TouchEnded` once they are apart. Two
//! that rest on each other when the constraint comes end their touch there
//! and then, and start no other before they have been apart.

use super::*;

/// The pairs kept apart, by part rather than by collider: they hold however
/// often either's assembly is built again.
#[derive(Default)]
pub(super) struct Apart {
    pairs: HashMap<Ref, (Ref, Ref)>,
    /// Each part's others, once per constraint.
    others: HashMap<Ref, Vec<Ref>>,
    /// The pairs inside each other, the older part first, and whether their
    /// `Touched` fired. The solver leaves them out, so it can't say.
    crossing: HashMap<(Ref, Ref), bool>,
}

fn ordered(a: Ref, b: Ref) -> (Ref, Ref) {
    match a.value() <= b.value() {
        true => (a, b),
        false => (b, a),
    }
}

impl Apart {
    pub(super) fn has(&self, constraint: Ref) -> bool {
        self.pairs.contains_key(&constraint)
    }

    /// The parts `part` passes through.
    pub(super) fn others_of(&self, part: Ref) -> &[Ref] {
        self.others.get(&part).map_or(&[], Vec::as_slice)
    }

    /// The parts of two colliders when they pass through each other, the
    /// older first.
    pub(super) fn pair(
        &self,
        by_collider: &HashMap<ColliderHandle, Ref>,
        a: ColliderHandle,
        b: ColliderHandle,
    ) -> Option<(Ref, Ref)> {
        if self.others.is_empty() {
            return None;
        }
        let (a, b) = (*by_collider.get(&a)?, *by_collider.get(&b)?);
        self.others_of(a).contains(&b).then(|| ordered(a, b))
    }

    /// The hooks `part`'s collider needs on top of the usual: only those of
    /// a part in a pair have theirs filtered. One that doesn't collide touches
    /// as ever.
    pub(super) fn hooks(&self, part: Ref) -> ActiveHooks {
        if self.others.contains_key(&part) {
            ActiveHooks::FILTER_CONTACT_PAIRS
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
        if let Some((a, b)) = new {
            let collider = |part| self.parts.get(&part).map(|placed| placed.collider);
            let resting = (collider(a).zip(collider(b)))
                .and_then(|(a, b)| self.narrow.contact_pair(a, b))
                .is_some_and(|pair| pair.has_any_active_contact());
            if resting {
                self.apart.crossing.insert(ordered(a, b), false);
            }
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

impl World {
    /// Adds the touches of the parts kept apart to a step's `touches`:
    /// `entered` are the pairs that went into each other in it.
    pub(super) fn touch_apart(&mut self, mut entered: Vec<(Ref, Ref)>, touches: &mut Vec<Touch>) {
        let mut crossing = std::mem::take(&mut self.apart.crossing);
        // They collide again: the touch goes on, it isn't another one.
        touches.retain(|t| !(t.began && crossing.remove(&ordered(t.a, t.b)) == Some(true)));
        // The solver finds them in whatever order its threads do.
        entered.sort_unstable();
        entered.dedup();
        for (a, b) in entered {
            if crossing.insert((a, b), true).is_none() {
                touches.push(Touch { a, b, began: true });
            }
        }
        let mut ended = Vec::new();
        crossing.retain(|&(a, b), touching| {
            let inside = self.overlap(a, b);
            if !inside && *touching {
                ended.push((a, b));
            }
            inside
        });
        ended.sort_unstable();
        touches.extend(ended.into_iter().map(|(a, b)| Touch { a, b, began: false }));
        self.apart.crossing = crossing;
    }

    fn overlap(&self, a: Ref, b: Ref) -> bool {
        let collider = |part| self.colliders.get(self.parts.get(&part)?.collider);
        collider(a)
            .zip(collider(b))
            .is_some_and(|(a, b)| inside(a, b))
    }
}

fn inside(a: &Collider, b: &Collider) -> bool {
    rapier3d::parry::query::intersection_test(a.position(), a.shape(), b.position(), b.shape())
        .is_ok_and(|hit| hit.intersecting)
}

/// What the pair filter knows of the parts kept apart.
pub(super) struct Through<'a> {
    pub(super) apart: &'a Apart,
    pub(super) by_collider: &'a HashMap<ColliderHandle, Ref>,
    /// The pairs it finds going into each other.
    pub(super) entered: &'a Mutex<Vec<(Ref, Ref)>>,
}

impl Through<'_> {
    pub(super) fn passes(&self, context: &PairFilterContext) -> bool {
        let (c1, c2) = (context.collider1, context.collider2);
        let Some((a, b)) = self.apart.pair(self.by_collider, c1, c2) else {
            return false;
        };
        if !self.apart.crossing.contains_key(&(a, b)) {
            let colliders = context.colliders.get(c1).zip(context.colliders.get(c2));
            if colliders.is_some_and(|(a, b)| inside(a, b)) {
                if let Ok(mut entered) = self.entered.lock() {
                    entered.push((a, b));
                }
            }
        }
        true
    }
}
