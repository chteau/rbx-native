//! The size of an accessory on the body that wears it (Studio 0.751): what
//! its part is to its `OriginalSize`, axis by axis, times what the proportions
//! it was made for are to the classic ones.

use rbx_dom::{Ref, Variant, Vector3Data, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::{children, is_a, named, wearer};

type Scale = [f32; 3];
const UNIT: Scale = [1.0; 3];

/// How much bigger an accessory made for a `ProportionsNormal` body is worn on
/// `part`, then one made for a `ProportionsSlender` one.
fn proportions(part: &str) -> [Scale; 2] {
    let limb = part.trim_start_matches("Left").trim_start_matches("Right");
    match limb {
        "Head" => [[1.6, 1.6, 1.6], [1.6816, 1.6, 1.6816]],
        "UpperTorso" => [[1.014, 0.814, 0.924], [1.156974, 0.884818, 1.0395]],
        "LowerTorso" => [[1.014, 0.814, 0.924], [1.062672, 1.060642, 1.0395]],
        "UpperArm" | "LowerArm" => [[1.121, 0.681, 0.968], [1.261125, 0.756591, 1.089]],
        "Hand" => [[1.39, 0.967, 1.201], [1.56375, 0.967, 1.351125]],
        "UpperLeg" => [[0.978, 0.814, 1.056], [1.024944, 0.87505, 1.188]],
        "LowerLeg" => [[0.978, 0.814, 1.056], [1.024944, 0.942612, 1.188]],
        "Foot" => [[1.404, 0.953, 0.931], [1.471392, 1.065454, 1.047375]],
        _ => [UNIT, UNIT],
    }
}

/// The vector `key` of `r`, and the name it is stored under (`size` for a
/// part's `Size`).
fn stored(dom: &WeakDom, db: &ReflectionDatabase, r: Ref, key: &str) -> Option<(String, Scale)> {
    match db.stored_or_default(dom.get(r)?, key)? {
        (name, Variant::Vector3(v)) => Some((name.to_owned(), [v.x, v.y, v.z])),
        _ => None,
    }
}

fn vector(dom: &WeakDom, db: &ReflectionDatabase, r: Ref, key: &str) -> Option<Scale> {
    stored(dom, db, r, key).map(|(_, v)| v)
}

fn data([x, y, z]: Scale) -> Variant {
    Variant::Vector3(Vector3Data { x, y, z })
}

fn times(a: Scale, b: Scale) -> Scale {
    std::array::from_fn(|i| a[i] * b[i])
}

/// `a` over `b`, 1 along an axis `b` has nothing of.
fn over(a: Scale, b: Scale) -> Scale {
    std::array::from_fn(|i| if b[i].abs() > 1e-6 { a[i] / b[i] } else { 1.0 })
}

/// Sizes `handle` to `part`, which it is about to be held to, its attachments
/// going along; with no `part`, to the character's body as a whole. Its first
/// size stays in `OriginalSize`, so it fits the next character too. Layered
/// clothing keeps its own: its cages do the fitting.
pub fn fit(dom: &mut WeakDom, db: &ReflectionDatabase, handle: Ref, part: Option<Ref>) {
    let Some((size_name, size)) = stored(dom, db, handle, "Size") else {
        return;
    };
    let noted = named(dom, handle, "OriginalSize");
    let original = noted
        .and_then(|value| vector(dom, db, value, "Value"))
        .unwrap_or(size);
    if noted.is_none() {
        let value = dom.new_instance("Vector3Value", "OriginalSize", None);
        let _ = dom.set_property(value, "Value", data(size));
        dom.set_parent(value, Some(handle));
    }
    let layered = children(dom, handle)
        .iter()
        .any(|&c| is_a(dom, db, c, "BaseWrap"));
    if layered {
        return;
    }
    let worn = times(original, scale(dom, db, handle, part));
    let by = over(worn, size);
    if by == UNIT {
        return;
    }
    let _ = dom.set_property(handle, &size_name, data(worn));
    let attachments: Vec<Ref> = children(dom, handle)
        .iter()
        .copied()
        .filter(|&a| is_a(dom, db, a, "Attachment"))
        .collect();
    for a in attachments {
        let at = dom.get(a).and_then(|i| i.properties().get("CFrame"));
        if let Some(Variant::CFrame(mut c)) = at.cloned() {
            c.position.x *= by[0];
            c.position.y *= by[1];
            c.position.z *= by[2];
            let _ = dom.set_property(a, "CFrame", Variant::CFrame(c));
        }
    }
}

fn scale(dom: &WeakDom, db: &ReflectionDatabase, handle: Ref, part: Option<Ref>) -> Scale {
    let Some(part) = part else {
        let humanoid = dom
            .parent(handle)
            .and_then(|accessory| wearer(dom, accessory))
            .map(|(_, humanoid)| humanoid);
        return humanoid
            .and_then(|h| vector(dom, db, h, "InternalBodyScale"))
            .unwrap_or(UNIT);
    };
    let body = named(dom, part, "OriginalSize")
        .and_then(|value| vector(dom, db, value, "Value"))
        .and_then(|original| Some(over(vector(dom, db, part, "Size")?, original)))
        .unwrap_or(UNIT);
    let name = dom.get(part).map(|i| i.name()).unwrap_or_default();
    let [normal, slender] = proportions(name);
    let made_for = named(dom, handle, "AvatarPartScaleType")
        .and_then(|value| dom.get(value)?.properties().get("Value").cloned());
    let kind = match made_for {
        Some(Variant::String(kind)) if kind == "ProportionsNormal" => normal,
        Some(Variant::String(kind)) if kind == "ProportionsSlender" => slender,
        _ => UNIT,
    };
    times(body, kind)
}
