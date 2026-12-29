//! A viewer's GPU memory over a session of playtests: what a run uploads
//! goes when the run does, and a dropped viewer leaves its device as empty
//! as it found it.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rbx_dom::editable::{self, Editable, MeshSource, Pixels, Triangles};
use rbx_dom::{CFrameData, Content, Instance, Ref, Variant, Vector3Data, WeakDom};

use super::*;
use crate::gpu::report::{by_label, Held};

/// A script's `EditableMesh` as the VM publishes it.
struct Built(Triangles);

impl MeshSource for Built {
    fn version(&self) -> u64 {
        0
    }

    fn triangles(&self) -> Triangles {
        self.0.clone()
    }

    fn into_any(self: Arc<Self>) -> Arc<dyn std::any::Any + Send + Sync> {
        self
    }
}

/// A device of the test's own rather than `gpu::for_tests`'s shared one, so
/// its allocator report holds nothing another test uploaded.
fn own_device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let adapter = gpu::adapter(&gpu::instance(), None)
        .map_err(|err| eprintln!("skipped: {err}"))
        .ok()?;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()
}

fn images(device: &wgpu::Device) -> Held {
    by_label(device)
        .and_then(|labels| labels.get("rbxview image").copied())
        .unwrap_or_default()
}

fn place() -> WeakDom {
    let mut dom = WeakDom::new();
    dom.insert(Instance::new(Ref::new(1), "Workspace", "Workspace"));
    dom.set_parent(Ref::new(1), None);
    dom
}

/// `place` with what a LocalScript adds while it plays: a part made of an
/// `EditableMesh` and painted with an `EditableImage`.
fn playing(mesh: Ref, image: Ref) -> WeakDom {
    let mut dom = place();
    let mut part = Instance::new(Ref::new(2), "MeshPart", "Painted");
    let properties = part.properties_mut();
    properties.insert(
        "MeshContent".into(),
        Variant::Content(Content::Object(mesh)),
    );
    properties.insert(
        "TextureContent".into(),
        Variant::Content(Content::Object(image)),
    );
    properties.insert(
        "size".into(),
        Variant::Vector3(Vector3Data {
            x: 2.0,
            y: 2.0,
            z: 1.0,
        }),
    );
    properties.insert(
        "CFrame".into(),
        Variant::CFrame(CFrameData {
            position: Vector3Data {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        }),
    );
    dom.insert(part);
    dom.set_parent(Ref::new(2), Some(Ref::new(1)));
    dom
}

fn reload(headless: &mut Headless, dom: &WeakDom) {
    headless.reload(dom).expect("reloads");
    let started = Instant::now();
    while headless.swap_assets() || headless.assets_in_flight() > 0 {
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}

/// A playtest's script repainting an `EditableImage` on a part names a new
/// image each time (see `textures::editable_version_key`), and every one of
/// them stayed uploaded for the rest of the session: half a gigabyte a
/// playtest for a 1024 px image painted five times a second. Only the
/// version drawn is held now, and nothing of a run once it stops.
#[test]
fn a_session_of_playtests_painting_editable_images_keeps_its_vram_flat() {
    let Some((device, queue)) = own_device() else {
        return;
    };
    if by_label(&device).is_none() {
        eprintln!("skipped: this backend keeps no allocator report (Metal, GL)");
        return;
    }
    let edit = place();
    let mut headless = Headless::build(
        &edit,
        Toggles {
            textures: true,
            materials: false,
            lights: true,
            clock_time: None,
            show_development_gui: false,
        },
        ReflectionDatabase::embedded(),
        View::default(),
        3,
        Some(On::Given((device.clone(), queue.clone()))),
        false,
    )
    .expect("builds");
    // What the first run holds, playing and once stopped: every run after
    // it holds exactly as much.
    let mut first: Option<(Held, Held)> = None;
    for _run in 0..3 {
        let triangle = Triangles {
            positions: vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0]],
            normals: vec![[0.0, 0.0, -1.0]; 3],
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            colors: vec![[1.0; 4]; 3],
        };
        let mesh = editable::publish(Editable::Mesh(Arc::new(Built(triangle))));
        let pixels = Arc::new(Mutex::new(Pixels {
            width: 64,
            height: 64,
            rgba: vec![255; 64 * 64 * 4],
            version: 0,
        }));
        let image = editable::publish(Editable::Image(pixels.clone()));
        let play = playing(mesh, image);
        reload(&mut headless, &play);
        gpu::release(&device, &queue);
        let painted = images(&device);
        for version in 1..5 {
            editable::lock(&pixels).version = version;
            reload(&mut headless, &play);
            gpu::release(&device, &queue);
            assert_eq!(
                images(&device).count,
                painted.count,
                "repainted {version} times"
            );
        }

        editable::withdraw(mesh);
        editable::withdraw(image);
        reload(&mut headless, &edit);
        gpu::release(&device, &queue);
        let stopped = images(&device);
        assert_eq!(stopped.count + 1, painted.count, "the run's image went");
        let (played, after) = *first.get_or_insert((painted, stopped));
        assert_eq!(
            (painted.count, stopped.count),
            (played.count, after.count),
            "a later run held more"
        );
    }

    drop(headless);
    gpu::release(&device, &queue);
    let left: Vec<String> = by_label(&device)
        .unwrap_or_default()
        .into_keys()
        .filter(|label| label.starts_with("rbxview"))
        .collect();
    assert!(left.is_empty(), "a dropped viewer left {left:?} behind");
}
