//! The clip's face channels at the playhead, written to the bound rig's
//! head `FaceControls` as Roblox's Animator writes them, so the viewer poses
//! the dynamic head while the editor plays or scrubs. Each channel's own
//! value is kept and put back with the joints' `Transform`s, so a save
//! never holds a preview.

use std::collections::{BTreeMap, HashMap};

use rbx_dom::{Ref, Variant, WeakDom};

/// Each (`FaceControls`, channel) the editor wrote, and what it held before.
pub(super) type FaceOriginals = HashMap<(Ref, String), Option<Variant>>;

/// The `FaceControls` under `model`'s `Head`.
fn controls(dom: &WeakDom, model: Ref) -> Option<Ref> {
    let find = |parent: Ref, pick: &dyn Fn(&rbx_dom::Instance) -> bool| {
        dom.get(parent)?
            .children()
            .iter()
            .copied()
            .find(|c| dom.get(*c).is_some_and(pick))
    };
    let head = find(model, &|i| i.name() == "Head")?;
    find(head, &|i| i.class() == "FaceControls")
}

/// Writes `values` (channel → 0..1) to `model`'s face, and puts back the
/// channels a previous write touched that `values` no longer keys. Whether
/// anything was written.
pub(super) fn write_faces(
    dom: &mut WeakDom,
    model: Ref,
    values: &BTreeMap<String, f32>,
    originals: &mut FaceOriginals,
) -> bool {
    let Some(controls) = controls(dom, model) else {
        return restore_faces(dom, originals);
    };
    let stale: Vec<(Ref, String)> = originals
        .keys()
        .filter(|(at, channel)| *at != controls || !values.contains_key(channel))
        .cloned()
        .collect();
    let mut wrote = false;
    for key in stale {
        if let Some(original) = originals.remove(&key) {
            wrote |= put_back(dom, &key, original);
        }
    }
    for (channel, value) in values {
        let value = Variant::Float32(*value);
        let Some(instance) = dom.get(controls) else {
            break;
        };
        let now = instance.properties().get(channel.as_str());
        if now == Some(&value) {
            continue;
        }
        originals
            .entry((controls, channel.clone()))
            .or_insert_with(|| now.cloned());
        wrote |= dom.set_property(controls, channel, value).is_ok();
    }
    wrote
}

fn put_back(
    dom: &mut WeakDom,
    (controls, channel): &(Ref, String),
    original: Option<Variant>,
) -> bool {
    if dom.get(*controls).is_none() {
        return false;
    }
    match original {
        Some(v) => dom.set_property(*controls, channel, v).is_ok(),
        None => dom.remove_property(*controls, channel).is_ok(),
    }
}

/// Puts back every channel [`write_faces`] changed, as it found it.
pub(super) fn restore_faces(dom: &mut WeakDom, originals: &mut FaceOriginals) -> bool {
    let mut wrote = false;
    for (key, original) in originals.drain() {
        wrote |= put_back(dom, &key, original);
    }
    wrote
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playback_poses_the_face_and_leaving_puts_it_back() {
        let mut dom = WeakDom::new();
        let model = dom.new_instance("Model", "R", None);
        let head = dom.new_instance("MeshPart", "Head", Some(model));
        let face = dom.new_instance("FaceControls", "FaceControls", Some(head));
        dom.set_property(face, "Pucker", Variant::Float32(0.25))
            .unwrap();
        let before = rbx_binary::serialize(&dom).expect("serialize");
        let mut originals = FaceOriginals::new();

        let frame = BTreeMap::from([("JawDrop".to_owned(), 0.5), ("Pucker".to_owned(), 1.0)]);
        assert!(write_faces(&mut dom, model, &frame, &mut originals));
        let read = |dom: &WeakDom, key: &str| dom.get(face).unwrap().properties().get(key).cloned();
        assert_eq!(read(&dom, "JawDrop"), Some(Variant::Float32(0.5)));
        // A clip that stops keying Pucker hands it back at once.
        let frame = BTreeMap::from([("JawDrop".to_owned(), 0.75)]);
        assert!(write_faces(&mut dom, model, &frame, &mut originals));
        assert_eq!(read(&dom, "Pucker"), Some(Variant::Float32(0.25)));

        assert!(restore_faces(&mut dom, &mut originals));
        assert_eq!(read(&dom, "JawDrop"), None);
        assert_eq!(rbx_binary::serialize(&dom).expect("serialize"), before);
    }
}
