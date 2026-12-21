//! A part switched to a material the place had never used is patched in
//! place, the material arrays taking one more layer, instead of the whole
//! scene being rebuilt: a game dressing its characters in new materials
//! mid-play rebuilt a heavy place once per new material.
//!
//! Needs a GPU. Without one the test says so and passes (see `isolation.rs`).

use std::path::PathBuf;

use rbx_dom::{CFrameData, Instance, Ref, Variant, Vector3Data, WeakDom};
use rbx_viewer::{Applied, Headless};

const SIZE: (u32, u32) = (96, 72);
const WORKSPACE: u32 = 1;
const PART: u32 = 2;
/// `Enum.Material.Neon` and `Wood`.
const NEON: u32 = 288;
const WOOD: u32 = 512;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/tests/TestPlace.rbxl")
}

fn place() -> WeakDom {
    let mut dom = WeakDom::new();
    dom.insert(Instance::new(Ref::new(WORKSPACE), "Workspace", "Workspace"));
    let mut part = Instance::new(Ref::new(PART), "Part", "Part");
    let properties = part.properties_mut();
    properties.insert(
        "size".into(),
        Variant::Vector3(Vector3Data {
            x: 4.0,
            y: 4.0,
            z: 4.0,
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
    dom.set_parent(Ref::new(WORKSPACE), None);
    dom.set_parent(Ref::new(PART), Some(Ref::new(WORKSPACE)));
    dom.take_changes();
    dom
}

#[test]
fn a_material_the_place_never_used_is_patched_not_rebuilt() {
    let mut headless = match Headless::load(&fixture(), false) {
        Ok(headless) => headless,
        Err(why) => {
            println!("skipped: no GPU to render with ({why})");
            return;
        }
    };
    let mut dom = place();
    headless.reload(&dom).expect("the DOM rebuilds");
    headless.open_at([0.0, 2.0, -10.0], [0.0, 0.0, 0.0], 70.0);
    headless.render_frame(SIZE.0, SIZE.1).expect("a frame");

    for material in [NEON, WOOD, NEON] {
        dom.set_property(Ref::new(PART), "Material", Variant::Enum(material))
            .expect("a part takes a Material");
        let changes = dom.take_changes();
        assert_eq!(
            headless.apply_changes(&dom, &changes).expect("applies"),
            Applied::Patched
        );
        headless.render_frame(SIZE.0, SIZE.1).expect("a frame");
    }
    headless.take_frame().expect("the last frame");
}
