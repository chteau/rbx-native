//! A layered garment on a dynamic head follows its face: a green ribbon
//! worn (through a `WrapLayer`) in front of a red head ribbon skinned half
//! to a `skull` bone and half to a `jaw` face bone drops its lower half with
//! the head's when `JawDrop` is written, as a patch, on the GPU's skinning
//! pass and on the CPU's alike. The garment has no skin of its own: the
//! head lends it its face bones.
//!
//! The meshes are written here (`version 5.00` with a FACS block for the
//! head, `version 4.00` without bones for the garment and the cage) and
//! served from the local asset cache as `rbxasset://rbx-native-local/...`.
//!
//! Needs a GPU. Without one the test says so and passes, rather than being
//! `#[ignore]`d: a software rasteriser (Mesa's lavapipe,
//! `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json`) is enough.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use rbx_dom::{CFrameData, Instance, Ref, Variant, Vector3Data, WeakDom};
use rbx_viewer::{Applied, Headless};

const SIZE: (u32, u32) = (160, 120);
const DRAIN: usize = 8;
const IDENTITY: [f32; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
/// `Enum.Material.SmoothPlastic`: no maps to fetch.
const SMOOTH_PLASTIC: u32 = 272;
const HEAD_PATH: &str = "rbx-native-local/tests/rbx_viewer-face-garment-head.mesh";
const GARMENT_PATH: &str = "rbx-native-local/tests/rbx_viewer-face-garment-beard.mesh";
const CAGE_PATH: &str = "rbx-native-local/tests/rbx_viewer-face-garment-cage.mesh";

const WORKSPACE: u32 = 1;
const RIG: u32 = 2;
const HEAD: u32 = 3;
const FACE_CONTROLS: u32 = 4;
const WRAP_TARGET: u32 = 5;
const ACCESSORY: u32 = 6;
const HANDLE: u32 = 7;
const WRAP_LAYER: u32 = 8;

/// Rows of the ribbons, top to bottom; the joint is the middle one.
const ROWS: [f32; 5] = [3.0, 1.5, 0.0, -1.5, -3.0];
/// How far the jaw bone moves down at `JawDrop` 1, in studs.
const DROP: f32 = 1.5;
/// How far in front of the head (towards the camera) the garment hangs.
const FRONT: f32 = -0.3;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/tests/TestPlace.rbxl")
}

/// A version 1 FACS matrix of one bone by one control.
fn matrix(value: f32) -> Vec<u8> {
    let mut out = 1u16.to_le_bytes().to_vec();
    out.extend(1u32.to_le_bytes());
    out.extend(1u32.to_le_bytes());
    out.extend(value.to_le_bytes());
    out
}

/// The FACS block: face bone `jaw`, control `c_JD` (`JawDrop`), which moves
/// the bone `DROP` studs down Y and does nothing else.
fn facs() -> Vec<u8> {
    let bones = b"jaw\0";
    let controls = b"c_JD\0";
    let mut transforms = Vec::new();
    for value in [0.0, -DROP, 0.0, 0.0, 0.0, 0.0] {
        transforms.extend(matrix(value));
    }
    let mut out = Vec::new();
    out.extend((bones.len() as u32).to_le_bytes());
    out.extend((controls.len() as u32).to_le_bytes());
    out.extend((transforms.len() as u64).to_le_bytes());
    out.extend(0u32.to_le_bytes()); // two-control correctives
    out.extend(0u32.to_le_bytes()); // three-control correctives
    out.extend(bones);
    out.extend(controls);
    out.extend(transforms);
    out
}

/// The vertices and faces of a ribbon `width` studs wide and six long down
/// native Y at depth `z`, facing −Z.
fn strip(width: f32, z: f32) -> (Vec<u8>, Vec<u8>, u32, u32) {
    let (mut vertices, mut faces) = (Vec::new(), Vec::new());
    for (row, &y) in ROWS.iter().enumerate() {
        for x in [-width / 2.0, width / 2.0] {
            for value in [x, y, z, 0.0, 0.0, -1.0, 0.0, 0.0] {
                vertices.extend(value.to_le_bytes());
            }
            vertices.extend([0, 0, 0, 127]); // tangent
            vertices.extend([255; 4]); // color
        }
        if row + 1 < ROWS.len() {
            let top = row as u32 * 2;
            for index in [top, top + 1, top + 2, top + 1, top + 3, top + 2] {
                faces.extend(index.to_le_bytes());
            }
        }
    }
    let rows = ROWS.len() as u32;
    (vertices, faces, rows * 2, (rows - 1) * 2)
}

/// The head: the top half weighted to `skull`, the bottom half to the face
/// bone `jaw`, the joint row split.
fn head() -> Vec<u8> {
    let (vertices, faces, vertex_count, face_count) = strip(1.0, 0.0);
    let names = b"skull\0jaw\0";
    let facs = facs();

    let mut out = b"version 5.00\n".to_vec();
    out.extend(32u16.to_le_bytes());
    out.extend(0u16.to_le_bytes()); // lod_type
    out.extend(vertex_count.to_le_bytes());
    out.extend(face_count.to_le_bytes());
    out.extend(0u16.to_le_bytes()); // num_lods
    out.extend(2u16.to_le_bytes()); // num_bones
    out.extend((names.len() as u32).to_le_bytes());
    out.extend(1u16.to_le_bytes()); // num_subsets
    out.push(0); // num_high_quality_lods
    out.push(0); // unused
    out.extend(1u32.to_le_bytes()); // facs_data_format
    out.extend((facs.len() as u32).to_le_bytes());
    out.extend(vertices);
    for &y in &ROWS {
        let weights: [u8; 4] = match y {
            y if y > 0.0 => [255, 0, 0, 0],
            0.0 => [128, 127, 0, 0],
            _ => [0, 255, 0, 0],
        };
        for _ in 0..2 {
            out.extend([0u8, 1, 0, 0]);
            out.extend(weights);
        }
    }
    out.extend(faces);
    for (name_offset, parent) in [(0u32, 0xFFFFu16), (6, 0)] {
        out.extend(name_offset.to_le_bytes());
        out.extend(parent.to_le_bytes());
        out.extend(parent.to_le_bytes());
        out.extend(0f32.to_le_bytes()); // culling
        for value in IDENTITY.iter().chain(&[0.0; 3]) {
            out.extend(value.to_le_bytes());
        }
    }
    out.extend(names);
    for word in [0, face_count, 0, vertex_count, 2] {
        out.extend(word.to_le_bytes());
    }
    for slot in 0..26u16 {
        let bone = if slot < 2 { slot } else { 0xFFFF };
        out.extend(bone.to_le_bytes());
    }
    out.extend(facs);
    out
}

/// A ribbon with no bones at all.
fn plain(width: f32, z: f32) -> Vec<u8> {
    let (vertices, faces, vertex_count, face_count) = strip(width, z);
    let mut out = b"version 4.00\n".to_vec();
    out.extend(24u16.to_le_bytes());
    out.extend(0u16.to_le_bytes()); // lod_type
    out.extend(vertex_count.to_le_bytes());
    out.extend(face_count.to_le_bytes());
    out.extend(0u16.to_le_bytes()); // num_lods
    out.extend(0u16.to_le_bytes()); // num_bones
    out.extend(0u32.to_le_bytes()); // sizeof_bone_names
    out.extend(0u16.to_le_bytes()); // num_subsets
    out.push(0); // num_high_quality_lods
    out.push(0); // unused
    out.extend(vertices);
    out.extend(faces);
    out
}

fn vector3([x, y, z]: [f32; 3]) -> Variant {
    Variant::Vector3(Vector3Data { x, y, z })
}

fn native(path: &str) -> Variant {
    Variant::String(format!("rbxasset://{path}"))
}

fn mesh_part(referent: u32, name: &str, mesh: &str, color: (u8, u8, u8)) -> Instance {
    let mut part = Instance::new(Ref::new(referent), "MeshPart", name);
    let properties = part.properties_mut();
    properties.insert("MeshId".to_string(), native(mesh));
    properties.insert("size".to_string(), vector3([1.0, 6.0, 0.2]));
    properties.insert("InitialSize".to_string(), vector3([1.0, 6.0, 0.2]));
    properties.insert(
        "CFrame".to_string(),
        Variant::CFrame(CFrameData {
            position: Vector3Data {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            rotation: IDENTITY,
        }),
    );
    properties.insert("Material".to_string(), Variant::Enum(SMOOTH_PLASTIC));
    let (r, g, b) = color;
    properties.insert("Color3uint8".to_string(), Variant::Color3uint8 { r, g, b });
    part
}

/// A rig of a red dynamic `Head` wearing a green `Beard` in front of it,
/// `JawDrop` at `jaw_drop`.
fn place(jaw_drop: f32) -> WeakDom {
    let mut dom = WeakDom::new();
    let mut add = |instance: Instance, parent: Option<u32>| {
        let referent = instance.referent();
        dom.insert(instance);
        dom.set_parent(referent, parent.map(Ref::new));
    };
    add(
        Instance::new(Ref::new(WORKSPACE), "Workspace", "Workspace"),
        None,
    );
    add(
        Instance::new(Ref::new(RIG), "Model", "Rig"),
        Some(WORKSPACE),
    );
    add(mesh_part(HEAD, "Head", HEAD_PATH, (255, 0, 0)), Some(RIG));
    let mut face = Instance::new(Ref::new(FACE_CONTROLS), "FaceControls", "FaceControls");
    face.properties_mut()
        .insert("JawDrop".to_string(), Variant::Float32(jaw_drop));
    add(face, Some(HEAD));
    let mut target = Instance::new(Ref::new(WRAP_TARGET), "WrapTarget", "WrapTarget");
    target
        .properties_mut()
        .insert("CageMeshId".to_string(), native(CAGE_PATH));
    add(target, Some(HEAD));
    add(
        Instance::new(Ref::new(ACCESSORY), "Accessory", "Beard"),
        Some(RIG),
    );
    add(
        mesh_part(HANDLE, "Handle", GARMENT_PATH, (0, 255, 0)),
        Some(ACCESSORY),
    );
    let mut layer = Instance::new(Ref::new(WRAP_LAYER), "WrapLayer", "WrapLayer");
    layer
        .properties_mut()
        .insert("ReferenceMeshId".to_string(), native(CAGE_PATH));
    add(layer, Some(HANDLE));
    dom.take_changes();
    dom
}

/// A renderer, with the lock that keeps these tests one at a time: three
/// devices starting side by side now and then lose one to the driver, and
/// a test that lost its device passes without having looked.
fn headless() -> Option<(Headless, std::sync::MutexGuard<'static, ()>)> {
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let turn = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // Once per run: two writes of the same cache entry at once trip over
    // each other's temporary file.
    static CACHED: std::sync::Once = std::sync::Once::new();
    CACHED.call_once(|| {
        let cache = rbx_assets::AssetCache::new(None).expect("the asset cache opens");
        for (path, bytes) in [
            (HEAD_PATH, head()),
            // Wider than the head, so the head never shows around it.
            (GARMENT_PATH, plain(1.2, FRONT)),
            (CAGE_PATH, plain(1.0, 0.0)),
        ] {
            cache.put_native(path, &bytes).expect("the mesh is cached");
        }
    });
    match Headless::load(&fixture(), false) {
        Ok(headless) => Some((headless, turn)),
        Err(why) => {
            println!("skipped: no GPU to render with ({why})");
            None
        }
    }
}

fn settle(headless: &mut Headless) {
    let until = Instant::now() + Duration::from_secs(20);
    while Instant::now() < until {
        let swapped = headless.swap_assets();
        if headless.assets_in_flight() == 0 && !swapped {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("the meshes never landed");
}

fn frame(headless: &mut Headless) -> Vec<u8> {
    for _ in 0..DRAIN {
        headless.render_frame(SIZE.0, SIZE.1).expect("a frame");
    }
    headless.take_frame().expect("the last frame");
    headless.render_frame(SIZE.0, SIZE.1).expect("a frame");
    headless
        .take_frame()
        .expect("the compared frame")
        .expect("one frame in flight")
        .pixels
}

/// The green garment, however it is lit.
fn green(pixel: &[u8]) -> bool {
    let [r, g, b] = [pixel[0], pixel[1], pixel[2]].map(u16::from);
    g > 30 && g > 2 * r + 8 && g > 2 * b + 8
}

/// The red head, however it is lit.
fn red(pixel: &[u8]) -> bool {
    let [r, g, b] = [pixel[0], pixel[1], pixel[2]].map(u16::from);
    r > 30 && r > 2 * g + 8 && r > 2 * b + 8
}

/// Pixels `is` picks whose row, as a fraction of the frame, passes `inside`.
fn count(pixels: &[u8], is: fn(&[u8]) -> bool, inside: impl Fn(f32) -> bool) -> usize {
    let (width, height) = (SIZE.0 as usize, SIZE.1 as usize);
    (0..height)
        .flat_map(|row| (0..width).map(move |column| (row, column)))
        .filter(|&(row, column)| {
            let at = (row * width + column) * 4;
            is(&pixels[at..at + 4]) && inside((row as f32 + 0.5) / height as f32)
        })
        .count()
}

/// Rows below where the resting ribbons end and above where the dropped
/// ones do (see `dynamic_head.rs`).
fn below_the_rest_end(row: f32) -> bool {
    row > 0.83
}

fn assert_closed(pixels: &[u8]) {
    assert!(count(pixels, green, |_| true) > 200, "the garment is drawn");
    assert_eq!(
        count(pixels, green, below_the_rest_end),
        0,
        "at rest nothing hangs below the garment's end"
    );
}

/// The garment dropped with the jaw: it reaches below where it ended, still
/// covers the skull, and the head's own dropped jaw stays behind it.
fn assert_open(pixels: &[u8]) {
    assert!(
        count(pixels, green, below_the_rest_end) > 20,
        "the garment follows the dropped jaw below where it ended"
    );
    assert!(
        count(pixels, green, |row| row < 0.4) > 20,
        "the garment over the skull stays where it was"
    );
    assert_eq!(
        count(pixels, red, |_| true),
        0,
        "the head's jaw does not drop out from under the garment"
    );
}

fn write_jaw_drop(headless: &mut Headless, dom: &mut WeakDom, value: f32) {
    dom.set_property(Ref::new(FACE_CONTROLS), "JawDrop", Variant::Float32(value))
        .expect("a FaceControls takes JawDrop");
    let changes = dom.take_changes();
    assert_eq!(
        headless.apply_changes(dom, &changes).expect("applies"),
        Applied::Patched,
        "a control write is a patch, not a reload"
    );
    settle(headless);
}

fn opened(headless: &mut Headless, jaw_drop: f32) -> WeakDom {
    let dom = place(jaw_drop);
    headless.reload(&dom).expect("the DOM rebuilds");
    settle(headless);
    headless.open_at([0.0, 0.0, -9.0], [0.0, 0.0, 0.0], 70.0);
    dom
}

#[test]
fn a_garment_on_a_dynamic_head_drops_with_its_jaw() {
    let Some((mut headless, _turn)) = headless() else {
        return;
    };
    let mut dom = opened(&mut headless, 0.0);
    let rest = frame(&mut headless);
    assert_closed(&rest);
    assert_eq!(count(&rest, red, |_| true), 0, "the garment hides the head");

    write_jaw_drop(&mut headless, &mut dom, 1.0);
    assert_open(&frame(&mut headless));
    write_jaw_drop(&mut headless, &mut dom, 0.0);
    assert_eq!(frame(&mut headless), rest, "the rest face draws as before");
}

#[test]
fn a_place_opened_mid_expression_wears_the_garment_on_the_open_jaw() {
    let Some((mut headless, _turn)) = headless() else {
        return;
    };
    opened(&mut headless, 1.0);
    assert_open(&frame(&mut headless));
}

/// Pixels that differ between two frames by more than rounding.
fn changed(a: &[u8], b: &[u8]) -> usize {
    let (a, b) = (a.as_chunks::<4>().0, b.as_chunks::<4>().0);
    a.iter()
        .zip(b)
        .filter(|(a, b)| (0..3).any(|c| a[c].abs_diff(b[c]) > 8))
        .count()
}

#[test]
fn the_gpu_poses_the_garment_as_the_cpu_does() {
    let Some((mut headless, _turn)) = headless() else {
        return;
    };
    if !headless.skins_on_gpu() {
        println!("skipped: this device skins on the CPU only");
        return;
    }
    let mut dom = opened(&mut headless, 0.0);
    write_jaw_drop(&mut headless, &mut dom, 1.0);
    let gpu = frame(&mut headless);
    assert_open(&gpu);
    headless.set_skins_on_gpu(false);
    let cpu = frame(&mut headless);
    assert_open(&cpu);
    let differing = changed(&gpu, &cpu);
    assert!(
        differing <= 8,
        "{differing} pixels differ between the GPU and the CPU pose"
    );
}
