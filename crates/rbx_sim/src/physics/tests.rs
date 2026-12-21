use rbx_dom::{CFrameData, Vector3Data};

use super::{cframe_of, pose_of};

#[test]
fn cframe_round_trips_through_a_pose() {
    let c = std::f32::consts::FRAC_1_SQRT_2;
    // 45 degrees about Y, row-major.
    let cframe = CFrameData {
        position: Vector3Data {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        },
        rotation: [c, 0.0, c, 0.0, 1.0, 0.0, -c, 0.0, c],
    };
    let back = cframe_of(&pose_of(&cframe));
    assert_eq!(back.position, cframe.position);
    for (a, b) in back.rotation.iter().zip(cframe.rotation) {
        assert!(
            (a - b).abs() < 1e-6,
            "{:?} vs {:?}",
            back.rotation,
            cframe.rotation
        );
    }
}

#[test]
fn a_weld_constraint_saved_off_does_not_weld() {
    use rbx_dom::{Variant, WeakDom};
    use rbx_reflection::ReflectionDatabase;

    let db = ReflectionDatabase::embedded();
    let mut dom = WeakDom::new();
    let a = dom.new_instance("Part", "A", None);
    let b = dom.new_instance("Part", "B", None);
    let weld = dom.new_instance("WeldConstraint", "Weld", None);
    dom.set_property(weld, "Part0", Variant::Ref(a)).unwrap();
    dom.set_property(weld, "Part1", Variant::Ref(b)).unwrap();
    let read = |dom: &WeakDom| super::Joint::read(dom, &db, dom.get(weld).unwrap()).is_some();

    dom.set_property(weld, "State", Variant::Int32(3)).unwrap();
    assert!(read(&dom));
    dom.set_property(weld, "State", Variant::Int32(0)).unwrap();
    assert!(!read(&dom));
}

// The per-frame walks go through the unanchored assemblies' indices alone,
// so a map of anchored parts costs a step nothing: the list has to follow
// every build, removal and refit, or a loose part would stop moving.
#[test]
fn only_unanchored_assemblies_are_walked_through_every_rebuild() {
    use std::cell::RefCell;
    use std::rc::Rc;

    use rbx_dom::{Variant, WeakDom};
    use rbx_lua::server::CollisionGroups;
    use rbx_reflection::ReflectionDatabase;

    let db = ReflectionDatabase::embedded();
    let groups = CollisionGroups::default();
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let part = |dom: &mut WeakDom, anchored: bool| {
        let part = dom.new_instance("Part", "Part", Some(workspace));
        dom.set_property(part, "Anchored", Variant::Bool(anchored))
            .unwrap();
        part
    };
    let ground = part(&mut dom, true);
    let first = part(&mut dom, false);
    for _ in 0..50 {
        part(&mut dom, true);
    }
    let second = part(&mut dom, false);

    let mut world = super::World::new(Rc::new(RefCell::new(super::Shared::default())));
    world.rebuild(&dom, &db, &groups);
    let walked = |world: &super::World| {
        let mut parts: Vec<_> = world.unanchored().into_iter().flatten().collect();
        parts.sort();
        parts
    };
    let mut both = vec![first, second];
    both.sort();
    assert_eq!(walked(&world), both);
    assert_eq!(world.free.len(), 2, "the 51 anchored parts are not walked");

    let (mut later, mut rig) = (Vec::new(), Vec::new());
    assert!(world.remove(
        &dom,
        &db,
        &groups,
        &[second],
        |_| false,
        &mut later,
        &mut rig
    ));
    assert_eq!(walked(&world), vec![first]);

    dom.set_property(first, "Anchored", Variant::Bool(true))
        .unwrap();
    assert!(world.refit(&dom, &db, &groups, &[first], &mut Vec::new()));
    assert!(walked(&world).is_empty());

    dom.set_property(ground, "Anchored", Variant::Bool(false))
        .unwrap();
    assert!(world.refit(&dom, &db, &groups, &[ground], &mut Vec::new()));
    assert_eq!(walked(&world), vec![ground]);
    world.step(196.2, 4, true, &mut []);
}

// A part taken out of a welded assembly leaves the rest built from what
// stays, split where the welds no longer join it, without a whole rebuild.
#[test]
fn removing_part_of_an_assembly_rebuilds_only_what_stays() {
    use std::cell::RefCell;
    use std::rc::Rc;

    use rbx_dom::{Variant, WeakDom};
    use rbx_lua::server::CollisionGroups;
    use rbx_reflection::ReflectionDatabase;

    let db = ReflectionDatabase::embedded();
    let groups = CollisionGroups::default();
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let parts: Vec<_> = (0..3)
        .map(|_| dom.new_instance("Part", "Part", Some(workspace)))
        .collect();
    let weld = |dom: &mut WeakDom, a, b| {
        let weld = dom.new_instance("WeldConstraint", "Weld", Some(workspace));
        dom.set_property(weld, "Part0", Variant::Ref(a)).unwrap();
        dom.set_property(weld, "Part1", Variant::Ref(b)).unwrap();
    };
    // A chain: 0 - 1 - 2.
    weld(&mut dom, parts[0], parts[1]);
    weld(&mut dom, parts[1], parts[2]);
    let mut world = super::World::new(Rc::new(RefCell::new(super::Shared::default())));
    world.rebuild(&dom, &db, &groups);
    let walked = |world: &super::World| {
        let mut assemblies = world.unanchored();
        assemblies.iter_mut().for_each(|a| a.sort());
        assemblies.sort();
        assemblies
    };
    assert_eq!(walked(&world), vec![parts.clone()]);

    let middle = parts[1];
    dom.remove(middle);
    let present = |r| dom.get(r).is_some();
    let (mut later, mut rig) = (Vec::new(), Vec::new());
    assert!(world.remove(&dom, &db, &groups, &[middle], present, &mut later, &mut rig));
    assert_eq!(walked(&world), vec![vec![parts[0]], vec![parts[2]]]);
    assert!(!world.is_part(middle));
}
