//! A capture comes back in RGBA even while the viewport streams its frames
//! in BGRA for GPUI: 0.4.1 handed `screen_capture` and template thumbnails
//! the streamed order, so every capture had red and blue swapped.
//!
//! Needs a GPU. Without one the test says so and passes, the same way
//! `isolation.rs` does.

use rbx_dom::{CFrameData, Instance, Ref, Variant, Vector3Data, WeakDom};
use rbx_viewer::Headless;

const SIZE: (u32, u32) = (160, 120);
const WORKSPACE: u32 = 1;
const BLOCK: u32 = 2;

/// `Workspace { Block }`: one red block in the middle of the view.
fn place() -> WeakDom {
    let mut dom = WeakDom::new();
    dom.insert(Instance::new(Ref::new(WORKSPACE), "Workspace", "Workspace"));
    let mut block = Instance::new(Ref::new(BLOCK), "Part", "Block");
    let properties = block.properties_mut();
    properties.insert(
        "size".to_string(),
        Variant::Vector3(Vector3Data {
            x: 4.0,
            y: 4.0,
            z: 4.0,
        }),
    );
    properties.insert(
        "CFrame".to_string(),
        Variant::CFrame(CFrameData {
            position: Vector3Data {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        }),
    );
    properties.insert(
        "Color3uint8".to_string(),
        Variant::Color3uint8 { r: 255, g: 0, b: 0 },
    );
    dom.insert(block);
    dom.set_parent(Ref::new(WORKSPACE), None);
    dom.set_parent(Ref::new(BLOCK), Some(Ref::new(WORKSPACE)));
    dom.take_changes();
    dom
}

fn middle(pixels: &[u8]) -> [u8; 3] {
    let at = (((SIZE.1 / 2) * SIZE.0 + SIZE.0 / 2) * 4) as usize;
    [pixels[at], pixels[at + 1], pixels[at + 2]]
}

fn red([r, g, b]: [u8; 3]) -> bool {
    r > 120 && u16::from(g) * 2 < u16::from(r) && u16::from(b) * 2 < u16::from(r)
}

#[test]
fn a_capture_is_rgba_while_the_viewport_streams_bgra() {
    let mut headless = match Headless::from_dom(&place(), false) {
        Ok(headless) => headless,
        Err(why) => {
            println!("skipped: no GPU to render with ({why})");
            return;
        }
    };
    headless.open_at([0.0, 0.0, -12.0], [0.0, 0.0, 0.0], 70.0);
    headless.set_bgra_frames(true);
    // A streamed frame in flight, as the viewport always has one.
    headless.render_frame(SIZE.0, SIZE.1).expect("a frame");

    let captured = headless.capture(SIZE.0, SIZE.1, None).expect("a capture");
    assert!(
        red(middle(&captured.pixels)),
        "{:?}",
        middle(&captured.pixels)
    );

    // The streamed frames themselves are still BGRA, red last.
    headless.render_frame(SIZE.0, SIZE.1).expect("a frame");
    let streamed = headless
        .take_frame()
        .expect("the streamed frame")
        .expect("one frame in flight");
    let [b, g, r] = middle(&streamed.pixels);
    assert!(red([r, g, b]), "{:?}", [b, g, r]);
}
