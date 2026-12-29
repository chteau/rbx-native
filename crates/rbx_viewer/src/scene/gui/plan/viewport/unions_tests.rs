//! Unions in a `ViewportFrame`: drawn as what they carve to, out of the
//! booleans the workspace's use, and followed where a game moves them.

use std::collections::HashMap;
use std::sync::Arc;

use glam::Vec3;
use rbx_assets::AssetRef;
use rbx_dom::{CFrameData, Ref, Variant, Vector3Data, WeakDom};
use rbx_reflection::ReflectionDatabase;

use crate::scene::union::tests_support::{asset_bytes, fallback_leaves, inline_bytes, Leaf};
use crate::scene::{GuiViewport, Scene, UnionEvaluations};

/// Its mesh only in `SolidMeshHolder`, as current Studio saves a union.
const SOLID_MESH: &[u8] =
    include_bytes!("../../../../../../../assets/tests/csg/BallMinusCylinder.solidmesh");

fn shared(raw: Vec<u8>) -> Variant {
    Variant::Unknown {
        type_id: 0x1c,
        raw: raw.into(),
    }
}

fn notched() -> Vec<Leaf> {
    vec![
        Leaf::additive(Vec3::ZERO, 2.0),
        Leaf::negation(Vec3::splat(1.0), 1.0),
    ]
}

/// A quarter turn about Y, at `x`.
fn turned(x: f32) -> Variant {
    Variant::CFrame(CFrameData {
        position: Vector3Data { x, y: 2.0, z: 3.0 },
        rotation: [0.0, 0.0, 1.0, 0.0, 1.0, 0.0, -1.0, 0.0, 0.0],
    })
}

fn union(dom: &mut WeakDom, parent: Ref, geometry: &[(&str, Variant)]) -> Ref {
    let union = dom.new_instance("UnionOperation", "Union", Some(parent));
    let cube = |side: f32| {
        Variant::Vector3(Vector3Data {
            x: side,
            y: side,
            z: side,
        })
    };
    let cframe = Variant::CFrame(CFrameData {
        position: Vector3Data {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    });
    let placed = [
        ("size", cube(4.0)),
        ("InitialSize", cube(2.0)),
        ("CFrame", cframe),
    ];
    for (name, value) in placed.iter().chain(geometry) {
        dom.set_property(union, name, value.clone()).unwrap();
    }
    union
}

/// `Workspace` and two empty `ViewportFrame`s.
fn place() -> (WeakDom, Ref, [Ref; 2]) {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let gui = dom.new_instance("ScreenGui", "ScreenGui", None);
    let frames = [(); 2].map(|()| dom.new_instance("ViewportFrame", "Frame", Some(gui)));
    (dom, workspace, frames)
}

fn frames(scene: &mut Scene) -> Vec<GuiViewport> {
    let mut frames = Vec::new();
    scene.each_viewport(&mut |viewport| frames.push(viewport.clone()));
    frames
}

fn none() -> HashMap<AssetRef, Vec<u8>> {
    HashMap::new()
}

#[test]
fn a_union_saved_with_its_mesh_alone_draws_that_mesh() {
    let database = ReflectionDatabase::embedded();
    let (mut dom, _, [frame, _]) = place();
    let saved = [
        ("ChildData2", shared(Vec::new())),
        ("SolidMeshHolder", shared(SOLID_MESH.to_vec())),
    ];
    let union = union(&mut dom, frame, &saved);
    let mut scene = Scene::from_dom(&dom, &database).unwrap();
    // Its box, until it is read.
    assert!(frames(&mut scene)[0].parts[0].is_drawn());

    scene.resolve_viewport_unions(&none(), &mut UnionEvaluations::default());

    let drawn = &frames(&mut scene)[0];
    assert!(!drawn.parts[0].is_drawn(), "the box gave way");
    let resolved = drawn.resolved();
    assert_eq!(resolved.instances.len(), 1);
    assert_eq!(resolved.instances[0].referent, union);
    let mesh = &resolved.meshes[&resolved.instances[0].mesh];
    assert_eq!(mesh.indices.len(), 560 * 3);
}

#[test]
fn one_union_in_frames_and_the_world_is_carved_once() {
    let database = ReflectionDatabase::embedded();
    let (mut dom, workspace, [one, two]) = place();
    let tree = || shared(inline_bytes(&notched()));
    let red = Variant::Color3uint8 { r: 255, g: 0, b: 0 };
    union(&mut dom, workspace, &[("ChildData2", tree())]);
    union(&mut dom, one, &[("ChildData2", tree())]);
    let painted = [
        ("ChildData2", tree()),
        ("UsePartColor", Variant::Bool(true)),
        ("Color3uint8", red),
        ("Transparency", Variant::Float32(0.25)),
    ];
    union(&mut dom, two, &painted);
    let mut scene = Scene::from_dom(&dom, &database).unwrap();
    let mut evaluations = UnionEvaluations::default();
    scene.resolve_unions(none(), &mut evaluations);
    scene.resolve_viewport_unions(&none(), &mut evaluations);

    let world = scene.resolved_file_meshes();
    let carved = Arc::clone(&world.meshes[&world.instances[0].mesh]);
    let frames = frames(&mut scene);
    for frame in &frames {
        let resolved = frame.resolved();
        assert_eq!(resolved.instances.len(), 1);
        let mesh = &resolved.meshes[&resolved.instances[0].mesh];
        assert!(Arc::ptr_eq(mesh, &carved));
    }
    let [plain, painted] = [0, 1].map(|at| &frames[at].unions.instances[0]);
    assert!(crate::scene::is_painted_union(&plain.mesh));
    assert!(!crate::scene::is_painted_union(&painted.mesh));
    assert_eq!((painted.color, painted.alpha), ([1.0, 0.0, 0.0], 0.75));
    // Nothing is owed after that, however often the GUI is planned around it.
    assert_eq!(scene.viewport_union_assets(), None);
}

#[test]
fn a_union_behind_an_asset_is_asked_for_and_stays_a_box_until_it_lands() {
    let database = ReflectionDatabase::embedded();
    let (mut dom, _, [frame, _]) = place();
    let id = Variant::String("rbxassetid://77".into());
    union(&mut dom, frame, &[("AssetId", id)]);
    let mut scene = Scene::from_dom(&dom, &database).unwrap();
    let mut evaluations = UnionEvaluations::default();
    assert_eq!(scene.viewport_union_assets(), Some(vec![AssetRef::Id(77)]));

    scene.resolve_viewport_unions(&none(), &mut evaluations);
    let waiting = &frames(&mut scene)[0];
    assert!(waiting.parts[0].is_drawn() && !waiting.has_meshes());

    let landed = HashMap::from([(AssetRef::Id(77), asset_bytes(&notched()))]);
    scene.resolve_viewport_unions(&landed, &mut evaluations);
    let drawn = &frames(&mut scene)[0];
    assert!(!drawn.parts[0].is_drawn() && drawn.has_meshes());
    assert_eq!(scene.viewport_union_assets(), None);
}

/// Carved or drawn as its pieces, a union a game moves is put where a fresh
/// plan would have it, with nothing joined again.
#[test]
fn a_union_moved_in_a_frame_is_drawn_where_it_stands() {
    let database = ReflectionDatabase::embedded();
    for (leaves, pieces) in [(notched(), 0), (fallback_leaves(3), 3)] {
        let (mut dom, _, [frame, _]) = place();
        let tree = shared(inline_bytes(&leaves));
        let union = union(&mut dom, frame, &[("ChildData2", tree)]);
        let mut evaluations = UnionEvaluations::default();
        let mut scene = Scene::from_dom(&dom, &database).unwrap();
        scene.resolve_viewport_unions(&none(), &mut evaluations);
        assert_eq!(frames(&mut scene)[0].parts.len(), 1 + pieces);

        for x in [4.0, 9.0] {
            dom.set_property(union, "CFrame", turned(x)).unwrap();
            let owes = scene.repose_viewport(&dom, &database, frame, &[(frame, union)]);
            assert_eq!(owes, Some(false));
        }
        assert_eq!(scene.viewport_union_assets(), None, "planned once");

        let mut fresh = Scene::from_dom(&dom, &database).unwrap();
        fresh.resolve_viewport_unions(&none(), &mut evaluations);
        let (moved, fresh) = (&frames(&mut scene)[0], &frames(&mut fresh)[0]);
        assert_eq!(moved.unions, fresh.unions);
        assert_eq!(moved.parts.len(), fresh.parts.len());
        for (a, b) in moved.parts.iter().zip(&fresh.parts) {
            assert_eq!(a.id, b.id);
            assert_eq!(a.is_drawn(), b.is_drawn());
            assert!(a.transform.abs_diff_eq(b.transform, 1e-4));
        }
    }
}
