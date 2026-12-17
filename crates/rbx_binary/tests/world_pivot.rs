//! A model's pivot moved here is held as `WorldPivot`, which Studio never
//! loads (`CanLoad` false): it must go out as `WorldPivotData`.

use rbx_binary::{deserialize, serialize};
use rbx_dom::{CFrameData, Variant, Vector3Data, WeakDom};

fn at(x: f32) -> CFrameData {
    CFrameData {
        position: Vector3Data { x, y: 0.0, z: 0.0 },
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    }
}

#[test]
fn an_edited_world_pivot_is_saved_as_world_pivot_data() {
    let mut dom = WeakDom::new();
    let edited = dom.new_instance("Model", "Edited", None);
    dom.set_property(
        edited,
        "WorldPivotData",
        Variant::OptionalCFrame(Some(at(1.0))),
    )
    .unwrap();
    dom.set_property(edited, "WorldPivot", Variant::CFrame(at(2.0)))
        .unwrap();
    let loaded = dom.new_instance("Model", "Loaded", None);
    dom.set_property(
        loaded,
        "WorldPivotData",
        Variant::OptionalCFrame(Some(at(3.0))),
    )
    .unwrap();

    let back = deserialize(&serialize(&dom).unwrap()).unwrap();
    let pivots: Vec<_> = back
        .root_refs()
        .iter()
        .map(|&r| back.get(r).unwrap().properties())
        .map(|p| {
            (
                p.get("WorldPivotData").cloned(),
                p.contains_key("WorldPivot"),
            )
        })
        .collect();
    assert_eq!(
        pivots,
        [
            (Some(Variant::OptionalCFrame(Some(at(2.0)))), false),
            (Some(Variant::OptionalCFrame(Some(at(3.0)))), false),
        ]
    );
}
