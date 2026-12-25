//! `HumanoidDescription`'s children. In Roblox its body parts and
//! accessories are `BodyPartDescription`s and `AccessoryDescription`s under
//! it, and `Head`, `HeadColor` or `HatAccessory` are another way to say the
//! same thing: a script can write either and read the other. Here both are
//! stored, for whoever reads only one, and kept in step after each write.
//! The rules are Studio 0.751's: the first child for a body part is the one
//! that counts, a written body part never loses its child, and a list of
//! accessories names the last child first.

use rbx_dom::{Color3Data, Ref, Variant, Vector3Data, WeakDom};

const DESCRIPTION: &str = "HumanoidDescription";
const PART: &str = "BodyPartDescription";
const ACCESSORY: &str = "AccessoryDescription";
/// Layered clothing, which has no property a script can read, as JSON.
const LAYERED: &str = "AccessoryBlob";

/// By `Enum.BodyPart`.
const PARTS: [(&str, &str); 6] = [
    ("Head", "HeadColor"),
    ("Torso", "TorsoColor"),
    ("LeftArm", "LeftArmColor"),
    ("RightArm", "RightArmColor"),
    ("LeftLeg", "LeftLegColor"),
    ("RightLeg", "RightLegColor"),
];

/// By `Enum.AccessoryType`, from 1: the rigid ones, that have a property.
const LISTS: [&str; 8] = [
    "HatAccessory",
    "HairAccessory",
    "FaceAccessory",
    "NeckAccessory",
    "ShouldersAccessory",
    "FrontAccessory",
    "BackAccessory",
    "WaistAccessory",
];

/// `Enum.AccessoryType`'s names.
const KINDS: [&str; 20] = [
    "Unknown",
    "Hat",
    "Hair",
    "Face",
    "Neck",
    "Shoulder",
    "Front",
    "Back",
    "Waist",
    "TShirt",
    "Shirt",
    "Pants",
    "Jacket",
    "Sweater",
    "Shorts",
    "LeftShoe",
    "RightShoe",
    "DressSkirt",
    "Eyebrow",
    "Eyelash",
];

/// What of a description one of its children, or properties, is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum About {
    Part(u32),
    List(u32),
    Layered,
}

/// The description and the piece of it a write to `at` changes.
pub(crate) type Link = (Ref, About);

fn class(dom: &WeakDom, r: Ref) -> &str {
    dom.get(r).map_or("", |i| i.class())
}

fn whole(dom: &WeakDom, r: Ref, key: &str) -> i64 {
    match dom.get(r).and_then(|i| i.properties().get(key)) {
        Some(Variant::Int64(n)) => *n,
        Some(Variant::Int32(n)) => i64::from(*n),
        Some(Variant::Enum(n)) => i64::from(*n),
        Some(Variant::Float64(n)) => *n as i64,
        _ => 0,
    }
}

fn color(dom: &WeakDom, r: Ref, key: &str) -> Color3Data {
    match dom.get(r).and_then(|i| i.properties().get(key)) {
        Some(Variant::Color3(color)) => *color,
        _ => Color3Data {
            r: 0.0,
            g: 0.0,
            b: 0.0,
        },
    }
}

/// What the child itself says it is, wherever it stands.
fn about(dom: &WeakDom, child: Ref) -> Option<About> {
    match class(dom, child) {
        PART => Some(About::Part(whole(dom, child, "BodyPart") as u32)),
        ACCESSORY => {
            let layered = dom
                .get(child)
                .and_then(|i| i.properties().get("IsLayered"))
                .is_some_and(|v| *v == Variant::Bool(true));
            Some(match layered {
                true => About::Layered,
                false => About::List(whole(dom, child, "AccessoryType") as u32),
            })
        }
        _ => None,
    }
}

/// `child` as a piece of the description it is under.
pub(crate) fn link(dom: &WeakDom, child: Ref) -> Option<Link> {
    // Asked at every write: most classes are told apart by their length.
    if !matches!(class(dom, child).len(), 19 | 20) {
        return None;
    }
    let about = about(dom, child)?;
    let parent = dom.parent(child)?;
    (class(dom, parent) == DESCRIPTION).then_some((parent, about))
}

/// What property `name` of `at` says, when `at` is a description.
pub(crate) fn property(dom: &WeakDom, at: Ref, name: &str) -> Option<Link> {
    if class(dom, at) != DESCRIPTION {
        return None;
    }
    let slot = |found: usize| found as u32;
    let part = PARTS
        .iter()
        .position(|(id, color)| [*id, *color].contains(&name));
    let list = || LISTS.iter().position(|list| *list == name);
    let about = match part {
        Some(found) => About::Part(slot(found)),
        None => About::List(slot(list()?) + 1),
    };
    Some((at, about))
}

fn pieces(dom: &WeakDom, description: Ref, wanted: About) -> Vec<Ref> {
    let children = dom.get(description).map_or(&[][..], |d| d.children());
    children
        .iter()
        .copied()
        .filter(|c| about(dom, *c) == Some(wanted))
        .collect()
}

fn put(dom: &mut WeakDom, at: Ref, key: &str, value: Variant) {
    if dom.get(at).and_then(|i| i.properties().get(key)) != Some(&value) {
        let _ = dom.set_property(at, key, value);
    }
}

fn add_accessory(dom: &mut WeakDom, description: Ref, kind: u32, id: i64) {
    let made = dom.new_instance(ACCESSORY, ACCESSORY, Some(description));
    let vector = |n| Variant::Vector3(Vector3Data { x: n, y: n, z: n });
    for (key, value) in [
        ("AccessoryType", Variant::Enum(kind)),
        ("AssetId", Variant::Int64(id)),
        ("IsLayered", Variant::Bool(false)),
        ("Order", Variant::Int32(0)),
        ("Puffiness", Variant::Float32(1.0)),
        ("Position", vector(0.0)),
        ("Rotation", vector(0.0)),
        ("Scale", vector(1.0)),
    ] {
        let _ = dom.set_property(made, key, value);
    }
}

/// A property was written: its children follow. (`removed` is how the
/// caller takes an instance out.)
pub(crate) fn property_wrote(
    dom: &mut WeakDom,
    (description, about): Link,
    removed: &mut dyn FnMut(&mut WeakDom, Ref),
) {
    match about {
        About::Part(slot) => {
            let (id_key, color_key) = PARTS[slot as usize];
            let id = whole(dom, description, id_key);
            let color = color(dom, description, color_key);
            let part = match pieces(dom, description, about).first() {
                Some(part) => *part,
                None => {
                    let made = dom.new_instance(PART, PART, Some(description));
                    let _ = dom.set_property(made, "BodyPart", Variant::Enum(slot));
                    made
                }
            };
            put(dom, part, "AssetId", Variant::Int64(id));
            put(dom, part, "Color", Variant::Color3(color));
        }
        About::List(kind) => {
            let ids = list_of(dom, description, LISTS[kind as usize - 1]);
            for old in pieces(dom, description, about) {
                if !ids.contains(&whole(dom, old, "AssetId")) {
                    removed(dom, old);
                }
            }
            let kept: Vec<i64> = pieces(dom, description, about)
                .iter()
                .map(|r| whole(dom, *r, "AssetId"))
                .collect();
            for id in ids.iter().rev().filter(|id| !kept.contains(id)) {
                add_accessory(dom, description, kind, *id);
            }
            child_changed(dom, (description, about));
        }
        About::Layered => {}
    }
}

/// The ids a list names, each once; what isn't one is skipped, as Studio
/// skips it (`"1,x,2"` reads back as `"1,2"`).
fn list_of(dom: &WeakDom, description: Ref, key: &str) -> Vec<i64> {
    let Some(Variant::String(text)) = dom
        .get(description)
        .and_then(|i| i.properties().get(key))
        .cloned()
    else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    for word in text.split(',') {
        let word = word.trim();
        let digits = word.len() - word.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        match word[..digits].parse() {
            Ok(id) if id > 0 && !ids.contains(&id) => ids.push(id),
            _ => {}
        }
    }
    ids
}

/// A child came, went or was written: the property about it follows.
pub(crate) fn child_changed(dom: &mut WeakDom, (description, about): Link) {
    if dom.get(description).is_none() {
        return;
    }
    let found = pieces(dom, description, about);
    match about {
        About::Part(slot) => {
            let Some((id_key, color_key)) = PARTS.get(slot as usize) else {
                return;
            };
            let (id, shade) = match found.first() {
                Some(part) => (whole(dom, *part, "AssetId"), color(dom, *part, "Color")),
                None => (0, color(dom, description, "")),
            };
            put(dom, description, id_key, Variant::Int64(id));
            put(dom, description, color_key, Variant::Color3(shade));
        }
        About::List(kind) => {
            let Some(key) = (kind as usize).checked_sub(1).and_then(|k| LISTS.get(k)) else {
                return;
            };
            let ids: Vec<String> = found
                .iter()
                .rev()
                .map(|r| whole(dom, *r, "AssetId").to_string())
                .collect();
            put(dom, description, key, Variant::String(ids.join(",")));
        }
        About::Layered => {
            let list: Vec<serde_json::Value> = found
                .iter()
                .map(|r| {
                    let puffiness = match dom.get(*r).and_then(|i| i.properties().get("Puffiness"))
                    {
                        Some(Variant::Float32(n)) => *n,
                        _ => 1.0,
                    };
                    let kind = whole(dom, *r, "AccessoryType") as usize;
                    serde_json::json!({
                        "AssetId": whole(dom, *r, "AssetId"),
                        "AccessoryType": KINDS.get(kind).copied().unwrap_or_default(),
                        "Order": whole(dom, *r, "Order"),
                        "Puffiness": puffiness,
                    })
                })
                .collect();
            let text = serde_json::Value::Array(list).to_string();
            put(dom, description, LAYERED, Variant::String(text));
        }
    }
}

/// Every property a description's children say something about, for one that
/// was built from its children.
pub fn settle(dom: &mut WeakDom, description: Ref) {
    let children = dom
        .get(description)
        .map_or(Vec::new(), |d| d.children().to_vec());
    let mut done = Vec::new();
    for child in children {
        if let Some(about) = about(dom, child).filter(|a| !done.contains(a)) {
            done.push(about);
            child_changed(dom, (description, about));
        }
    }
}
