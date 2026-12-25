//! An animation made of poses, kept with the clip it was turned into: the
//! poses ride along in an attribute of the `KeyframeSequence`, so they can
//! be changed again. One changed by hand since is read back from its keys.

use std::collections::HashMap;

use glam::Vec3;
use rbx_animation::motion::{Body, Motion};
use rbx_animation::{sequence, Clip, Rig};
use rbx_dom::{Ref, Variant, WeakDom};

use super::place;

const ATTRIBUTE: &str = "RbxnMotion";
const ATTRIBUTES: &str = "AttributesSerialize";
const HOME: &str = "Animations";
const PLAYER: &str = include_str!("motion/player.luau");

/// The size of each of the rig's parts.
pub(crate) fn sizes(dom: &WeakDom, rig: &Rig) -> HashMap<Ref, Vec3> {
    let parts = rig
        .root
        .into_iter()
        .chain(rig.joints.iter().map(|j| j.part1));
    parts
        .filter_map(|part| {
            let props = dom.get(part)?.properties();
            match props.get("size").or_else(|| props.get("Size"))? {
                Variant::Vector3(v) => Some((part, Vec3::new(v.x, v.y, v.z))),
                _ => None,
            }
        })
        .collect()
}

/// The rig's own animation called `name`.
pub(crate) fn saved(dom: &WeakDom, model: Ref, name: &str) -> Option<Ref> {
    let folder = place::held_folder(dom, model)?;
    let children = dom.get(folder)?.children().iter().copied();
    let mut found = children.filter(|&r| {
        dom.get(r)
            .is_some_and(|i| i.name() == name && i.class() == "KeyframeSequence")
    });
    found.next()
}

/// The poses of a saved animation, and whether they are the ones it was
/// made from.
pub(crate) fn poses(dom: &WeakDom, sequence: Ref, body: &Body) -> (Motion, bool) {
    let clip = sequence::read(dom, sequence);
    let kept = dom.get(sequence).and_then(|i| {
        let Variant::String(text) = i.attributes().remove(ATTRIBUTE)? else {
            return None;
        };
        Motion::parse(&text).ok()
    });
    let same = kept.filter(|motion| {
        let again = motion.make(&clip.name, body);
        again.is_ok_and(|made| alike(&made.clip, &clip))
    });
    match same {
        Some(motion) => (motion, true),
        None => (Motion::of(&clip, body), false),
    }
}

/// The same but for what writing it down rounds off.
fn alike(a: &Clip, b: &Clip) -> bool {
    a.keyframes.len() == b.keyframes.len()
        && a.keyframes.iter().zip(&b.keyframes).all(|(a, b)| {
            (a.time - b.time).abs() < 1e-3
                && a.poses.len() == b.poses.len()
                && a.poses.iter().all(|(bone, key)| {
                    b.poses.get(bone).is_some_and(|other| {
                        let turn = key.cframe.rotation.dot(other.cframe.rotation).abs();
                        turn > 1.0 - 1e-4
                            && key.cframe.position.distance(other.cframe.position) < 1e-2
                    })
                })
        })
}

/// Writes `clip` where Roblox's own editor saves for this rig, over the one
/// of that name, with the poses it came from.
pub(crate) fn save(dom: &mut WeakDom, model: Ref, rig: &Rig, clip: &Clip, from: &Motion) -> Ref {
    let folder = place::save_folder(dom, model);
    let sequence = match saved(dom, model, &clip.name) {
        Some(held) => {
            sequence::overwrite(dom, held, clip, Some(rig));
            held
        }
        None => sequence::write(dom, Some(folder), clip, Some(rig)),
    };
    let held = dom
        .get(sequence)
        .and_then(|i| i.properties().get(ATTRIBUTES));
    let text = Variant::String(from.to_json());
    if let Some(blob) = rbx_dom::attributes::set_attribute(held, ATTRIBUTE, Some(&text), None) {
        let _ = dom.set_property(sequence, ATTRIBUTES, blob);
    }
    sequence
}

/// Puts a copy of the animation and what plays it where a game's scripts
/// reach: `ReplicatedStorage.Animations`. Answers the copy.
pub(crate) fn playable(dom: &mut WeakDom, model: Ref, rig: &Rig, clip: &Clip) -> Ref {
    let storage = place::root_service(dom, "ReplicatedStorage")
        .unwrap_or_else(|| dom.new_instance("ReplicatedStorage", "ReplicatedStorage", None));
    let held = |dom: &mut WeakDom, over: Ref, class: &str, name: &str| {
        place::child(dom, over, name)
            .filter(|&r| dom.get(r).is_some_and(|i| i.class() == class))
            .unwrap_or_else(|| dom.new_instance(class, name, Some(over)))
    };
    let home = held(dom, storage, "Folder", HOME);
    let player = held(dom, home, "ModuleScript", "Player");
    let _ = dom.set_property(player, "Source", Variant::String(PLAYER.to_owned()));
    let name = dom
        .get(model)
        .map_or(String::new(), |i| i.name().to_owned());
    let own = held(dom, home, "Folder", &name);
    if let Some(old) = place::child(dom, own, &clip.name) {
        dom.remove(old);
    }
    sequence::write(dom, Some(own), clip, Some(rig))
}

#[cfg(test)]
mod tests;
