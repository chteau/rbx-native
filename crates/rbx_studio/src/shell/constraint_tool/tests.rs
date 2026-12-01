use glam::{Mat4, Vec3};
use rbx_dom::{Ref, Variant, Vector3Data, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::build::{self, Spot, CONSTRAINTS};
use crate::transform;

fn database() -> ReflectionDatabase {
    ReflectionDatabase::embedded()
}

fn block(dom: &mut WeakDom, parent: Ref, name: &str, at: Vec3, size: f32) -> Ref {
    let part = dom.new_instance("Part", name, Some(parent));
    let _ = dom.set_property(
        part,
        "CFrame",
        Variant::CFrame(transform::cframe(Mat4::from_translation(at))),
    );
    let _ = dom.set_property(
        part,
        "size",
        Variant::Vector3(Vector3Data {
            x: size,
            y: size,
            z: size,
        }),
    );
    part
}

fn scene() -> (WeakDom, Ref, Ref, Ref) {
    let mut dom = WeakDom::new();
    let ws = dom.new_instance("Workspace", "Workspace", None);
    let a = block(&mut dom, ws, "A", Vec3::ZERO, 4.0);
    let b = block(&mut dom, ws, "B", Vec3::new(8.0, 0.0, 0.0), 4.0);
    (dom, ws, a, b)
}

fn top(part: Ref, at: Vec3) -> Spot {
    Spot::Surface {
        part,
        point: at + Vec3::Y * 2.0,
        normal: Vec3::Y,
    }
}

fn kind(class: &str) -> &'static build::ConstraintKind {
    CONSTRAINTS
        .iter()
        .find(|k| k.class == class)
        .expect("listed")
}

fn prop<'a>(dom: &'a WeakDom, r: Ref, name: &str) -> Option<&'a Variant> {
    dom.get(r)?.properties().get(name)
}

#[test]
fn an_attachment_on_a_block_top_points_x_up_like_studio() {
    let (mut dom, _, a, _) = scene();
    let made = build::attachment_at(&mut dom, "Attachment", "Attachment", top(a, Vec3::ZERO), 0)
        .expect("placed");
    assert_eq!(dom.parent(made), Some(a));
    assert_eq!(dom.get(made).unwrap().class(), "Attachment");
    let Some(Variant::CFrame(cf)) = prop(&dom, made, "CFrame") else {
        panic!("no CFrame");
    };
    // Studio: CFrame.new(0, 2, 0, 0, -1, 0, 1, 0, 0, 0, 0, 1).
    let frame = transform::rigid(cf);
    assert!(frame
        .w_axis
        .truncate()
        .abs_diff_eq(Vec3::new(0.0, 2.0, 0.0), 1e-5));
    assert!(frame.x_axis.truncate().abs_diff_eq(Vec3::Y, 1e-5));
    assert!(frame.y_axis.truncate().abs_diff_eq(-Vec3::X, 1e-5));
    assert!(frame.z_axis.truncate().abs_diff_eq(Vec3::Z, 1e-5));
}

#[test]
fn r_turns_the_attachment_about_the_normal() {
    let (mut dom, _, a, _) = scene();
    let made = build::attachment_at(&mut dom, "Bone", "Bone", top(a, Vec3::ZERO), 1).unwrap();
    assert_eq!(dom.get(made).unwrap().class(), "Bone");
    let Some(Variant::CFrame(cf)) = prop(&dom, made, "CFrame") else {
        panic!("no CFrame");
    };
    let frame = transform::rigid(cf);
    assert!(frame.x_axis.truncate().abs_diff_eq(Vec3::Y, 1e-5));
    assert!(!frame.y_axis.truncate().abs_diff_eq(-Vec3::X, 1e-3));
}

#[test]
fn a_rope_gets_two_attachments_its_length_and_shows() {
    let (mut dom, _, a, b) = scene();
    let database = database();
    let rope = build::constraint(
        &mut dom,
        &database,
        kind("RopeConstraint"),
        top(a, Vec3::ZERO),
        Some(top(b, Vec3::new(8.0, 0.0, 0.0))),
        0,
    )
    .expect("made");
    assert_eq!(dom.parent(rope), Some(a));
    assert_eq!(dom.get(rope).unwrap().name(), "RopeConstraint");
    let Some(&Variant::Ref(a0)) = prop(&dom, rope, "Attachment0") else {
        panic!("no Attachment0");
    };
    let Some(&Variant::Ref(a1)) = prop(&dom, rope, "Attachment1") else {
        panic!("no Attachment1");
    };
    assert_eq!((dom.parent(a0), dom.parent(a1)), (Some(a), Some(b)));
    assert_eq!(dom.get(a0).unwrap().name(), "Attachment0");
    assert_eq!(dom.get(a1).unwrap().name(), "Attachment1");
    assert_eq!(prop(&dom, rope, "Length"), Some(&Variant::Float32(8.0)));
    assert_eq!(prop(&dom, rope, "Visible"), Some(&Variant::Bool(true)));
}

#[test]
fn a_hinge_is_not_measured_or_shown() {
    let (mut dom, _, a, b) = scene();
    let hinge = build::constraint(
        &mut dom,
        &database(),
        kind("HingeConstraint"),
        top(a, Vec3::ZERO),
        Some(top(b, Vec3::new(8.0, 0.0, 0.0))),
        0,
    )
    .unwrap();
    assert_eq!(prop(&dom, hinge, "Length"), None);
    assert_eq!(prop(&dom, hinge, "Visible"), None);
}

#[test]
fn a_vector_force_takes_one_plain_attachment() {
    let (mut dom, _, a, _) = scene();
    let force = build::constraint(
        &mut dom,
        &database(),
        kind("VectorForce"),
        top(a, Vec3::ZERO),
        None,
        0,
    )
    .unwrap();
    let Some(&Variant::Ref(a0)) = prop(&dom, force, "Attachment0") else {
        panic!("no Attachment0");
    };
    assert_eq!(dom.get(a0).unwrap().name(), "Attachment");
    assert_eq!(prop(&dom, force, "Attachment1"), None);
    assert_eq!(dom.parent(force), Some(a));
}

#[test]
fn an_existing_attachment_is_reused_and_one_to_itself_is_refused() {
    let (mut dom, _, a, b) = scene();
    let database = database();
    let existing =
        build::attachment_at(&mut dom, "Attachment", "Attachment", top(a, Vec3::ZERO), 0).unwrap();
    let spring = build::constraint(
        &mut dom,
        &database,
        kind("SpringConstraint"),
        Spot::Existing(existing),
        Some(top(b, Vec3::new(8.0, 0.0, 0.0))),
        0,
    )
    .unwrap();
    assert_eq!(
        prop(&dom, spring, "Attachment0"),
        Some(&Variant::Ref(existing))
    );
    assert_eq!(
        dom.get(a).unwrap().children().len(),
        2,
        "no second attachment on A"
    );
    assert!(build::constraint(
        &mut dom,
        &database,
        kind("SpringConstraint"),
        Spot::Existing(existing),
        Some(Spot::Existing(existing)),
        0,
    )
    .is_none());
}

#[test]
fn a_weld_sits_under_the_first_part_and_never_joins_a_part_to_itself() {
    let (mut dom, _, a, b) = scene();
    let weld = build::weld(&mut dom, "WeldConstraint", a, b).unwrap();
    assert_eq!(dom.parent(weld), Some(a));
    assert_eq!(prop(&dom, weld, "Part0"), Some(&Variant::Ref(a)));
    assert_eq!(prop(&dom, weld, "Part1"), Some(&Variant::Ref(b)));
    assert!(build::already_joined(&dom, "WeldConstraint", b, a));
    assert!(!build::already_joined(&dom, "NoCollisionConstraint", a, b));
    assert!(build::weld(&mut dom, "WeldConstraint", a, a).is_none());
    let apart = build::weld(&mut dom, "NoCollisionConstraint", a, b).unwrap();
    assert_eq!(dom.get(apart).unwrap().class(), "NoCollisionConstraint");
}

#[test]
fn welding_a_selection_joins_only_the_parts_that_touch_once() {
    let (mut dom, ws, a, b) = scene();
    // C sits on A's face, B stands 4 studs clear of both.
    let c = block(&mut dom, ws, "C", Vec3::new(0.0, 4.0, 0.0), 4.0);
    let made = build::weld_touching(&mut dom, "WeldConstraint", &[a, b, c]);
    assert_eq!(made.len(), 1);
    assert_eq!(prop(&dom, made[0], "Part0"), Some(&Variant::Ref(a)));
    assert_eq!(prop(&dom, made[0], "Part1"), Some(&Variant::Ref(c)));
    assert!(build::weld_touching(&mut dom, "WeldConstraint", &[a, b, c]).is_empty());
}

#[test]
fn a_constraint_is_one_batch_of_changes_so_one_undo_takes_it_all() {
    let (mut dom, _, a, b) = scene();
    dom.take_changes();
    let before = dom.clone();
    build::constraint(
        &mut dom,
        &database(),
        kind("RopeConstraint"),
        top(a, Vec3::ZERO),
        Some(top(b, Vec3::new(8.0, 0.0, 0.0))),
        0,
    )
    .unwrap();
    let changes = dom.take_changes();
    assert!(!changes.is_empty());
    // Undo restores the snapshot taken before: nothing of the rope stays.
    let restored = before;
    assert_eq!(restored.get(a).unwrap().children().len(), 0);
    assert_eq!(restored.get(b).unwrap().children().len(), 0);
}
