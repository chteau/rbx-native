//! A game shut in with no asset at all still has a sky and materials: ours.

use std::sync::Arc;
use std::time::{Duration, Instant};

use rbx_assets::sealed::{seal, SealedStore};
use rbx_assets::AssetRef;
use rbx_dom::{CFrameData, Color3Data, Variant, Vector3Data, WeakDom};
use rbx_reflection::ReflectionDatabase;
use rbx_viewer::{set_look, Headless, Look};

const SIZE: (u32, u32) = (240, 160);

struct Nothing;

impl SealedStore for Nothing {
    fn get(&self, _: &AssetRef) -> Option<Vec<u8>> {
        None
    }
}

/// A brick wall ahead, and sky over it. `panels` are what a `Sky` names, in
/// the order of its properties here.
fn place(panels: Option<[u64; 7]>) -> WeakDom {
    let mut dom = WeakDom::new();
    let world = dom.new_instance("Workspace", "Workspace", None);
    let part = dom.new_instance("Part", "Wall", Some(world));
    let brick = ReflectionDatabase::shared()
        .enum_value("Material", "Brick")
        .unwrap();
    let grey = Color3Data {
        r: 0.6,
        g: 0.6,
        b: 0.6,
    };
    for (name, value) in [
        ("Anchored", Variant::Bool(true)),
        ("Material", Variant::Enum(brick)),
        ("Color", Variant::Color3(grey)),
        (
            "size",
            Variant::Vector3(Vector3Data {
                x: 40.,
                y: 10.,
                z: 1.,
            }),
        ),
        (
            "CFrame",
            Variant::CFrame(CFrameData {
                position: Vector3Data {
                    x: 0.,
                    y: -5.,
                    z: -12.,
                },
                rotation: [1., 0., 0., 0., 1., 0., 0., 0., 1.],
            }),
        ),
    ] {
        dom.set_property(part, name, value).unwrap();
    }
    let lighting = dom.new_instance("Lighting", "Lighting", None);
    if let Some(ids) = panels {
        let sky = dom.new_instance("Sky", "Sky", Some(lighting));
        let names = [
            "SkyboxBk",
            "SkyboxFt",
            "SkyboxLf",
            "SkyboxRt",
            "SkyboxUp",
            "SkyboxDn",
            "SunTextureId",
        ];
        for (name, id) in names.into_iter().zip(ids) {
            let uri = Variant::String(format!("rbxassetid://{id}"));
            dom.set_property(sky, name, uri).unwrap();
        }
    }
    dom
}

fn draw(dom: &WeakDom) -> Option<Vec<u8>> {
    let mut headless = match Headless::from_dom(dom, true) {
        Ok(headless) => headless,
        Err(why) => {
            println!("skipped: no GPU to render with ({why})");
            return None;
        }
    };
    // Into the corner where two sides of the sky meet.
    headless.open_at([0., 0., 0.], [0.6, 0.35, -1.], 90.);
    let started = Instant::now();
    while headless.swap_assets() || headless.assets_in_flight() > 0 {
        assert!(started.elapsed() < Duration::from_secs(60), "still loading");
        std::thread::sleep(Duration::from_millis(5));
    }
    for _ in 0..24 {
        headless.render_frame(SIZE.0, SIZE.1).unwrap();
    }
    assert_eq!(headless.drain_warnings(), Vec::<String>::new());
    Some(headless.take_frame().unwrap().unwrap().pixels)
}

#[test]
fn a_game_without_an_asset_has_our_sky_and_materials() {
    // For the whole process, so this is the only test in it.
    rbx_net::set_forced(true);
    assert!(seal(Arc::new(Nothing)));
    set_look(Look::Own);

    let Some(plain) = draw(&place(None)) else {
        return;
    };
    let row = |y: u32| -> Vec<[u8; 3]> {
        (0..SIZE.0)
            .map(|x| {
                let at = ((y * SIZE.0 + x) * 4) as usize;
                [plain[at], plain[at + 1], plain[at + 2]]
            })
            .collect()
    };
    let spread = |row: &[[u8; 3]]| {
        let light = row
            .iter()
            .map(|p| p.iter().map(|c| u32::from(*c)).sum::<u32>());
        light.clone().max().unwrap() - light.min().unwrap()
    };
    let sky = row(8);
    assert!(sky.iter().all(|[r, _, b]| b >= r && *b > 80));
    assert!(spread(&sky) > 40, "not a cloud");
    assert!(spread(&row(130)) > 40, "a flat wall");

    // What the template's own `Sky` does: one upload on several sides. None
    // of them can be had, and nothing says which side a picture was for.
    let named = draw(&place(Some([1001, 1001, 1001, 1001, 1002, 1003, 1004]))).unwrap();
    // The sky alone, on average: a software adapter needn't draw the same
    // picture twice to the last bit, and another sky is tens of levels off.
    let sky = (SIZE.0 * SIZE.1 / 3 * 4) as usize;
    let apart = |(a, b): (&u8, &u8)| u32::from(a.abs_diff(*b));
    let total: u32 = named[..sky].iter().zip(&plain[..sky]).map(apart).sum();
    let worst = named[..sky].iter().zip(&plain[..sky]).map(apart).max();
    let mean = total as f32 / sky as f32;
    assert!(
        mean < 1.,
        "another sky than the default one: {mean} levels off, {worst:?} at most"
    );
}
