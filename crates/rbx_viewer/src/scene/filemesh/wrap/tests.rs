use super::*;

fn mesh(points: &[[f32; 3]]) -> Arc<rbx_mesh::SkinnedMesh> {
    Arc::new(rbx_mesh::SkinnedMesh::from(rbx_mesh::Mesh {
        version: (4, 1),
        vertices: points
            .iter()
            .map(|&position| rbx_mesh::Vertex {
                position,
                normal: [0.0, 0.0, 1.0],
                uv: [0.0; 2],
                color: [255; 4],
            })
            .collect(),
        indices: Vec::new(),
        lods: Vec::new(),
        bounds: rbx_mesh::Aabb {
            min: [-1.0; 3],
            max: [1.0; 3],
        },
    }))
}

fn id(n: u64) -> AssetRef {
    AssetRef::Id(n)
}

fn wrap(order: f32) -> Wrap {
    Wrap {
        reference: id(1),
        origin: Mat4::IDENTITY,
        outer: None,
        order,
        reskin: false,
        bind: None,
        targets: vec![Target {
            cage: id(2),
            origin: Mat4::IDENTITY,
            mesh: id(3),
            fit: Fit::Part {
                cframe: Mat4::IDENTITY,
                size: Vec3::ONE,
                initial_size: Some(Vec3::ONE),
            },
            part: "UpperTorso".into(),
            referent: Ref::new(5),
            hsr: None,
        }],
        hsr: None,
        character: Ref::new(0),
    }
}

fn meshes(body: &[[f32; 3]]) -> HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>> {
    let reference = [[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 2.0, 0.0]];
    HashMap::from([
        (id(1), mesh(&reference)),
        (id(2), mesh(body)),
        (id(3), mesh(&[])),
    ])
}

fn moved(order: f32, body: &[[f32; 3]]) -> Vec3 {
    let garment = mesh(&[[0.5, 1.0, 0.0]]);
    let out = deform(&wrap(order), Mat4::IDENTITY, &garment, &meshes(body)).unwrap();
    Vec3::from(out.vertices[0].position)
}

#[test]
fn a_body_the_reference_fits_leaves_the_garment_where_it_is() {
    let at = moved(-1.0, &[[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 2.0, 0.0]]);
    assert!(at.distance(Vec3::new(0.5, 1.0, 0.0)) < 1e-5, "{at}");
}

#[test]
fn a_wider_body_carries_the_garment_out_with_it() {
    let at = moved(-1.0, &[[0.4, 0.0, 0.0], [0.4, 1.0, 0.0], [0.4, 2.0, 0.0]]);
    assert!(at.distance(Vec3::new(0.9, 1.0, 0.0)) < 1e-5, "{at}");
}

#[test]
fn a_higher_order_sits_further_out() {
    let body = [[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 2.0, 0.0]];
    assert!(moved(2.0, &body).z > moved(0.0, &body).z);
}

#[test]
fn without_its_cages_the_garment_is_left_alone() {
    let garment = mesh(&[[0.0; 3]]);
    assert!(deform(&wrap(0.0), Mat4::IDENTITY, &garment, &HashMap::new()).is_none());
}

/// The meshes a jacket worn on a one-part rig asks for, with its cages saved
/// under `cage` (the body's) and `reference` (the jacket's).
fn worn_garment_wants(cage: &str, reference: &str) -> Vec<AssetRef> {
    use rbx_dom::{CFrameData, Instance, Vector3Data};
    let mut dom = WeakDom::new();
    let add =
        |dom: &mut WeakDom, n: u32, class: &str, parent: Option<Ref>, props: &[(&str, Variant)]| {
            let referent = Ref::new(n);
            let mut instance = Instance::new(referent, class, class);
            for (key, value) in props {
                instance
                    .properties_mut()
                    .insert((*key).into(), value.clone());
            }
            dom.insert(instance);
            dom.set_parent(referent, parent);
            referent
        };
    let at = Variant::CFrame(CFrameData {
        position: Vector3Data {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    });
    let size = Variant::Vector3(Vector3Data {
        x: 1.0,
        y: 1.0,
        z: 1.0,
    });
    let content = |n: u64| Variant::String(format!("rbxassetid://{n}"));
    let mesh_part = |id: u64| {
        [
            ("MeshId", content(id)),
            ("size", size.clone()),
            ("CFrame", at.clone()),
        ]
    };
    let workspace = add(&mut dom, 1, "Workspace", None, &[]);
    let rig = add(&mut dom, 2, "Model", Some(workspace), &[]);
    let torso = add(&mut dom, 3, "MeshPart", Some(rig), &mesh_part(10));
    add(
        &mut dom,
        4,
        "WrapTarget",
        Some(torso),
        &[(cage, content(11))],
    );
    let jacket = add(&mut dom, 5, "Accessory", Some(rig), &[]);
    let handle = add(&mut dom, 6, "MeshPart", Some(jacket), &mesh_part(20));
    add(
        &mut dom,
        7,
        "WrapLayer",
        Some(handle),
        &[(reference, content(21))],
    );

    let database = ReflectionDatabase::embedded();
    let wrap = of(&dom, &database, handle).unwrap();
    wrap.meshes().cloned().collect()
}

#[test]
fn a_worn_layered_garment_asks_for_its_cages() {
    assert_eq!(
        worn_garment_wants("CageMeshId", "ReferenceMeshId"),
        vec![id(21), id(11), id(10)]
    );
}

#[test]
fn cages_saved_as_content_properties_are_read_too() {
    assert_eq!(
        worn_garment_wants("CageMeshContent", "ReferenceMeshContent"),
        vec![id(21), id(11), id(10)]
    );
}

#[test]
fn a_reference_standing_off_the_body_is_slid_onto_it_first() {
    // Uneven rungs, so no other vertex is a nearer match across the gap.
    let rungs: Vec<[f32; 3]> = (0..12)
        .flat_map(|i| {
            let y = (i * i) as f32 * 0.05;
            [[-0.3, y, 0.0], [0.3, y, 0.1]]
        })
        .collect();
    let lifted: Vec<[f32; 3]> = rungs.iter().map(|p| [p[0], p[1] + 0.8, p[2]]).collect();
    let meshes = HashMap::from([
        (id(1), mesh(&rungs)),
        (id(2), mesh(&lifted)),
        (id(3), mesh(&[])),
    ]);
    let garment = mesh(&[[0.0, 2.0, 0.05], [0.0, 3.0, 0.05]]);
    let out = deform(&wrap(-1.0), Mat4::IDENTITY, &garment, &meshes).unwrap();
    for (before, after) in garment.vertices.iter().zip(&out.vertices) {
        let moved = Vec3::from(after.position) - Vec3::from(before.position);
        assert!(moved.distance(Vec3::new(0.0, 0.8, 0.0)) < 0.02, "{moved}");
    }
}

#[test]
fn bind_offset_turns_the_garment_about_the_root_part() {
    use rbx_dom::{CFrameData, Instance, Vector3Data};
    let cframe = |y: f32, rotation: [f32; 9]| {
        Variant::CFrame(CFrameData {
            position: Vector3Data { x: 0.0, y, z: 0.0 },
            rotation,
        })
    };
    let identity = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    // A quarter turn about Z: X goes to Y.
    let quarter = [0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    let mut dom = WeakDom::new();
    let mut add =
        |n: u32, class: &str, name: &str, parent: Option<Ref>, props: Vec<(&str, Variant)>| {
            let mut instance = Instance::new(Ref::new(n), class, name);
            for (key, value) in props {
                instance.properties_mut().insert(key.into(), value);
            }
            dom.insert(instance);
            dom.set_parent(Ref::new(n), parent);
            Ref::new(n)
        };
    let content = |n: u64| Variant::String(format!("rbxassetid://{n}"));
    let size = Variant::Vector3(Vector3Data {
        x: 1.0,
        y: 1.0,
        z: 1.0,
    });
    let rig = add(1, "Model", "Rig", None, vec![]);
    add(
        2,
        "Part",
        "HumanoidRootPart",
        Some(rig),
        vec![("CFrame", cframe(5.0, identity))],
    );
    let torso = add(
        3,
        "MeshPart",
        "UpperTorso",
        Some(rig),
        vec![
            ("MeshId", content(10)),
            ("size", size.clone()),
            ("CFrame", cframe(6.0, identity)),
        ],
    );
    add(
        4,
        "WrapTarget",
        "WrapTarget",
        Some(torso),
        vec![("CageMeshId", content(11))],
    );
    let jacket = add(5, "Accessory", "Jacket", Some(rig), vec![]);
    let handle = add(
        6,
        "MeshPart",
        "Handle",
        Some(jacket),
        vec![
            ("MeshId", content(20)),
            ("size", size),
            ("CFrame", cframe(6.0, identity)),
        ],
    );
    add(
        7,
        "WrapLayer",
        "WrapLayer",
        Some(handle),
        vec![
            ("ReferenceMeshId", content(21)),
            ("BindOffset", cframe(0.0, quarter)),
        ],
    );

    let wrap = of(&dom, &ReflectionDatabase::embedded(), handle).unwrap();
    let bind = wrap
        .bind
        .expect("a BindOffset that is not the identity")
        .world();
    // The root part stays put; a point a stud to its side swings above it.
    assert!(
        bind.transform_point3(Vec3::new(0.0, 5.0, 0.0))
            .distance(Vec3::new(0.0, 5.0, 0.0))
            < 1e-5
    );
    let swung = bind.transform_point3(Vec3::new(1.0, 5.0, 0.0));
    assert!(swung.distance(Vec3::new(0.0, 6.0, 0.0)) < 1e-5, "{swung}");
    // The garment moves with it, in its own mesh space.
    let moved = rebound(&mesh(&[[1.0, 5.0, 0.0]]).mesh, bind);
    assert!(Vec3::from(moved.vertices[0].position).distance(Vec3::new(0.0, 6.0, 0.0)) < 1e-5);
}

/// A dynamic head of three vertices up the Y axis: the chin on the face
/// bone `jaw`, the crown on `skull`, which the face leaves alone, and the
/// neck on `UpperTorso`, the part below.
fn dynamic_head() -> Arc<rbx_mesh::SkinnedMesh> {
    use rbx_mesh::{Bone, Envelope, Facs, Skin, Subset};
    let bone = |name: &str| Bone {
        name: name.into(),
        parent: None,
        lod_parent: None,
        culling: 0.0,
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        position: [0.0; 3],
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
            vec![bone("skull"), bone("jaw"), bone("UpperTorso")],
            vec![Subset {
                faces: 0..0,
                vertices: 0..3,
                bones: vec![0, 1, 2],
            }],
            vec![envelope(1), envelope(0), envelope(2)],
        )
    };
    let points = [[0.0, 4.0, 0.0], [0.0, 5.0, 0.0], [0.0, 3.0, 0.0]];
    Arc::new(rbx_mesh::SkinnedMesh {
        mesh: mesh(&points).mesh.clone(),
        skin: Some(skin),
    })
}

/// A wrap over a torso (cage 2, mesh 3) and a dynamic head (cage 4, mesh
/// 5), with their meshes.
fn worn_on_a_face() -> (Wrap, HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>) {
    let mut wrap = wrap(0.0);
    let head = Target {
        cage: id(4),
        mesh: id(5),
        part: "Head".into(),
        referent: Ref::new(6),
        ..wrap.targets[0].clone()
    };
    wrap.targets.push(head);
    let meshes = HashMap::from([
        (id(2), mesh(&[[0.0, 0.0, 0.0], [0.0, 1.0, 0.0]])),
        (id(3), mesh(&[])),
        (
            id(4),
            mesh(&[[0.0, 3.0, 0.0], [0.0, 4.0, 0.0], [0.0, 5.0, 0.0]]),
        ),
        (id(5), dynamic_head()),
    ]);
    (wrap, meshes)
}

#[test]
fn a_garment_on_a_dynamic_head_is_lent_its_face_bones() {
    let (wrap, meshes) = worn_on_a_face();
    // Over the torso, the neck, the chin and the crown.
    let garment = mesh(&[
        [0.1, 0.5, 0.0],
        [0.1, 3.0, 0.0],
        [0.1, 4.0, 0.0],
        [0.1, 5.0, 0.0],
    ]);
    let skin = lent_skin(&wrap, Mat4::IDENTITY, &garment, &meshes).unwrap();
    let names: Vec<&str> = skin.bones.iter().map(|bone| bone.name.as_str()).collect();
    assert_eq!(names, ["UpperTorso", "Head", "jaw"]);
    let heaviest = |vertex: usize| {
        let (bone, weight) = skin.influences[vertex]
            .iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        assert!(weight > 0.9, "vertex {vertex}: {weight} on {bone}");
        names[usize::from(bone)]
    };
    assert_eq!(heaviest(0), "UpperTorso");
    // The head's own neck follows the torso: so does the garment there.
    assert_eq!(heaviest(1), "UpperTorso");
    assert_eq!(heaviest(2), "jaw");
    // A bone the face leaves alone is the head itself.
    assert_eq!(heaviest(3), "Head");
    for influence in &skin.influences {
        let total: f32 = influence.weights.iter().sum();
        assert!((total - 1.0).abs() < 1e-5, "{total}");
    }
}

#[test]
fn a_plain_head_lends_no_face_bones() {
    let (wrap, mut meshes) = worn_on_a_face();
    meshes.insert(id(5), mesh(&[[0.0, 4.0, 0.0]]));
    let garment = mesh(&[[0.1, 4.0, 0.0]]);
    let skin = lent_skin(&wrap, Mat4::IDENTITY, &garment, &meshes).unwrap();
    let names: Vec<&str> = skin.bones.iter().map(|bone| bone.name.as_str()).collect();
    assert_eq!(names, ["UpperTorso", "Head"]);
    assert_eq!(skin.influences[0].bones[0], 1);
    assert!(wrap.head(&meshes).is_none());
}

#[test]
fn a_skin_naming_only_face_bones_is_the_garments_own() {
    let (wrap, meshes) = worn_on_a_face();
    let named = |name: &str| rbx_mesh::Skin {
        bones: vec![lent_bone(name)],
        subsets: Vec::new(),
        envelopes: Vec::new(),
        influences: Vec::new(),
        facs: None,
    };
    assert!(names_the_body(&wrap, &named("jaw"), &meshes));
    assert!(names_the_body(&wrap, &named("Head"), &meshes));
    assert!(
        !names_the_body(&wrap, &named("skull"), &meshes),
        "a bone the face leaves alone binds to nothing"
    );
}
