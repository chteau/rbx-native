use super::grid::Grid;
use super::*;
use rbx_dom::{CFrameData, Vector3Data};

fn at(x: f32) -> Variant {
    Variant::CFrame(CFrameData {
        position: Vector3Data { x, y: 0.0, z: 0.0 },
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    })
}

fn part(dom: &mut WeakDom, parent: Ref, x: f32) -> Ref {
    let part = dom.new_instance("Part", "Part", Some(parent));
    dom.set_property(part, "CFrame", at(x)).ok();
    part
}

/// What the kept units and a fresh walk of `dom` find, to compare: the
/// order they are listed in doesn't matter.
fn same_as_a_walk(kept: &mut Units, dom: &WeakDom, characters: &HashSet<Ref>) {
    let db = ReflectionDatabase::shared();
    let none = &|_: Ref| Vec::new();
    let player = Ref::new(u32::MAX);
    let told = |unit: &Unit| {
        let mut boxes = unit.boxes.clone();
        boxes.sort_by(|a, b| a.partial_cmp(b).unwrap());
        (unit.root, unit.kind == Kind::Persistent, boxes)
    };
    let mut fresh: Vec<_> = units(dom, db, player, characters, none)
        .iter()
        .map(told)
        .collect();
    let look = kept.get(dom, db, player, characters, none);
    let mut got: Vec<_> = look
        .index
        .iter()
        .map(|(root, &at)| {
            assert_eq!(look.units[at].root, *root);
            let persistent = look.units[at].kind == Kind::Persistent;
            assert_eq!(look.persistent.contains(&at), persistent);
            told(&look.units[at])
        })
        .collect();
    fresh.sort_by_key(|u| u.0);
    got.sort_by_key(|u| u.0);
    assert_eq!(got, fresh);
    let everywhere = [([0.0; 3], 1e6)];
    let near = look.grid.near(&everywhere, |_| true);
    let boxed = got.iter().filter(|u| !u.2.is_empty()).count();
    assert_eq!(near.len(), boxed);
}

#[test]
fn kept_units_match_a_walk_after_unlogged_moves() {
    let mut dom = WeakDom::new();
    let ws = dom.new_instance("Workspace", "Workspace", None);
    let a = part(&mut dom, ws, 0.0);
    let model = dom.new_instance("Model", "Model", Some(ws));
    dom.set_property(model, "ModelStreamingMode", Variant::Enum(1))
        .ok();
    let inside = part(&mut dom, model, 100.0);
    let nobody = HashSet::default();
    let mut kept = Units::default();
    same_as_a_walk(&mut kept, &dom, &nobody);
    for (r, x) in [(a, 500.0), (inside, 900.0)] {
        dom.get_mut(r)
            .unwrap()
            .properties_mut()
            .insert("CFrame".into(), at(x));
    }
    kept.note(&dom, &[], [a, inside].into_iter());
    same_as_a_walk(&mut kept, &dom, &nobody);
}

/// Whatever scripts do to the tree between two looks (parts, folders and
/// models made, moved about, put away, brought back, destroyed, welded into
/// one streaming model or taken apart, worn as a character), the units kept
/// are those a walk of the whole Workspace finds.
#[test]
fn kept_units_match_a_walk_after_any_edits() {
    for seed in 1..40u32 {
        let mut state = seed.wrapping_mul(2_654_435_761);
        let mut roll = |below: usize| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 9) as usize % below
        };
        let mut dom = WeakDom::new();
        let ws = dom.new_instance("Workspace", "Workspace", None);
        let storage = dom.new_instance("ServerStorage", "ServerStorage", None);
        let mut all = vec![ws, storage];
        let mut characters = HashSet::default();
        let mut kept = Units::default();
        same_as_a_walk(&mut kept, &dom, &characters);
        dom.take_changes();
        for _ in 0..40 {
            for _ in 0..1 + roll(6) {
                all.retain(|r| dom.get(*r).is_some());
                let (r, other) = (all[roll(all.len())], all[roll(all.len())]);
                let fixed = r == ws || r == storage;
                match roll(10) {
                    0..=2 => all.push(part(&mut dom, other, roll(3000) as f32)),
                    3 => all.push(dom.new_instance("Model", "Model", Some(other))),
                    4 => all.push(dom.new_instance("Folder", "Folder", Some(other))),
                    5 if !fixed => {
                        let mut up = Some(other);
                        while up.is_some_and(|at| at != r) {
                            up = up.and_then(|at| dom.parent(at));
                        }
                        if up.is_none() {
                            dom.set_parent(r, Some(other));
                        }
                    }
                    6 if !fixed => dom.set_parent(r, None),
                    7 if !fixed && roll(3) == 0 => {
                        dom.remove(r);
                    }
                    8 if dom.get(r).is_some_and(|i| i.class() == "Model") => {
                        let mode = Variant::Enum(roll(3) as u32);
                        dom.set_property(r, "ModelStreamingMode", mode).ok();
                    }
                    9 if dom.get(r).is_some_and(|i| i.class() == "Model") => {
                        let was = characters.remove(&r);
                        if !was {
                            characters.insert(r);
                        }
                    }
                    _ => {}
                }
            }
            let changes: Vec<_> = dom.take_changes().into_iter().map(|c| (0, c)).collect();
            kept.note(&dom, &changes, std::iter::empty());
            if roll(3) > 0 {
                same_as_a_walk(&mut kept, &dom, &characters);
            }
        }
        same_as_a_walk(&mut kept, &dom, &characters);
    }
}

/// The grid a look measures from leaves out no unit in reach of an
/// area: parts on cube edges, a huge one, a model spread far apart,
/// against small and large radii.
#[test]
fn the_grid_keeps_every_unit_in_reach() {
    let mut units = Vec::new();
    let mut seed = 7u32;
    let mut next = |range: f32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (seed >> 8) as f32 / (1u32 << 24) as f32 * range * 2.0 - range
    };
    for _ in 0..3000 {
        let c = [next(3000.0), next(200.0), next(3000.0)];
        units.push(Unit {
            root: Ref::new(1),
            kind: Kind::Spatial,
            boxes: vec![(c, [next(4.0).abs(), 0.5, next(4.0).abs()])],
        });
    }
    for edge in [-128.0, -64.0, 0.0, 64.0, 256.0, 512.0] {
        units.push(unit([edge, 0.0, edge]));
    }
    units.push(Unit {
        root: Ref::new(1),
        kind: Kind::Spatial,
        boxes: vec![([0.0, -10.0, 0.0], [4096.0, 8.0, 4096.0])],
    });
    units.push(Unit {
        root: Ref::new(1),
        kind: Kind::Spatial,
        boxes: vec![
            ([-2500.0, 0.0, 0.0], [1.0; 3]),
            ([2500.0, 0.0, 0.0], [1.0; 3]),
        ],
    });
    let grid = {
        let mut grid = Grid::default();
        for (at, unit) in units.iter().enumerate() {
            grid.file(at, Grid::span(unit));
        }
        grid
    };
    for areas in [
        vec![([0.0, 0.0, 0.0], 64.0)],
        vec![
            ([700.0, 20.0, -300.0], 1024.0),
            ([-1500.0, 0.0, 10.0], 64.0),
        ],
        vec![([2400.0, 0.0, 30.0], 300.0)],
    ] {
        let near = grid.near(&areas, |_| true);
        for (at, unit) in units.iter().enumerate() {
            let reached = areas.iter().any(|(c, r)| unit.reach(*c) <= *r);
            assert!(
                !reached || near.contains(&at),
                "unit {at} in reach of {areas:?}"
            );
        }
    }

    // And the other way about: one left out is surely within the radius.
    for (foci, radius) in [
        (vec![[0.0, 0.0, 0.0]], 1024.0),
        (vec![[700.0, 20.0, -300.0], [-1500.0, 0.0, 10.0]], 700.0),
        (vec![[2400.0, 0.0, 30.0]], 64.0),
    ] {
        let edge = grid.beyond(&foci, radius, |_| true);
        let stays = |unit: &Unit| foci.iter().any(|f| unit.reach(*f) <= radius);
        for (at, unit) in units.iter().enumerate() {
            assert!(
                stays(unit) || edge.contains(&at),
                "unit {at} is past {radius} of {foci:?}"
            );
        }
        let measured = units.iter().enumerate().filter(|(at, _)| edge.contains(at));
        assert!(radius < 100.0 || measured.count() < units.len());
    }
}

fn unit(at: [f32; 3]) -> Unit {
    Unit {
        root: Ref::new(1),
        kind: Kind::Spatial,
        boxes: vec![(at, [1.0, 1.0, 1.0])],
    }
}

#[test]
fn reach_counts_whole_cubes_on_the_furthest_axis() {
    let focus = [-3.0, 3.0, -2.0];
    // P64's box touches the focus's cube column; P72's doesn't.
    assert!(unit([64.0, 5.0, 0.0]).reach(focus) <= 64.0);
    assert!(unit([72.0, 5.0, 0.0]).reach(focus) > 64.0);
    // N128's box reaches into the cube 61 studs away.
    assert!(unit([-128.0, 5.0, 0.0]).reach(focus) <= 64.0);
    // On the diagonal it's the furthest axis that counts.
    let at_zero = [0.0, 8.0, 0.0];
    assert_eq!(unit([1086.0, 5.0, 1086.0]).reach(at_zero), 1024.0);
    assert_eq!(unit([1088.0, 5.0, 0.0]).reach(at_zero), 1024.0);
    assert!(unit([1152.0, 5.0, 0.0]).reach(at_zero) > 1024.0);
}
