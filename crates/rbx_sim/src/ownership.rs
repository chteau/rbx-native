//! Network ownership: which peer simulates each unanchored assembly. The
//! server decides (the BasePart network ownership docs and the Ownership
//! golden): a character belongs to its player, `SetNetworkOwner` pins an
//! assembly to a player or the server, and the rest goes, under auto, to
//! the nearest player whose character is within reach, once it has been in
//! the world for a couple of frames. Each client simulates what it owns and
//! the parts only it has; everything else moves where the server says.

use std::cmp::Ordering;

use rbx_dom::{Ref, WeakDom};
use rbx_reflection::ReflectionDatabase;
use rustc_hash::{FxHashMap, FxHashMap as HashMap, FxHashSet as HashSet};

/// Roblox's error for the ownership API on an anchored assembly.
pub(crate) const ANCHORED: &str =
    "Network Ownership API cannot be called on Anchored parts or parts welded to Anchored parts.";

/// Studs from a character's root within which its player takes unowned
/// parts when the place doesn't say (`Player.MaximumSimulationRadius`'s
/// default). A player's `SimulationRadius`, capped by its
/// `MaximumSimulationRadius`, is its reach.
pub(crate) const REACH: f64 = 1000.0;

/// Frames a new assembly stays with the server before auto ownership looks
/// at it (Ownership `near_trace`: the server's after 1 frame, the player's
/// by 10).
const SETTLE: u64 = 2;

/// Referents from here up are instances a client made itself; the server
/// never has them. Each client allocates from its own slice.
pub const CLIENT_REFS: u32 = 1 << 30;
const CLIENT_SLICE: u32 = 1 << 26;

/// Where client `index` starts allocating referents.
pub fn client_refs(index: usize) -> u32 {
    CLIENT_REFS + CLIENT_SLICE * index as u32
}

pub(crate) fn client_made(part: Ref) -> bool {
    part.value() >= CLIENT_REFS
}

#[derive(Default)]
pub struct Ownership {
    /// The server's `SetNetworkOwner` pins, per part (`None`: the server).
    /// A pin covers the assembly the part was in when it was set; after
    /// welds join or split assemblies, each one follows its root part's.
    explicit: HashMap<Ref, Option<Ref>>,
    /// Each part's owner as its assembly last resolved it, and whether
    /// that came from auto ownership: one owner for a whole assembly.
    resolved: HashMap<Ref, (Option<Ref>, bool)>,
    /// The frame each part was first seen unanchored.
    seen: HashMap<Ref, u64>,
    /// A client: the parts its player owns, as the server last said.
    pub owned: HashSet<Ref>,
    pub client: bool,
    /// Server Authority: the server simulates everything (a client what
    /// it predicts, `owned`).
    pub server_authority: bool,
}

impl Ownership {
    /// The player who owns `part`'s assembly, `None` for the server.
    pub fn owner(&self, part: Ref) -> Option<Ref> {
        match self.resolved.get(&part) {
            Some((owner, _)) => *owner,
            None => self.explicit.get(&part).copied().flatten(),
        }
    }

    pub fn is_auto(&self, part: Ref) -> bool {
        match self.resolved.get(&part) {
            Some((_, auto)) => *auto,
            None => !self.explicit.contains_key(&part),
        }
    }

    /// `SetNetworkOwner(owner)` on the assembly of `parts`, or back to auto.
    pub fn pin(&mut self, parts: &[Ref], owner: Option<Ref>, auto: bool) {
        for part in parts {
            if auto {
                self.explicit.remove(part);
                self.resolved.remove(part);
            } else {
                self.explicit.insert(*part, owner);
                self.resolved.insert(*part, (owner, false));
            }
        }
    }

    /// Whether this peer leaves the assembly of `parts` to another peer.
    pub fn remote(&self, parts: &[Ref]) -> bool {
        if self.client {
            let mine = parts.iter().any(|p| self.owned.contains(p))
                || parts.iter().all(|p| client_made(*p));
            !mine
        } else {
            !self.server_authority && parts.iter().any(|p| self.owner(*p).is_some())
        }
    }

    /// The server's ownership for this frame. `assemblies` are the
    /// unanchored ones, each root part first: its pin, if any, is the whole
    /// assembly's; otherwise auto ownership gives it to the player whose
    /// character is in it, else the nearest one in reach. `characters` are
    /// each player's character parts and root position; `position` where a
    /// part is.
    pub fn assign(
        &mut self,
        frame: u64,
        assemblies: &[Vec<Ref>],
        characters: &[(Ref, HashSet<Ref>, [f64; 3])],
        position: impl Fn(Ref) -> Option<[f64; 3]>,
        reach: impl Fn(Ref) -> f64,
    ) {
        let live: HashSet<Ref> = assemblies.iter().flatten().copied().collect();
        self.seen.retain(|p, _| live.contains(p));
        self.resolved.clear();
        for parts in assemblies {
            let Some(root) = parts.first() else {
                continue;
            };
            let resolved = match self.explicit.get(root) {
                Some(pinned) => (*pinned, false),
                None => (
                    self.auto_owner(frame, parts, characters, &position, &reach),
                    true,
                ),
            };
            for part in parts {
                self.resolved.insert(*part, resolved);
            }
        }
        // Pinned parts no world assembly holds yet keep their pin.
        for (part, owner) in &self.explicit {
            self.resolved.entry(*part).or_insert((*owner, false));
        }
    }

    fn auto_owner(
        &mut self,
        frame: u64,
        parts: &[Ref],
        characters: &[(Ref, HashSet<Ref>, [f64; 3])],
        position: impl Fn(Ref) -> Option<[f64; 3]>,
        reach: impl Fn(Ref) -> f64,
    ) -> Option<Ref> {
        let born = parts
            .iter()
            .map(|p| *self.seen.entry(*p).or_insert(frame))
            .max()
            .unwrap_or(frame);
        if let Some(character) = characters
            .iter()
            .find(|(_, model, _)| parts.iter().any(|p| model.contains(p)))
        {
            return Some(character.0);
        }
        if frame < born + SETTLE {
            return None;
        }
        let at = position(parts[0])?;
        characters
            .iter()
            .map(|(player, _, root)| {
                let d: f64 = (0..3).map(|i| (root[i] - at[i]).powi(2)).sum();
                (*player, d.sqrt())
            })
            .filter(|(player, d)| *d <= reach(*player))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(player, _)| player)
    }

    /// Forgets the pins of parts that are gone.
    pub fn retain(&mut self, dom: &WeakDom) {
        self.explicit.retain(|p, _| dom.get(*p).is_some());
    }

    /// Every part `player` owns.
    pub fn owned_by(&self, player: Ref) -> HashSet<Ref> {
        if self.server_authority {
            return HashSet::default();
        }
        self.resolved
            .iter()
            .filter(|(_, (owner, _))| *owner == Some(player))
            .map(|(p, _)| *p)
            .collect()
    }
}

/// Whether `r` hangs in `dom`'s Workspace: a joint anywhere else joins
/// nothing, as on Roblox.
fn in_workspace(dom: &WeakDom, r: Ref) -> bool {
    let mut top = r;
    while let Some(parent) = dom.parent(top) {
        top = parent;
    }
    dom.get(top).is_some_and(|i| i.class() == "Workspace") && dom.in_tree(top)
}

/// Which of two instances of one tree comes first with the last child ahead
/// of the first, and a parent ahead of its children: the order the parts of
/// an assembly have always been met in, which their masses are summed in.
fn met_first(dom: &WeakDom, a: Ref, b: Ref) -> Ordering {
    let chain = |r: Ref| {
        let mut chain: Vec<Ref> = std::iter::successors(Some(r), |r| dom.parent(*r)).collect();
        chain.reverse();
        chain
    };
    let (a, b) = (chain(a), chain(b));
    let split = a.iter().zip(&b).position(|(a, b)| a != b);
    let Some(split) = split else {
        return a.len().cmp(&b.len());
    };
    let siblings = match split.checked_sub(1) {
        Some(above) => dom.get(a[above]).map_or(&[][..], |i| i.children()),
        None => dom.root_refs(),
    };
    let at = |r: Ref| siblings.iter().position(|s| *s == r);
    at(b[split]).cmp(&at(a[split]))
}

/// The assembly `part` is in as the DOM stands now (parts joined by rigid
/// joints, as the world builds them), and whether any of it is anchored:
/// what the ownership API works on before the world is next rebuilt.
pub(crate) fn assembly_in_dom(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    part: Ref,
) -> (Vec<Ref>, bool) {
    // By part: the joints on it and the part at their other end.
    let mut links: FxHashMap<Ref, Vec<(Ref, Ref)>> = FxHashMap::default();
    for joint in dom.joints() {
        let ends = dom
            .get(joint)
            .and_then(|instance| crate::physics::joint_parts(dom, db, instance));
        if let Some((a, b)) = ends {
            links.entry(a).or_default().push((joint, b));
            links.entry(b).or_default().push((joint, a));
        }
    }
    let mut parts = vec![part];
    let mut seen: HashSet<Ref> = parts.iter().copied().collect();
    let mut i = 0;
    while i < parts.len() {
        let mut on = links.remove(&parts[i]).unwrap_or_default();
        on.retain(|(joint, _)| in_workspace(dom, *joint));
        on.sort_by(|a, b| met_first(dom, a.0, b.0));
        for (_, next) in &on {
            if dom.get(*next).is_some() && seen.insert(*next) {
                parts.push(*next);
            }
        }
        i += 1;
    }
    let anchored = parts.iter().any(|p| {
        dom.get(*p)
            .and_then(|i| db.stored_or_default(i, "Anchored"))
            .is_some_and(|(_, v)| matches!(v, rbx_dom::Variant::Bool(true)))
    });
    (parts, anchored)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbx_dom::Variant;

    /// The assembly by a walk of the whole Workspace, as it was first
    /// written: same parts, same order.
    fn by_walking(dom: &WeakDom, db: &ReflectionDatabase, part: Ref) -> Vec<Ref> {
        let mut links: HashMap<Ref, Vec<Ref>> = HashMap::default();
        let mut stack: Vec<Ref> = (dom.root_refs().iter().copied())
            .filter(|r| dom.get(*r).is_some_and(|i| i.class() == "Workspace"))
            .collect();
        while let Some(r) = stack.pop() {
            let instance = dom.get(r).unwrap();
            stack.extend(instance.children().iter().copied());
            if let Some((a, b)) = crate::physics::joint_parts(dom, db, instance) {
                links.entry(a).or_default().push(b);
                links.entry(b).or_default().push(a);
            }
        }
        let mut parts = vec![part];
        let mut i = 0;
        while i < parts.len() {
            for next in links.get(&parts[i]).into_iter().flatten() {
                if dom.get(*next).is_some() && !parts.contains(next) {
                    parts.push(*next);
                }
            }
            i += 1;
        }
        parts
    }

    #[test]
    fn an_assemblys_parts_come_in_the_order_a_walk_meets_them() {
        let db = ReflectionDatabase::shared();
        let mut dom = WeakDom::new();
        let world = dom.new_instance("Workspace", "Workspace", None);
        let storage = dom.new_instance("ServerStorage", "ServerStorage", None);
        let mut parts = Vec::new();
        for n in 0..6 {
            let model = dom.new_instance("Model", "Model", Some(world));
            for _ in 0..7 {
                // Some parts under others, as a rig's are not but a tool's
                // may be.
                let under = match parts.last() {
                    Some(last) if n % 2 == 0 => *last,
                    _ => model,
                };
                parts.push(dom.new_instance("Part", "Part", Some(under)));
            }
        }
        // Any joint between any two parts, hung anywhere.
        let mut dice = 7u64;
        let mut roll = |of: usize| {
            dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (dice >> 33) as usize % of
        };
        let classes = ["Weld", "Motor6D", "WeldConstraint", "ManualWeld"];
        for n in 0..60 {
            let under = match roll(8) {
                0 => storage,
                1 => world,
                _ => parts[roll(parts.len())],
            };
            let joint = dom.new_instance(classes[n % 4], "Joint", Some(under));
            for end in ["Part0", "Part1"] {
                let _ = dom.set_property(joint, end, Variant::Ref(parts[roll(parts.len())]));
            }
            if n % 9 == 0 {
                dom.unparent(joint);
            }
            if n % 10 == 9 {
                dom.remove(parts.swap_remove(roll(parts.len())));
                parts.retain(|p| dom.get(*p).is_some());
            }
        }
        let mut together = 0;
        for part in &parts {
            let (ours, _) = assembly_in_dom(&dom, db, *part);
            assert_eq!(ours, by_walking(&dom, db, *part));
            together = together.max(ours.len());
        }
        assert!(together > 5, "{together}");
    }

    /// `rbx_dom` has no reflection to ask what a joint is.
    #[test]
    fn the_dom_keeps_every_class_the_dump_calls_a_joint() {
        let db = ReflectionDatabase::shared();
        for class in db.class_names() {
            let joint = db.is_subclass_of(class, "JointInstance")
                || matches!(
                    class,
                    "WeldConstraint" | "RigidConstraint" | "AnimationConstraint"
                );
            assert_eq!(WeakDom::is_joint_class(class), joint, "{class}");
        }
    }
}
