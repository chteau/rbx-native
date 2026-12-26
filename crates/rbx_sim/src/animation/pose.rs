//! An `Animator`'s pose written to the joints of its model.

use super::*;

/// Writes the blended pose to the `Transform` of each Motor6D or
/// `AnimationConstraint` whose `Part1` (`Attachment1`'s part) a track poses.
/// While a track plays, every other joint of the model rests, switched off or
/// not, over what a script wrote since the last frame. With none playing the
/// joints keep what they have (AnimationTrack `rest_hip`: a sliver of the
/// walk's last faded frame, not the rest pose), but for `own`, the character
/// a client plays: its joints rest all the same (Studio 0.751).
/// A joint in `held` takes that instead of the animator's pose.
/// Not logged: `Transform` changes every frame and fires no `Changed`.
pub(super) fn write(
    dom: &mut WeakDom,
    joints: &JointsUnder,
    animator: Ref,
    rig: Option<&Animator>,
    own: Option<Ref>,
    held: &HashMap<Ref, CFrameData>,
) {
    let Some(model) = model_of(dom, animator) else {
        return;
    };
    let pose = rig.map(Animator::posed).unwrap_or_default();
    if pose.is_empty() && own != Some(model) {
        return;
    }
    for &joint in joints.under(dom, model, false).iter() {
        let Some(instance) = dom.get(joint) else {
            continue;
        };
        let end = |key: &str| match instance.properties().get(key) {
            Some(Variant::Ref(r)) if dom.get(*r).is_some() => Some(*r),
            _ => None,
        };
        let part1 = end("Part1").or_else(|| dom.parent(end("Attachment1")?));
        let posed = part1.and_then(|p| {
            let name = dom.get(p)?.name();
            let at = pose.binary_search_by(|(posed, _)| (**posed).cmp(name));
            Some(pose[at.ok()?].1.to_data())
        });
        let transform = match posed {
            Some(frame) => frame,
            None if in_nested_rig(dom, model, joint) => continue,
            None => IDENTITY,
        };
        let Some(props) = dom.get_mut(joint).map(|i| i.properties_mut()) else {
            continue;
        };
        let transform = Variant::CFrame(held.get(&joint).copied().unwrap_or(transform));
        match props.get_mut("Transform") {
            Some(old) => *old = transform,
            None if posed.is_none() => {}
            None => {
                props.insert("Transform".into(), transform);
            }
        }
    }
}

/// The `Animator` of the character `model`.
pub(super) fn animator_of(dom: &WeakDom, model: Ref) -> Option<Ref> {
    let children = dom.get(model)?.children();
    children.iter().find_map(|&c| animator_under(dom, c))
}

/// Whether `joint` belongs to a rig inside `model`, with a `Humanoid` or an
/// `AnimationController` of its own.
fn in_nested_rig(dom: &WeakDom, model: Ref, joint: Ref) -> bool {
    let is = |at: Ref, classes: &[&str]| dom.get(at).is_some_and(|i| classes.contains(&i.class()));
    let mut at = dom.parent(joint);
    while let Some(up) = at.filter(|up| *up != model) {
        let children = dom.get(up).map(|i| i.children()).unwrap_or_default();
        let mut children = children.iter();
        if is(up, &["Model"]) && children.any(|&c| is(c, &["Humanoid", "AnimationController"])) {
            return true;
        }
        at = dom.parent(up);
    }
    false
}
