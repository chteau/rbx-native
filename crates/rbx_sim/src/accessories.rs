//! What a character wears: an `Accessory` put in a model with a `Humanoid`,
//! by `Humanoid:AddAccessory` or just by its `Parent`, has its handle moved
//! onto the attachment of the same name on the body and held there.
//!
//! All measured in Studio 0.751, with `AvatarApi`'s live server agreeing on
//! what it covers: an R15 character holds it with a `RigidConstraint`, an R6
//! one with a `Weld`, a handle with no attachment the body has hangs from the
//! head's `HeadWeld`. The handle notes its size, stops colliding (a script
//! can turn that back on) and weighs nothing for as long as it is held: a
//! character weighs the same in any hat.

use rbx_dom::{CFrameData, Ref, Variant, Vector3Data, WeakDom};
use rbx_reflection::ReflectionDatabase;

use crate::humanoid::{cframe, identity, inverse, mul, reference};

/// The engine half of `Humanoid:AddAccessory` (`avatar.luau` checks what it
/// was given and parents it).
pub(crate) const HOLD: &str = "AddAccessory#hold";
const RIGID: &str = "AccessoryRigidConstraint";
const WELD: &str = "AccessoryWeld";
const HEAD_WELD: &str = "HeadWeld";

fn children(dom: &WeakDom, of: Ref) -> &[Ref] {
    dom.get(of).map(|i| i.children()).unwrap_or_default()
}

fn named(dom: &WeakDom, parent: Ref, name: &str) -> Option<Ref> {
    let is = |c: &&Ref| dom.get(**c).is_some_and(|i| i.name() == name);
    children(dom, parent).iter().find(is).copied()
}

fn is_a(dom: &WeakDom, db: &ReflectionDatabase, r: Ref, class: &str) -> bool {
    dom.get(r)
        .is_some_and(|i| db.is_subclass_of(i.class(), class))
}

pub(crate) fn is_accessory(dom: &WeakDom, db: &ReflectionDatabase, r: Ref) -> bool {
    is_a(dom, db, r, "Accoutrement")
}

/// The character wearing `accessory`, when it is in one.
fn wearer(dom: &WeakDom, accessory: Ref) -> Option<(Ref, Ref)> {
    let model = dom.parent(accessory)?;
    let is = |c: &&Ref| dom.get(**c).is_some_and(|i| i.class() == "Humanoid");
    let humanoid = children(dom, model).iter().find(is).copied()?;
    Some((model, humanoid))
}

/// The part `joint` holds `handle` to.
fn held_to(dom: &WeakDom, joint: Ref, handle: Ref) -> Option<Ref> {
    let part = |key| reference(dom, joint, key);
    let under = |key| dom.parent(reference(dom, joint, key)?);
    [
        part("Part0"),
        part("Part1"),
        under("Attachment0"),
        under("Attachment1"),
    ]
    .into_iter()
    .flatten()
    .find(|&end| end != handle)
}

fn own_joints(dom: &WeakDom, handle: Ref) -> impl Iterator<Item = Ref> + '_ {
    [RIGID, WELD]
        .into_iter()
        .filter_map(move |name| named(dom, handle, name))
}

fn head_weld(dom: &WeakDom, model: Ref, handle: Ref) -> Option<Ref> {
    let head = named(dom, model, "Head")?;
    children(dom, head).iter().copied().find(|&w| {
        dom.get(w).is_some_and(|i| i.name() == HEAD_WELD)
            && reference(dom, w, "Part1") == Some(handle)
    })
}

/// Whether `model`'s body holds `handle`, a part of an accessory in it. A
/// clone of a worn hat comes with a joint to the body it was cloned off.
fn is_held(dom: &WeakDom, model: Ref, handle: Ref) -> bool {
    let on_body =
        |joint| held_to(dom, joint, handle).is_some_and(|part| dom.parent(part) == Some(model));
    own_joints(dom, handle).any(on_body) || head_weld(dom, model, handle).is_some()
}

/// Whether `part` is the handle of an accessory a character holds: it weighs
/// nothing.
pub(crate) fn is_worn(dom: &WeakDom, db: &ReflectionDatabase, part: Ref) -> bool {
    dom.parent(part)
        .filter(|&accessory| is_accessory(dom, db, accessory))
        .and_then(|accessory| wearer(dom, accessory))
        .is_some_and(|(model, _)| is_held(dom, model, part))
}

/// The attachment called `name` on `model`'s body, out of what it wears.
fn seat(dom: &WeakDom, db: &ReflectionDatabase, model: Ref, name: &str) -> Option<Ref> {
    children(dom, model)
        .iter()
        .filter(|&&part| is_a(dom, db, part, "BasePart"))
        .flat_map(|&part| children(dom, part))
        .copied()
        .find(|&a| {
            dom.get(a)
                .is_some_and(|i| i.class() == "Attachment" && i.name() == name)
        })
}

/// Takes `accessory`, just moved out of `old`, off any body it is no longer
/// in. What a `RigidConstraint` held collides again, what a `Weld` held
/// doesn't (Studio 0.751).
pub(crate) fn let_go(dom: &mut WeakDom, db: &ReflectionDatabase, accessory: Ref, old: Option<Ref>) {
    let now = dom.parent(accessory);
    let Some(handle) =
        named(dom, accessory, "Handle").filter(|&handle| is_a(dom, db, handle, "BasePart"))
    else {
        return;
    };
    let stale: Vec<Ref> = own_joints(dom, handle)
        .filter(|&joint| held_to(dom, joint, handle).is_some_and(|part| dom.parent(part) != now))
        .chain(
            old.filter(|_| old != now)
                .and_then(|model| head_weld(dom, model, handle)),
        )
        .collect();
    for joint in stale {
        let rigid = dom.get(joint).is_some_and(|i| i.name() == RIGID);
        dom.remove(joint);
        if rigid {
            let _ = dom.set_property(handle, "CanCollide", Variant::Bool(true));
        }
    }
}

fn moved(by: [f32; 3]) -> CFrameData {
    let [x, y, z] = by;
    CFrameData {
        position: Vector3Data { x, y, z },
        ..identity()
    }
}

/// Puts `accessory` on the character it is in, unless it is held already (a
/// character out of a file) or has nothing to hold it by.
pub(crate) fn hold(dom: &mut WeakDom, db: &ReflectionDatabase, accessory: Ref) {
    let Some((model, humanoid)) = wearer(dom, accessory) else {
        return;
    };
    let Some(handle) =
        named(dom, accessory, "Handle").filter(|&handle| is_a(dom, db, handle, "BasePart"))
    else {
        return;
    };
    if is_held(dom, model, handle) {
        return;
    }
    // A clone's joint to the body it was cloned off.
    let_go(dom, db, accessory, None);
    let pair = children(dom, handle).iter().find_map(|&own| {
        let own_name = dom.get(own).filter(|i| i.class() == "Attachment")?.name();
        Some((own, seat(dom, db, model, own_name)?))
    });
    let at = |dom: &WeakDom, r: Ref| cframe(dom, db, r).unwrap_or(identity());
    let joint = match pair {
        Some((own, on)) => {
            let Some(part) = dom.parent(on) else {
                return;
            };
            let (c0, c1) = (at(dom, own), at(dom, on));
            let seated = mul(&mul(&at(dom, part), &c1), &inverse(&c0));
            let _ = dom.set_property(handle, "CFrame", Variant::CFrame(seated));
            let r15 = dom
                .get(humanoid)
                .and_then(|h| db.stored_or_default(h, "RigType"))
                .is_some_and(|(_, rig)| matches!(rig, Variant::Enum(1)));
            if r15 {
                let rigid = dom.new_instance("RigidConstraint", RIGID, None);
                let _ = dom.set_property(rigid, "Attachment0", Variant::Ref(own));
                let _ = dom.set_property(rigid, "Attachment1", Variant::Ref(on));
                (rigid, handle)
            } else {
                (weld(dom, WELD, (handle, c0), (part, c1)), handle)
            }
        }
        // The head holds it by its `AttachmentPoint`.
        None => {
            let Some(head) = named(dom, model, "Head").filter(|&h| is_a(dom, db, h, "BasePart"))
            else {
                return;
            };
            let c0 = moved([0.0, 0.5, 0.0]);
            let c1 = match dom
                .get(accessory)
                .and_then(|a| db.stored_or_default(a, "AttachmentPoint"))
            {
                Some((_, Variant::CFrame(point))) => *point,
                _ => identity(),
            };
            let seated = mul(&mul(&at(dom, head), &c0), &inverse(&c1));
            let _ = dom.set_property(handle, "CFrame", Variant::CFrame(seated));
            (weld(dom, HEAD_WELD, (head, c0), (handle, c1)), head)
        }
    };
    let _ = dom.set_property(handle, "CanCollide", Variant::Bool(false));
    if named(dom, handle, "OriginalSize").is_none() {
        let size = dom
            .get(handle)
            .and_then(|h| db.stored_or_default(h, "Size"))
            .map(|(_, size)| size.clone());
        let noted = dom.new_instance("Vector3Value", "OriginalSize", None);
        if let Some(size) = size {
            let _ = dom.set_property(noted, "Value", size);
        }
        dom.set_parent(noted, Some(handle));
    }
    dom.set_parent(joint.0, Some(joint.1));
}

fn weld(
    dom: &mut WeakDom,
    name: &str,
    (part0, c0): (Ref, CFrameData),
    (part1, c1): (Ref, CFrameData),
) -> Ref {
    let weld = dom.new_instance("Weld", name, None);
    for (key, value) in [
        ("Part0", Variant::Ref(part0)),
        ("Part1", Variant::Ref(part1)),
        ("C0", Variant::CFrame(c0)),
        ("C1", Variant::CFrame(c1)),
    ] {
        let _ = dom.set_property(weld, key, value);
    }
    weld
}
