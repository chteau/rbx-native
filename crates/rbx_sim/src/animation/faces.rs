//! The face channels an Animator plays, written to the `FaceControls` under
//! its model's `Head`, the way a Roblox client does (a server's Animator
//! leaves them alone, and a write there never reaches a client:
//! <https://create.roblox.com/docs/reference/engine/classes/FaceControls>
//! tags every channel `NotReplicated`).
//!
//! Only the channels a playing track keys are written, every frame, with
//! what the tracks blend to. Every other channel is left as it is: what a
//! script wrote there, or what the last track to key it left. Studio 0.751,
//! the `DynamicHeads` conformance test on a client: with the mood stopped
//! and the smile playing, `JawDrop` (which only the mood keys) still reads
//! the mood's 0.389; with every track stopped the face holds its last
//! pose; a write of `JawDrop` and `Pucker` then stays, also once the smile
//! plays again; a write to a channel a playing track keys is gone the next
//! frame.

use rbx_animation::animator::Animator;
use rbx_dom::{Ref, Variant, WeakDom};

fn number(dom: &WeakDom, at: Ref, key: &str) -> f32 {
    match dom.get(at).and_then(|i| i.properties().get(key)) {
        Some(Variant::Float32(v)) => *v,
        Some(Variant::Float64(v)) => *v as f32,
        _ => 0.,
    }
}

/// The `FaceControls` of `model`'s head.
fn controls_of(dom: &WeakDom, model: Ref) -> Option<Ref> {
    let child = |parent: Ref, pick: &dyn Fn(&rbx_dom::Instance) -> bool| {
        dom.get(parent)?
            .children()
            .iter()
            .copied()
            .find(|c| dom.get(*c).is_some_and(pick))
    };
    let head = child(model, &|i| i.name() == "Head")?;
    child(head, &|i| i.class() == "FaceControls")
}

/// Writes the face `rig` plays onto `model`'s `FaceControls`; pushes each
/// channel that moved onto `moved`. Not logged, as a joint's `Transform`
/// isn't: the tracks replicate, not the values they make.
pub(crate) fn pose(dom: &mut WeakDom, model: Ref, rig: &Animator, moved: &mut Vec<(Ref, String)>) {
    let blend = rig.faces();
    if blend.is_empty() {
        return;
    }
    let Some(controls) = controls_of(dom, model) else {
        return;
    };
    for (channel, value) in blend {
        if number(dom, controls, &channel) == value {
            continue;
        }
        if let Some(instance) = dom.get_mut(controls) {
            instance
                .properties_mut()
                .insert(channel.as_str().into(), Variant::Float32(value));
            moved.push((controls, channel));
        }
    }
}
