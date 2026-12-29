//! What a guest may do to the server's world: its own character, what it
//! owns and what it was sent, nothing else. A wrong reference isn't always
//! an attack (the server may just have destroyed it), so what fails here is
//! left out, not a reason to drop the player.

use rbx_dom::{Ref, WeakDom};
use rbx_lua::server::{Packet, Wire};
use rustc_hash::FxHashSet;

use crate::animation::TrackOp;
use crate::humanoid::reference;
use crate::ownership::client_made;
use crate::sim::Simulation;
use crate::tools::ClientOp;

/// Characters in a chat message, as Roblox's own limit.
const CHAT: usize = 200;
/// Bytes in the short texts of a packet (a drag's phase, a method).
const WORD: usize = 64;
/// Numbers in a drag.
const NUMBERS: usize = 64;

fn class_is(dom: &WeakDom, r: Ref, class: &str) -> bool {
    dom.get(r).is_some_and(|i| i.class() == class)
}

fn within(dom: &WeakDom, r: Ref, holder: Ref) -> bool {
    std::iter::successors(Some(r), |&at| dom.parent(at)).any(|at| at == holder)
}

/// The packet as the server takes it, instances the guest was never sent
/// as `nil`; `None` when it isn't one a player sends.
pub(super) fn packet(sim: &Simulation, known: &FxHashSet<Ref>, packet: Packet) -> Option<Packet> {
    let dom = sim.dom();
    let here = |r: Ref, classes: &[&str]| {
        known.contains(&r) && dom.get(r).is_some_and(|i| classes.contains(&i.class()))
    };
    Some(match packet {
        Packet::Event {
            remote,
            args,
            unreliable,
        } => {
            let class = match unreliable {
                true => "UnreliableRemoteEvent",
                false => "RemoteEvent",
            };
            here(remote, &[class]).then_some(())?;
            Packet::Event {
                remote,
                args: clean(sim, known, args),
                unreliable,
            }
        }
        Packet::Invoke { remote, id, args } => {
            here(remote, &["RemoteFunction"]).then_some(())?;
            Packet::Invoke {
                remote,
                id,
                args: clean(sim, known, args),
            }
        }
        Packet::Reply { id, result } => Packet::Reply {
            id,
            result: match result {
                Ok(values) => Ok(clean(sim, known, values)),
                Err(why) => Err(why.chars().take(CHAT).collect()),
            },
        },
        Packet::Chat {
            channel, text, id, ..
        } => {
            here(channel, &["TextChannel"]).then_some(())?;
            Packet::Chat {
                channel,
                text: text.chars().take(CHAT).collect(),
                id: (id.len() <= WORD).then_some(id)?,
                // Who it's from is the server's to say.
                source: None,
            }
        }
        Packet::Drag {
            phase,
            detector,
            part,
            numbers,
        } => {
            let detectors = ["DragDetector", "ClickDetector", "ProximityPrompt"];
            let fits = phase.len() <= WORD && numbers.len() <= NUMBERS;
            (fits && here(detector, &detectors)).then_some(())?;
            Packet::Drag {
                phase,
                detector,
                part: part.filter(|p| known.contains(p)),
                numbers,
            }
        }
    })
}

fn clean(sim: &Simulation, known: &FxHashSet<Ref>, args: Vec<Wire>) -> Vec<Wire> {
    args.into_iter().map(|arg| value(sim, known, arg)).collect()
}

fn value(sim: &Simulation, known: &FxHashSet<Ref>, wire: Wire) -> Wire {
    match wire {
        Wire::Instance(r) if !known.contains(&r) => Wire::Nil,
        Wire::Enum {
            enum_name,
            item,
            value,
        } if sim.db().enum_value(&enum_name, &item) != Some(value) => Wire::Nil,
        Wire::Table(entries) => Wire::Table(
            (entries.into_iter())
                .map(|(k, v)| (self::value(sim, known, k), self::value(sim, known, v)))
                // Neither can be a key.
                .filter(|(k, _)| match k {
                    Wire::Nil => false,
                    Wire::Number(n) => !n.is_nan(),
                    _ => true,
                })
                .collect(),
        ),
        other => other,
    }
}

/// Whether `player` decides `humanoid`'s state: they simulate it.
pub(super) fn drives(sim: &Simulation, owned: &FxHashSet<Ref>, humanoid: Ref) -> bool {
    (sim.humanoid_root(humanoid)).is_some_and(|root| owned.contains(&root))
}

pub(super) fn tool(
    sim: &Simulation,
    known: &FxHashSet<Ref>,
    owned: &FxHashSet<Ref>,
    player: Ref,
    op: &ClientOp,
) -> bool {
    match op {
        ClientOp::Sound(sound, _) => known.contains(sound),
        ClientOp::MoveToFinished(humanoid, _) => drives(sim, owned, *humanoid),
        // The server checks these two for everybody.
        ClientOp::Move(..) | ClientOp::Reset(_) => true,
        ClientOp::Activate(tool, _) => {
            let dom = sim.dom();
            let character = reference(&dom, player, "Character");
            class_is(&dom, *tool, "Tool") && character.is_some() && dom.parent(*tool) == character
        }
    }
}

pub(super) fn track(
    sim: &Simulation,
    known: &FxHashSet<Ref>,
    owned: &FxHashSet<Ref>,
    player: Ref,
    op: &TrackOp,
) -> bool {
    let TrackOp::Load {
        track,
        animator,
        id,
        ..
    } = op
    else {
        // Of a track they never loaded: nothing answers to it.
        return true;
    };
    if !client_made(*track) || !known.contains(animator) || id.len() > 256 {
        return false;
    }
    let dom = sim.dom();
    if reference(&dom, player, "Character").is_some_and(|c| within(&dom, *animator, c)) {
        return true;
    }
    // A rig they simulate: its humanoid is the animator's parent.
    dom.parent(*animator).is_some_and(|h| drives(sim, owned, h))
}
