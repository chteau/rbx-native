use super::*;
use crate::hash::FastSet;
use crate::scene::material::Kind;
use rbx_dom::{CFrameData, Instance, Vector3Data};
use std::collections::HashMap;

const IDENTITY_ROTATION: [f32; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

fn database() -> ReflectionDatabase {
    ReflectionDatabase::embedded()
}

/// Every entry carries a material slot; these fixtures are about geometry, so
/// they hand the planner a throwaway catalog and ignore what it fills in.
fn planned(dom: &WeakDom) -> Plan {
    let database = database();
    plan(dom, &database, &mut Catalog::new(dom, &database))
}

fn cframe_at(x: f32, y: f32, z: f32) -> Variant {
    Variant::CFrame(CFrameData {
        position: Vector3Data { x, y, z },
        rotation: IDENTITY_ROTATION,
    })
}

fn vector3_variant(x: f32, y: f32, z: f32) -> Variant {
    Variant::Vector3(Vector3Data { x, y, z })
}

fn fake_mesh(bounds_size: [f32; 3]) -> rbx_mesh::SkinnedMesh {
    let half: Vec3 = Vec3::from(bounds_size) / 2.0;
    rbx_mesh::SkinnedMesh::from(rbx_mesh::Mesh {
        version: (4, 1),
        vertices: Vec::new(),
        indices: Vec::new(),
        lods: Vec::new(),
        bounds: rbx_mesh::Aabb {
            min: (-half).to_array(),
            max: half.to_array(),
        },
    })
}

#[test]
fn a_mesh_part_reads_mesh_id_as_a_plain_string() {
    let mut dom = WeakDom::new();
    let workspace = Ref::new(9000);
    dom.insert(Instance::new(workspace, "Workspace", "Workspace"));
    dom.set_parent(workspace, None);
    let referent = Ref::new(1);
    let mut instance = Instance::new(referent, "MeshPart", "Rock");
    let properties = instance.properties_mut();
    properties.insert(
        "MeshId".into(),
        Variant::String("rbxassetid://42".to_string()),
    );
    properties.insert("size".into(), vector3_variant(10.0, 10.0, 10.0));
    properties.insert("CFrame".into(), cframe_at(0.0, 0.0, 0.0));
    dom.insert(instance);
    dom.set_parent(referent, Some(workspace));

    let plan = planned(&dom);

    assert_eq!(plan.entries.len(), 1);
    assert_eq!(plan.entries[0].mesh, AssetRef::Id(42));
    assert_eq!(plan.mesh_refs(), vec![AssetRef::Id(42)]);
}

#[test]
fn a_mesh_part_reads_mesh_id_wrapped_in_content() {
    let mut dom = WeakDom::new();
    let workspace = Ref::new(9000);
    dom.insert(Instance::new(workspace, "Workspace", "Workspace"));
    dom.set_parent(workspace, None);
    let referent = Ref::new(1);
    let mut instance = Instance::new(referent, "MeshPart", "Rock");
    let properties = instance.properties_mut();
    properties.insert(
        "MeshId".into(),
        Variant::Content(rbx_dom::Content::Uri("rbxassetid://99".to_string())),
    );
    properties.insert("size".into(), vector3_variant(10.0, 10.0, 10.0));
    properties.insert("CFrame".into(), cframe_at(0.0, 0.0, 0.0));
    dom.insert(instance);
    dom.set_parent(referent, Some(workspace));

    let plan = planned(&dom);

    assert_eq!(plan.entries[0].mesh, AssetRef::Id(99));
}

#[test]
fn a_mesh_part_with_an_empty_mesh_id_reads_mesh_content() {
    let mut dom = WeakDom::new();
    let workspace = Ref::new(9000);
    dom.insert(Instance::new(workspace, "Workspace", "Workspace"));
    dom.set_parent(workspace, None);
    let referent = Ref::new(1);
    let mut instance = Instance::new(referent, "MeshPart", "Barrel");
    let properties = instance.properties_mut();
    properties.insert("MeshId".into(), Variant::String(String::new()));
    properties.insert(
        "MeshContent".into(),
        Variant::Content(rbx_dom::Content::Uri("rbxassetid://77".to_string())),
    );
    properties.insert("size".into(), vector3_variant(2.0, 3.0, 2.0));
    properties.insert("CFrame".into(), cframe_at(0.0, 0.0, 0.0));
    dom.insert(instance);
    dom.set_parent(referent, Some(workspace));

    let plan = planned(&dom);

    assert_eq!(plan.entries[0].mesh, AssetRef::Id(77));
}

#[test]
fn mesh_part_scale_fits_size_over_initial_size() {
    let mut dom = WeakDom::new();
    let workspace = Ref::new(9000);
    dom.insert(Instance::new(workspace, "Workspace", "Workspace"));
    dom.set_parent(workspace, None);
    let referent = Ref::new(1);
    let mut instance = Instance::new(referent, "MeshPart", "Rock");
    let properties = instance.properties_mut();
    properties.insert(
        "MeshId".into(),
        Variant::String("rbxassetid://1".to_string()),
    );
    properties.insert("size".into(), vector3_variant(20.0, 40.0, 60.0));
    properties.insert("InitialSize".into(), vector3_variant(10.0, 10.0, 10.0));
    properties.insert("CFrame".into(), cframe_at(5.0, 0.0, 0.0));
    dom.insert(instance);
    dom.set_parent(referent, Some(workspace));

    let plan = planned(&dom);
    // The mesh's own bounds must be ignored once InitialSize is present.
    let mesh = fake_mesh([2.0, 2.0, 2.0]);
    let transform = plan.entries[0].fit.transform(&mesh);

    assert!(transform
        .transform_vector3(Vec3::X)
        .abs_diff_eq(Vec3::new(2.0, 0.0, 0.0), 1e-5));
    assert!(transform
        .transform_vector3(Vec3::Y)
        .abs_diff_eq(Vec3::new(0.0, 4.0, 0.0), 1e-5));
    assert!(transform
        .transform_point3(Vec3::ZERO)
        .abs_diff_eq(Vec3::new(5.0, 0.0, 0.0), 1e-5));
}

#[test]
fn mesh_part_without_initial_size_fits_the_meshs_own_bounds() {
    let mut dom = WeakDom::new();
    let workspace = Ref::new(9000);
    dom.insert(Instance::new(workspace, "Workspace", "Workspace"));
    dom.set_parent(workspace, None);
    let referent = Ref::new(1);
    let mut instance = Instance::new(referent, "MeshPart", "Rock");
    let properties = instance.properties_mut();
    properties.insert(
        "MeshId".into(),
        Variant::String("rbxassetid://1".to_string()),
    );
    properties.insert("size".into(), vector3_variant(4.0, 4.0, 4.0));
    properties.insert("CFrame".into(), cframe_at(0.0, 0.0, 0.0));
    dom.insert(instance);
    dom.set_parent(referent, Some(workspace));

    let plan = planned(&dom);
    let mesh = fake_mesh([2.0, 2.0, 2.0]);
    let transform = plan.entries[0].fit.transform(&mesh);

    // Native bounds are 2 studs wide; size asks for 4, so scale is 2x.
    assert!(transform
        .transform_vector3(Vec3::X)
        .abs_diff_eq(Vec3::new(2.0, 0.0, 0.0), 1e-5));
}

#[test]
fn a_special_mesh_child_reads_scale_and_offset_ignoring_the_parts_size() {
    let mut dom = WeakDom::new();
    let workspace = Ref::new(9000);
    dom.insert(Instance::new(workspace, "Workspace", "Workspace"));
    dom.set_parent(workspace, None);
    let part_ref = Ref::new(1);
    let mut part = Instance::new(part_ref, "Part", "Part");
    part.properties_mut()
        .insert("size".into(), vector3_variant(1.0, 1.0, 1.0));
    part.properties_mut()
        .insert("CFrame".into(), cframe_at(10.0, 0.0, 0.0));
    dom.insert(part);
    dom.set_parent(part_ref, Some(workspace));

    let mesh_ref = Ref::new(2);
    let mut mesh_instance = Instance::new(mesh_ref, "SpecialMesh", "Mesh");
    let properties = mesh_instance.properties_mut();
    properties.insert("MeshType".into(), Variant::Enum(FILE_MESH));
    properties.insert(
        "MeshId".into(),
        Variant::String("rbxassetid://7".to_string()),
    );
    properties.insert("Scale".into(), vector3_variant(2.0, 2.0, 2.0));
    properties.insert("Offset".into(), vector3_variant(0.0, 1.0, 0.0));
    dom.insert(mesh_instance);
    dom.set_parent(mesh_ref, Some(part_ref));

    let plan = planned(&dom);

    assert_eq!(plan.entries.len(), 1);
    assert_eq!(plan.entries[0].referent, part_ref);
    let mesh = fake_mesh([100.0, 100.0, 100.0]); // must be ignored entirely
    let transform = plan.entries[0].fit.transform(&mesh);
    assert!(transform
        .transform_vector3(Vec3::X)
        .abs_diff_eq(Vec3::new(2.0, 0.0, 0.0), 1e-5));
    assert!(transform
        .transform_point3(Vec3::ZERO)
        .abs_diff_eq(Vec3::new(10.0, 1.0, 0.0), 1e-5));
}

#[test]
fn a_special_mesh_head_wears_its_makeup() {
    let mut dom = WeakDom::new();
    let workspace = Ref::new(9000);
    dom.insert(Instance::new(workspace, "Workspace", "Workspace"));
    dom.set_parent(workspace, None);
    let part_ref = Ref::new(1);
    let mut head = Instance::new(part_ref, "Part", "Head");
    head.properties_mut()
        .insert("size".into(), vector3_variant(1.0, 1.0, 1.0));
    head.properties_mut()
        .insert("CFrame".into(), cframe_at(0.0, 0.0, 0.0));
    dom.insert(head);
    dom.set_parent(part_ref, Some(workspace));
    let mut mesh = Instance::new(Ref::new(2), "SpecialMesh", "Mesh");
    mesh.properties_mut()
        .insert("MeshType".into(), Variant::Enum(FILE_MESH));
    mesh.properties_mut().insert(
        "MeshId".into(),
        Variant::String("rbxassetid://7".to_string()),
    );
    dom.insert(mesh);
    dom.set_parent(Ref::new(2), Some(part_ref));
    let mut decal = Instance::new(Ref::new(3), "Decal", "Smile");
    decal.properties_mut().insert(
        "Texture".into(),
        Variant::String("rbxassetid://8".to_string()),
    );
    dom.insert(decal);
    dom.set_parent(Ref::new(3), Some(part_ref));
    dom.insert(Instance::new(
        Ref::new(4),
        "WrapTextureTransfer",
        "WrapTextureTransfer",
    ));
    dom.set_parent(Ref::new(4), Some(Ref::new(3)));

    let plan = planned(&dom);

    assert_eq!(plan.entries[0].makeup.len(), 1);
}

#[test]
fn a_special_mesh_with_another_mesh_type_is_left_to_shape_resolve() {
    let mut dom = WeakDom::new();
    let workspace = Ref::new(9000);
    dom.insert(Instance::new(workspace, "Workspace", "Workspace"));
    dom.set_parent(workspace, None);
    let part_ref = Ref::new(1);
    let mut part = Instance::new(part_ref, "Part", "Part");
    part.properties_mut()
        .insert("size".into(), vector3_variant(1.0, 1.0, 1.0));
    part.properties_mut()
        .insert("CFrame".into(), cframe_at(0.0, 0.0, 0.0));
    dom.insert(part);
    dom.set_parent(part_ref, Some(workspace));

    let mesh_ref = Ref::new(2);
    let mut mesh_instance = Instance::new(mesh_ref, "SpecialMesh", "Mesh");
    // MeshType::Sphere, not FileMesh.
    mesh_instance
        .properties_mut()
        .insert("MeshType".into(), Variant::Enum(3));
    dom.insert(mesh_instance);
    dom.set_parent(mesh_ref, Some(part_ref));

    assert!(planned(&dom).entries.is_empty());
}

#[test]
fn an_empty_mesh_id_is_skipped_rather_than_producing_a_dangling_download() {
    let mut dom = WeakDom::new();
    let workspace = Ref::new(9000);
    dom.insert(Instance::new(workspace, "Workspace", "Workspace"));
    dom.set_parent(workspace, None);
    let referent = Ref::new(1);
    let mut instance = Instance::new(referent, "MeshPart", "Rock");
    let properties = instance.properties_mut();
    properties.insert("MeshId".into(), Variant::String(String::new()));
    properties.insert("size".into(), vector3_variant(1.0, 1.0, 1.0));
    properties.insert("CFrame".into(), cframe_at(0.0, 0.0, 0.0));
    dom.insert(instance);
    dom.set_parent(referent, Some(workspace));

    assert!(planned(&dom).entries.is_empty());
}

#[test]
fn resolve_hides_only_referents_whose_mesh_actually_downloaded() {
    let mut dom = WeakDom::new();
    let workspace = Ref::new(9000);
    dom.insert(Instance::new(workspace, "Workspace", "Workspace"));
    dom.set_parent(workspace, None);
    for (id, mesh_id) in [(1u32, 1u64), (2u32, 2u64)] {
        let referent = Ref::new(id);
        let mut instance = Instance::new(referent, "MeshPart", "Rock");
        let properties = instance.properties_mut();
        properties.insert(
            "MeshId".into(),
            Variant::String(format!("rbxassetid://{mesh_id}")),
        );
        properties.insert("size".into(), vector3_variant(1.0, 1.0, 1.0));
        properties.insert("CFrame".into(), cframe_at(0.0, 0.0, 0.0));
        dom.insert(instance);
        dom.set_parent(referent, Some(workspace));
    }

    let plan = planned(&dom);
    let mut meshes = HashMap::new();
    meshes.insert(AssetRef::Id(1), Arc::new(fake_mesh([1.0, 1.0, 1.0])));
    // Asset 2's mesh never downloaded (unknown mesh version, network failure, ...).

    let (resolved, hidden) = resolve(&plan, meshes, HashMap::new());

    assert_eq!(resolved.instances.len(), 1);
    assert_eq!(resolved.instances[0].mesh, AssetRef::Id(1));
    assert_eq!(hidden, FastSet::from_iter([Ref::new(1)]));
}

#[test]
fn a_texture_that_failed_to_download_still_resolves_the_mesh_untextured() {
    let mut dom = WeakDom::new();
    let workspace = Ref::new(9000);
    dom.insert(Instance::new(workspace, "Workspace", "Workspace"));
    dom.set_parent(workspace, None);
    let referent = Ref::new(1);
    let mut instance = Instance::new(referent, "MeshPart", "Rock");
    let properties = instance.properties_mut();
    properties.insert(
        "MeshId".into(),
        Variant::String("rbxassetid://1".to_string()),
    );
    properties.insert(
        "TextureID".into(),
        Variant::String("rbxassetid://2".to_string()),
    );
    properties.insert("size".into(), vector3_variant(1.0, 1.0, 1.0));
    properties.insert("CFrame".into(), cframe_at(0.0, 0.0, 0.0));
    dom.insert(instance);
    dom.set_parent(referent, Some(workspace));

    let plan = planned(&dom);
    let mut meshes = HashMap::new();
    meshes.insert(AssetRef::Id(1), Arc::new(fake_mesh([1.0, 1.0, 1.0])));

    let (resolved, _) = resolve(&plan, meshes, HashMap::new());

    assert_eq!(resolved.instances.len(), 1);
    assert_eq!(resolved.instances[0].texture, None);
}

#[path = "tests/appearance.rs"]
mod appearance;
#[path = "tests/head.rs"]
mod head;

#[test]
fn a_force_field_mesh_part_is_capped_at_half_opaque_like_a_part() {
    let mut dom = WeakDom::new();
    let workspace = Ref::new(9000);
    dom.insert(Instance::new(workspace, "Workspace", "Workspace"));
    dom.set_parent(workspace, None);
    let referent = Ref::new(1);
    let mut instance = Instance::new(referent, "MeshPart", "Shell");
    let properties = instance.properties_mut();
    properties.insert(
        "MeshId".into(),
        Variant::String("rbxassetid://42".to_string()),
    );
    // 1584 is `Enum.Material.ForceField` (creator-docs' Material.yaml).
    properties.insert("Material".into(), Variant::Enum(1584));
    properties.insert("size".into(), vector3_variant(4.0, 4.0, 4.0));
    properties.insert("CFrame".into(), cframe_at(0.0, 0.0, 0.0));
    dom.insert(instance);
    dom.set_parent(referent, Some(workspace));

    let plan = planned(&dom);

    assert_eq!(plan.entries[0].material.kind, Kind::ForceField);
    // Half-opaque is what sends it to the blended pipelines, where the
    // shell's see-through look is drawn at all.
    assert_eq!(plan.entries[0].alpha, 0.5);
}

/// What real Studio drew for OpenArena's muzzle flash (a textured
/// MeshPart, Neon or SmoothPlastic, Transparency 0 or above): a textured
/// Neon one is lit like SmoothPlastic, and a see-through one keeps its
/// image's alpha rather than laying the image over its colour.
#[test]
fn a_textured_neon_mesh_part_is_plain_and_a_see_through_one_keeps_its_alpha() {
    let mut dom = WeakDom::new();
    let workspace = Ref::new(9000);
    dom.insert(Instance::new(workspace, "Workspace", "Workspace"));
    dom.set_parent(workspace, None);
    // 288 is `Enum.Material.Neon` (creator-docs' Material.yaml).
    for (id, texture, transparency) in [(1, true, 0.0), (2, false, 0.0), (3, true, 0.4)] {
        let referent = Ref::new(id);
        let mut instance = Instance::new(referent, "MeshPart", "Flash");
        let properties = instance.properties_mut();
        properties.insert(
            "MeshId".into(),
            Variant::String("rbxassetid://1".to_string()),
        );
        if texture {
            properties.insert(
                "TextureID".into(),
                Variant::String("rbxassetid://2".to_string()),
            );
        }
        properties.insert("Material".into(), Variant::Enum(288));
        properties.insert("Transparency".into(), Variant::Float32(transparency));
        properties.insert("size".into(), vector3_variant(1.0, 1.0, 1.0));
        properties.insert("CFrame".into(), cframe_at(0.0, 0.0, 0.0));
        dom.insert(instance);
        dom.set_parent(referent, Some(workspace));
    }

    let plan = planned(&dom);
    let entry = |id| {
        plan.entries
            .iter()
            .find(|e| e.referent == Ref::new(id))
            .unwrap()
    };
    assert_eq!(entry(1).material.kind, Kind::Plastic);
    assert_eq!(entry(2).material.kind, Kind::Neon);
    assert_eq!(entry(1).backing, Backing::Solid);
    assert_eq!(entry(3).backing, Backing::Image);
}

/// Studio 0.748, one face image on opaque MeshParts: a Rig Builder head
/// shows its grey colour where the image is empty, the same head out of the
/// rig, renamed in it or under an R6 Humanoid shows the image's own colour.
#[test]
fn only_an_r15_body_part_shows_its_colour_through_its_image() {
    let mut dom = WeakDom::new();
    let workspace = Ref::new(9000);
    dom.insert(Instance::new(workspace, "Workspace", "Workspace"));
    dom.set_parent(workspace, None);
    let rig = |dom: &mut WeakDom, id: u32, rig_type: Option<u32>| {
        let model = Ref::new(id);
        dom.insert(Instance::new(model, "Model", "Rig"));
        dom.set_parent(model, Some(workspace));
        let humanoid = Ref::new(id + 1);
        let mut instance = Instance::new(humanoid, "Humanoid", "Humanoid");
        if let Some(value) = rig_type {
            instance
                .properties_mut()
                .insert("RigType".into(), Variant::Enum(value));
        }
        dom.insert(instance);
        dom.set_parent(humanoid, Some(model));
        model
    };
    let r15 = rig(&mut dom, 100, Some(1));
    let r6 = rig(&mut dom, 200, Some(0));
    let unset = rig(&mut dom, 300, None);
    let cases = [
        (1, "Head", r15, Backing::Color),
        (2, "LeftHand", r15, Backing::Color),
        (3, "Head2", r15, Backing::Solid),
        (4, "Head", r6, Backing::Solid),
        (5, "Head", unset, Backing::Solid),
        (6, "Head", workspace, Backing::Solid),
    ];
    for (id, name, parent, _) in cases {
        let referent = Ref::new(id);
        let mut instance = Instance::new(referent, "MeshPart", name);
        let properties = instance.properties_mut();
        properties.insert(
            "MeshId".into(),
            Variant::String("rbxassetid://1".to_string()),
        );
        properties.insert(
            "TextureID".into(),
            Variant::String("rbxassetid://2".to_string()),
        );
        properties.insert("size".into(), vector3_variant(1.0, 1.0, 1.0));
        properties.insert("CFrame".into(), cframe_at(0.0, 0.0, 0.0));
        dom.insert(instance);
        dom.set_parent(referent, Some(parent));
    }

    let plan = planned(&dom);
    for (id, name, _, backing) in cases {
        let entry = plan
            .entries
            .iter()
            .find(|e| e.referent == Ref::new(id))
            .unwrap();
        assert_eq!(entry.backing, backing, "{name} #{id}");
    }
}

/// Studio 0.751, a dynamic head's `SpecialMesh` form (issue #631): on the
/// `Head` of an R6 rig its face lies over the head's colour, the same head
/// out of the rig, renamed or under an R15 Humanoid shows the image's own
/// colour, opaque, and only a see-through head keeps the image's alpha.
#[test]
fn only_an_r6_head_shows_its_colour_through_its_special_mesh_image() {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let mut rig = |rig_type: u32| {
        let model = dom.new_instance("Model", "Rig", Some(workspace));
        let humanoid = dom.new_instance("Humanoid", "Humanoid", Some(model));
        dom.set_property(humanoid, "RigType", Variant::Enum(rig_type))
            .unwrap();
        model
    };
    let (r6, r15) = (rig(0), rig(1));
    let cases = [
        ("Head", r6, 0.0, Backing::Color),
        ("Head2", r6, 0.0, Backing::Solid),
        ("Head", r15, 0.0, Backing::Solid),
        ("Head", workspace, 0.0, Backing::Solid),
        ("Head", r6, 0.02, Backing::Image),
    ];
    let heads = cases.map(|(name, parent, transparency, _)| {
        let part = dom.new_instance("Part", name, Some(parent));
        dom.set_property(part, "size", vector3_variant(2.0, 1.0, 1.0))
            .unwrap();
        dom.set_property(part, "CFrame", cframe_at(0.0, 0.0, 0.0))
            .unwrap();
        dom.set_property(part, "Transparency", Variant::Float32(transparency))
            .unwrap();
        let mesh = dom.new_instance("SpecialMesh", "Mesh", Some(part));
        dom.set_property(mesh, "MeshType", Variant::Enum(FILE_MESH))
            .unwrap();
        for (key, uri) in [
            ("MeshId", "rbxassetid://1"),
            ("TextureId", "rbxassetid://2"),
        ] {
            dom.set_property(mesh, key, Variant::String(uri.to_string()))
                .unwrap();
        }
        part
    });

    let plan = planned(&dom);
    for (head, (name, _, transparency, backing)) in heads.into_iter().zip(cases) {
        let entry = plan.entries.iter().find(|e| e.referent == head).unwrap();
        assert_eq!(entry.backing, backing, "{name} at {transparency}");
    }
}

/// The copy each backing draws: the flash image Roblox serves (black where
/// its alpha is 0) stays black on a plain opaque MeshPart, takes the part's
/// red on a body part, and is left alone with its alpha where that is kept.
#[test]
fn a_backed_image_fills_its_empty_texels_with_what_shows_through() {
    let texture = AssetRef::Thumb("flash".to_string());
    let mut images = HashMap::new();
    images.insert(
        texture.clone(),
        Arc::new(Image {
            width: 2,
            height: 1,
            pixels: vec![0, 0, 0, 0, 255, 247, 191, 143],
        }),
    );
    let red = [1.0, 0.0, 0.0];
    let pixels =
        |key: &AssetRef, images: &HashMap<AssetRef, Arc<Image>>| images[key].pixels.clone();

    let solid = backed(&texture, Backing::Solid, red, &mut images);
    assert_eq!(pixels(&solid, &images), [0, 0, 0, 255, 255, 247, 191, 255]);
    let over = backed(&texture, Backing::Color, red, &mut images);
    assert_eq!(pixels(&over, &images)[..4], [255, 0, 0, 255]);
    assert_eq!(backed(&texture, Backing::Image, red, &mut images), texture);
}

/// Far more tinted copies in use than the cache's spare room are all kept:
/// a heavy place draws hundreds, and dropping them whenever the cap was
/// reached made every resolve blend each of them again.
#[test]
fn tinted_copies_in_use_are_never_blended_twice() {
    let texture = AssetRef::Thumb("see-through".to_string());
    let source = Arc::new(Image {
        width: 1,
        height: 1,
        pixels: vec![0, 0, 0, 0],
    });
    let tints: Vec<[f32; 3]> = (0..3 * MOST_DERIVED)
        .map(|i| [i as f32 / 1000.0, 0.5, 0.5])
        .collect();
    let resolve = || {
        let mut images = HashMap::from([(texture.clone(), source.clone())]);
        for tint in &tints {
            backed(&texture, Backing::Color, *tint, &mut images);
        }
        images
    };
    let first = resolve();
    let again = resolve();
    for (key, image) in &first {
        assert!(Arc::ptr_eq(image, &again[key]), "{key:?} was blended again");
    }
}

/// A script's `EditableMesh` as the VM publishes it.
struct Built(rbx_dom::editable::Triangles);

impl rbx_dom::editable::MeshSource for Built {
    fn version(&self) -> u64 {
        0
    }

    fn triangles(&self) -> rbx_dom::editable::Triangles {
        self.0.clone()
    }

    fn into_any(self: Arc<Self>) -> Arc<dyn std::any::Any + Send + Sync> {
        self
    }
}

#[test]
fn a_mesh_part_draws_a_scripts_editable_mesh_and_image() {
    use rbx_dom::editable::{publish, withdraw, Editable, Pixels, Triangles};
    let triangle = Triangles {
        positions: vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 3.0, 1.0]],
        normals: vec![[0.0, 0.0, -1.0]; 3],
        uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
        colors: vec![[1.0, 0.5, 0.0, 1.0]; 3],
    };
    let mesh = publish(Editable::Mesh(Arc::new(Built(triangle.clone()))));
    let pixels = Arc::new(std::sync::Mutex::new(Pixels {
        width: 1,
        height: 1,
        rgba: vec![255, 0, 0, 255],
        version: 0,
    }));
    let image = publish(Editable::Image(pixels.clone()));
    let mut dom = WeakDom::new();
    let workspace = Ref::new(9000);
    dom.insert(Instance::new(workspace, "Workspace", "Workspace"));
    dom.set_parent(workspace, None);
    let referent = Ref::new(1);
    let mut instance = Instance::new(referent, "MeshPart", "Made");
    let properties = instance.properties_mut();
    properties.insert(
        "MeshContent".into(),
        Variant::Content(rbx_dom::Content::Object(mesh)),
    );
    properties.insert(
        "TextureContent".into(),
        Variant::Content(rbx_dom::Content::Object(image)),
    );
    properties.insert("size".into(), vector3_variant(2.0, 3.0, 1.0));
    properties.insert("CFrame".into(), cframe_at(0.0, 0.0, 0.0));
    dom.insert(instance);
    dom.set_parent(referent, Some(workspace));

    let plan = planned(&dom);
    let entry = &plan.entries[0];
    assert!(matches!(
        crate::textures::editable_of(&entry.mesh),
        Some(Editable::Mesh(_))
    ));
    assert!(matches!(
        entry
            .texture
            .as_ref()
            .and_then(crate::textures::editable_of),
        Some(Editable::Image(_))
    ));

    let drawn = crate::assets::editable_mesh(&triangle);
    assert_eq!(drawn.indices, vec![0, 1, 2]);
    assert_eq!(drawn.bounds.min, [0.0, 0.0, 0.0]);
    assert_eq!(drawn.bounds.max, [2.0, 3.0, 1.0]);
    assert_eq!(drawn.vertices[2].color, [255, 128, 0, 255]);

    // A script painting the image after the first draw names new pixels.
    let first = entry.texture.clone();
    rbx_dom::editable::lock(&pixels).version = 1;
    let repainted = planned(&dom).entries[0].texture.clone();
    assert_ne!(repainted, first);
    assert!(first.as_ref().is_some_and(crate::textures::editable_stale));
    withdraw(mesh);
    withdraw(image);
}
