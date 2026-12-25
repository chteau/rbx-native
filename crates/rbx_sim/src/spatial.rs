//! The workspace's parts as parry shapes, for `WorldRoot` spatial queries
//! (`Raycast`, `Blockcast`, `GetPartBoundsInBox`, ...).
//!
//! The index answers for the DOM as it is now: the parts physics (or
//! replication, or animation posing) moved and the ones scripts changed
//! are read again; a part coming or going walks the Workspace again.

use rapier3d::parry::bounding_volume::{Aabb, BoundingVolume};
use rapier3d::parry::partitioning::{Bvh, BvhBuildStrategy, BvhNode};
use rapier3d::parry::query::{cast_shapes, intersection_test, Ray, ShapeCastOptions};
use rapier3d::parry::shape::Shape;
use rapier3d::prelude::*;
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

use rbx_dom::{Change, Instance, Ref, Variant, WeakDom};
use rbx_lua::server::{CollisionGroups, QueryFilter, QueryHit, QueryShape};
use rbx_reflection::ReflectionDatabase;

use crate::journal::Journal;
use crate::physics::part::PartData;
use crate::physics::pose_of;
use crate::scripts;

/// A hit at time of impact zero is a start inside, not a hit.
const EPSILON: Real = 1e-6;

#[derive(Clone)]
pub(crate) struct Entry {
    pub(crate) referent: Ref,
    pub(crate) shape: SharedShape,
    pub(crate) pose: Pose,
    pub(crate) size: [Real; 3],
    pub(crate) can_query: bool,
    pub(crate) can_collide: bool,
    pub(crate) group: String,
}

/// The raw properties a part's query shape and flags come from: while they
/// stay the same, a rebuild only moves the entry to the part's new CFrame.
const SHAPE_KEYS: &[&str] = &[
    "Size",
    "size",
    "Shape",
    "MeshId",
    "MeshContent",
    "CollisionFidelity",
    "CanQuery",
    "CanCollide",
    "CollisionGroup",
    "PhysicalConfigData",
    "InitialSize",
];

/// What a part's entry was built from, and the entry (`None` for a part
/// with no query shape).
struct Built {
    class: String,
    /// Those of [`SHAPE_KEYS`] it had, in that order: a part has a few, and
    /// a big place tens of thousands of parts.
    keys: Vec<(&'static str, Variant)>,
    entry: Option<Entry>,
}

/// Studs a moved part's box in the tree is larger than the part: it is only
/// filed again once it leaves that. Each goes in where it fits by itself, so
/// a car driving off costs its own way down the tree and not a pass over a
/// whole city's.
const SLACK: Real = 0.5;

#[derive(Default)]
pub struct Spatial {
    entries: Vec<Entry>,
    /// Boxes round the entries' own, so a query only tests the parts near it.
    tree: Bvh,
    /// Per part, what its entry was last built from.
    built_from: HashMap<Ref, Built>,
    /// Per class, whether it's a `BasePart`.
    part_classes: HashMap<String, bool>,
    /// Each part's index in `entries`.
    slots: HashMap<Ref, usize>,
    built: bool,
    /// The DOM edits seen since the last refresh, and what they touched.
    journal: Journal,
    touched: HashSet<Ref>,
    /// The touched parts with an edit to what their shape is built from;
    /// the others only moved.
    reshaped: HashSet<Ref>,
    /// Roots of subtrees with parts that came or went.
    moved: Vec<Ref>,
    structural: bool,
}

/// Whether `class` holds a world of its own: its parts answer its own
/// queries (a `WorldModel`'s) and none of Workspace's.
fn own_world(class: &str) -> bool {
    matches!(class, "WorldModel" | "ViewportFrame")
}

/// Whether `r` is in Workspace's world: under it, and in no `WorldModel`
/// or `ViewportFrame` there.
fn in_workspace(dom: &WeakDom, r: Ref) -> bool {
    let mut at = Some(r);
    while let Some(here) = at {
        let Some(instance) = dom.get(here) else {
            return false;
        };
        if instance.class() == "Workspace" {
            return true;
        }
        if own_world(instance.class()) {
            return false;
        }
        at = dom.parent(here);
    }
    false
}

fn to_vec(v: [f64; 3]) -> Vector {
    Vector::new(v[0], v[1], v[2])
}

fn to_array(v: Vector) -> [f64; 3] {
    v.to_array()
}

fn allowed(
    entry: &Entry,
    filter: &QueryFilter,
    dom: &WeakDom,
    groups: &CollisionGroups,
    skip: Option<Ref>,
) -> bool {
    // CanQuery only takes a part out when it doesn't collide (Roblox's
    // rays hit a CanCollide part whatever its CanQuery).
    (entry.can_query || entry.can_collide)
        && Some(entry.referent) != skip
        && (!filter.respect_can_collide || entry.can_collide)
        && groups.collides(&entry.group, &filter.collision_group)
        && filter.names(dom, entry.referent) == filter.include
}

impl Spatial {
    /// Builds an index straight from entries.
    #[cfg(test)]
    pub(crate) fn from_entries(entries: Vec<Entry>) -> Self {
        let mut spatial = Spatial {
            slots: entries.iter().map(|e| e.referent).zip(0..).collect(),
            entries,
            ..Default::default()
        };
        spatial.index();
        spatial
    }

    /// Takes note of `changes`, drained from the DOM's log (numbered from
    /// `first`), so the next refresh knows what they touched.
    pub fn note(&mut self, dom: &WeakDom, db: &ReflectionDatabase, first: u64, changes: &[Change]) {
        let fresh = self.journal.fresh(first, changes);
        self.classify(dom, db, fresh);
    }

    /// Brings the index up to `dom` unless nothing could have changed
    /// since the last time: only the parts that changed (`moved`, moved
    /// without a logged edit, and the edited ones) when every edit since
    /// was seen and no part came or went, everything otherwise.
    pub fn refresh(&mut self, dom: &WeakDom, db: &ReflectionDatabase, moved: HashSet<Ref>) {
        let log = self.journal.log(dom);
        self.classify(dom, db, log);
        self.touched
            .extend(moved.into_iter().filter(|r| self.slots.contains_key(r)));
        if self.built
            && self.touched.is_empty()
            && self.moved.is_empty()
            && !self.structural
            && self.journal.whole()
        {
            return;
        }
        let whole = self.journal.reset(dom);
        let structural = std::mem::take(&mut self.structural);
        let touched = std::mem::take(&mut self.touched);
        let reshaped = std::mem::take(&mut self.reshaped);
        let came_or_went = std::mem::take(&mut self.moved);
        if !(self.built
            && whole
            && !structural
            && self.update(dom, db, touched, &reshaped, came_or_went))
        {
            self.rebuild(dom, db);
        }
        self.built = true;
    }

    /// Sorts `changes` into parts to re-read and edits that need the whole
    /// Workspace walked again (a part coming or going).
    fn classify(&mut self, dom: &WeakDom, db: &ReflectionDatabase, changes: &[Change]) {
        for change in changes {
            if self.structural {
                return;
            }
            match change {
                // A part with no query shape yet may get one.
                Change::Property { referent, name } if self.built_from.contains_key(referent) => {
                    if self.slots.contains_key(referent) {
                        self.touched.insert(*referent);
                        if SHAPE_KEYS.contains(&name.as_str()) {
                            self.reshaped.insert(*referent);
                        }
                    } else {
                        self.structural = true;
                    }
                }
                Change::Property { .. } => {}
                Change::Removed(referent) => {
                    if self.built_from.contains_key(referent) {
                        self.moved.push(*referent);
                    }
                }
                Change::Added(referent) | Change::Parent { referent, .. } => {
                    let parts = self.built_from.contains_key(referent)
                        || scripts::subtree(dom, *referent)
                            .into_iter()
                            .any(|r| dom.get(r).is_some_and(|i| self.is_part(db, i.class())));
                    if parts {
                        self.moved.push(*referent);
                    }
                }
                Change::Class(_) => self.structural = true,
            }
        }
    }

    /// Re-reads the `touched` parts, only the pose of those not
    /// `reshaped`. `false` when a part's entry is gone.
    fn update(
        &mut self,
        dom: &WeakDom,
        db: &ReflectionDatabase,
        mut touched: HashSet<Ref>,
        reshaped: &HashSet<Ref>,
        came_or_went: Vec<Ref>,
    ) -> bool {
        if touched.is_empty() && came_or_went.is_empty() {
            return true;
        }
        // A few parts came or went: their leaves change in the tree (a car
        // spawning in a city of 100k parts doesn't index them all again).
        // Many, and it is built again. Moved ones are refit in place.
        let mut changed = 0;
        for root in came_or_went {
            let placed = in_workspace(dom, root);
            let subtree = if dom.get(root).is_some() {
                scripts::subtree(dom, root)
            } else {
                vec![root]
            };
            for r in subtree {
                let part = dom.get(r).filter(|i| self.is_part(db, i.class()));
                match part {
                    Some(instance) if placed && in_workspace(dom, r) => {
                        if self.built_from.contains_key(&r) {
                            touched.insert(r);
                        } else {
                            let built = Self::read(db, instance, None);
                            self.place(r, built);
                            if let Some(&slot) = self.slots.get(&r) {
                                let entry = &self.entries[slot];
                                self.tree
                                    .insert(entry.shape.compute_aabb(&entry.pose), slot as u32);
                                changed += 1;
                            }
                        }
                    }
                    _ => {
                        touched.remove(&r);
                        if let Some(&slot) = self.slots.get(&r) {
                            // The last entry takes the slot: its leaf too.
                            let last = self.entries.len() - 1;
                            self.tree.remove(slot as u32);
                            if slot != last {
                                self.tree.remove(last as u32);
                                let entry = &self.entries[last];
                                self.tree
                                    .insert(entry.shape.compute_aabb(&entry.pose), slot as u32);
                            }
                            changed += 1;
                        }
                        self.take_out(r);
                    }
                }
            }
        }
        for referent in touched {
            let Some(instance) = dom.get(referent) else {
                return false;
            };
            let slot = self.slots[&referent];
            let moved = match (
                instance.properties().get("CFrame"),
                reshaped.contains(&referent),
            ) {
                (Some(Variant::CFrame(cf)), false) => self
                    .built_from
                    .get_mut(&referent)
                    .and_then(|built| built.entry.as_mut())
                    .map(|entry| {
                        entry.pose = pose_of(cf);
                        entry.pose
                    }),
                _ => None,
            };
            let aabb = match moved {
                Some(pose) => {
                    let entry = &mut self.entries[slot];
                    entry.pose = pose;
                    entry.shape.compute_aabb(&pose)
                }
                None => {
                    let previous = self.built_from.remove(&referent);
                    let built = Self::read(db, instance, previous);
                    let Some(entry) = &built.entry else {
                        return false;
                    };
                    let aabb = entry.shape.compute_aabb(&entry.pose);
                    self.entries[slot] = entry.clone();
                    self.built_from.insert(referent, built);
                    aabb
                }
            };
            self.tree
                .reinsert_or_update_with_change_detection(aabb, slot as u32, SLACK);
        }
        if changed * 8 >= self.entries.len() {
            self.index();
        }
        true
    }

    /// Walks the whole Workspace again, keeping the shapes of parts whose
    /// shape properties stayed the same.
    fn rebuild(&mut self, dom: &WeakDom, db: &ReflectionDatabase) {
        let mut previous = std::mem::take(&mut self.built_from);
        self.entries.clear();
        self.slots.clear();
        if let Some(workspace) = dom
            .root_refs()
            .iter()
            .copied()
            .find(|r| dom.get(*r).is_some_and(|i| i.class() == "Workspace"))
        {
            let mut parts = Vec::new();
            let mut stack = vec![workspace];
            while let Some(at) = stack.pop() {
                let Some(instance) = dom.get(at) else {
                    continue;
                };
                if own_world(instance.class()) {
                    continue;
                }
                stack.extend(instance.children().iter().rev());
                if !self.is_part(db, instance.class()) {
                    continue;
                }
                parts.push((at, instance, previous.remove(&at)));
            }
            for (at, instance, previous) in parts {
                self.place(at, Self::read(db, instance, previous));
            }
        }
        self.index();
    }

    /// Adds `part`'s entry.
    fn place(&mut self, part: Ref, built: Built) {
        if let Some(entry) = &built.entry {
            self.slots.insert(part, self.entries.len());
            self.entries.push(entry.clone());
        }
        self.built_from.insert(part, built);
    }

    /// Takes `part`'s entry out, the last entry taking its slot.
    fn take_out(&mut self, part: Ref) {
        self.built_from.remove(&part);
        if let Some(slot) = self.slots.remove(&part) {
            self.entries.swap_remove(slot);
            if let Some(moved) = self.entries.get(slot) {
                self.slots.insert(moved.referent, slot);
            }
        }
    }

    /// Whether `class` is a `BasePart`, remembered per class.
    fn is_part(&mut self, db: &ReflectionDatabase, class: &str) -> bool {
        if let Some(known) = self.part_classes.get(class) {
            return *known;
        }
        let known = db.is_subclass_of(class, "BasePart");
        self.part_classes.insert(class.to_owned(), known);
        known
    }

    /// A part's entry as it stands, reusing `previous`'s shape while its
    /// shape properties stay the same.
    fn read(db: &ReflectionDatabase, instance: &Instance, previous: Option<Built>) -> Built {
        let properties = instance.properties();
        let class = instance.class();
        let now = || (SHAPE_KEYS.iter()).filter_map(|k| Some((*k, properties.get(k)?)));
        let same = |old: &Built| {
            old.class == class
                && old.keys.len() == now().count()
                && (old.keys.iter().zip(now()))
                    .all(|((k, v), (key, value))| *k == key && v == value)
        };
        let mut built = match previous {
            Some(old) if same(&old) => old,
            _ => Built {
                class: class.to_owned(),
                keys: now().map(|(k, v)| (k, v.clone())).collect(),
                entry: PartData::read_solid(db, instance).map(|part| Entry {
                    referent: part.referent,
                    shape: part.shape_collider().shape,
                    pose: pose_of(&part.cframe),
                    size: [part.size.x, part.size.y, part.size.z].map(Real::from),
                    can_query: part.can_query,
                    can_collide: part.can_collide,
                    group: part.collision_group,
                }),
            },
        };
        if let Some(entry) = &mut built.entry {
            if let Some(Variant::CFrame(cf)) = properties.get("CFrame") {
                entry.pose = pose_of(cf);
            }
        }
        built
    }

    fn index(&mut self) {
        self.tree = Bvh::from_iter(
            BvhBuildStrategy::Binned,
            self.entries
                .iter()
                .enumerate()
                .map(|(i, e)| (i, e.shape.compute_aabb(&e.pose))),
        );
    }

    /// The entries whose box `hits`, in tree order.
    fn near(&self, hits: impl Fn(&BvhNode) -> bool) -> Vec<&Entry> {
        let mut found: Vec<u32> = self.tree.leaves(hits).collect();
        found.sort_unstable();
        found
            .into_iter()
            .map(|i| &self.entries[i as usize])
            .collect()
    }

    /// The entries whose box meets `aabb`, in tree order.
    fn near_box(&self, aabb: &Aabb) -> Vec<&Entry> {
        let mut found: Vec<u32> = self.tree.intersect_aabb(aabb).collect();
        found.sort_unstable();
        found
            .into_iter()
            .map(|i| &self.entries[i as usize])
            .collect()
    }

    fn entry(&self, part: Ref) -> Option<&Entry> {
        self.slots.get(&part).map(|&slot| &self.entries[slot])
    }

    /// The query shape, and the part it must never hit.
    fn resolve(&self, shape: &QueryShape) -> Option<(SharedShape, Option<Ref>)> {
        match shape {
            QueryShape::Box(size) => {
                let half = to_vec(*size) / 2.0;
                Some((SharedShape::cuboid(half.x, half.y, half.z), None))
            }
            QueryShape::Ball(radius) => Some((SharedShape::ball(*radius), None)),
            QueryShape::Part(part) => self.entry(*part).map(|e| (e.shape.clone(), Some(*part))),
        }
    }

    pub fn raycast(
        &self,
        origin: [f64; 3],
        direction: [f64; 3],
        filter: &QueryFilter,
        dom: &WeakDom,
        groups: &CollisionGroups,
    ) -> Option<QueryHit> {
        let (origin, dir) = (to_vec(origin), to_vec(direction));
        let length = dir.length();
        if length <= 0.0 {
            return None;
        }
        let ray = Ray::new(origin, dir);
        let mut best: Option<(Real, Vector, Ref)> = None;
        for entry in self
            .near(|node| node.cast_ray(&ray, 1.0) < Real::MAX)
            .into_iter()
            .filter(|e| allowed(e, filter, dom, groups, None))
        {
            let shape: &dyn Shape = &*entry.shape;
            let Some(hit) = shape.cast_ray_and_get_normal(&entry.pose, &ray, 1.0, true) else {
                continue;
            };
            let toi = hit.time_of_impact;
            if toi > EPSILON && best.is_none_or(|(t, _, _)| toi < t) {
                best = Some((toi, hit.normal, entry.referent));
            }
        }
        let (toi, normal, part) = best?;
        Some(QueryHit {
            part,
            position: to_array(origin + dir * toi),
            normal: to_array(normal),
            distance: toi * length,
            material: None,
        })
    }

    pub fn shapecast(
        &self,
        shape: &QueryShape,
        from: &rbx_dom::CFrameData,
        direction: [f64; 3],
        filter: &QueryFilter,
        dom: &WeakDom,
        groups: &CollisionGroups,
    ) -> Option<QueryHit> {
        let (moving, skip) = self.resolve(shape)?;
        let start = pose_of(from);
        let dir = to_vec(direction);
        let length = dir.length();
        if length <= 0.0 {
            return None;
        }
        let moving: &dyn Shape = &*moving;
        let options = ShapeCastOptions {
            max_time_of_impact: 1.0,
            target_distance: 0.0,
            stop_at_penetration: false,
            compute_impact_geometry_on_penetration: true,
        };
        let mut best: Option<(Real, Vector, Vector, Ref)> = None;
        let from_box = moving.compute_aabb(&start);
        let swept = from_box.merged(&Aabb::new(from_box.mins + dir, from_box.maxs + dir));
        for entry in self
            .near_box(&swept)
            .into_iter()
            .filter(|e| allowed(e, filter, dom, groups, skip))
        {
            let target: &dyn Shape = &*entry.shape;
            let overlapping = intersection_test(&start, moving, &entry.pose, target)
                .map(|i| i.intersecting)
                .unwrap_or(false);
            if overlapping {
                continue;
            }
            let Ok(Some(hit)) = cast_shapes(
                &start,
                dir,
                moving,
                &entry.pose,
                Vector::ZERO,
                target,
                options,
            ) else {
                continue;
            };
            if best.is_none_or(|(t, _, _, _)| hit.time_of_impact < t) {
                best = Some((
                    hit.time_of_impact,
                    entry.pose.transform_point(hit.witness2),
                    entry.pose.rotation * hit.normal2,
                    entry.referent,
                ));
            }
        }
        let (toi, position, normal, part) = best?;
        Some(QueryHit {
            part,
            position: to_array(position),
            normal: to_array(normal),
            distance: toi * length,
            material: None,
        })
    }

    pub fn overlap(
        &self,
        shape: &QueryShape,
        at: &rbx_dom::CFrameData,
        exact: bool,
        filter: &QueryFilter,
        dom: &WeakDom,
        groups: &CollisionGroups,
    ) -> Vec<Ref> {
        let Some((query, skip)) = self.resolve(shape) else {
            return Vec::new();
        };
        let pose = pose_of(at);
        let query: &dyn Shape = &*query;
        let limit = if filter.max_parts == 0 {
            usize::MAX
        } else {
            filter.max_parts
        };
        // The inexact test reads each part's own box, which its world box
        // holds, so the world boxes are a sound first cut for both.
        let area = query.compute_aabb(&pose);
        self.near_box(&area)
            .into_iter()
            .filter(|e| allowed(e, filter, dom, groups, skip))
            .filter(|entry| {
                let hit = if exact {
                    intersection_test(&pose, query, &entry.pose, &*entry.shape)
                } else {
                    let half = Vector::new(entry.size[0], entry.size[1], entry.size[2]) / 2.0;
                    let oriented = SharedShape::cuboid(half.x, half.y, half.z);
                    intersection_test(&pose, query, &entry.pose, &*oriented)
                };
                hit.map(|i| i.intersecting).unwrap_or(false)
            })
            .map(|e| e.referent)
            .take(limit)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use rbx_dom::CFrameData;

    use super::*;

    static NEXT_ID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

    fn block(at: [Real; 3], size: [Real; 3]) -> Entry {
        Entry {
            referent: Ref::new(NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)),
            shape: SharedShape::cuboid(size[0] / 2.0, size[1] / 2.0, size[2] / 2.0),
            pose: Pose::from_parts(Vector::new(at[0], at[1], at[2]), Rotation::IDENTITY),
            size,
            can_query: true,
            can_collide: true,
            group: "Default".to_owned(),
        }
    }

    fn filter() -> QueryFilter {
        QueryFilter {
            parts: HashSet::default(),
            under: Default::default(),
            include: false,
            respect_can_collide: false,
            collision_group: "Default".to_owned(),
            max_parts: 0,
            ignore_water: false,
        }
    }

    fn cframe(x: f32, y: f32, z: f32) -> CFrameData {
        CFrameData {
            position: rbx_dom::Vector3Data { x, y, z },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        }
    }

    #[test]
    fn ray_hits_the_near_face() {
        let wall = block([0.0, 0.0, 10.0], [4.0, 4.0, 4.0]);
        let part = wall.referent;
        let spatial = Spatial::from_entries(vec![wall]);
        let hit = spatial
            .raycast(
                [0.0; 3],
                [0.0, 0.0, 30.0],
                &filter(),
                &WeakDom::new(),
                &CollisionGroups::default(),
            )
            .expect("hit");
        assert_eq!(hit.part, part);
        assert!((hit.distance - 8.0).abs() < 1e-4);
        assert!((hit.position[2] - 8.0).abs() < 1e-4);
        assert!((hit.normal[2] + 1.0).abs() < 1e-4);
    }

    #[test]
    fn ray_from_inside_misses() {
        let spatial = Spatial::from_entries(vec![block([0.0, 0.0, 10.0], [4.0, 4.0, 4.0])]);
        let hit = spatial.raycast(
            [0.0, 0.0, 10.0],
            [0.0, 0.0, 30.0],
            &filter(),
            &WeakDom::new(),
            &CollisionGroups::default(),
        );
        assert!(hit.is_none());
    }

    #[test]
    fn blockcast_ignores_what_it_starts_in() {
        let spatial = Spatial::from_entries(vec![block([0.0; 3], [4.0, 4.0, 4.0])]);
        let hit = spatial.shapecast(
            &QueryShape::Box([2.0; 3]),
            &cframe(0.0, 0.0, 0.0),
            [0.0, 0.0, 30.0],
            &filter(),
            &WeakDom::new(),
            &CollisionGroups::default(),
        );
        assert!(hit.is_none());
    }

    #[test]
    fn bounds_query_finds_overlapping_boxes() {
        let near = block([0.0; 3], [4.0, 4.0, 4.0]);
        let found = near.referent;
        let spatial = Spatial::from_entries(vec![near, block([20.0, 0.0, 0.0], [4.0; 3])]);
        let parts = spatial.overlap(
            &QueryShape::Box([2.0; 3]),
            &cframe(2.5, 0.0, 0.0),
            false,
            &filter(),
            &WeakDom::new(),
            &CollisionGroups::default(),
        );
        assert_eq!(parts, vec![found]);
    }

    /// An excluded character's parts are passed through whether they were
    /// in it when the params were made or put on since.
    #[test]
    fn a_filter_names_what_is_under_its_instances_now() {
        let mut dom = WeakDom::new();
        let model = dom.new_instance("Model", "Crowd", None);
        let limb = dom.new_instance("Part", "Limb", Some(model));
        let hat = dom.new_instance("Part", "Hat", None);
        let entry = |referent, z| Entry {
            referent,
            ..block([0.0, 0.0, z], [4.0; 3])
        };
        let spatial = Spatial::from_entries(vec![entry(limb, 10.0), entry(hat, 20.0)]);
        let crowd = |include| QueryFilter {
            under: [model].into(),
            include,
            ..filter()
        };
        let hit = |dom: &WeakDom, include| {
            let groups = CollisionGroups::default();
            spatial
                .raycast([0.0; 3], [0.0, 0.0, 50.0], &crowd(include), dom, &groups)
                .map(|hit| hit.part)
        };
        assert_eq!(hit(&dom, false), Some(hat));
        assert_eq!(hit(&dom, true), Some(limb));
        dom.set_parent(hat, Some(limb));
        assert_eq!(hit(&dom, false), None);
        dom.set_parent(limb, None);
        assert_eq!(hit(&dom, true), None);
        assert_eq!(hit(&dom, false), Some(limb));
    }

    /// The index reads less of a part than physics does, and both must make
    /// the same shape of it.
    #[test]
    fn a_part_read_for_queries_is_the_one_physics_reads() {
        let db = ReflectionDatabase::shared();
        let mut dom = WeakDom::new();
        for class in [
            "Part",
            "WedgePart",
            "CornerWedgePart",
            "MeshPart",
            "TrussPart",
            "Folder",
        ] {
            for shape in 0..5 {
                let r = dom.new_instance(class, class, None);
                let set = [
                    ("CFrame", Variant::CFrame(cframe(1.0, 2.0, shape as f32))),
                    ("Shape", Variant::Enum(shape)),
                    ("CanQuery", Variant::Bool(shape != 1)),
                    ("CanCollide", Variant::Bool(shape != 2)),
                    (
                        "CollisionGroup",
                        Variant::String(["", "A"][shape as usize % 2].into()),
                    ),
                    ("MeshId", Variant::String(format!("rbxassetid://{shape}"))),
                ];
                for (name, value) in set {
                    let _ = dom.set_property(r, name, value);
                }
                let instance = dom.get(r).unwrap();
                let said = |part: PartData| {
                    let made = part.shape_collider().shape.compute_local_aabb();
                    let asset = (class == "MeshPart").then_some(part.asset());
                    let asset = format!("{asset:?} {made:?} {:?} {:?}", part.size, part.cframe);
                    (
                        asset,
                        part.can_query,
                        part.can_collide,
                        part.collision_group,
                    )
                };
                assert_eq!(
                    PartData::read_solid(db, instance).map(said),
                    PartData::read(db, instance).map(said)
                );
            }
        }
    }

    /// Parts that move about, come and go leave the index answering as one
    /// built from the same Workspace does.
    #[test]
    fn a_kept_index_answers_like_a_new_one() {
        let db = ReflectionDatabase::shared();
        let mut state = 9u32;
        let mut roll = |below: u32| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 9) % below
        };
        let mut dom = WeakDom::new();
        let ws = dom.new_instance("Workspace", "Workspace", None);
        let mut parts = Vec::new();
        let mut kept = Spatial::default();
        let groups = CollisionGroups::default();
        for step in 0..60 {
            for _ in 0..if step == 0 { 300 } else { roll(4) } {
                parts.push(dom.new_instance("Part", "Part", Some(ws)));
                let r = parts[parts.len() - 1];
                let _ = dom.set_property(r, "CFrame", Variant::CFrame(cframe(0.0, 0.0, 0.0)));
            }
            for _ in 0..40 {
                let r = parts[roll(parts.len() as u32) as usize];
                let near = |v: u32| v as f32 / 10.0 - 40.0;
                let at = cframe(near(roll(800)), near(roll(800)), near(roll(800)));
                let _ = dom.set_property(r, "CFrame", Variant::CFrame(at));
            }
            for _ in 0..roll(4) {
                dom.remove(parts.swap_remove(roll(parts.len() as u32) as usize));
            }
            kept.refresh(&dom, db, HashSet::default());
            let mut new = Spatial::default();
            new.refresh(&dom, db, HashSet::default());
            for _ in 0..20 {
                let from = [0; 3].map(|_| f64::from(roll(800)) / 10.0 - 40.0);
                let way = [0; 3].map(|_| f64::from(roll(800)) / 5.0 - 80.0);
                let hit = |s: &Spatial| {
                    s.raycast(from, way, &filter(), &dom, &groups)
                        .map(|h| (h.part, h.distance))
                };
                assert_eq!(hit(&kept), hit(&new), "step {step}");
                let [x, y, z] = from.map(|v| v as f32);
                let mut found = [&kept, &new].map(|s| {
                    let shape = QueryShape::Ball(6.0);
                    s.overlap(&shape, &cframe(x, y, z), true, &filter(), &dom, &groups)
                });
                found.iter_mut().for_each(|f| f.sort_unstable());
                assert_eq!(found[0], found[1], "step {step}");
            }
        }
    }
}
