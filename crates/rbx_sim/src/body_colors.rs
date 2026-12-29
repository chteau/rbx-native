//! `BodyColors` in a character: writing one of its colours paints the parts
//! it is for, as does putting a `BodyColors` in.

use rbx_dom::{Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use crate::humanoid::set;

/// What each colour paints: an R6 rig's part and an R15 one's.
const PAINTS: [(&str, &str, &[&str]); 6] = [
    ("HeadColor3", "Head", &[]),
    ("TorsoColor3", "Torso", &["UpperTorso", "LowerTorso"]),
    (
        "LeftArmColor3",
        "Left Arm",
        &["LeftUpperArm", "LeftLowerArm", "LeftHand"],
    ),
    (
        "RightArmColor3",
        "Right Arm",
        &["RightUpperArm", "RightLowerArm", "RightHand"],
    ),
    (
        "LeftLegColor3",
        "Left Leg",
        &["LeftUpperLeg", "LeftLowerLeg", "LeftFoot"],
    ),
    (
        "RightLegColor3",
        "Right Leg",
        &["RightUpperLeg", "RightLowerLeg", "RightFoot"],
    ),
];

/// Paints the character `colors` is in: every part it has a colour stored
/// for, or only those of `key`.
pub(crate) fn paint(dom: &mut WeakDom, db: &ReflectionDatabase, colors: Ref, key: Option<&str>) {
    let Some(of) = dom.get(colors).filter(|i| i.class() == "BodyColors") else {
        return;
    };
    let children = |of: Ref| dom.get(of).map(|i| i.children()).unwrap_or_default();
    let class = |of: Ref| dom.get(of).map(|i| i.class()).unwrap_or_default();
    let Some(model) = dom.parent(colors) else {
        return;
    };
    if !children(model).iter().any(|c| class(*c) == "Humanoid") {
        return;
    }
    let mut painted = Vec::new();
    for (name, r6, r15) in PAINTS {
        if key.is_some_and(|key| key != name) {
            continue;
        }
        let Some(color @ Variant::Color3(_)) = of.properties().get(name) else {
            continue;
        };
        for part in children(model) {
            let its = dom.get(*part).map(|i| i.name()).unwrap_or_default();
            if (its == r6 || r15.contains(&its)) && db.is_subclass_of(class(*part), "BasePart") {
                painted.push((*part, color.clone()));
            }
        }
    }
    for (part, color) in painted {
        set(dom, db, part, "Color", color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As the bytes the renderer reads, not only what a script reads back.
    #[test]
    fn a_painted_part_keeps_its_colour_as_bytes() {
        let mut dom = WeakDom::new();
        let model = crate::character::noob(&mut dom, "Player", None);
        let child = |name: &str| {
            let children = dom.get(model).unwrap().children().iter().copied();
            children
                .clone()
                .find(|c| dom.get(*c).unwrap().name() == name)
        };
        let (colors, arm) = (child("Body Colors").unwrap(), child("Left Arm").unwrap());
        let red = Variant::Color3(rbx_dom::Color3Data {
            r: 1.0,
            g: 0.0,
            b: 0.0,
        });
        dom.set_property(colors, "LeftArmColor3", red).unwrap();
        let db = ReflectionDatabase::shared();
        paint(&mut dom, db, colors, Some("LeftArmColor3"));
        assert_eq!(
            dom.get(arm).unwrap().properties()["Color3uint8"],
            Variant::Color3uint8 { r: 255, g: 0, b: 0 }
        );
    }
}
