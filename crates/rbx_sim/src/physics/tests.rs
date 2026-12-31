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

/// Leaning towers of `boxes` parts, and `chains` of eight joined by balls
/// or hinges, some off an anchored end.
fn towers_and_chains(boxes: usize, chains: usize) -> rbx_dom::WeakDom {
    use rbx_dom::{Variant, WeakDom};

    let at = |x: f32, y: f32, z: f32| {
        Variant::CFrame(CFrameData {
            position: Vector3Data { x, y, z },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        })
    };
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let part = |dom: &mut WeakDom, place: Variant, [x, y, z]: [f32; 3], anchored: bool| {
        let part = dom.new_instance("Part", "Part", Some(workspace));
        dom.set_property(part, "CFrame", place).unwrap();
        dom.set_property(part, "size", Variant::Vector3(Vector3Data { x, y, z }))
            .unwrap();
        dom.set_property(part, "Anchored", Variant::Bool(anchored))
            .unwrap();
        part
    };
    part(&mut dom, at(0.0, -5.0, 0.0), [500.0, 10.0, 500.0], true);
    for i in 0..boxes {
        let (tower, floor) = ((i / 12) as f32, (i % 12) as f32);
        let place = at(tower * 3.0 + floor * 0.13, 1.05 + 2.05 * floor, 0.0);
        part(&mut dom, place, [2.0; 3], false);
    }
    for chain in 0..chains {
        let z = 12.0 + 6.0 * chain as f32;
        let mut last = part(&mut dom, at(0.0, 20.0, z), [1.0; 3], chain % 2 == 0);
        for link in 1..8 {
            let place = at(2.0 * link as f32, 20.0, z);
            let next = part(&mut dom, place, [1.6, 0.8, 0.8], false);
            let class = ["BallSocketConstraint", "HingeConstraint"][chain / 2 % 2];
            let joint = dom.new_instance(class, class, Some(workspace));
            for (end, of, side) in [("Attachment0", last, 1.0), ("Attachment1", next, -1.0)] {
                let attachment = dom.new_instance("Attachment", "Attachment", Some(of));
                dom.set_property(attachment, "CFrame", at(side, 0.0, 0.0))
                    .unwrap();
                dom.set_property(joint, end, Variant::Ref(attachment))
                    .unwrap();
            }
            last = next;
        }
    }
    dom
}

// Where the solver runs follows the clock (`pool::Turns`), and recordings
// replay on other machines: every body must end every frame in the same
// place at the same speed, to the last bit, also when a world changes over
// between two steps.
#[test]
fn threads_make_no_difference() {
    use std::cell::RefCell;
    use std::rc::Rc;

    use rbx_lua::server::CollisionGroups;
    use rbx_reflection::ReflectionDatabase;

    use super::pool::Way;

    let db = ReflectionDatabase::embedded();
    let groups = CollisionGroups::default();
    for (boxes, chains) in [(24, 4), (240, 16)] {
        let dom = towers_and_chains(boxes, chains);
        let run = |way: &dyn Fn(usize) -> Way| {
            let mut world = super::World::new(Rc::new(RefCell::new(super::Shared::default())));
            world.rebuild(&dom, &db, &groups);
            (0..60)
                .map(|frame| {
                    world.turns.only = Some(way(frame));
                    // One step at a time, so that they change over at all.
                    world.step(196.2, 1, false, &mut []);
                    let bits = |b: &rapier3d::prelude::RigidBody| {
                        let (p, l, a) = (b.position(), b.linvel(), b.angvel());
                        let (t, r) = (p.translation, p.rotation);
                        [
                            t.x, t.y, t.z, r.x, r.y, r.z, r.w, l.x, l.y, l.z, a.x, a.y, a.z,
                        ]
                        .map(f64::to_bits)
                    };
                    world.bodies.iter().map(|(_, b)| bits(b)).collect()
                })
                .collect::<Vec<Vec<[u64; 13]>>>()
        };
        let here = run(&|_| Way::Here);
        assert_ne!(here[0], here[59], "nothing moved");
        for (name, other) in [
            ("the pool", run(&|_| Way::Pool)),
            (
                "changing over",
                run(&|frame| [Way::Here, Way::Pool][frame / 3 % 2]),
            ),
        ] {
            let differs = here.iter().zip(&other).position(|(a, b)| a != b);
            assert_eq!(differs, None, "{boxes} boxes, {name}: first frame off");
        }
    }
}

// A car of anchored parts welded together, driven by a script that writes
// every part's CFrame each frame, as `PivotTo` does, or as the server's come
// in: each stands where it was written, in the body and for the queries, and
// where the others stand doesn't change with one moved on its own.
#[test]
fn the_parts_of_an_anchored_model_stand_where_a_script_writes_them() {
    use rbx_dom::{Variant, WeakDom};
    use rbx_lua::server::CollisionGroups;
    use rbx_reflection::ReflectionDatabase;

    let db = ReflectionDatabase::embedded();
    let at = |x: f32, z: f32| CFrameData {
        position: Vector3Data { x, y: 7.3, z },
        rotation: [0.6, 0.0, 0.8, 0.0, 1.0, 0.0, -0.8, 0.0, 0.6],
    };
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let parts: Vec<_> = (0..4)
        .map(|i| {
            let part = dom.new_instance("Part", "Part", Some(workspace));
            let place = Variant::CFrame(at(900.7 + 3.1 * i as f32, 411.9));
            dom.set_property(part, "CFrame", place).unwrap();
            dom.set_property(part, "Anchored", Variant::Bool(true))
                .unwrap();
            part
        })
        .collect();
    for part in &parts[1..] {
        let weld = dom.new_instance("WeldConstraint", "Weld", Some(workspace));
        dom.set_property(weld, "Part0", Variant::Ref(parts[0]))
            .unwrap();
        dom.set_property(weld, "Part1", Variant::Ref(*part))
            .unwrap();
    }
    let mut world = super::World::new(Default::default());
    world.rebuild(&dom, &db, &CollisionGroups::default());
    world.step(196.2, 1, false, &mut []);
    let expect = |world: &super::World, i: usize, x: f32, z: f32| {
        let collider = &world.colliders[world.parts[&parts[i]].collider];
        let body = &world.bodies[collider.parent().unwrap()];
        let within = *body.position() * *collider.position_wrt_parent().unwrap();
        for stands in [cframe_of(collider.position()), cframe_of(&within)] {
            let (dx, dz) = (stands.position.x - x, stands.position.z - z);
            assert!(dx.abs() < 1e-3 && dz.abs() < 1e-3, "{i}: {stands:?}");
        }
    };

    for frame in 1..40 {
        // The third turns away from the rest, like a wheel.
        let z = |i: usize| 411.9 + (0.37 + f32::from(i == 2) * 0.05) * frame as f32;
        for (i, part) in parts.iter().enumerate() {
            let to = at(900.7 + 3.1 * i as f32, z(i));
            match frame % 2 {
                0 => drop(world.teleport(*part, &to)),
                _ => world.place_alone(*part, &to),
            }
        }
        world.step(196.2, 1, false, &mut []);
        for i in 0..parts.len() {
            expect(&world, i, 900.7 + 3.1 * i as f32, z(i));
        }
    }

    world.teleport(parts[2], &at(950.0, 400.0));
    world.step(196.2, 1, false, &mut []);
    expect(&world, 2, 950.0, 400.0);
    expect(&world, 3, 910.0, 411.9 + 0.37 * 39.0);
}
