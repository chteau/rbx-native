use std::collections::HashMap;
use std::sync::Arc;

use glam::Vec3;
use rbx_assets::AssetRef;
use rbx_dom::{CFrameData, Instance, Ref, Variant, Vector3Data, WeakDom};
use rbx_mesh::{Bone, Envelope, Facs, Skin, Subset};
use rbx_reflection::ReflectionDatabase;

use crate::scene::filemesh::{plan, resolve, Plan, Resolved};
use crate::scene::material::Catalog;

const HEAD: Ref = Ref::new(2);
const CONTROLS: Ref = Ref::new(3);
const IDENTITY: [f32; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

fn vector3(v: Vec3) -> Variant {
    Variant::Vector3(Vector3Data {
        x: v.x,
        y: v.y,
        z: v.z,
    })
}

/// Two vertices: one on the `jaw` bone, which `JawDrop` lowers half a stud,
/// one on `skull`, which nothing moves.
fn head_mesh() -> rbx_mesh::SkinnedMesh {
    let vertex = |y: f32| rbx_mesh::Vertex {
        position: [0.0, y, 0.0],
        normal: [0.0, 0.0, -1.0],
        uv: [0.0, 0.0],
        color: [255; 4],
    };
    let bone = |name: &str| Bone {
        name: name.to_owned(),
        parent: None,
        lod_parent: None,
        culling: 0.0,
        rotation: IDENTITY,
        position: [0.0, 0.0, 0.0],
    };
    let envelope = |slot| Envelope {
        slots: [slot, 0, 0, 0],
        weights: [255, 0, 0, 0],
    };
    let skin = Skin {
        facs: Some(Facs {
            bones: vec!["jaw".into()],
            controls: vec!["c_JD".into()],
            correctives: Vec::new(),
            position: [vec![0.0], vec![-0.5], vec![0.0]],
            rotation: [vec![0.0], vec![0.0], vec![0.0]],
        }),
        ..Skin::new(
            vec![bone("jaw"), bone("skull")],
            vec![Subset {
                faces: 0..1,
                vertices: 0..2,
                bones: vec![0, 1],
            }],
            vec![envelope(0), envelope(1)],
        )
    };
    rbx_mesh::SkinnedMesh {
        mesh: rbx_mesh::Mesh {
            version: (6, 0),
            bounds: rbx_mesh::Aabb {
                min: [-0.5, -0.5, -0.5],
                max: [0.5, 0.5, 0.5],
            },
            vertices: vec![vertex(-0.5), vertex(0.5)],
            indices: vec![0, 1, 1],
            lods: Vec::new(),
        },
        skin: Some(skin),
    }
}

/// A lone `MeshPart` head straight under `Workspace`, with a
/// `FaceControls` whose `JawDrop` is `jaw`.
fn place(jaw: f32) -> WeakDom {
    let mut dom = WeakDom::new();
    let workspace = Ref::new(1);
    dom.insert(Instance::new(workspace, "Workspace", "Workspace"));
    dom.set_parent(workspace, None);
    let mut head = Instance::new(HEAD, "MeshPart", "Head");
    let properties = head.properties_mut();
    properties.insert("MeshId".into(), Variant::String("rbxassetid://9".into()));
    properties.insert("size".into(), vector3(Vec3::ONE));
    properties.insert("InitialSize".into(), vector3(Vec3::ONE));
    properties.insert(
        "CFrame".into(),
        Variant::CFrame(CFrameData {
            position: Vector3Data {
                x: 0.0,
                y: 3.0,
                z: 0.0,
            },
            rotation: IDENTITY,
        }),
    );
    dom.insert(head);
    dom.set_parent(HEAD, Some(workspace));
    dom.insert(Instance::new(CONTROLS, "FaceControls", "FaceControls"));
    dom.set_parent(CONTROLS, Some(HEAD));
    set_jaw(&mut dom, jaw);
    dom
}

fn set_jaw(dom: &mut WeakDom, value: f32) {
    dom.get_mut(CONTROLS)
        .unwrap()
        .properties_mut()
        .insert("JawDrop".into(), Variant::Float32(value));
}

fn resolved(dom: &WeakDom) -> (Plan, Resolved) {
    let database = ReflectionDatabase::embedded();
    let plan = plan(dom, &database, &mut Catalog::new(dom, &database));
    let meshes = HashMap::from([(AssetRef::Id(9), Arc::new(head_mesh()))]);
    let resolved = resolve(&plan, meshes, HashMap::new()).0;
    (plan, resolved)
}

fn jaw_y(mesh: &rbx_mesh::Mesh) -> f32 {
    mesh.vertices[0].position[1]
}

#[test]
fn a_lone_dynamic_head_opens_its_jaw_from_face_controls() {
    let dom = place(1.0);
    let (plan, mut resolved) = resolved(&dom);
    let rig = resolved.rigs.get_mut(&HEAD).expect("rigged for its face");
    let posed = rig.pose(&plan.poses).expect("posed by JawDrop");
    assert!((jaw_y(&posed) - -1.0).abs() < 1e-5, "{}", jaw_y(&posed));
    assert_eq!(posed.vertices[1].position, [0.0, 0.5, 0.0]);
}

#[test]
fn writing_or_removing_face_controls_reposes_the_head() {
    let mut dom = place(0.5);
    let (mut plan, mut resolved) = resolved(&dom);
    let rig = resolved.rigs.get_mut(&HEAD).unwrap();
    assert!((jaw_y(&rig.pose(&plan.poses).unwrap()) - -0.75).abs() < 1e-5);

    set_jaw(&mut dom, 0.5);
    assert!(!plan.poses.face(&dom, HEAD), "the same value is no change");

    set_jaw(&mut dom, 0.0);
    assert!(plan.poses.face(&dom, HEAD));
    assert!(plan.poses.take_dirty());
    let rig = resolved.rigs.get_mut(&HEAD).unwrap();
    assert_eq!(jaw_y(&rig.pose(&plan.poses).unwrap()), -0.5, "back at rest");

    set_jaw(&mut dom, 1.0);
    assert!(plan.poses.face(&dom, HEAD));
    dom.remove(CONTROLS);
    assert!(plan.poses.face(&dom, HEAD), "taken away, the face rests");
    assert!(plan.poses.face_of(HEAD).is_empty());
}

const RIG: Ref = Ref::new(10);
const HANDLE: Ref = Ref::new(12);
const LAYER: Ref = Ref::new(13);
/// 90° about +Z, row-major: +X goes to +Y.
const QUARTER_Z: [f32; 9] = [0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

fn points(points: &[[f32; 3]]) -> rbx_mesh::SkinnedMesh {
    let mut mesh = head_mesh();
    mesh.skin = None;
    mesh.mesh.indices.clear();
    mesh.mesh.vertices = points
        .iter()
        .map(|&position| rbx_mesh::Vertex {
            position,
            ..mesh.mesh.vertices[0]
        })
        .collect();
    mesh
}

/// [`place`]'s head, twice its mesh's size, in a rig, wearing a beard: a
/// layered garment of two vertices a tenth of a stud in front of the
/// head's own two (the chin at world `(0, 2, 0)`, the crown at `(0, 4, 0)`),
/// its handle a stud in front of the head, its cages fitting the head as
/// it is.
fn bearded(jaw: f32) -> WeakDom {
    let mut dom = place(jaw);
    let workspace = dom.parent(HEAD).unwrap();
    let mut add = |referent: Ref, class: &str, parent: Ref, props: Vec<(&str, Variant)>| {
        let mut instance = Instance::new(referent, class, class);
        for (key, value) in props {
            instance.properties_mut().insert(key.into(), value);
        }
        dom.insert(instance);
        dom.set_parent(referent, Some(parent));
    };
    let asset = |id: u32| Variant::String(format!("rbxassetid://{id}"));
    add(RIG, "Model", workspace, Vec::new());
    add(
        Ref::new(11),
        "WrapTarget",
        HEAD,
        vec![("CageMeshId", asset(31))],
    );
    add(Ref::new(14), "Accessory", RIG, Vec::new());
    add(
        HANDLE,
        "MeshPart",
        Ref::new(14),
        vec![
            ("MeshId", asset(32)),
            ("size", vector3(Vec3::ONE)),
            ("InitialSize", vector3(Vec3::ONE)),
            (
                "CFrame",
                Variant::CFrame(CFrameData {
                    position: Vector3Data {
                        x: 0.0,
                        y: 3.0,
                        z: -1.0,
                    },
                    rotation: IDENTITY,
                }),
            ),
        ],
    );
    add(
        LAYER,
        "WrapLayer",
        HANDLE,
        vec![("ReferenceMeshId", asset(33))],
    );
    dom.set_parent(HEAD, Some(RIG));
    dom.get_mut(HEAD)
        .unwrap()
        .properties_mut()
        .insert("size".into(), vector3(Vec3::splat(2.0)));
    dom
}

/// [`bearded`] resolved, the beard's mesh being `beard` (or two bare
/// vertices).
fn worn(dom: &WeakDom, beard: Option<rbx_mesh::SkinnedMesh>) -> (Plan, Resolved) {
    let database = ReflectionDatabase::embedded();
    let plan = plan(dom, &database, &mut Catalog::new(dom, &database));
    let rest = [[0.0, -1.0, 0.9], [0.0, 1.0, 0.9]];
    let meshes = HashMap::from([
        (AssetRef::Id(9), Arc::new(head_mesh())),
        (
            AssetRef::Id(31),
            Arc::new(points(&[[0.0, -0.5, 0.0], [0.0, 0.5, 0.0]])),
        ),
        (
            AssetRef::Id(32),
            Arc::new(beard.unwrap_or_else(|| points(&rest))),
        ),
        (
            AssetRef::Id(33),
            Arc::new(points(&[[0.0, -1.0, 1.0], [0.0, 1.0, 1.0]])),
        ),
    ]);
    let resolved = resolve(&plan, meshes, HashMap::new()).0;
    (plan, resolved)
}

fn at(mesh: &rbx_mesh::Mesh, vertex: usize) -> Vec3 {
    Vec3::from(mesh.vertices[vertex].position)
}

/// The beard hangs 0.9 in front of its handle, less the lift its `Order`
/// gives it; a lent weight is all but whole (the far vertex keeps a few
/// thousandths).
fn assert_near(actual: Vec3, expected: Vec3) {
    assert!(
        actual.abs_diff_eq(expected, 5e-3),
        "{actual} is not {expected}"
    );
}

#[test]
fn a_garment_on_a_dynamic_head_follows_its_face() {
    let mut dom = bearded(0.0);
    let (mut plan, mut resolved) = worn(&dom, None);
    let rig = resolved.rigs.get_mut(&HANDLE).expect("the beard is rigged");
    let names: Vec<&str> = (rig.source().skin.as_ref().unwrap().bones.iter())
        .map(|bone| bone.name.as_str())
        .collect();
    assert_eq!(names, ["Head", "jaw"], "the head lent its face bone");
    assert!(
        rig.pose(&plan.poses).is_none(),
        "at rest it stays as fitted"
    );

    // The jaw drops half a native stud, a whole one on a head twice the
    // size: the chin of the beard goes down with it, in the beard's space.
    set_jaw(&mut dom, 1.0);
    assert!(plan.poses.face(&dom, HEAD));
    let posed = rig.pose(&plan.poses).expect("the face moved the beard");
    assert_near(at(&posed, 0), Vec3::new(0.0, -2.0, 0.9));
    assert_near(at(&posed, 1), Vec3::new(0.0, 1.0, 0.9));

    // The head turns a quarter about its centre: the open jaw turns with it.
    dom.get_mut(HEAD).unwrap().properties_mut().insert(
        "CFrame".into(),
        Variant::CFrame(CFrameData {
            position: Vector3Data {
                x: 0.0,
                y: 3.0,
                z: 0.0,
            },
            rotation: QUARTER_Z,
        }),
    );
    plan.poses.track(&dom, HEAD);
    let posed = rig.pose(&plan.poses).expect("the head turned");
    assert_near(at(&posed, 0), Vec3::new(2.0, 0.0, 0.9));
    assert_near(at(&posed, 1), Vec3::new(-1.0, 0.0, 0.9));

    set_jaw(&mut dom, 0.0);
    assert!(plan.poses.face(&dom, HEAD));
    let posed = rig.pose(&plan.poses).expect("the jaw closed");
    assert_near(at(&posed, 0), Vec3::new(1.0, 0.0, 0.9));
}

#[test]
fn a_place_opened_mid_expression_wears_the_garment_on_the_open_jaw() {
    let dom = bearded(0.5);
    let (plan, mut resolved) = worn(&dom, None);
    let rig = resolved.rigs.get_mut(&HANDLE).unwrap();
    let posed = rig.pose(&plan.poses).expect("posed as it opens");
    assert_near(at(&posed, 0), Vec3::new(0.0, -1.5, 0.9));
}

/// The beard with a skin of its own: the chin on `chin`, the crown on
/// `Head`.
fn skinned_beard(chin: &str) -> rbx_mesh::SkinnedMesh {
    let mut beard = points(&[[0.0, -1.0, 0.9], [0.0, 1.0, 0.9]]);
    let mut skin = head_mesh().skin.unwrap();
    skin.facs = None;
    skin.bones[0].name = chin.into();
    skin.bones[0].parent = Some(1);
    skin.bones[1].name = "Head".into();
    beard.skin = Some(skin);
    beard
}

#[test]
fn a_garment_skinned_to_a_face_bone_follows_it_through_its_own_skin() {
    let mut dom = bearded(0.0);
    let (mut plan, mut resolved) = worn(&dom, Some(skinned_beard("jaw")));
    let rig = resolved.rigs.get_mut(&HANDLE).unwrap();
    let skin = rig.source().skin.as_ref().unwrap();
    assert_eq!(skin.bones[0].name, "jaw");
    assert_eq!(skin.bones.len(), 2, "its own skin, not a lent one");
    set_jaw(&mut dom, 1.0);
    plan.poses.face(&dom, HEAD);
    let posed = rig.pose(&plan.poses).expect("the face moved the beard");
    assert_near(at(&posed, 0), Vec3::new(0.0, -2.0, 0.9));
    assert_near(at(&posed, 1), Vec3::new(0.0, 1.0, 0.9));
}

/// Catalog brows and hair come skinned to `Head`, or to face bones of
/// another head's naming: what they give the head follows this one's face.
#[test]
fn a_garment_skinned_to_the_head_alone_follows_the_face_under_it() {
    let mut dom = bearded(0.0);
    let (mut plan, mut resolved) = worn(&dom, Some(skinned_beard("SomeOtherJaw")));
    set_jaw(&mut dom, 1.0);
    plan.poses.face(&dom, HEAD);
    let rig = resolved.rigs.get_mut(&HANDLE).unwrap();
    let names: Vec<&str> = (rig.source().skin.as_ref().unwrap().bones.iter())
        .map(|bone| bone.name.as_str())
        .collect();
    assert_eq!(names, ["SomeOtherJaw", "Head", "jaw"]);
    let posed = rig.pose(&plan.poses).expect("the face moved the beard");
    assert_near(at(&posed, 0), Vec3::new(0.0, -2.0, 0.9));
    assert_near(at(&posed, 1), Vec3::new(0.0, 1.0, 0.9));
}

/// `Enum.WrapLayerAutoSkin.EnabledOverride`: the body's skin replaces the
/// garment's own, face bones included.
#[test]
fn auto_skin_override_lends_the_heads_skin() {
    let mut dom = bearded(0.0);
    dom.get_mut(LAYER)
        .unwrap()
        .properties_mut()
        .insert("AutoSkin".into(), Variant::Enum(2));
    let (mut plan, mut resolved) = worn(&dom, Some(skinned_beard("SomeOtherJaw")));
    set_jaw(&mut dom, 1.0);
    plan.poses.face(&dom, HEAD);
    let rig = resolved.rigs.get_mut(&HANDLE).unwrap();
    let names: Vec<&str> = (rig.source().skin.as_ref().unwrap().bones.iter())
        .map(|bone| bone.name.as_str())
        .collect();
    assert_eq!(names, ["Head", "jaw"]);
    let posed = rig.pose(&plan.poses).expect("the face moved the beard");
    assert_near(at(&posed, 0), Vec3::new(0.0, -2.0, 0.9));
}
