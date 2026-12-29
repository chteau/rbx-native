//! What lands reaches the parts that name it and no others, and the picture
//! is the one a whole resolve makes.

use std::sync::Arc;
use std::time::Duration;

use rbx_assets::AssetRef;
use rbx_dom::{Ref, Variant, WeakDom};

use super::join::MOST_JOINED;
use super::posed_tests::{drawn, opened, part, set, Painted};
use super::tests::{noop_headless, settle};
use super::*;

fn workspace() -> (WeakDom, Ref) {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    (dom, workspace)
}

/// `dom` with nothing landed yet, and what then does. The default sky's own
/// pictures are left out: they take the whole place on purpose.
fn landing(dom: &WeakDom, materials: bool) -> (Headless, Vec<AssetRef>) {
    let mut headless = noop_headless();
    headless.toggles.textures = true;
    headless.toggles.materials = materials;
    headless.resident = Resident::fed_by(Arc::new(Painted));
    headless.reload(dom).expect("reloads");
    let landed = headless.resident.settle(Duration::from_secs(30)).references;
    let loaded = &headless.loaded;
    let landed = (landed.into_iter())
        .filter(|asset| !loaded.is_sky(asset))
        .collect();
    (headless, landed)
}

fn meshed(headless: &Headless) -> usize {
    let resolved = headless.loaded.scene().resolved_file_meshes();
    resolved.instances.len()
}

#[test]
fn a_material_that_lands_is_drawn_on_what_is_made_of_it_as_a_whole_resolve_would() {
    let (mut dom, workspace) = workspace();
    part(&mut dom, "Part", workspace, 0.0);
    let database = ReflectionDatabase::embedded();
    let items = database.enum_items("Material").expect("is there");
    let brick = items.iter().find(|(name, _)| name == "Brick");
    let brick = Variant::Enum(brick.expect("is there").1);
    for (class, x) in [("Part", 10.0), ("MeshPart", 20.0), ("Part", 30.0)] {
        let wall = part(&mut dom, class, workspace, x);
        set(&mut dom, wall, "Material", brick.clone());
    }
    let (mut headless, landed) = landing(&dom, true);
    assert!(!landed.is_empty());
    let bare = drawn(&mut headless);

    assert!(headless.join(&landed), "no whole resolve is needed");
    assert!(headless.remade.is_empty(), "all of it at once");
    let joined = drawn(&mut headless);
    assert_ne!(joined, bare);
    headless.resolve_whole(&landed);
    assert_eq!(drawn(&mut headless), joined);
}

#[test]
fn a_game_on_screen_is_given_a_wide_landing_a_few_parts_at_a_time() {
    let (mut dom, workspace) = workspace();
    let parts = 2 * MOST_JOINED + 10;
    for at in 0..parts {
        part(&mut dom, "MeshPart", workspace, at as f32 * 4.0);
    }
    let (mut headless, landed) = landing(&dom, false);
    headless.playing = true;
    assert_eq!(meshed(&headless), 0);
    assert!(headless.join(&landed));
    assert_eq!(meshed(&headless), MOST_JOINED);
    assert!(headless.assets_in_flight() > 0, "the rest is still to come");

    settle(&mut headless);
    assert_eq!(meshed(&headless), parts);
    assert_eq!(drawn(&mut headless), drawn(&mut opened(&dom)));
}

#[test]
fn a_material_landing_on_a_game_goes_on_from_tick_to_tick() {
    let (mut dom, workspace) = workspace();
    for x in [0.0, 10.0, 20.0] {
        part(&mut dom, "Part", workspace, x);
    }
    let mut headless = opened(&dom);
    let before = drawn(&mut headless);
    let parts: Vec<Ref> = (headless.loaded.scene().parts().iter())
        .map(|part| part.referent())
        .collect();
    // One gone since its material landed is passed over.
    headless.remade.push_back(Ref::new(999));
    headless.remade.extend(parts);
    assert_eq!(headless.assets_in_flight(), 1);
    let now = std::time::Instant::now();
    assert!(headless.draw_remade(Some(now)));
    assert_eq!(headless.remade.len(), 3, "one at least, whatever the time");
    settle(&mut headless);
    assert!(headless.remade.is_empty());
    assert_eq!(drawn(&mut headless), before);
}
