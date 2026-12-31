//! Ours stand in for Roblox's textures only while those can't be had: the
//! ground keeps its colour meanwhile, and the real ones take over once they
//! are there.

use std::path::Path;
use std::time::{Duration, Instant};

use rbx_dom::{Variant, WeakDom};
use rbx_materials::{Face, MapKind, Set};
use rbx_terrain::{smooth_grid, Cell, Material, VoxelGrid};
use rbx_viewer::{set_look, Headless, Look};

const SIZE: (u32, u32) = (160, 100);

/// Nothing but grass, in a place that never turned the 2022 materials on.
fn meadow() -> WeakDom {
    let mut dom = WeakDom::new();
    let world = dom.new_instance("Workspace", "Workspace", None);
    dom.new_instance("Lighting", "Lighting", None);
    let terrain = dom.new_instance("Terrain", "Terrain", Some(world));
    let mut grid = VoxelGrid::new();
    for x in -12..12 {
        for z in -12..12 {
            grid.set([x, -1, z], Cell::full(Material::Grass));
        }
    }
    let grid = Variant::Unknown {
        type_id: 1,
        raw: smooth_grid::encode(&grid).into(),
    };
    dom.set_property(terrain, "SmoothGrid", grid).unwrap();
    let blades = Variant::Bool(false);
    dom.set_property(terrain, "Decoration", blades).unwrap();
    dom
}

/// The mean colour of what is straight below.
fn ground(headless: &mut Headless) -> [f32; 3] {
    let started = Instant::now();
    while headless.swap_assets() || headless.assets_in_flight() > 0 {
        assert!(started.elapsed() < Duration::from_secs(60), "still loading");
        std::thread::sleep(Duration::from_millis(5));
    }
    headless.open_at([0., 30., 0.], [0.01, 0., 0.], 50.);
    for _ in 0..24 {
        headless.render_frame(SIZE.0, SIZE.1).unwrap();
    }
    let pixels = headless.take_frame().unwrap().unwrap().pixels;
    let count = (pixels.len() / 4) as f32;
    [0, 1, 2].map(|c| pixels.chunks(4).map(|p| f32::from(p[c])).sum::<f32>() / count)
}

fn write_picture(path: &Path, colour: [u8; 4]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut encoder = png::Encoder::new(std::fs::File::create(path).unwrap(), 4, 4);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&colour.repeat(16)).unwrap();
}

#[test]
fn ground_is_ours_until_the_real_texture_is_there() {
    // For the whole process, so this is the only test in it.
    let cache = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_CACHE_HOME", cache.path());
    rbx_net::set_forced(true);
    set_look(Look::RobloxOrOwn);

    let dom = meadow();
    let mut headless = match Headless::from_dom(&dom, true) {
        Ok(headless) => headless,
        Err(why) => return println!("skipped: no GPU to render with ({why})"),
    };
    let [r, g, b] = ground(&mut headless);
    assert!(g > r + 10. && g > b + 30., "grass is green: {r} {g} {b}");

    // Still nothing to be had: ours stay.
    headless.reload(&dom).unwrap();
    let again = ground(&mut headless);
    assert!((again[1] - g).abs() < 3., "{again:?} was {g}");

    // The file turned up. It is a finished picture, so its own colour shows.
    let grass = rbx_materials::terrain("Grass", Set::Legacy, Face::Top).unwrap();
    let id = grass.map(MapKind::Color).unwrap();
    let file = cache.path().join(format!("rbx-native/assets/ids/{id}"));
    write_picture(&file, [200, 30, 30, 255]);
    headless.reload(&dom).unwrap();
    // Nothing waits for it, since ours is there to show, but it comes.
    let started = Instant::now();
    loop {
        let [r, g, b] = ground(&mut headless);
        if r > g + 40. && r > b + 40. {
            break;
        }
        let waited = started.elapsed() < Duration::from_secs(60);
        assert!(waited, "the file is red: {r} {g} {b}");
    }
}
