//! Keeping a second copy of a DOM in step with the first, one change log at
//! a time, at a cost that scales with the edit rather than the tree.
//!
//! A consumer on another thread (a viewport's render thread, say) that reads
//! the DOM after every edit cannot borrow the editor's copy, and cloning the
//! whole tree per keystroke is the cost the change log exists to avoid. So
//! the editor hands over a [`Snapshot`] of each instance the log names, the
//! instance as it stands *now*, or its absence, and the consumer's own copy
//! is brought in line by [`WeakDom::mirror`]. The log is read as a list of
//! *which* instances may differ, never for the values it does not carry, so
//! an undo hands over the very log its mutation produced against the restored
//! tree and the mirror ends up restored too.

use std::sync::Arc;

use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

use super::WeakDom;
use crate::change::Change;
use crate::instance::Instance;
use crate::prop_name::PropName;
use crate::reference::Ref;
use crate::variant::Variant;

/// The values a [`Held::Motion`] snapshot carries.
type Moved = Arc<[(PropName, Variant)]>;

/// One instance as the DOM that produced a change log holds it now, with the
/// parent it hangs under, or its absence, or only where it moved to.
/// Produced by [`WeakDom::snapshot`], consumed by [`WeakDom::mirror`].
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    referent: Ref,
    /// `None` at the root level; meaningless unless `held` is whole.
    parent: Option<Ref>,
    held: Held,
}

#[derive(Debug, Clone, PartialEq)]
enum Held {
    /// The DOM no longer holds the instance.
    Gone,
    Whole(Arc<Instance>),
    /// The log only moved the instance: its [`MOTION`] values. Handing
    /// the instance itself over would leave it shared with the mirror, and
    /// a source that moves it again next frame (a game's physics) would
    /// copy it whole to write, as the mirror would to draw it in between.
    Motion(Arc<[(PropName, Variant)]>),
}

/// What a move writes: the `CFrame`, and the velocities physics writes
/// with it without logging them.
const MOTION: [&str; 5] = [
    "CFrame",
    "AssemblyLinearVelocity",
    "AssemblyAngularVelocity",
    "Velocity",
    "RotVelocity",
];

impl Snapshot {
    /// `referent` as gone: a mirror takes it out with what hangs under it.
    pub fn absent(referent: Ref) -> Snapshot {
        Snapshot {
            referent,
            parent: None,
            held: Held::Gone,
        }
    }

    pub fn referent(&self) -> Ref {
        self.referent
    }

    /// Whether it hangs at the root level (and isn't gone).
    pub fn at_root(&self) -> bool {
        matches!(self.held, Held::Whole(_)) && self.parent.is_none()
    }

    /// The instance's class, where the snapshot holds it whole.
    pub fn class(&self) -> Option<&str> {
        match &self.held {
            Held::Whole(instance) => Some(instance.class()),
            _ => None,
        }
    }
}

impl WeakDom {
    /// What a mirror of this DOM has to be handed to come back in step after
    /// `changes` (see [`WeakDom::mirror`]), each referent once: every
    /// instance the log names, as it stands now, and, for one added,
    /// removed or moved, the parents whose child lists changed with it: the
    /// one it hangs under now and the one a move took it from. A property
    /// write costs one shared instance; only a structural change copies a
    /// parent, since only a structural change reorders one, and a parent's
    /// copy carries its children in the order this DOM holds them, which is
    /// what an undo needs to put a moved child back in its old place among
    /// its siblings rather than at the end.
    pub fn snapshot(&self, changes: &[Change]) -> Vec<Snapshot> {
        let mut wanted = Vec::new();
        let mut seen = HashSet::default();
        // Of those, the ones the log did more to than move, see
        // `Held::Motion`.
        let mut whole = HashSet::default();
        let mut want = |referent: Ref, moved: bool| {
            if !moved {
                whole.insert(referent);
            }
            if seen.insert(referent) {
                wanted.push(referent);
            }
        };
        for change in changes {
            match change {
                Change::Property { referent, name } => {
                    want(*referent, MOTION.contains(&name.as_str()))
                }
                // A class change reorders no child list, so, like a write,
                // it costs the one instance, which carries its new class.
                Change::Class(referent) => want(*referent, false),
                Change::Parent { referent, old, new } => {
                    want(*referent, false);
                    for parent in [old, new].into_iter().flatten() {
                        want(*parent, false);
                    }
                    if let Some(parent) = self.parent(*referent) {
                        want(parent, false);
                    }
                }
                Change::Added(referent) | Change::Removed(referent) => {
                    want(*referent, false);
                    // Nothing in the log names the parent a removal detached
                    // from, and the undo of that removal puts the instance
                    // back under it: its child list is what says where.
                    if let Some(parent) = self.parent(*referent) {
                        want(parent, false);
                    }
                }
            }
        }
        wanted
            .into_iter()
            .map(|referent| Snapshot {
                referent,
                // One under a destroyed parent is in no tree, like one
                // parented to nil: the mirror has no such parent.
                parent: (self.parent(referent)).filter(|p| self.instances.contains_key(p)),
                held: match self.instances.get(&referent) {
                    None => Held::Gone,
                    Some(instance) if !whole.contains(&referent) => Held::Motion(
                        (MOTION.iter())
                            .filter_map(|name| instance.properties().get_key_value(name))
                            .map(|(name, value)| (*name, value.clone()))
                            .collect(),
                    ),
                    Some(instance) => Held::Whole(Arc::clone(instance)),
                },
            })
            .collect()
    }

    /// Brings this DOM, a copy of another, kept in step edit by edit, in
    /// line with what [`WeakDom::snapshot`] took off that other after one of
    /// its change logs. Each snapshot is the truth about its instance: an
    /// absent one is taken out with whatever still hangs under it, a present
    /// one is put in place (class, name, properties and children as copied),
    /// hung under its parent and, where that parent was copied too, in the
    /// exact place among its siblings the source holds it. Nothing here is
    /// recorded in this DOM's own change log: a mirror's edits are not edits.
    ///
    /// Every present instance goes in before any absent one comes out. The
    /// snapshots are taken once the whole log has run, so a parent destroyed
    /// at the end of it is already absent when the first child moved out of
    /// it names it; taken out in log order, it would take a later-moved
    /// sibling's subtree with it, and that sibling would come back with
    /// children the mirror no longer has.
    pub fn mirror(&mut self, snapshots: Vec<Snapshot>) {
        self.reshape();
        // What an instance is handed whole last is the truth about it, and
        // the moves handed after it land on top. Several
        // logs' snapshots folded into one batch (a consumer that fell
        // behind takes them that way) name a moving instance once per log,
        // and only where it ended up is worth hanging it; one taken out by
        // an early log and put back by a later one is there.
        let mut order = Vec::with_capacity(snapshots.len());
        let mut last: HashMap<Ref, Snapshot> = HashMap::default();
        // In the order handed; `cut` says where an instance was last handed
        // whole, which voids the moves handed for it before that.
        let mut moves: Vec<(Ref, Moved)> = Vec::new();
        let mut cut: HashMap<Ref, usize> = HashMap::default();
        for snapshot in snapshots {
            let referent = snapshot.referent;
            if let Held::Motion(values) = snapshot.held {
                moves.push((referent, values));
                continue;
            }
            cut.insert(referent, moves.len());
            if last.insert(referent, snapshot).is_none() {
                order.push(referent);
            }
        }
        // Every instance goes in before any is hung. A parent the batch
        // carries is then already the copy that lists its children, in the
        // source's order, and is neither appended to nor taken from. Hung
        // as they came, a child reaching a parent whose snapshot had
        // already landed made that parent writable, which copies an
        // instance still shared with the source, and the copy stayed: a
        // game that spawned things left every parent it spawned under
        // held once more per mirror.
        let mut hung = Vec::with_capacity(order.len());
        let mut absent = Vec::new();
        for referent in order {
            let Some(snapshot) = last.remove(&referent) else {
                continue;
            };
            match snapshot.held {
                Held::Whole(instance) => {
                    self.next_ref = (self.next_ref).max(referent.value().saturating_add(1));
                    self.joints.came(referent, instance.class());
                    self.instances.insert(referent, instance);
                    hung.push((referent, snapshot.parent));
                }
                Held::Gone => absent.push(referent),
                Held::Motion(_) => {}
            }
        }
        for (referent, parent) in hung {
            self.hang(referent, parent);
        }
        for referent in absent {
            self.mirror_absent(referent);
        }
        for (at, (referent, values)) in moves.into_iter().enumerate() {
            if cut.get(&referent).is_some_and(|&from| at < from) {
                continue;
            }
            let Some(instance) = self.instances.get_mut(&referent) else {
                continue;
            };
            let properties = Arc::make_mut(instance).properties_mut();
            for (name, value) in values.iter() {
                properties.insert(*name, value.clone());
            }
        }
    }

    /// Hangs `referent`, already in, under `parent` if it is not there yet.
    fn hang(&mut self, referent: Ref, parent: Option<Ref>) {
        let hung_under = self.parents.get(&referent).copied();
        let at_root = hung_under.is_none() && self.root_refs.contains(&referent);
        if hung_under != parent || (parent.is_none() && !at_root) {
            self.detach(referent);
            match parent {
                Some(parent) => {
                    self.parents.insert(referent, parent);
                    if let Some(instance) = self.instances.get_mut(&parent) {
                        // Appended only where the parent's own snapshot does
                        // not settle the order, see `snapshot`.
                        if !instance.children().contains(&referent) {
                            Arc::make_mut(instance).children_mut().push(referent);
                        }
                    }
                }
                None => self.root_refs.push(referent),
            }
        }
    }

    fn mirror_absent(&mut self, referent: Ref) {
        if !self.instances.contains_key(&referent) {
            return;
        }
        self.detach(referent);
        // Every descendant is named by the same log (`remove` records each),
        // so this is only ever a no-op for them, kept for the invariant that
        // nothing hangs under an instance that is gone.
        let mut stack = vec![referent];
        while let Some(current) = stack.pop() {
            if let Some(instance) = self.instances.remove(&current) {
                stack.extend_from_slice(instance.children());
                self.parents.remove(&current);
                self.joints.went(current);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::variant::Variant;

    fn part(dom: &mut WeakDom, name: &str, parent: Option<Ref>) -> Ref {
        let referent = dom.new_instance("Part", name, parent);
        dom.set_property(referent, "Transparency", Variant::Float32(0.0))
            .unwrap();
        referent
    }

    struct Fixture {
        storage: Ref,
        model: Ref,
        children: [Ref; 3],
    }

    /// `Workspace { Model { A, B, C } }` next to `ServerStorage`, its log
    /// drained.
    fn place() -> (WeakDom, Fixture) {
        let mut dom = WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        let storage = dom.new_instance("ServerStorage", "ServerStorage", None);
        let model = dom.new_instance("Model", "Model", Some(workspace));
        let children = [
            part(&mut dom, "A", Some(model)),
            part(&mut dom, "B", Some(model)),
            part(&mut dom, "C", Some(model)),
        ];
        dom.take_changes();
        (
            dom,
            Fixture {
                storage,
                model,
                children,
            },
        )
    }

    /// Structural equality of two DOMs: the same instances (children order
    /// included), the same parent edges, the same roots.
    fn assert_in_step(mirror: &WeakDom, source: &WeakDom) {
        assert_eq!(mirror.instances, source.instances);
        assert_eq!(mirror.parents, source.parents);
        let roots = |dom: &WeakDom| -> HashSet<Ref> { dom.root_refs.iter().copied().collect() };
        assert_eq!(roots(mirror), roots(source));
        assert_eq!(mirror.root_refs.len(), source.root_refs.len());
    }

    /// Runs `edit` on the source, mirrors its log forwards, then undoes it
    /// the way an editor's history does, the tree from before put back
    /// whole, the *edit's* log handed over, mirrors that, and redoes it.
    fn round_trip(edit: impl Fn(&mut WeakDom, &Fixture)) {
        let (mut dom, fixture) = place();
        let mut mirror = dom.clone();
        let before = dom.clone();
        edit(&mut dom, &fixture);
        let log = dom.take_changes();
        assert!(!log.is_empty());

        mirror.mirror(dom.snapshot(&log));
        assert_in_step(&mirror, &dom);

        let after = dom.clone();
        dom = before;
        mirror.mirror(dom.snapshot(&log));
        assert_in_step(&mirror, &dom);

        dom = after;
        mirror.mirror(dom.snapshot(&log));
        assert_in_step(&mirror, &dom);
        assert!(
            mirror.changes.is_empty(),
            "a mirror's edits are not edits of its own"
        );
    }

    #[test]
    fn a_property_write_and_a_rename_follow() {
        round_trip(|dom, fixture| {
            let [a, ..] = fixture.children;
            dom.set_property(a, "Transparency", Variant::Float32(0.5))
                .unwrap();
            dom.set_name(a, "Renamed").unwrap();
        });
    }

    #[test]
    fn a_class_change_follows_and_undoes() {
        round_trip(|dom, fixture| {
            let [a, ..] = fixture.children;
            dom.set_class(a, "WedgePart").unwrap();
            dom.set_class(fixture.model, "Folder").unwrap();
        });
    }

    #[test]
    fn an_insert_with_its_setup_writes_follows_and_undoes() {
        round_trip(|dom, fixture| {
            let inserted = part(dom, "D", Some(fixture.model));
            dom.new_instance("Decal", "Decal", Some(inserted));
        });
    }

    // The middle child goes, so its undo has to put it back *between* its
    // siblings rather than after them.
    #[test]
    fn a_subtree_delete_follows_and_its_undo_restores_sibling_order() {
        round_trip(|dom, fixture| {
            let [_, b, _] = fixture.children;
            dom.new_instance("Decal", "Decal", Some(b));
            dom.take_changes();
            dom.remove(b);
        });
    }

    #[test]
    fn a_reparent_follows_and_its_undo_puts_the_child_back_in_place() {
        round_trip(|dom, fixture| {
            let [_, b, _] = fixture.children;
            dom.set_parent(b, Some(fixture.storage));
        });
    }

    #[test]
    fn a_move_to_the_root_and_back_follows() {
        round_trip(|dom, fixture| {
            dom.set_parent(fixture.model, None);
        });
    }

    #[test]
    fn two_moves_in_one_log_leave_every_parent_exact() {
        round_trip(|dom, fixture| {
            let [a, _, c] = fixture.children;
            let folder = dom.new_instance("Folder", "Folder", Some(fixture.storage));
            dom.set_parent(a, Some(folder));
            dom.set_parent(a, Some(fixture.storage));
            dom.set_parent(c, Some(fixture.model));
        });
    }

    #[test]
    fn an_instance_inserted_and_removed_in_one_log_never_reaches_the_mirror() {
        round_trip(|dom, fixture| {
            let short_lived = part(dom, "Gone", Some(fixture.model));
            dom.remove(short_lived);
        });
    }

    // #474: a Command Bar loop moved each Tool out of a Model, then
    // destroyed the Model. The first move already named the Model, absent by
    // the time the snapshots were taken, and taking it out there took the
    // second Tool's children with it before that Tool's own move landed.
    #[test]
    fn children_moved_out_then_their_parent_destroyed_keep_their_subtrees() {
        let (mut dom, fixture) = place();
        let [a, b, _] = fixture.children;
        dom.new_instance("Decal", "Decal", Some(a));
        dom.new_instance("Decal", "Decal", Some(b));
        dom.take_changes();
        let mut mirror = dom.clone();
        let before = dom.clone();

        dom.set_parent(a, Some(fixture.storage));
        dom.set_parent(b, Some(fixture.storage));
        dom.remove(fixture.model);
        let log = dom.take_changes();
        mirror.mirror(dom.snapshot(&log));
        assert_in_step(&mirror, &dom);

        let after = std::mem::replace(&mut dom, before);
        mirror.mirror(dom.snapshot(&log));
        assert_in_step(&mirror, &dom);

        mirror.mirror(after.snapshot(&log));
        assert_in_step(&mirror, &after);
    }

    // What the hand-off costs: one instance for a write, the parents too
    // for a move, never the tree.
    #[test]
    fn a_snapshot_copies_the_instances_the_log_names_and_no_more() {
        let (mut dom, fixture) = place();
        let [a, ..] = fixture.children;
        dom.set_property(a, "Transparency", Variant::Float32(1.0))
            .unwrap();
        let log = dom.take_changes();
        let snapshots = dom.snapshot(&log);
        assert_eq!(snapshots.len(), 1);
        assert_eq!(snapshots[0].referent, a);

        dom.set_parent(a, Some(fixture.storage));
        let log = dom.take_changes();
        let snapshots = dom.snapshot(&log);
        let named: std::collections::HashSet<Ref> = snapshots.iter().map(|s| s.referent).collect();
        assert_eq!(
            named,
            std::collections::HashSet::from([a, fixture.model, fixture.storage])
        );
    }

    // A consumer that fell behind takes several logs' snapshots as one
    // batch: it ends up where taking them one by one would have left it.
    #[test]
    fn several_logs_folded_into_one_batch_end_where_each_in_turn_would() {
        let (mut dom, fixture) = place();
        let [a, b, c] = fixture.children;
        let before = dom.clone();
        let mut folded = Vec::new();
        let mut in_turn = dom.clone();
        type Edit<'a> = Box<dyn Fn(&mut WeakDom) + 'a>;
        let mut logs: Vec<Edit<'_>> = vec![
            Box::new(|dom| {
                dom.set_parent(a, Some(fixture.storage));
            }),
            Box::new(|dom| {
                dom.set_parent(a, Some(fixture.model));
                dom.set_name(b, "Renamed").unwrap();
            }),
            Box::new(|dom| {
                dom.remove(c);
            }),
        ];
        // And an undo of the removal, which puts back an instance an
        // earlier log of the same batch took out.
        let removed = std::rc::Rc::new(std::cell::RefCell::new(None));
        for edit in logs.drain(..) {
            let kept = dom.clone();
            edit(&mut dom);
            let log = dom.take_changes();
            *removed.borrow_mut() = Some((kept, log.clone()));
            let snapshots = dom.snapshot(&log);
            in_turn.mirror(snapshots.clone());
            folded.extend(snapshots);
        }
        let (kept, log) = removed.borrow_mut().take().unwrap();
        dom = kept;
        let snapshots = dom.snapshot(&log);
        in_turn.mirror(snapshots.clone());
        folded.extend(snapshots);

        let mut mirror = before;
        mirror.mirror(folded);
        assert_in_step(&in_turn, &dom);
        assert_in_step(&mirror, &dom);
        assert!(mirror.get(c).is_some(), "put back by the last log");
    }

    // What a mirror holds of its own: nothing. Every instance a hand-off
    // names ends up the source's very copy, the parents things were added
    // under, moved between or taken from included, in whatever order the
    // snapshots come. A parent copied on the way stayed copied, and a game
    // that spawns things all the time had each of them held once per mirror.
    #[test]
    fn a_mirror_shares_every_instance_a_hand_off_names_with_its_source() {
        let (mut dom, fixture) = place();
        let mirror = dom.clone();
        let [a, b, _] = fixture.children;
        for name in ["one", "two", "three"] {
            part(&mut dom, name, Some(fixture.model));
        }
        dom.set_parent(a, Some(fixture.storage));
        dom.set_parent(b, None);
        let log = dom.take_changes();
        let snapshots = dom.snapshot(&log);

        for order in [snapshots.clone(), snapshots.into_iter().rev().collect()] {
            let mut mirror = mirror.clone();
            let named: Vec<Ref> = order.iter().map(|s| s.referent).collect();
            mirror.mirror(order);
            assert_in_step(&mirror, &dom);
            for referent in named {
                assert!(
                    Arc::ptr_eq(&mirror.instances[&referent], &dom.instances[&referent]),
                    "{referent:?} was copied"
                );
            }
        }
    }
    // A part a game moves every frame: the mirror takes where it went
    // and keeps its own copy, so neither side copies it to write again.
    #[test]
    fn a_move_hands_over_its_values_not_the_instance() {
        let (mut dom, fixture) = place();
        let mut mirror = dom.clone();
        let [a, b, _] = fixture.children;
        let at = |x| Variant::Vector3(crate::Vector3Data { x, y: 0., z: 0. });
        dom.set_property(a, "AssemblyLinearVelocity", at(1.))
            .unwrap();
        dom.set_property(b, "AssemblyLinearVelocity", at(2.))
            .unwrap();
        dom.set_property(b, "Transparency", Variant::Float32(0.5))
            .unwrap();
        let log = dom.take_changes();
        let first = dom.snapshot(&log);
        dom.set_property(a, "AssemblyLinearVelocity", at(3.))
            .unwrap();
        let log = dom.take_changes();
        let second = dom.snapshot(&log);
        assert!(matches!(second[0].held, Held::Motion(_)));

        mirror.mirror(first.into_iter().chain(second).collect());
        assert_in_step(&mirror, &dom);
        assert!(Arc::ptr_eq(&mirror.instances[&b], &dom.instances[&b]));
        assert!(!Arc::ptr_eq(&mirror.instances[&a], &dom.instances[&a]));
    }
}
