//! A client's streaming units kept from one look to the next.

use std::collections::BTreeSet;

use rbx_dom::{Change, Ref, WeakDom};
use rbx_reflection::ReflectionDatabase;
use rustc_hash::{FxHashMap, FxHashSet, FxHashSet as HashSet};

use super::grid::Grid;
use super::{
    bounds, is_part, kind_of, members, mode, model_boxes, unit_of, units, units_from, whole, Kind,
    Unit,
};

/// Every unit under Workspace. Walking all of it took a city's look 40 ms
/// or more, so it happens once: after that only what came, went or moved
/// is read again.
#[derive(Default)]
pub(crate) struct Units {
    /// By slot. One whose unit is gone has no boxes and no `index` entry
    /// until the next unit takes it.
    units: Vec<Unit>,
    free: Vec<usize>,
    index: FxHashMap<Ref, usize>,
    /// The PersistentPerPlayer models, whose kind is asked again each look.
    per_player: BTreeSet<usize>,
    persistent: BTreeSet<usize>,
    characters: HashSet<Ref>,
    walked: bool,
    moved: FxHashSet<Ref>,
    /// Roots of subtrees whose units may be others than the ones kept.
    reshaped: Vec<Ref>,
    grid: Grid,
    /// The parts of each whole model, by part: the model they measure in.
    members: FxHashMap<Ref, Ref>,
}

/// What a look reads of [`Units`].
pub(crate) struct Look<'u> {
    pub units: &'u [Unit],
    /// Each unit's place in `units`, by root.
    pub index: &'u FxHashMap<Ref, usize>,
    pub grid: &'u Grid,
    pub persistent: &'u BTreeSet<usize>,
}

fn placed(dom: &WeakDom, r: Ref) -> bool {
    let mut at = r;
    while let Some(parent) = dom.parent(at) {
        at = parent;
    }
    dom.get(at).is_some_and(|i| i.class() == "Workspace")
}

/// `r` and everything in it; `r` alone once it is destroyed.
fn subtree(dom: &WeakDom, r: Ref) -> Vec<Ref> {
    let mut out = vec![r];
    let mut next = 0;
    while let Some(instance) = out.get(next).map(|&at| dom.get(at)) {
        out.extend(instance.into_iter().flat_map(|i| i.children()));
        next += 1;
    }
    out
}

impl Units {
    /// What changed on the server since the last look: its logged changes,
    /// and the parts physics (or a client owning them) moved unlogged.
    pub(crate) fn note(
        &mut self,
        dom: &WeakDom,
        changes: &[(u64, Change)],
        moved: impl Iterator<Item = Ref>,
    ) {
        // The first look reads everything as it is by then.
        if !self.walked {
            return;
        }
        for (_, change) in changes {
            let (r, reshapes) = match change {
                Change::Property { referent, name } => match name.as_str() {
                    "CFrame" | "Size" | "size" => {
                        self.moved.insert(*referent);
                        continue;
                    }
                    "ModelStreamingMode" => (*referent, true),
                    _ => continue,
                },
                // Whatever it left may be out of Workspace by now too, so
                // where it was doesn't say whether it held units.
                Change::Parent { referent, .. } => (*referent, self.reshapes(dom, *referent)),
                Change::Added(r) => (
                    *r,
                    (self.index.contains_key(r) || placed(dom, *r)) && self.reshapes(dom, *r),
                ),
                Change::Class(r) => (*r, true),
                Change::Removed(r) => (*r, self.reshapes(dom, *r)),
            };
            if reshapes {
                self.reshaped.push(r);
            }
        }
        self.moved.extend(moved);
    }

    /// Whether `r` coming, going or moving changes the list of units. A
    /// unit's root or anything holding others does; a childless attachment,
    /// sound, joint or value doesn't. A part joining or leaving a whole
    /// model only has the model measured again.
    fn reshapes(&mut self, dom: &WeakDom, r: Ref) -> bool {
        if self.index.contains_key(&r) {
            return true;
        }
        let Some(instance) = dom.get(r) else {
            if let Some(model) = self.members.remove(&r) {
                self.moved.insert(model);
            }
            return false;
        };
        if instance.class() == "Model" || !instance.children().is_empty() {
            return true;
        }
        let db = ReflectionDatabase::shared();
        if !is_part(db, instance.class()) {
            return false;
        }
        let was = self.members.remove(&r);
        if let Some(model) = was {
            self.moved.insert(model);
        }
        match unit_of(dom, db, r, &self.characters) {
            Some(model) if model != r && self.index.contains_key(&model) => {
                self.members.insert(r, model);
                self.moved.insert(model);
                false
            }
            // Out of Workspace: it was a model's part or nothing.
            None => false,
            Some(_) => true,
        }
    }

    fn add(&mut self, dom: &WeakDom, unit: Unit) {
        let at = self.free.pop().unwrap_or(self.units.len());
        self.index.insert(unit.root, at);
        self.grid.file(at, Grid::span(&unit));
        if mode(dom, unit.root) == 3 {
            self.per_player.insert(at);
        }
        if unit.kind == Kind::Persistent {
            self.persistent.insert(at);
        }
        match self.units.get_mut(at) {
            Some(slot) => *slot = unit,
            None => self.units.push(unit),
        }
    }

    fn take_out(&mut self, root: Ref) {
        let Some(at) = self.index.remove(&root) else {
            return;
        };
        self.grid.unfile(at);
        self.per_player.remove(&at);
        self.persistent.remove(&at);
        self.units[at].boxes.clear();
        self.free.push(at);
    }

    /// Finds the units under each of `reshaped` again.
    fn reshape(
        &mut self,
        dom: &WeakDom,
        db: &ReflectionDatabase,
        player: Ref,
        persistent_for: &dyn Fn(Ref) -> Vec<Ref>,
    ) {
        let mut once = FxHashSet::default();
        let mut roots = std::mem::take(&mut self.reshaped);
        roots.retain(|r| once.insert(*r));
        for &root in &roots {
            for r in subtree(dom, root) {
                self.take_out(r);
                if let Some(model) = self.members.remove(&r) {
                    self.moved.insert(model);
                }
            }
        }
        for root in roots {
            if dom.parent(root).is_none() || !placed(dom, root) {
                continue;
            }
            // A whole model holding it is the unit, however far up.
            let holder = std::iter::successors(Some(root), |&at| dom.parent(at))
                .filter(|&at| whole(dom, at, &self.characters))
                .last();
            if let Some(model) = holder.filter(|m| self.index.contains_key(m)) {
                self.moved.insert(model);
                for r in subtree(dom, root) {
                    let part = dom.get(r).is_some_and(|i| is_part(db, i.class()));
                    if part && r != model {
                        self.members.insert(r, model);
                    }
                }
                continue;
            }
            let mut found = units_from(
                vec![holder.unwrap_or(root)],
                dom,
                db,
                player,
                &self.characters,
                persistent_for,
            );
            // What came with something above it is in already.
            found.retain(|unit| !self.index.contains_key(&unit.root));
            self.members
                .extend(members(dom, db, &found, &self.characters));
            for unit in found {
                self.add(dom, unit);
            }
        }
    }

    /// The units [`units`] would find now.
    pub(crate) fn get(
        &mut self,
        dom: &WeakDom,
        db: &ReflectionDatabase,
        player: Ref,
        characters: &HashSet<Ref>,
        persistent_for: &dyn Fn(Ref) -> Vec<Ref>,
    ) -> Look<'_> {
        if !self.walked {
            self.walked = true;
            self.characters = characters.clone();
            let found = units(dom, db, player, characters, persistent_for);
            self.members = members(dom, db, &found, characters);
            for unit in found {
                self.add(dom, unit);
            }
        }
        if self.characters != *characters {
            // One streams as a whole, and as its parts once it is nobody's.
            let mut changed: Vec<Ref> = self
                .characters
                .symmetric_difference(characters)
                .copied()
                .collect();
            changed.sort_unstable();
            self.reshaped.extend(changed);
            self.characters = characters.clone();
        }
        if !self.reshaped.is_empty() {
            self.reshape(dom, db, player, persistent_for);
        }
        let mut is_part = |class: &str| is_part(db, class);
        // Each unit once, however many of its parts moved: a car's or a
        // rig's whole model was measured again once per part.
        let roots: FxHashSet<Ref> = self
            .moved
            .drain()
            .filter_map(|part| unit_of(dom, db, part, characters))
            .collect();
        for root in roots {
            let Some(&at) = self.index.get(&root) else {
                continue;
            };
            self.units[at].boxes = match whole(dom, root, characters) {
                true => model_boxes(dom, root, &mut is_part),
                false => bounds(dom, root).into_iter().collect(),
            };
            self.grid.refile(at, &self.units[at]);
        }
        for &at in &self.per_player {
            let kind = kind_of(dom, self.units[at].root, player, persistent_for);
            self.units[at].kind = kind;
            if kind == Kind::Persistent {
                self.persistent.insert(at);
            } else {
                self.persistent.remove(&at);
            }
        }
        Look {
            units: &self.units,
            index: &self.index,
            grid: &self.grid,
            persistent: &self.persistent,
        }
    }
}
