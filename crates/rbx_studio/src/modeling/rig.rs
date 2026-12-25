//! A model with bones in the place: a `Model` holding a union for each bone
//! and the `Motor6D`s between them, which is what the Animation Editor,
//! Studio and an `Animator` take for a rig. Its recipe stays on the `Model`,
//! so it goes on being edited as one shape.

use glam::{DMat3, DMat4, DVec3};
use rbx_dom::{Ref, Variant, WeakDom};
use rbx_modeler::rig::ROOT;
use rbx_modeler::Piece;
use rbx_reflection::ReflectionDatabase;

use super::{at_rest, matrix, placed, set, vector, Model, CLASS, SMOOTH_PLASTIC};

/// Marks what this module made, so a part somebody added to the rig is
/// never mistaken for one and taken out.
const MARK: &str = "RbxnBone";
/// The root's side, whatever the model's size, so a rig scaled in the place
/// tells by how much.
const SIDE: f64 = 1.0;

fn child(dom: &WeakDom, of: Ref, named: impl Fn(&rbx_dom::Instance) -> bool) -> Option<Ref> {
    let mut children = dom.get(of)?.children().iter().copied();
    children.find(|&r| dom.get(r).is_some_and(&named))
}

fn marked(instance: &rbx_dom::Instance) -> bool {
    instance.attributes().contains_key(MARK)
}

pub(super) fn root(dom: &WeakDom, rig: Ref) -> Option<Ref> {
    child(dom, rig, |i| i.name() == ROOT)
}

/// The unions of a rig, by the bone each is.
pub(crate) fn pieces(dom: &WeakDom, rig: Ref) -> Vec<(String, Ref)> {
    let Some(instance) = dom.get(rig).filter(|i| i.class() == "Model") else {
        return Vec::new();
    };
    let made = instance.children().iter().filter_map(|&r| {
        let piece = dom.get(r).filter(|i| marked(i))?;
        Some((piece.name().to_owned(), r))
    });
    made.collect()
}

fn scale(dom: &WeakDom, db: &ReflectionDatabase, root: Ref) -> f64 {
    let keys = db.stored_names("Part", "Size");
    let found = dom.get(root).and_then(|i| {
        let mut held = keys.iter().filter_map(|key| i.properties().get(key));
        held.find_map(|v| match v {
            Variant::Vector3(size) => Some(f64::from(size.x) / SIDE),
            _ => None,
        })
    });
    found.filter(|s| *s > 1e-4).unwrap_or(1.0)
}

/// Where the rig stands, as [`super::frame`] for a union.
pub(super) fn frame(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    rig: Ref,
    middle: [f64; 3],
) -> Option<DMat4> {
    let root = root(dom, rig)?;
    let at = matrix(super::cframe(dom, root)?);
    let by = DVec3::splat(scale(dom, db, root));
    Some(at * DMat4::from_scale(by) * DMat4::from_translation(-DVec3::from(middle)))
}

/// Makes `rig` hold `model`, standing where `stands` puts the recipe's own
/// numbers. Pieces keep their parts, and so what was put inside them, for as
/// long as their bone keeps its name.
pub(super) fn write(
    dom: &mut WeakDom,
    db: &ReflectionDatabase,
    rig: Ref,
    model: &Model,
    stands: DMat4,
    material: Option<Variant>,
) {
    let (by, turn, _) = stands.to_scale_rotation_translation();
    let (by, turn) = (by.x.abs(), DMat3::from_quat(turn));
    let point = |p: [f64; 3]| stands.transform_point3(DVec3::from(p));
    let root = root(dom, rig).unwrap_or_else(|| dom.new_instance("Part", ROOT, Some(rig)));
    let middle = point(model.corners.middle);
    set(dom, db, root, "Size", vector(DVec3::splat(SIDE * by)));
    set(dom, db, root, "CFrame", placed(middle, turn));
    set(dom, db, root, "Transparency", Variant::Float32(1.0));
    set(dom, db, root, "CanCollide", Variant::Bool(false));
    set(dom, db, root, "Anchored", Variant::Bool(true));
    set(dom, db, rig, "PrimaryPart", Variant::Ref(root));

    let before = pieces(dom, rig);
    let made_of = before.iter().find_map(|(_, r)| {
        let piece = dom.get(*r)?;
        piece.properties().get("Material").cloned()
    });
    let material = material
        .or(made_of)
        .unwrap_or(Variant::Enum(SMOOTH_PLASTIC));
    let mut parts = Vec::new();
    for piece in &model.pieces {
        let class = if piece.corners.triangles.is_empty() {
            "Part"
        } else {
            CLASS
        };
        let held = before.iter().find(|(name, _)| *name == piece.name);
        let held = held.map(|(_, r)| *r);
        let same = held.filter(|r| dom.get(*r).is_some_and(|i| i.class() == class));
        let r = same.unwrap_or_else(|| {
            let r = dom.new_instance(class, &piece.name, Some(rig));
            set(dom, db, r, "UsePartColor", Variant::Bool(false));
            set(dom, db, r, "Material", material.clone());
            super::mark(dom, r, MARK, &Variant::Bool(true));
            if let Some(old) = held {
                super::adopt(dom, old, r);
            }
            r
        });
        fill(dom, db, r, piece, by);
        // Hung from the root, which stands still by itself.
        set(dom, db, r, "Anchored", Variant::Bool(false));
        let middle = match class {
            CLASS => point(piece.corners.middle),
            _ => point(piece.at),
        };
        set(dom, db, r, "CFrame", placed(middle, turn));
        parts.push((r, middle));
    }
    for (_, old) in before {
        if !parts.iter().any(|(r, _)| *r == old) {
            dom.remove(old);
        }
    }
    for (piece, &(part, own)) in model.pieces.iter().zip(&parts) {
        let (hangs, from) = piece.parent.map_or((root, middle), |p| parts[p]);
        let is = |i: &rbx_dom::Instance| i.class() == "Motor6D" && marked(i);
        let joint = child(dom, part, is).unwrap_or_else(|| {
            let joint = dom.new_instance("Motor6D", &piece.name, Some(part));
            super::mark(dom, joint, MARK, &Variant::Bool(true));
            joint
        });
        let back = turn.transpose();
        let (c0, c1) = (
            back * (point(piece.at) - from),
            back * (point(piece.at) - own),
        );
        set(dom, db, joint, "Part0", Variant::Ref(hangs));
        set(dom, db, joint, "Part1", Variant::Ref(part));
        set(dom, db, joint, "C0", placed(c0, DMat3::IDENTITY));
        set(dom, db, joint, "C1", placed(c1, DMat3::IDENTITY));
        set(dom, db, joint, "Transform", at_rest());
    }
    let plays = |i: &rbx_dom::Instance| ["Humanoid", "AnimationController"].contains(&i.class());
    if child(dom, rig, plays).is_none() {
        let controller = dom.new_instance("AnimationController", "AnimationController", Some(rig));
        dom.new_instance("Animator", "Animator", Some(controller));
    }
}

fn fill(dom: &mut WeakDom, db: &ReflectionDatabase, r: Ref, piece: &Piece, by: f64) {
    if piece.corners.triangles.is_empty() {
        // A bone that only carries others: there to be turned, not seen.
        set(dom, db, r, "Size", vector(DVec3::splat(0.2 * by)));
        set(dom, db, r, "Transparency", Variant::Float32(1.0));
        set(dom, db, r, "CanCollide", Variant::Bool(false));
        return;
    }
    rbx_lua::csg::put_mesh(dom, db, r, &piece.corners.triangles());
    set(
        dom,
        db,
        r,
        "Size",
        vector(DVec3::from(piece.corners.size) * by),
    );
}

#[cfg(test)]
mod tests;
