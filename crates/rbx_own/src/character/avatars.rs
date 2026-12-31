//! What scripts get for an avatar in a game with no Roblox behind it: our
//! character, in the colours a `HumanoidDescription` names. Clothes and
//! accessories are Roblox's to hand out, so nobody wears any.

use rbx_dom::{Color3Data, Ref, Variant, WeakDom};
use rbx_sim::Avatars;

use super::{character, set, Body, LEGS, SKIN, TORSO};

/// `Enum.BodyPart`, by value: what a description and a `BodyColors` call its
/// colour, and ours.
const SLOTS: [(&str, &str, [u8; 3]); 6] = [
    ("HeadColor", "HeadColor3", SKIN),
    ("TorsoColor", "TorsoColor3", TORSO),
    ("LeftArmColor", "LeftArmColor3", SKIN),
    ("RightArmColor", "RightArmColor3", SKIN),
    ("LeftLegColor", "LeftLegColor3", LEGS),
    ("RightLegColor", "RightLegColor3", LEGS),
];

/// Everybody's avatar in an exported game, on R15 in this body.
pub struct Blocks(pub Body);

impl Avatars for Blocks {
    fn description(&self, _: i64) -> Result<WeakDom, String> {
        let mut dom = WeakDom::new();
        let root = dom.new_instance("HumanoidDescription", "HumanoidDescription", None);
        for (property, _, rgb) in SLOTS {
            set(&mut dom, root, property, color(rgb));
        }
        Ok(dom)
    }

    fn character(&self, description: &WeakDom, r6: bool) -> Result<WeakDom, String> {
        let mut dom = character(if r6 { Body::R6 } else { self.0 });
        let look = colors(description);
        let model = dom.root_refs()[0];
        for child in dom.get(model).unwrap().children().to_vec() {
            let Some((name, class)) = dom.get(child).map(|i| (i.name(), i.class())) else {
                continue;
            };
            if class == "BodyColors" {
                for ((_, property, _), rgb) in SLOTS.into_iter().zip(look) {
                    set(&mut dom, child, property, color(rgb));
                }
            } else if matches!(class, "Part" | "MeshPart") {
                let [r, g, b] = look[slot(name)];
                set(
                    &mut dom,
                    child,
                    "Color3uint8",
                    Variant::Color3uint8 { r, g, b },
                );
            }
        }
        Ok(dom)
    }
}

/// The slot a part of the body is coloured by.
fn slot(part: &str) -> usize {
    let limb = part.contains("Arm") || part.contains("Hand");
    let leg = part.contains("Leg") || part.contains("Foot");
    match part {
        "Head" => 0,
        _ if limb => 2 + usize::from(part.starts_with("Right")),
        _ if leg => 4 + usize::from(part.starts_with("Right")),
        _ => 1,
    }
}

fn color(rgb: [u8; 3]) -> Variant {
    let [r, g, b] = rgb.map(|c| f32::from(c) / 255.);
    Variant::Color3(Color3Data { r, g, b })
}

/// The colours a description names: its body parts' own first, then its
/// `HeadColor` and the like, ours for what it leaves out.
fn colors(description: &WeakDom) -> [[u8; 3]; 6] {
    let read = |of: Ref, property: &str| match description.get(of)?.properties().get(property) {
        Some(Variant::Color3(c)) => Some([c.r, c.g, c.b].map(|v| (v * 255.).round() as u8)),
        _ => None,
    };
    let mut look = SLOTS.map(|(_, _, ours)| ours);
    let Some(root) = description.root_refs().first().copied() else {
        return look;
    };
    for ((property, _, _), rgb) in SLOTS.into_iter().zip(&mut look) {
        *rgb = read(root, property).unwrap_or(*rgb);
    }
    for part in description.get(root).map_or(&[][..], |i| i.children()) {
        let which = description
            .get(*part)
            .and_then(|i| i.properties().get("BodyPart"));
        let Some(Variant::Enum(which)) = which else {
            continue;
        };
        if let (Some(rgb), Some(named)) = (look.get_mut(*which as usize), read(*part, "Color")) {
            *rgb = named;
        }
    }
    look
}
