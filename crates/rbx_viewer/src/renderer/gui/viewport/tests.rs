//! One red part in front of a camera, baked into a small texture and read
//! back: the middle pixel is the part, the corner is the transparent clear
//! the frame's own background shows through, and, one level up, the
//! element now carries that texture as its image, so the quad build emits a
//! textured run for it.

use rbx_dom::{CFrameData, UDim, UDim2, Variant, Vector3Data, WeakDom};
use rbx_reflection::ReflectionDatabase;

use glam::Vec3;

use super::batch::MAX_SIDE;
use super::*;
use crate::renderer::gui::quads;
use crate::renderer::gui::text::Typesetter;
use crate::renderer::material::{self, Materials};
use crate::scene::{gui_layout_with, GuiRect, Scene};

const SIZE: (u32, u32) = (32, 32);

fn cframe(x: f32, y: f32, z: f32) -> Variant {
    Variant::CFrame(CFrameData {
        position: Vector3Data { x, y, z },
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    })
}

fn whole() -> Variant {
    Variant::UDim2(UDim2 {
        x: UDim {
            scale: 1.0,
            offset: 0,
        },
        y: UDim {
            scale: 1.0,
            offset: 0,
        },
    })
}

/// A workspace with one part (a scene needs one), and a full-screen
/// `ViewportFrame` looking at a red 2-stud cube from 10 studs back.
fn place() -> WeakDom {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let gui = dom.new_instance("ScreenGui", "ScreenGui", None);
    dom.set_property(gui, "ScreenInsets", Variant::Enum(0))
        .unwrap();
    let frame = dom.new_instance("ViewportFrame", "ViewportFrame", Some(gui));
    dom.set_property(frame, "Size", whole()).unwrap();
    dom.set_property(frame, "BackgroundTransparency", Variant::Float32(1.0))
        .unwrap();
    let camera = dom.new_instance("Camera", "Camera", Some(frame));
    dom.set_property(camera, "CFrame", cframe(0.0, 0.0, 10.0))
        .unwrap();
    dom.set_property(frame, "CurrentCamera", Variant::Ref(camera))
        .unwrap();
    for (parent, x) in [(workspace, 100.0), (frame, 0.0)] {
        let part = dom.new_instance("Part", "Part", Some(parent));
        dom.set_property(part, "CFrame", cframe(x, 0.0, 0.0))
            .unwrap();
        dom.set_property(
            part,
            "size",
            Variant::Vector3(Vector3Data {
                x: 2.0,
                y: 2.0,
                z: 2.0,
            }),
        )
        .unwrap();
        dom.set_property(
            part,
            "Color3uint8",
            Variant::Color3uint8 { r: 255, g: 0, b: 0 },
        )
        .unwrap();
    }
    dom
}

/// The texture's pixels, RGBA8 in row-major order.
fn read_back(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture) -> Vec<u8> {
    let (width, height) = (texture.width(), texture.height());
    // A copy row has to be a multiple of 256 bytes.
    let row = (width * 4).div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row * height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(std::iter::once(encoder.finish()));
    let slice = buffer.slice(..);
    slice.map_async(wgpu::MapMode::Read, |result| {
        result.expect("the readback maps")
    });
    device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        })
        .expect("the GPU never caught up");
    let mapped = slice.get_mapped_range().expect("the readback is mapped");
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        let start = (y * row) as usize;
        pixels.extend_from_slice(&mapped[start..start + (width * 4) as usize]);
    }
    pixels
}

#[test]
fn a_red_part_lands_in_the_middle_over_a_transparent_clear() {
    let Some((device, queue)) = crate::gpu::for_tests() else {
        return;
    };
    let database = ReflectionDatabase::embedded();
    let dom = place();
    let scene = Scene::from_dom(&dom, &database).unwrap();
    let quality = QualityLevel::default().profile();
    let material_layout = material::layout(&device);
    let materials = Materials::new(
        &device,
        &queue,
        &material_layout,
        scene.materials(),
        &quality,
    );
    let mut viewports = Viewports::new(&device, &queue, &material_layout, &quality);
    let mut atlas = Atlas::new(
        &device,
        &queue,
        &[],
        &crate::load::Answered::new(),
        &quality,
    );
    let mut fonts = Typesetter::new();

    let mut elements = gui_layout_with(
        scene.gui_screens(),
        [SIZE.0 as f32, SIZE.1 as f32],
        &mut fonts,
    );
    assert_eq!(elements.len(), 1);
    assert!(elements[0].image.is_none());
    viewports.bake_all(
        &device,
        &queue,
        &materials.bind_group,
        &mut atlas,
        "test",
        &mut elements,
    );

    // The frame now shows its bake as an image, tinted and faded like an
    // `ImageLabel`'s, and the quad build samples it rather than the flat
    // white texel a plain background does.
    let image = elements[0]
        .image
        .as_ref()
        .expect("the bake became the image");
    assert_eq!(image.tint, [1.0; 3]);
    assert_eq!(image.alpha, 1.0);
    let slot = atlas.slot_of()[&image.asset];
    assert_eq!(slot.size, [SIZE.0 as f32, SIZE.1 as f32]);
    let (_, runs, _) = quads::build(&elements, atlas.slot_of(), SIZE, &mut fonts);
    assert!(runs.iter().any(|run| run.texture == slot.linear));
    assert!(runs.iter().all(|run| run.texture != quads::WHITE));

    let pixels = read_back(&device, &queue, &viewports.textures[&image.asset]);
    let at = |x: u32, y: u32| {
        let start = ((y * SIZE.0 + x) * 4) as usize;
        &pixels[start..start + 4]
    };
    let middle = at(SIZE.0 / 2, SIZE.1 / 2);
    assert!(
        middle[0] > 150 && middle[1] < 20 && middle[2] < 20 && middle[3] == 255,
        "the part is lit red in the middle: {middle:?}"
    );
    assert_eq!(at(0, 0)[3], 0, "nothing drawn in the corner");

    // A second layout at another size replaces the texture under the same
    // key instead of growing the atlas.
    let groups = atlas.groups().len();
    let mut again = gui_layout_with(scene.gui_screens(), [16.0, 8.0], &mut fonts);
    viewports.bake_all(
        &device,
        &queue,
        &materials.bind_group,
        &mut atlas,
        "test",
        &mut again,
    );
    assert_eq!(atlas.groups().len(), groups);
    assert_eq!(
        atlas.slot_of()[&again[0].image.as_ref().unwrap().asset].size,
        [16.0, 8.0]
    );
}

// The texture is only worth baking where something would show in it.
#[test]
fn a_frame_with_no_camera_or_no_box_is_left_without_an_image() {
    let Some((device, queue)) = crate::gpu::for_tests() else {
        return;
    };
    let database = ReflectionDatabase::embedded();
    let mut dom = place();
    let frame = dom
        .root_refs()
        .iter()
        .flat_map(|&root| dom.get(root).unwrap().children().to_vec())
        .find(|&child| dom.get(child).unwrap().class() == "ViewportFrame")
        .unwrap();
    dom.set_property(
        frame,
        "CurrentCamera",
        Variant::Ref(rbx_dom::Ref::new(u32::MAX)),
    )
    .unwrap();
    let scene = Scene::from_dom(&dom, &database).unwrap();
    let quality = QualityLevel::default().profile();
    let material_layout = material::layout(&device);
    let materials = Materials::new(
        &device,
        &queue,
        &material_layout,
        scene.materials(),
        &quality,
    );
    let mut viewports = Viewports::new(&device, &queue, &material_layout, &quality);
    let mut atlas = Atlas::new(
        &device,
        &queue,
        &[],
        &crate::load::Answered::new(),
        &quality,
    );
    let mut fonts = Typesetter::new();

    let mut elements = gui_layout_with(scene.gui_screens(), [32.0, 32.0], &mut fonts);
    viewports.bake_all(
        &device,
        &queue,
        &materials.bind_group,
        &mut atlas,
        "test",
        &mut elements,
    );
    assert!(elements[0].image.is_none());

    assert_eq!(
        pixels(&GuiRect {
            x: 0.0,
            y: 0.0,
            width: 0.4,
            height: 10.0
        }),
        None
    );
    assert_eq!(
        pixels(&GuiRect {
            x: 0.0,
            y: 0.0,
            width: 10.2,
            height: 1.0e6
        }),
        Some((11, MAX_SIDE))
    );
}

// Opaque parts go first, grouped by shape; translucent ones follow, the
// furthest from the eye first, so nearer glass blends over farther glass.
#[test]
fn the_batch_draws_opaque_shapes_first_and_glass_back_to_front() {
    let database = ReflectionDatabase::embedded();
    let mut dom = place();
    let frame = dom
        .root_refs()
        .iter()
        .flat_map(|&root| dom.get(root).unwrap().children().to_vec())
        .find(|&child| dom.get(child).unwrap().class() == "ViewportFrame")
        .unwrap();
    for (z, transparency) in [(-5.0, 0.5), (5.0, 0.5), (0.0, 0.0)] {
        let part = dom.new_instance("Part", "Part", Some(frame));
        dom.set_property(part, "CFrame", cframe(0.0, 0.0, z))
            .unwrap();
        dom.set_property(
            part,
            "size",
            Variant::Vector3(Vector3Data {
                x: 1.0,
                y: 1.0,
                z: 1.0,
            }),
        )
        .unwrap();
        dom.set_property(part, "Transparency", Variant::Float32(transparency))
            .unwrap();
    }
    let scene = Scene::from_dom(&dom, &database).unwrap();
    let elements = gui_layout_with(scene.gui_screens(), [32.0, 32.0], &mut Typesetter::new());
    let viewport = elements[0].viewport.as_ref().unwrap();
    let parts: Vec<&Part> = viewport.parts.iter().collect();

    let (instances, runs) = batch(&parts, Vec3::new(0.0, 0.0, 10.0));

    assert_eq!(instances.len(), 4);
    assert_eq!(runs.len(), 2);
    assert!(!runs[0].blended && runs[0].instances == (0..2));
    assert!(runs[1].blended && runs[1].instances == (2..4));
    // The far pane (z = -5) is uploaded before the near one (z = 5).
    assert_eq!(instances[2].center().z, -5.0);
    assert_eq!(instances[3].center().z, 5.0);
}

// The editor's view of a frame lays the bake over the background the way
// the GUI pass does: the empty clear shows the background (itself over the
// backdrop), an opaque texel shows through `ImageTransparency`, and the
// tint multiplies in linear light.
#[test]
fn a_frame_drawn_alone_composites_as_the_gui_does() {
    let look = Look {
        tint: [1.0, 1.0, 1.0],
        alpha: 0.5,
        background: [0.0, 0.0, 0.0],
        background_alpha: 0.5,
    };
    let mut pixels = vec![0, 0, 0, 0, 255, 255, 255, 255];
    look.composite(&mut pixels, [1.0, 1.0, 1.0]);
    // Black at half over white is 0.5 encoded; white at half over that 0.75.
    assert_eq!(&pixels[..4], &[128, 128, 128, 255]);
    assert_eq!(&pixels[4..], &[191, 191, 191, 255]);

    let red = Look {
        tint: [1.0, 0.0, 0.0],
        alpha: 1.0,
        ..look
    };
    let mut pixels = vec![255, 255, 255, 255];
    red.composite(&mut pixels, [0.0, 0.0, 0.0]);
    assert_eq!(pixels, [255, 0, 0, 255]);
}

/// [`place`] with the frame's cube a `MeshPart` instead, whose mesh is one
/// triangle filling the lower left half of its box.
fn mesh_place() -> (WeakDom, rbx_mesh::SkinnedMesh) {
    let mut dom = place();
    let frame = dom
        .root_refs()
        .iter()
        .flat_map(|&root| dom.get(root).unwrap().children().to_vec())
        .find(|&child| dom.get(child).unwrap().class() == "ViewportFrame")
        .unwrap();
    let cube = dom
        .get(frame)
        .unwrap()
        .children()
        .iter()
        .copied()
        .find(|&child| dom.get(child).unwrap().class() == "Part")
        .unwrap();
    dom.remove(cube);
    let part = dom.new_instance("MeshPart", "Head", Some(frame));
    for (name, value) in [
        ("CFrame", cframe(0.0, 0.0, 0.0)),
        ("MeshId", Variant::String("rbxassetid://7".to_owned())),
        (
            "size",
            Variant::Vector3(Vector3Data {
                x: 2.0,
                y: 2.0,
                z: 2.0,
            }),
        ),
        ("Color3uint8", Variant::Color3uint8 { r: 255, g: 0, b: 0 }),
    ] {
        dom.set_property(part, name, value).unwrap();
    }
    let vertex = |x: f32, y: f32| rbx_mesh::Vertex {
        position: [x, y, 0.0],
        normal: [0.0, 0.0, 1.0],
        uv: [0.0, 0.0],
        color: [255; 4],
    };
    let mesh = rbx_mesh::SkinnedMesh::from(rbx_mesh::Mesh {
        version: (4, 1),
        vertices: vec![vertex(-1.0, -1.0), vertex(1.0, -1.0), vertex(-1.0, 1.0)],
        indices: vec![0, 1, 2],
        lods: Vec::new(),
        bounds: rbx_mesh::Aabb {
            min: [-1.0; 3],
            max: [1.0; 3],
        },
    });
    (dom, mesh)
}

/// Every GUI re-plan asks every frame to join its meshes again; a frame
/// whose assets are the very same keeps the join it has (twenty avatar
/// frames re-joined on each batch held the render thread for seconds).
#[test]
fn a_frame_joins_its_meshes_again_only_when_they_change() {
    let database = ReflectionDatabase::embedded();
    let (dom, mesh) = mesh_place();
    let mut scene = Scene::from_dom(&dom, &database).unwrap();
    let landed = std::collections::HashMap::from([(AssetRef::Id(7), std::sync::Arc::new(mesh))]);
    let none = std::collections::HashMap::new();
    let joins = |scene: &mut Scene| {
        let mut joins = Vec::new();
        scene.each_viewport(&mut |viewport| joins.push(viewport.meshes.joins));
        joins
    };
    scene.resolve_viewport_meshes(&landed, &none);
    scene.resolve_viewport_meshes(&landed, &none);
    assert_eq!(joins(&mut scene), [1]);
    let again = std::collections::HashMap::from([(
        AssetRef::Id(7),
        std::sync::Arc::new((*landed[&AssetRef::Id(7)]).clone()),
    )]);
    scene.resolve_viewport_meshes(&again, &none);
    assert_eq!(joins(&mut scene), [2]);
}

/// A game animating what a frame shows moves its parts every step: each
/// is drawn where it stands now off the join the frame has, never a new one.
#[test]
fn a_part_moved_in_a_frame_keeps_its_join() {
    let database = ReflectionDatabase::embedded();
    let (mut dom, mesh) = mesh_place();
    let mut scene = Scene::from_dom(&dom, &database).unwrap();
    let landed = std::collections::HashMap::from([(AssetRef::Id(7), std::sync::Arc::new(mesh))]);
    let none = std::collections::HashMap::new();
    scene.resolve_viewport_meshes(&landed, &none);
    let frame = (dom.root_refs().iter())
        .flat_map(|&root| dom.get(root).unwrap().children().to_vec())
        .find(|&child| dom.get(child).unwrap().class() == "ViewportFrame")
        .unwrap();
    let part = (dom.get(frame).unwrap().children().iter().copied())
        .find(|&child| dom.get(child).unwrap().class() == "MeshPart")
        .unwrap();
    dom.set_property(part, "CFrame", cframe(1.0, 2.0, 3.0))
        .unwrap();
    assert_eq!(
        scene.repose_viewport(&dom, &database, frame, &[(frame, part)]),
        Some(false)
    );

    let mut fresh = Scene::from_dom(&dom, &database).unwrap();
    fresh.resolve_viewport_meshes(&landed, &none);
    let drawn = |scene: &mut Scene| {
        let mut drawn = Vec::new();
        scene.each_viewport(&mut |viewport| {
            drawn.push((
                viewport.meshes.joins,
                viewport.meshes.instances[0].model,
                viewport.parts.clone(),
            ))
        });
        drawn
    };
    let (moved, fresh) = (drawn(&mut scene), drawn(&mut fresh));
    assert_eq!(moved[0].0, 1, "joined once");
    assert_eq!(moved[0].1, fresh[0].1);
    assert_eq!(moved[0].2, fresh[0].2);
}

/// The first frame of `scene`, drawn at [`SIZE`].
fn bake(device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene) -> Vec<u8> {
    let quality = QualityLevel::default().profile();
    let material_layout = material::layout(device);
    let materials = Materials::new(device, queue, &material_layout, scene.materials(), &quality);
    let mut viewports = Viewports::new(device, queue, &material_layout, &quality);
    let mut atlas = Atlas::new(device, queue, &[], &crate::load::Answered::new(), &quality);
    let mut fonts = Typesetter::new();
    let mut elements = gui_layout_with(
        scene.gui_screens(),
        [SIZE.0 as f32, SIZE.1 as f32],
        &mut fonts,
    );
    viewports.bake_all(
        device,
        queue,
        &materials.bind_group,
        &mut atlas,
        "test",
        &mut elements,
    );
    let image = elements[0].image.as_ref().expect("the frame baked");
    read_back(device, queue, &viewports.textures[&image.asset])
}

#[test]
fn a_mesh_part_in_a_frame_draws_its_mesh_not_its_box() {
    let Some((device, queue)) = crate::gpu::for_tests() else {
        return;
    };
    let database = ReflectionDatabase::embedded();
    let (dom, mesh) = mesh_place();
    let mut scene = Scene::from_dom(&dom, &database).unwrap();
    let (meshes, _) = scene.viewport_mesh_assets();
    assert_eq!(meshes, [AssetRef::Id(7)]);
    let landed = std::collections::HashMap::from([(AssetRef::Id(7), std::sync::Arc::new(mesh))]);
    scene.resolve_viewport_meshes(&landed, &std::collections::HashMap::new());

    let pixels = bake(&device, &queue, &scene);
    let at = |x: u32, y: u32| {
        let start = ((y * SIZE.0 + x) * 4) as usize;
        pixels[start..start + 4].to_vec()
    };
    // Lower left of the middle: inside the triangle. Upper right: inside
    // the box the triangle replaced, and nothing drawn there now.
    let inside = at(SIZE.0 / 2 - 2, SIZE.1 / 2 + 1);
    assert!(
        inside[0] > 150 && inside[1] < 20 && inside[3] == 255,
        "the triangle is drawn red: {inside:?}"
    );
    assert_eq!(at(SIZE.0 / 2 + 1, SIZE.1 / 2 - 2)[3], 0, "the box is gone");
}

/// A union saved with its mesh alone (a ball with a cylinder taken out)
/// draws that mesh, in its own colours.
#[test]
fn a_union_in_a_frame_draws_its_mesh_not_its_box() {
    let Some((device, queue)) = crate::gpu::for_tests() else {
        return;
    };
    let database = ReflectionDatabase::embedded();
    let (mut dom, _) = mesh_place();
    let part = (crate::scene::descendants(&dom))
        .find(|&part| dom.get(part).unwrap().class() == "MeshPart")
        .unwrap();
    dom.set_class(part, "UnionOperation").unwrap();
    let raw = include_bytes!("../../../../../../assets/tests/csg/BallMinusCylinder.solidmesh");
    let cube = |side: f32| {
        Variant::Vector3(Vector3Data {
            x: side,
            y: side,
            z: side,
        })
    };
    let mesh = Variant::Unknown {
        type_id: 0x1c,
        raw: raw.to_vec().into(),
    };
    for (name, value) in [
        ("size", cube(6.0)),
        ("InitialSize", cube(8.0)),
        ("SolidMeshHolder", mesh),
    ] {
        dom.set_property(part, name, value).unwrap();
    }
    let mut scene = Scene::from_dom(&dom, &database).unwrap();
    scene.resolve_viewport_unions(&HashMap::new(), &mut Default::default());

    let pixels = bake(&device, &queue, &scene);
    let red = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 100 && p[1] < 20 && p[2] < 20 && p[3] == 255);
    assert!(red.count() > 20, "the ball is drawn red");
    let corner = (SIZE.1 / 2 + 8) * SIZE.0 + SIZE.0 / 2 + 8;
    assert_eq!(pixels[corner as usize * 4 + 3], 0, "the box is gone");
}

/// A camera pose as a `CFrame`, looking from `eye` at `target`.
fn look_at(eye: Vec3, target: Vec3) -> Variant {
    let world = glam::camera::rh::view::look_at_mat4(eye, target, Vec3::Y).inverse();
    let axes = [world.x_axis, world.y_axis, world.z_axis];
    Variant::CFrame(CFrameData {
        position: Vector3Data {
            x: eye.x,
            y: eye.y,
            z: eye.z,
        },
        rotation: std::array::from_fn(|i| axes[i % 3][i / 3]),
    })
}

/// One R15 part: its name, offset from the root, size and colour.
type Limb = (&'static str, [f32; 3], [f32; 3], [u8; 3]);

/// An R15 character's parts.
const R15: [Limb; 15] = [
    ("Head", [0.0, 1.5, 0.0], [1.2, 1.2, 1.2], [255, 220, 0]),
    ("UpperTorso", [0.0, 0.2, 0.0], [2.0, 1.6, 1.0], [0, 0, 255]),
    ("LowerTorso", [0.0, -0.8, 0.0], [2.0, 0.4, 1.0], [0, 0, 255]),
    (
        "LeftUpperArm",
        [-1.5, 0.35, 0.0],
        [1.0, 0.8, 1.0],
        [255, 220, 0],
    ),
    (
        "LeftLowerArm",
        [-1.5, -0.25, 0.0],
        [1.0, 0.6, 1.0],
        [255, 220, 0],
    ),
    (
        "LeftHand",
        [-1.5, -0.8, 0.0],
        [1.0, 0.4, 1.0],
        [255, 220, 0],
    ),
    (
        "RightUpperArm",
        [1.5, 0.35, 0.0],
        [1.0, 0.8, 1.0],
        [255, 220, 0],
    ),
    (
        "RightLowerArm",
        [1.5, -0.25, 0.0],
        [1.0, 0.6, 1.0],
        [255, 220, 0],
    ),
    (
        "RightHand",
        [1.5, -0.8, 0.0],
        [1.0, 0.4, 1.0],
        [255, 220, 0],
    ),
    (
        "LeftUpperLeg",
        [-0.5, -1.5, 0.0],
        [1.0, 0.8, 1.0],
        [0, 160, 0],
    ),
    (
        "LeftLowerLeg",
        [-0.5, -2.2, 0.0],
        [1.0, 0.6, 1.0],
        [0, 160, 0],
    ),
    ("LeftFoot", [-0.5, -2.8, 0.0], [1.0, 0.4, 1.0], [0, 160, 0]),
    (
        "RightUpperLeg",
        [0.5, -1.5, 0.0],
        [1.0, 0.8, 1.0],
        [0, 160, 0],
    ),
    (
        "RightLowerLeg",
        [0.5, -2.2, 0.0],
        [1.0, 0.6, 1.0],
        [0, 160, 0],
    ),
    ("RightFoot", [0.5, -2.8, 0.0], [1.0, 0.4, 1.0], [0, 160, 0]),
];

/// A shop's outfit preview: a full-screen `ViewportFrame` with a
/// `WorldModel` holding an R15 character standing away from the origin,
/// seen through a camera the script never parented, so the frame knows it
/// only by the pose it carries (`CameraCFrame`/`CameraFieldOfView`, what
/// the simulation writes for it) and `CurrentCamera` names an instance
/// the renderer's copy of the game does not hold.
fn avatar_place(root: Vec3, eye: Vec3) -> WeakDom {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    dom.new_instance("Part", "Part", Some(workspace));
    let gui = dom.new_instance("ScreenGui", "ScreenGui", None);
    dom.set_property(gui, "ScreenInsets", Variant::Enum(0))
        .unwrap();
    let frame = dom.new_instance("ViewportFrame", "ViewportFrame", Some(gui));
    dom.set_property(frame, "Size", whole()).unwrap();
    dom.set_property(frame, "BackgroundTransparency", Variant::Float32(1.0))
        .unwrap();
    let loose = rbx_dom::Ref::new(dom.next_ref() + 1000);
    for (name, value) in [
        ("CurrentCamera", Variant::Ref(loose)),
        ("CameraCFrame", look_at(eye, root)),
        ("CameraFieldOfView", Variant::Float32(70f32.to_radians())),
    ] {
        dom.set_property(frame, name, value).unwrap();
    }
    let world = dom.new_instance("WorldModel", "WorldModel", Some(frame));
    let model = dom.new_instance("Model", "Character", Some(world));
    dom.new_instance("Humanoid", "Humanoid", Some(model));
    let hrp = dom.new_instance("Part", "HumanoidRootPart", Some(model));
    dom.set_property(hrp, "Transparency", Variant::Float32(1.0))
        .unwrap();
    for (name, offset, size, [r, g, b]) in R15 {
        let part = dom.new_instance("Part", name, Some(model));
        let at = root + Vec3::from(offset);
        for (property, value) in [
            ("CFrame", cframe(at.x, at.y, at.z)),
            (
                "size",
                Variant::Vector3(Vector3Data {
                    x: size[0],
                    y: size[1],
                    z: size[2],
                }),
            ),
            ("Color3uint8", Variant::Color3uint8 { r, g, b }),
        ] {
            dom.set_property(part, property, value).unwrap();
        }
    }
    dom.set_property(hrp, "CFrame", cframe(root.x, root.y, root.z))
        .unwrap();
    dom
}

/// The avatar shows whole, head to feet, from a few studs and pulled back:
/// each part's middle lands on a pixel of its own colour.
#[test]
fn an_r15_avatar_in_a_frame_shows_head_to_feet() {
    let Some((device, queue)) = crate::gpu::for_tests() else {
        return;
    };
    const AVATAR: (u32, u32) = (60, 90);
    let database = ReflectionDatabase::embedded();
    let root = Vec3::new(37.0, 3.0, -12.0);
    for offset in [Vec3::new(0.0, 1.5, -6.0), Vec3::new(0.0, 4.0, -14.0)] {
        let dom = avatar_place(root, root + offset);
        let scene = Scene::from_dom(&dom, &database).unwrap();
        let quality = QualityLevel::default().profile();
        let material_layout = material::layout(&device);
        let materials = Materials::new(
            &device,
            &queue,
            &material_layout,
            scene.materials(),
            &quality,
        );
        let mut viewports = Viewports::new(&device, &queue, &material_layout, &quality);
        let mut atlas = Atlas::new(
            &device,
            &queue,
            &[],
            &crate::load::Answered::new(),
            &quality,
        );
        let mut fonts = Typesetter::new();
        let mut elements = gui_layout_with(
            scene.gui_screens(),
            [AVATAR.0 as f32, AVATAR.1 as f32],
            &mut fonts,
        );
        viewports.bake_all(
            &device,
            &queue,
            &materials.bind_group,
            &mut atlas,
            "test",
            &mut elements,
        );
        let viewport = elements[0].viewport.as_ref().expect("a viewport frame");
        let camera = viewport.camera.expect("the frame looks through its pose");
        let image = elements[0].image.as_ref().expect("the frame baked");
        let pixels = read_back(&device, &queue, &viewports.textures[&image.asset]);

        let projection = camera.view_projection(AVATAR.0 as f32 / AVATAR.1 as f32);
        for (name, at, _, color) in R15 {
            let clip = projection * (root + Vec3::from(at)).extend(1.0);
            let ndc = clip.truncate() / clip.w;
            let x = ((ndc.x + 1.0) / 2.0 * AVATAR.0 as f32) as u32;
            let y = ((1.0 - ndc.y) / 2.0 * AVATAR.1 as f32) as u32;
            assert!(x < AVATAR.0 && y < AVATAR.1, "{name} is off the frame");
            let start = ((y * AVATAR.0 + x) * 4) as usize;
            let pixel = &pixels[start..start + 4];
            let strongest = (0..3).max_by_key(|&c| color[c]).unwrap();
            assert!(
                pixel[3] == 255 && pixel[strongest] > 60,
                "{name} at {offset} is drawn: {pixel:?} at ({x}, {y})"
            );
        }
    }
}
