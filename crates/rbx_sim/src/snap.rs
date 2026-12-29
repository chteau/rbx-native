//! A joint pulls its two parts together.
//!
//! Measured in Studio with a `Weld`, `Motor6D`, `Motor` and `Snap`: once a
//! joint in Workspace is made, switched on or given another `C0`, `C1` or
//! part, `Part1` stands at `Part0 * C0 * C1⁻¹`. Whatever hangs on the side
//! that moves comes along. The side with an anchored part stays; of two
//! loose ones, the one whose root part would be the root of both. Two
//! anchored sides stay as they are.

use std::cmp::Ordering;

use rapier3d::prelude::Pose;
use rbx_dom::{CFrameData, Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

use crate::humanoid::mul;
use crate::physics::{cframe_of, joint_parts, pose_of, same_place, World};

/// The joints whose `C0` and `C1` say how their parts stand. A
/// `WeldConstraint` keeps them as they are, a `RigidConstraint` and an
/// `AnimationConstraint` are laid out with the rigs.
pub(crate) const CLASSES: &[&str] = &["ManualWeld", "Motor", "Motor6D", "Snap", "Weld"];

/// What changes how such a joint holds its parts.
pub(crate) const PROPERTIES: &[&str] = &["C0", "C1", "Enabled", "Part0", "Part1"];

/// Where the parts go that `joints`, in the order given, pull along.
/// `unbuilt` are the joints `world` doesn't know of yet, or not as they are,
/// `laid_out` the models whose joints animations pose: those do it there.
/// `remote`: the server changed them, and sends what that moved there.
pub(crate) fn pull(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    world: &World,
    joints: &[Ref],
    unbuilt: impl FnOnce() -> Vec<Ref>,
    laid_out: impl FnOnce() -> HashSet<Ref>,
    remote: bool,
) -> Vec<(Ref, CFrameData)> {
    let mut at = Frames {
        dom,
        db,
        moved: HashMap::default(),
        order: Vec::new(),
    };
    let apart: Vec<Ref> = (joints.iter().copied())
        .filter(|&joint| at.correction(joint).is_some())
        .collect();
    if apart.is_empty() {
        return Vec::new();
    }
    let laid_out = laid_out();
    let links = Links::new(dom, db, world, unbuilt());
    for joint in apart {
        if !in_workspace(dom, joint) || ancestors(dom, joint).any(|r| laid_out.contains(&r)) {
            continue;
        }
        // An earlier joint may have put this one's parts right.
        let Some((part0, part1, to)) = at.correction(joint) else {
            continue;
        };
        let (Some(first), Some(second)) = (
            links.side(joint, part0, part1),
            links.side(joint, part1, part0),
        ) else {
            continue; // held together by another joint as well
        };
        let outranks = first.root.outranks(&second.root);
        let first_stays = match (first.anchored, second.anchored) {
            (true, true) => continue,
            // Anchored here alone, maybe (a script holding its own player's
            // character), and the car it sits in would come to it: what the
            // server moved says who did.
            (one, two) if remote && one != two && one != outranks => continue,
            (true, false) => true,
            (false, true) => false,
            (false, false) => outranks,
        };
        if first_stays {
            at.shift(&second.parts, &to);
        } else {
            at.shift(&first.parts, &to.inverse());
        }
    }
    let Frames { moved, order, .. } = at;
    order.into_iter().map(|part| (part, moved[&part])).collect()
}

/// `part` and what holds to it by the joints as they are now, those in
/// `rejoined` changed since `world` was built.
pub(crate) fn held_with(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    world: &World,
    part: Ref,
    rejoined: Vec<Ref>,
) -> Vec<Ref> {
    let links = Links::new(dom, db, world, rejoined);
    let mut parts = vec![part];
    let mut seen: HashSet<Ref> = parts.iter().copied().collect();
    let mut i = 0;
    while i < parts.len() {
        parts.extend((links.on(parts[i]).map(|(_, next)| next)).filter(|&next| seen.insert(next)));
        i += 1;
    }
    parts
}

/// Where a part just let go belongs, by a joint that held it apart.
pub(crate) struct LetGo {
    /// The part it goes back to.
    pub to: Ref,
    /// How it stands to that.
    pub offset: Pose,
    /// It and what hangs on it.
    pub with: Vec<Ref>,
}

/// `part` was let go: a joint to something anchored elsewhere takes it back
/// (Studio), a `WeldConstraint` to where it had it first. `None` when it is
/// where one holds it.
pub(crate) fn let_go(
    dom: &WeakDom,
    world: &World,
    part: Ref,
    laid_out: impl FnOnce() -> HashSet<Ref>,
) -> Option<LetGo> {
    // The other part of a joint of `from`, and how `from` should stand to it
    // if it doesn't.
    let look = |joint: Ref, from: Ref| -> Option<(Ref, Option<Pose>)> {
        let (a, b, offset) = match world.welded(joint) {
            Some(welded) => welded,
            None if CLASSES.contains(&dom.get(joint)?.class()) => {
                let (a, b, offset) = crate::animation::holds(dom, joint)?;
                (a, b, pose_of(&offset))
            }
            None => {
                let (a, b) = world.ends(joint)?;
                return Some((if a == from { b } else { a }, None));
            }
        };
        let (other, offset) = match a == from {
            true => (b, offset.inverse()),
            false => (a, offset),
        };
        let held = cframe_of(&(world.stands(other)? * offset));
        let off = !same_place(&held, &cframe_of(&world.stands(from)?));
        Some((other, off.then_some(offset)))
    };
    let mut back = None;
    let mut joints = world.joints_of(part);
    joints.sort_unstable();
    for joint in joints {
        match look(joint, part) {
            Some((other, None)) if world.is_anchored(other) => return None,
            Some((other, Some(offset))) if back.is_none() => back = Some((joint, other, offset)),
            _ => {}
        }
    }
    let (joint, to, offset) = back?;
    // Animations put those where they go.
    let laid_out = laid_out();
    if ancestors(dom, joint).any(|r| laid_out.contains(&r)) {
        return None;
    }
    let mut with = vec![part];
    let mut seen: HashSet<Ref> = [part, to].into_iter().collect();
    let mut i = 0;
    while i < with.len() {
        for joint in world.joints_of(with[i]) {
            if let Some((other, None)) = look(joint, with[i]) {
                if !world.is_anchored(other) && seen.insert(other) {
                    with.push(other);
                }
            }
        }
        i += 1;
    }
    Some(LetGo { to, offset, with })
}

/// The loose parts `part` takes along, by the joints as they are now with the
/// `unbuilt` ones.
pub(crate) fn taken_along(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    world: &World,
    part: Ref,
    unbuilt: Vec<Ref>,
) -> Vec<Ref> {
    let links = Links::new(dom, db, world, unbuilt);
    let mut parts = vec![part];
    let mut seen: HashSet<Ref> = parts.iter().copied().collect();
    let mut i = 0;
    while i < parts.len() {
        for (_, next) in links.on(parts[i]) {
            if seen.insert(next) && !crate::humanoid::flag(dom, db, next, "Anchored") {
                parts.push(next);
            }
        }
        i += 1;
    }
    parts.remove(0);
    parts
}

/// Where parts stand, those already pulled where they were pulled to.
struct Frames<'a> {
    dom: &'a WeakDom,
    db: &'a ReflectionDatabase,
    moved: HashMap<Ref, CFrameData>,
    order: Vec<Ref>,
}

impl Frames<'_> {
    fn get(&self, part: Ref) -> Option<CFrameData> {
        if let Some(moved) = self.moved.get(&part) {
            return Some(*moved);
        }
        match self.db.stored_or_default(self.dom.get(part)?, "CFrame") {
            Some((_, Variant::CFrame(at))) => Some(*at),
            _ => None,
        }
    }

    /// The parts `joint` holds and the move, in place, that would put the
    /// second right. `None` when it stands there already.
    ///
    /// A rigid move, not a product of the matrices as stored: a transposed
    /// rotation is only its inverse when it is exact, and what it is off by
    /// came back twice as big from every pull. A script that wrote `C0` each
    /// frame had its parts at NaN in half a second.
    fn correction(&self, joint: Ref) -> Option<(Ref, Ref, Pose)> {
        let class = self.dom.get(joint)?.class();
        if !CLASSES.contains(&class) {
            return None;
        }
        let (part0, part1, offset) = crate::animation::holds(self.dom, joint)?;
        let (from, stands) = (self.get(part0)?, self.get(part1)?);
        let held = mul(&from, &offset);
        if part0 == part1 || same_place(&held, &stands) {
            return None;
        }
        Some((part0, part1, pose_of(&held) * pose_of(&stands).inverse()))
    }

    fn shift(&mut self, parts: &[Ref], by: &Pose) {
        for &part in parts {
            let Some(at) = self.get(part) else { continue };
            let to = cframe_of(&(*by * pose_of(&at)));
            if self.moved.insert(part, to).is_none() {
                self.order.push(part);
            }
        }
    }
}

/// What makes a part its assembly's root: a `RootPriority`, a mass of its
/// own, its volume, then the newest.
struct Rank {
    priority: i64,
    massive: bool,
    volume: f32,
    part: Ref,
}

impl Rank {
    fn read(dom: &WeakDom, db: &ReflectionDatabase, part: Ref) -> Rank {
        let read = |key: &'static str| Some(db.stored_or_default(dom.get(part)?, key)?.1);
        Rank {
            priority: match read("RootPriority") {
                Some(Variant::Int32(n)) => i64::from(*n),
                Some(Variant::Int64(n)) => *n,
                _ => 0,
            },
            massive: !matches!(read("Massless"), Some(Variant::Bool(true))),
            volume: match read("Size") {
                Some(Variant::Vector3(s)) => s.x * s.y * s.z,
                _ => 0.0,
            },
            part,
        }
    }

    fn outranks(&self, other: &Rank) -> bool {
        let by_mass = (self.priority.cmp(&other.priority))
            .then(self.massive.cmp(&other.massive))
            .then(self.volume.total_cmp(&other.volume))
            .then(self.part.cmp(&other.part));
        by_mass == Ordering::Greater
    }
}

/// The parts on one side of a joint.
struct Side {
    parts: Vec<Ref>,
    anchored: bool,
    root: Rank,
}

/// The rigid joints on each part: the world's, and those it has yet to
/// build.
struct Links<'a> {
    dom: &'a WeakDom,
    db: &'a ReflectionDatabase,
    world: &'a World,
    unbuilt: HashMap<Ref, Vec<Ref>>,
}

impl<'a> Links<'a> {
    fn new(
        dom: &'a WeakDom,
        db: &'a ReflectionDatabase,
        world: &'a World,
        joints: Vec<Ref>,
    ) -> Self {
        let mut unbuilt: HashMap<Ref, Vec<Ref>> = HashMap::default();
        for joint in joints {
            let ends = dom.get(joint).and_then(|i| joint_parts(dom, db, i));
            if let Some((a, b)) = ends {
                unbuilt.entry(a).or_default().push(joint);
                unbuilt.entry(b).or_default().push(joint);
            }
        }
        Links {
            dom,
            db,
            world,
            unbuilt,
        }
    }

    /// The joints on `part` as they are now, each with its other part.
    fn on(&self, part: Ref) -> impl Iterator<Item = (Ref, Ref)> + '_ {
        let built = self.world.joints_of(part).into_iter();
        let unbuilt = self.unbuilt.get(&part).into_iter().flatten().copied();
        built.chain(unbuilt).filter_map(move |joint| {
            let (a, b) = joint_parts(self.dom, self.db, self.dom.get(joint)?)?;
            let next = match (a == part, b == part) {
                (true, _) => b,
                (_, true) => a,
                _ => return None,
            };
            let holds = self.dom.get(next).is_some() && in_workspace(self.dom, joint);
            holds.then_some((joint, next))
        })
    }

    /// What holds to `from` without `joint`, or `None` if `far` does.
    fn side(&self, joint: Ref, from: Ref, far: Ref) -> Option<Side> {
        let (dom, db) = (self.dom, self.db);
        let mut parts = vec![from];
        let mut seen: HashSet<Ref> = parts.iter().copied().collect();
        let mut i = 0;
        while i < parts.len() {
            for (by, next) in self.on(parts[i]) {
                if by == joint {
                    continue;
                }
                if next == far {
                    return None;
                }
                if seen.insert(next) {
                    parts.push(next);
                }
            }
            i += 1;
        }
        let anchored = parts.iter().any(|&p| {
            let anchored = dom.get(p).and_then(|i| db.stored_or_default(i, "Anchored"));
            matches!(anchored, Some((_, Variant::Bool(true))))
        });
        let ranks = parts.iter().map(|&p| Rank::read(dom, db, p));
        let root = ranks.reduce(|a, b| if b.outranks(&a) { b } else { a })?;
        Some(Side {
            parts,
            anchored,
            root,
        })
    }
}

fn ancestors(dom: &WeakDom, of: Ref) -> impl Iterator<Item = Ref> + '_ {
    std::iter::successors(dom.parent(of), |r| dom.parent(*r))
}

fn in_workspace(dom: &WeakDom, r: Ref) -> bool {
    ancestors(dom, r).any(|r| dom.get(r).is_some_and(|i| i.class() == "Workspace"))
}
