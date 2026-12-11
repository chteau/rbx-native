use rbx_dom::{NumberSequence, NumberSequenceKeypoint, Variant};

use super::*;

fn props(entries: Vec<(&str, Variant)>) -> Properties {
    entries
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect()
}

fn flat(value: f32) -> Variant {
    Variant::NumberSequence(NumberSequence {
        keypoints: vec![
            NumberSequenceKeypoint {
                time: 0.0,
                value,
                envelope: 0.0,
            },
            NumberSequenceKeypoint {
                time: 1.0,
                value,
                envelope: 0.0,
            },
        ],
    })
}

/// The flag is process-wide; every test that reads layers turns it on, and
/// none turns it off, so tests running side by side agree.
fn on() {
    set_particle_layers(true);
}

#[test]
fn nothing_turned_on_reads_as_no_layers() {
    on();
    assert!(Layers::read(&props(vec![])).is_none());
    // A texture set but its layer off is still nothing.
    let set = props(vec![(
        "DetailContent",
        Variant::String("rbxassetid://1".into()),
    )]);
    assert!(Layers::read(&set).is_none());
}

#[test]
fn an_enabled_layer_takes_its_default_image() {
    on();
    let layers = Layers::read(&props(vec![("DetailEnabled", Variant::Bool(true))])).unwrap();
    let detail = layers.detail.as_ref().unwrap();
    assert_eq!(detail.texture, AssetRef::parse(DEFAULT_DETAIL).unwrap());
    assert!(layers.warp.is_none());
    assert_eq!(layers.textures().count(), 1);
}

#[test]
fn erosion_alone_is_a_layer() {
    on();
    let layers = Layers::read(&props(vec![("AlphaErosion", flat(0.5))])).unwrap();
    let state = LayerState::at(&layers, &Clocks::default(), 0.5, 0.0);
    assert_eq!(state.erosion, 0.5);
    assert_eq!(state.base_warp, 0.0, "no warp field, no warp");
}

#[test]
fn scrolling_integrates_the_speed() {
    on();
    let layers = Layers::read(&props(vec![
        ("WarpEnabled", Variant::Bool(true)),
        ("WarpScrollSpeedX", flat(2.0)),
    ]))
    .unwrap();
    let mut clocks = Clocks::spawn(&layers, &mut Rng::new(1));
    for _ in 0..10 {
        clocks.step(&layers, 0.0, 0.1);
    }
    let state = LayerState::at(&layers, &clocks, 0.0, 0.0);
    assert!((state.warp.offset[0] - 2.0).abs() < 1e-5);
    assert_eq!(state.warp.offset[1], 0.0);
    assert!(
        (state.base_warp - WARP_UV).abs() < 1e-6,
        "strength 1 is 0.1 UV"
    );
    assert_eq!(state.detail_warp, 0.0, "no detail layer to warp");
}

#[test]
fn size_and_squash_scale_the_uvs() {
    on();
    let layers = Layers::read(&props(vec![
        ("DetailEnabled", Variant::Bool(true)),
        ("DetailSize", flat(2.0)),
        ("DetailSquash", flat(1.0)),
    ]))
    .unwrap();
    let state = LayerState::at(&layers, &Clocks::default(), 0.0, 0.0);
    assert_eq!(state.detail.scale, [1.0, 0.25]);
}
