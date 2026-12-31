use rbx_dom::{Instance, Ref, WeakDom};

use super::*;

pub(super) fn noop_headless() -> Headless {
    let mut dom = WeakDom::new();
    dom.insert(Instance::new(Ref::new(1), "Workspace", "Workspace"));
    dom.set_parent(Ref::new(1), None);
    Headless::build(
        &dom,
        Toggles {
            textures: false,
            materials: false,
            lights: true,
            clock_time: None,
            show_development_gui: false,
        },
        ReflectionDatabase::embedded(),
        View::default(),
        3,
        Some(On::Given(wgpu::Device::noop(
            &wgpu::DeviceDescriptor::default(),
        ))),
        false,
    )
    .expect("the no-op device builds anything")
}

/// Play moves the game camera every frame, its eye one stud from the
/// point it looks at: an orthographic view stays at the place's
/// `OrthographicSize` (35 studs tall in Studio's Play, measured) rather
/// than zooming to that one stud.
#[test]
fn a_game_camera_moved_each_frame_keeps_the_orthographic_size() {
    let mut headless = noop_headless();
    headless.open_at([0.0, 10.0, 12.0], [0.0, 10.0, 11.0], 70.0);
    headless.set_orthographic(true);
    headless.set_ortho_span(35.0, crate::OrthoAxis::Vertical);
    headless.apply_ortho_span(800, 400);
    for z in [11.0, 25.0] {
        headless.open_at([0.0, 10.0, z + 1.0], [0.0, 10.0, z], 70.0);
        assert!((headless.view_pose().ortho_scale - 17.5).abs() < 1e-3);
    }
}

/// A device handed to `build` is built on once, at the rung a build
/// starts at, and keeps the whole cap to draw up to: there is no adapter
/// of its own to step down on.
#[test]
fn a_handed_in_device_builds_once_at_the_starting_rung() {
    let mut dom = WeakDom::new();
    dom.insert(Instance::new(Ref::new(1), "Workspace", "Workspace"));
    dom.set_parent(Ref::new(1), None);
    let ooms = gpu::ooms();

    let headless = Headless::build(
        &dom,
        Toggles {
            textures: false,
            materials: false,
            lights: true,
            clock_time: None,
            show_development_gui: false,
        },
        ReflectionDatabase::embedded(),
        View::default(),
        3,
        Some(On::Given(wgpu::Device::noop(
            &wgpu::DeviceDescriptor::default(),
        ))),
        false,
    )
    .expect("the no-op device builds anything");

    assert_eq!(headless.rung.level, 3);
    assert!(matches!(headless.quality, QualityLevel::Level(level) if level <= 3));
    assert_eq!(gpu::ooms(), ooms);
}

/// Serves one small triangle for every mesh id, and nothing else.
pub(super) struct Triangles;

impl crate::load::Source for Triangles {
    fn image(
        &self,
        _: &rbx_assets::AssetRef,
    ) -> Result<crate::assets::Image, crate::assets::Failure> {
        Err(crate::assets::Failure {
            warning: "no images here".into(),
            transient: false,
        })
    }

    fn mesh(
        &self,
        _: &rbx_assets::AssetRef,
    ) -> Result<rbx_mesh::SkinnedMesh, crate::assets::Failure> {
        let vertex = |x: f32| rbx_mesh::Vertex {
            position: [x, 0.0, 0.0],
            normal: [0.0, 1.0, 0.0],
            uv: [0.0; 2],
            color: [255; 4],
        };
        Ok(rbx_mesh::SkinnedMesh::from(rbx_mesh::Mesh {
            version: (2, 0),
            vertices: vec![vertex(0.0), vertex(1.0), vertex(2.0)],
            indices: vec![0, 1, 2],
            lods: Vec::new(),
            bounds: rbx_mesh::Aabb {
                min: [0.0; 3],
                max: [2.0, 0.0, 0.0],
            },
        }))
    }

    fn bytes(&self, _: &rbx_assets::AssetRef) -> Result<Vec<u8>, crate::assets::Failure> {
        Err(crate::assets::Failure {
            warning: "no bytes here".into(),
            transient: false,
        })
    }
}

pub(super) fn mesh_part(referent: u32, mesh: u32) -> Instance {
    let mut part = Instance::new(Ref::new(referent), "MeshPart", "MeshPart");
    let properties = part.properties_mut();
    properties.insert(
        "MeshId".into(),
        rbx_dom::Variant::String(format!("rbxassetid://{mesh}")),
    );
    properties.insert(
        "size".into(),
        rbx_dom::Variant::Vector3(rbx_dom::Vector3Data {
            x: 2.0,
            y: 2.0,
            z: 2.0,
        }),
    );
    properties.insert(
        "CFrame".into(),
        rbx_dom::Variant::CFrame(rbx_dom::CFrameData {
            position: rbx_dom::Vector3Data {
                x: referent as f32 * 4.0,
                y: 0.0,
                z: 0.0,
            },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        }),
    );
    part
}

/// Lets every fetch land and folds it in.
pub(super) fn settle(headless: &mut Headless) {
    let started = std::time::Instant::now();
    while headless.swap_assets() || headless.assets_in_flight() > 0 || !headless.landed.is_empty() {
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
    }
}

pub(super) fn draws_mesh(headless: &Headless, referent: u32) -> bool {
    let resolved = headless.loaded.scene().resolved_file_meshes();
    resolved.slot_of(Ref::new(referent)).is_some()
}

/// Local Run's StreamingEnabled takes a far part out of the client and puts
/// it back later. Its mesh is still in memory by then, so no fetch lands it,
/// and a swap-in in between (any other asset arriving) had dropped it from
/// the resolved set: the part came back as its grey box and stayed one.
#[test]
fn a_mesh_part_streamed_out_and_back_in_draws_its_mesh_again() {
    let mut dom = WeakDom::new();
    dom.insert(Instance::new(Ref::new(1), "Workspace", "Workspace"));
    dom.set_parent(Ref::new(1), None);
    for (referent, mesh) in [(2, 10), (3, 11)] {
        dom.insert(mesh_part(referent, mesh));
        dom.set_parent(Ref::new(referent), Some(Ref::new(1)));
    }
    let mut headless = noop_headless();
    headless.toggles.textures = true;
    headless.resident = Resident::fed_by(std::sync::Arc::new(Triangles));
    headless.reload(&dom).expect("reloads");
    settle(&mut headless);
    assert!(draws_mesh(&headless, 2) && draws_mesh(&headless, 3));

    // Streamed out, then a swap-in (another part's asset landing).
    let far = dom.get(Ref::new(2)).cloned().expect("the part is there");
    dom.remove(Ref::new(2));
    headless
        .apply_changes(&dom, &[rbx_dom::Change::Removed(Ref::new(2))])
        .expect("patches");
    dom.insert(mesh_part(4, 12));
    dom.set_parent(Ref::new(4), Some(Ref::new(1)));
    headless
        .apply_changes(&dom, &[rbx_dom::Change::Added(Ref::new(4))])
        .expect("patches");
    settle(&mut headless);

    // Streamed back in.
    dom.insert(far);
    dom.set_parent(Ref::new(2), Some(Ref::new(1)));
    headless
        .apply_changes(&dom, &[rbx_dom::Change::Added(Ref::new(2))])
        .expect("patches");
    settle(&mut headless);
    assert!(draws_mesh(&headless, 2), "the part came back as a box");
}

/// Serves a small flat image for every image id, and nothing else.
struct Templates;

impl crate::load::Source for Templates {
    fn image(
        &self,
        _: &rbx_assets::AssetRef,
    ) -> Result<crate::assets::Image, crate::assets::Failure> {
        Ok(crate::assets::Image {
            width: 4,
            height: 4,
            pixels: vec![200; 4 * 4 * 4],
        })
    }

    fn mesh(
        &self,
        _: &rbx_assets::AssetRef,
    ) -> Result<rbx_mesh::SkinnedMesh, crate::assets::Failure> {
        Err(crate::assets::Failure {
            warning: "no meshes here".into(),
            transient: false,
        })
    }

    fn bytes(&self, _: &rbx_assets::AssetRef) -> Result<Vec<u8>, crate::assets::Failure> {
        Err(crate::assets::Failure {
            warning: "no bytes here".into(),
            transient: false,
        })
    }
}

fn wears_shirt(headless: &mut Headless) -> bool {
    headless.offscreen.with_renderer(|renderer, _, _| {
        (1..=crate::textures::CUTS).any(|cut| renderer.paints_face((Ref::new(4), cut)))
    })
}

/// A 2x2x1 `Part` at the origin.
fn part(referent: u32, name: &str) -> Instance {
    let mut part = Instance::new(Ref::new(referent), "Part", name);
    part.properties_mut().insert(
        "size".into(),
        rbx_dom::Variant::Vector3(rbx_dom::Vector3Data {
            x: 2.0,
            y: 2.0,
            z: 1.0,
        }),
    );
    part.properties_mut().insert(
        "CFrame".into(),
        rbx_dom::Variant::CFrame(rbx_dom::CFrameData {
            position: rbx_dom::Vector3Data {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        }),
    );
    part
}

/// An NPC whose shirt reached the client before its limbs: the template
/// landed while nothing was drawn with it, and the limbs that came after
/// stayed bare until the shirt was moved out and back in.
#[test]
fn a_limb_arriving_after_its_shirt_landed_wears_the_shirt() {
    let mut dom = WeakDom::new();
    dom.insert(Instance::new(Ref::new(1), "Workspace", "Workspace"));
    dom.set_parent(Ref::new(1), None);
    dom.insert(part(9, "Floor"));
    dom.set_parent(Ref::new(9), Some(Ref::new(1)));
    let mut headless = noop_headless();
    headless.toggles.textures = true;
    headless.resident = Resident::fed_by(std::sync::Arc::new(Templates));
    headless.reload(&dom).expect("reloads");
    settle(&mut headless);
    // A bare torso patched in first, so the dressed one needs nothing new:
    // no other landing comes along to join the decals again.
    dom.insert(Instance::new(Ref::new(7), "Model", "Bare"));
    dom.set_parent(Ref::new(7), Some(Ref::new(1)));
    dom.insert(part(8, "Torso"));
    dom.set_parent(Ref::new(8), Some(Ref::new(7)));
    headless
        .apply_changes(&dom, &[rbx_dom::Change::Added(Ref::new(7))])
        .expect("patches");
    settle(&mut headless);

    dom.insert(Instance::new(Ref::new(2), "Model", "Npc"));
    dom.set_parent(Ref::new(2), Some(Ref::new(1)));
    let mut shirt = Instance::new(Ref::new(3), "Shirt", "Shirt");
    shirt.properties_mut().insert(
        "ShirtTemplate".into(),
        rbx_dom::Variant::String("rbxassetid://500".into()),
    );
    dom.insert(shirt);
    dom.set_parent(Ref::new(3), Some(Ref::new(2)));
    let applied = headless
        .apply_changes(&dom, &[rbx_dom::Change::Added(Ref::new(2))])
        .expect("patches");
    assert_eq!(applied, crate::Applied::Patched);
    settle(&mut headless);

    dom.insert(part(4, "Torso"));
    dom.set_parent(Ref::new(4), Some(Ref::new(2)));
    let applied = headless
        .apply_changes(&dom, &[rbx_dom::Change::Added(Ref::new(4))])
        .expect("patches");
    assert_eq!(applied, crate::Applied::Patched);
    settle(&mut headless);
    assert!(wears_shirt(&mut headless), "the torso came in bare");
}

/// A crowd of dressed characters spawning owes a clothing join on nearly
/// every batch, and each join is the whole place's resolve and upload: run
/// back to back they held the render thread for seconds. Right after a
/// heavy one the next waits its rest out, then the next tick does it.
#[test]
fn a_clothing_join_right_after_a_heavy_one_waits_its_turn() {
    let mut dom = WeakDom::new();
    dom.insert(Instance::new(Ref::new(1), "Workspace", "Workspace"));
    dom.set_parent(Ref::new(1), None);
    dom.insert(part(9, "Floor"));
    dom.set_parent(Ref::new(9), Some(Ref::new(1)));
    let mut headless = noop_headless();
    headless.toggles.textures = true;
    headless.resident = Resident::fed_by(std::sync::Arc::new(Templates));
    headless.reload(&dom).expect("reloads");
    settle(&mut headless);
    dom.insert(Instance::new(Ref::new(2), "Model", "Npc"));
    dom.set_parent(Ref::new(2), Some(Ref::new(1)));
    let mut shirt = Instance::new(Ref::new(3), "Shirt", "Shirt");
    shirt.properties_mut().insert(
        "ShirtTemplate".into(),
        rbx_dom::Variant::String("rbxassetid://500".into()),
    );
    dom.insert(shirt);
    dom.set_parent(Ref::new(3), Some(Ref::new(2)));
    headless
        .apply_changes(&dom, &[rbx_dom::Change::Added(Ref::new(2))])
        .expect("patches");
    settle(&mut headless);

    // The last swap-in just took a second.
    headless.swap_cost = std::time::Duration::from_secs(1);
    headless.swapped = std::time::Instant::now();
    dom.insert(part(4, "Torso"));
    dom.set_parent(Ref::new(4), Some(Ref::new(2)));
    headless
        .apply_changes(&dom, &[rbx_dom::Change::Added(Ref::new(4))])
        .expect("patches");
    assert!(!wears_shirt(&mut headless), "joined during the rest");
    assert!(
        headless.assets_in_flight() > 0,
        "the owed join is forgotten"
    );

    headless.swapped = std::time::Instant::now() - std::time::Duration::from_secs(9);
    assert!(headless.swap_assets(), "the rested join did not run");
    assert!(wears_shirt(&mut headless), "the torso came in bare");
    settle(&mut headless);
    assert!(headless.dressing.is_empty());
}
