//! A `SurfaceLight` against Studio 0.751: under Future it lights the face it
//! sits on, however short its `Range`, and nothing on the part's other faces.
//! Studio's white 4-stud face reads 121 of 255 at Brightness 0.2 in the dark,
//! and 251 at 2.
//!
//! Needs a GPU. Without one the test says so and passes, the same way
//! `isolation.rs` does.

use rbx_dom::{CFrameData, Instance, Ref, Variant, Vector3Data, WeakDom};
use rbx_viewer::{Headless, QualityLevel};

const SIZE: (u32, u32) = (160, 160);
const DRAIN: usize = 8;
const SMOOTH_PLASTIC: u32 = 272;
const FUTURE: u32 = 4;
const BACK: u32 = 2;

/// A white block in a black, unlit Future place, a `SurfaceLight` on its back
/// face (+Z).
fn place(brightness: f32) -> WeakDom {
    let mut dom = WeakDom::new();
    let mut add = |id: u32, class: &str, parent: Option<u32>, set: &[(&str, Variant)]| {
        let mut instance = Instance::new(Ref::new(id), class, class);
        for (name, value) in set {
            instance
                .properties_mut()
                .insert((*name).into(), value.clone());
        }
        dom.insert(instance);
        dom.set_parent(Ref::new(id), parent.map(Ref::new));
    };
    let black = Variant::Color3uint8 { r: 0, g: 0, b: 0 };
    add(1, "Workspace", None, &[]);
    add(
        2,
        "Lighting",
        None,
        &[
            ("Technology", Variant::Enum(FUTURE)),
            ("Brightness", Variant::Float32(0.0)),
            ("Ambient", black.clone()),
            ("OutdoorAmbient", black),
            ("EnvironmentDiffuseScale", Variant::Float32(0.0)),
            ("EnvironmentSpecularScale", Variant::Float32(0.0)),
        ],
    );
    let zero = Vector3Data {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    let size = Vector3Data {
        x: 4.0,
        y: 4.0,
        z: 1.0,
    };
    add(
        3,
        "Part",
        Some(1),
        &[
            ("size", Variant::Vector3(size)),
            (
                "CFrame",
                Variant::CFrame(CFrameData {
                    position: zero,
                    rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
                }),
            ),
            (
                "Color3uint8",
                Variant::Color3uint8 {
                    r: 255,
                    g: 255,
                    b: 255,
                },
            ),
            ("Material", Variant::Enum(SMOOTH_PLASTIC)),
        ],
    );
    add(
        4,
        "SurfaceLight",
        Some(3),
        &[
            ("Face", Variant::Enum(BACK)),
            ("Brightness", Variant::Float32(brightness)),
            ("Range", Variant::Float32(2.0)),
            ("Angle", Variant::Float32(0.0)),
        ],
    );
    dom.take_changes();
    dom
}

/// The middle of the picture from `z` studs along the light, `None` without
/// a GPU.
fn middle(brightness: f32, z: f32) -> Option<u8> {
    let dom = place(brightness);
    let mut headless = match Headless::from_dom(&dom, false) {
        Ok(headless) => headless,
        Err(why) => {
            println!("no GPU: {why}");
            return None;
        }
    };
    headless.open_at([0.0, 0.0, z], [0.0; 3], 70.0);
    headless.set_quality(QualityLevel::Level(QualityLevel::MAX));
    for _ in 0..DRAIN {
        headless.render_frame(SIZE.0, SIZE.1).expect("a frame");
    }
    headless.take_frame().expect("the last frame");
    headless.render_frame(SIZE.0, SIZE.1).expect("a frame");
    let frame = headless.take_frame().expect("the compared frame");
    let pixels = frame.expect("one frame in flight").pixels;
    let at = ((SIZE.1 / 2 * SIZE.0 + SIZE.0 / 2) * 4) as usize;
    Some(pixels[at])
}

#[test]
fn a_surface_light_lights_the_face_it_sits_on() {
    for (brightness, studio) in [(0.2_f32, 121_u8), (2.0, 251)] {
        let Some(face) = middle(brightness, 12.0) else {
            println!("skipped: no GPU to render with");
            return;
        };
        assert!(face.abs_diff(studio) <= 12, "{brightness}: {face}");
    }
    let behind = middle(2.0, -12.0).expect("the same GPU");
    assert!(behind < 12, "{behind}");
}
