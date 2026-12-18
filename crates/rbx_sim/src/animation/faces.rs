//! The face channels an Animator plays, written to the `FaceControls` under
//! its model's `Head`, the way a Roblox client does (a server's Animator
//! leaves them alone: its scripts only read what scripts wrote). Once a
//! track has keyed the face, the Animator owns all of it for good: every
//! frame each channel reads what the tracks blend to, 0 where none keys it
//! (also once they all stopped), so a script's write lasts one frame. A face
//! no track has keyed yet is the scripts' (Studio 0.751, on a client: a
//! write of `Pucker` reads 0 a few frames on while the mood plays, after it
//! stopped and with no track left at all).

use std::collections::HashSet;

use rbx_animation::animator::Animator;
use rbx_animation::facs::REGIONS;
use rbx_dom::{Ref, Variant, WeakDom};

/// The `FaceControls` an Animator owns.
#[derive(Default)]
pub(crate) struct Faces(HashSet<Ref>);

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

impl Faces {
    /// Writes `rig`'s face onto `model`'s `FaceControls` if it owns them;
    /// pushes each channel that moved onto `moved`. Not logged, as a joint's
    /// `Transform` isn't: the tracks replicate, not the values they make.
    pub(crate) fn pose(
        &mut self,
        dom: &mut WeakDom,
        model: Ref,
        rig: &Animator,
        moved: &mut Vec<(Ref, String)>,
    ) {
        let Some(controls) = controls_of(dom, model) else {
            return;
        };
        let blend = rig.faces();
        if blend.is_empty() && !self.0.contains(&controls) {
            return;
        }
        self.0.insert(controls);
        for channel in REGIONS.iter().flat_map(|(_, channels)| channels.iter()) {
            let value = blend.get(*channel).copied().unwrap_or(0.);
            if number(dom, controls, channel) == value {
                continue;
            }
            if let Some(instance) = dom.get_mut(controls) {
                instance
                    .properties_mut()
                    .insert((*channel).to_owned(), Variant::Float32(value));
                moved.push((controls, (*channel).to_owned()));
            }
        }
    }

    /// Forgets the `FaceControls` that left the place.
    pub(crate) fn retain(&mut self, dom: &WeakDom) {
        self.0.retain(|controls| dom.get(*controls).is_some());
    }
}
