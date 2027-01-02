use super::*;
use rbx_dom::Instance;
use rbx_terrain::Cell;

fn place(grid: Option<&VoxelGrid>) -> WeakDom {
    let mut dom = WeakDom::new();
    dom.insert(Instance::new(Ref::new(1), "Workspace", "Workspace"));
    let mut terrain = Instance::new(Ref::new(2), "Terrain", "Terrain");
    if let Some(grid) = grid {
        terrain.properties_mut().insert(
            "SmoothGrid".into(),
            Variant::Unknown {
                type_id: 1,
                raw: rbx_terrain::smooth_grid::encode(grid).into(),
            },
        );
    }
    dom.insert(terrain);
    dom.set_parent(Ref::new(2), Some(Ref::new(1)));
    dom
}

fn database() -> ReflectionDatabase {
    ReflectionDatabase::embedded()
}

#[test]
fn reads_the_voxels_and_claims_a_layer_per_material() {
    let mut grid = VoxelGrid::new();
    grid.set([0, 0, 0], Cell::full(Material::Grass));
    grid.set([1, 0, 0], Cell::full(Material::Rock));
    grid.set([2, 0, 0], Cell::full(Material::Water));
    let dom = place(Some(&grid));
    let database = database();
    let mut catalog = Catalog::new(&dom, &database);
    let terrain = Terrain::plan(&dom, &database, &mut catalog, None).unwrap();
    assert_eq!(terrain.grid, grid);
    assert!(terrain.error.is_none());
    // Plastic, then the top, the sides and the underside of Grass and Rock;
    // water takes no pack.
    assert_eq!(catalog.layers(), 7);
    assert_ne!(
        terrain.slots(&catalog, Material::Grass)[0].layer,
        terrain.slots(&catalog, Material::Rock)[0].layer
    );
    assert!(terrain.has_water());
    assert_eq!(terrain.water_slot().kind, Kind::Water);
    let extent = terrain.extent().unwrap();
    assert_eq!(extent.min, Vec3::ZERO);
    assert_eq!(extent.max, Vec3::splat(128.0));
}

#[test]
fn an_unreadable_grid_draws_nothing_and_says_why() {
    let mut dom = place(None);
    dom.get_mut(Ref::new(2)).unwrap().properties_mut().insert(
        "SmoothGrid".into(),
        Variant::Unknown {
            type_id: 1,
            raw: vec![9, 5].into(),
        },
    );
    let database = database();
    let mut catalog = Catalog::new(&dom, &database);
    let terrain = Terrain::plan(&dom, &database, &mut catalog, None).unwrap();
    assert!(terrain.grid.is_empty());
    assert!(terrain.error.as_ref().unwrap().contains("version 9"));
    assert!(terrain.extent().is_none());
}

#[test]
fn defaults_match_a_fresh_place() {
    let dom = place(None);
    let database = database();
    let mut catalog = Catalog::new(&dom, &database);
    let terrain = Terrain::plan(&dom, &database, &mut catalog, None).unwrap();
    assert_eq!(terrain.water.transparency, 0.3);
    assert_eq!(terrain.water.wave_speed, 10.0);
    assert_eq!(*terrain.palette.colors(), MaterialColors::default());
    assert!(!terrain.has_water());
}

#[test]
fn grass_follows_decoration_length_and_wind_without_a_reload() {
    let mut grid = VoxelGrid::new();
    grid.set([0, 0, 0], Cell::full(Material::Grass));
    let mut dom = place(Some(&grid));
    let database = database();
    let mut scene = crate::scene::Scene::from_dom(&dom, &database).unwrap();
    let grass = scene.terrain().unwrap().grass;
    assert!(grass.enabled);
    assert_eq!(grass.length, 0.7);
    assert_eq!(grass.wind, Vec3::ZERO);

    let terrain = dom.get_mut(Ref::new(2)).unwrap().properties_mut();
    terrain.insert("Decoration".into(), Variant::Bool(false));
    terrain.insert("GrassLength".into(), Variant::Float32(0.2));
    dom.get_mut(Ref::new(1)).unwrap().properties_mut().insert(
        "GlobalWind".into(),
        Variant::Vector3(rbx_dom::Vector3Data {
            x: 10.0,
            y: 0.0,
            z: 5.0,
        }),
    );
    let changed = scene.resync_terrain(&dom, &database);
    // Nothing to re-mesh: the grass is redrawn from the chunks already there.
    assert!(changed.is_empty());
    let grass = scene.terrain().unwrap().grass;
    assert!(!grass.enabled);
    assert!((grass.length - 0.2).abs() < 1e-6);
    assert_eq!(grass.wind, Vec3::new(10.0, 0.0, 5.0));
}

/// What a running game writes into `SmoothGrid` after load, 42,000 studs
/// out as a test place's water is, then a hole it digs: each re-meshes the
/// chunks it touched and keeps the rest.
#[test]
fn water_a_script_fills_far_out_and_digs_again_resyncs_its_chunks() {
    let mut dom = place(None);
    let database = database();
    let mut scene = crate::scene::Scene::from_dom(&dom, &database).unwrap();
    let mut grid = VoxelGrid::new();
    for x in 10_500..10_510 {
        grid.set([x, 0, 0], Cell::full(Material::Water));
    }
    let write = |dom: &mut WeakDom, grid: &VoxelGrid| {
        dom.get_mut(Ref::new(2)).unwrap().properties_mut().insert(
            "SmoothGrid".into(),
            Variant::Unknown {
                type_id: 1,
                raw: rbx_terrain::smooth_grid::encode(grid).into(),
            },
        );
    };
    write(&mut dom, &grid);
    let changed = scene.resync_terrain(&dom, &database);
    assert!(changed.contains(&ChunkKey::containing([10_500, 0, 0])));
    let terrain = scene.terrain().unwrap();
    assert!(terrain.error.is_none(), "{:?}", terrain.error);
    assert!(terrain.has_water());

    grid.set([10_509, 0, 0], Cell::AIR);
    write(&mut dom, &grid);
    let changed = scene.resync_terrain(&dom, &database);
    // The dug chunk and the neighbours whose meshes share its border.
    let dug = ChunkKey::containing([10_509, 0, 0]);
    assert!(changed.contains(&dug));
    assert!(changed
        .iter()
        .all(|k| k.x == dug.x && k.y >= -1 && k.z >= -1));
    assert_eq!(scene.terrain().unwrap().grid, grid);
}

/// A rebuild of the scene takes the ground over: only what the file changed
/// since is read again, and nothing the terrain holds is lost.
#[test]
fn a_new_scene_takes_the_old_ones_ground() {
    let mut grid = VoxelGrid::new();
    grid.set([0, 0, 0], Cell::full(Material::Grass));
    let mut dom = place(Some(&grid));
    let database = database();
    let mut old = crate::scene::Scene::from_dom(&dom, &database).unwrap();
    let meshed = old.terrain().unwrap().grid.clone();

    let same = old.take_terrain();
    let mut same = crate::scene::Scene::from_dom_on(&dom, &database, same).unwrap();
    let ground = same.terrain().unwrap();
    assert!(meshed.changed_meshes(&ground.grid).is_empty());
    assert!(!ground.slots.is_empty());

    grid.set([400, 0, 0], Cell::full(Material::Rock));
    dom.get_mut(Ref::new(2)).unwrap().properties_mut().insert(
        "SmoothGrid".into(),
        Variant::Unknown {
            type_id: 1,
            raw: rbx_terrain::smooth_grid::encode(&grid).into(),
        },
    );
    let before = same.take_terrain();
    let new = crate::scene::Scene::from_dom_on(&dom, &database, before).unwrap();
    let ground = new.terrain().unwrap();
    let changed = meshed.changed_meshes(&ground.grid);
    assert!(changed.contains(&ChunkKey::containing([400, 0, 0])));
    assert!(!changed.contains(&ChunkKey::containing([0, 0, 0])));
    let fresh = crate::scene::Scene::from_dom(&dom, &database).unwrap();
    assert_eq!(ground.slots, fresh.terrain().unwrap().slots);
}

#[test]
fn a_picture_in_its_own_colour_is_left_alone() {
    let [brightness, along, across] = recolor([106, 127, 63], [106, 127, 63]);
    assert_eq!((brightness, along, across), (1.0, 1.0, 0.0));
}

#[test]
fn a_grey_takes_all_of_a_picture_s_colour_away() {
    let [brightness, along, across] = recolor([128, 128, 128], [138, 86, 62]);
    assert!((brightness - 128.0 / 138.0).abs() < 1e-6);
    assert_eq!((along, across), (0.0, 0.0));
}

#[test]
fn a_dark_picture_is_at_most_twice_as_bright() {
    let [brightness, ..] = recolor([255, 255, 255], [30, 30, 37]);
    assert_eq!(brightness, 2.0);
}

/// Studio's blades over the ground of before 2022, as shares of the red they
/// have: pink on pure red ground, and no grey or black one takes a hue.
#[test]
fn blades_turn_with_the_picture_of_the_ground() {
    let blade = |color| recolored(recolor(color, [106, 127, 63]), BLADE);
    let [r, g, b] = blade([200, 0, 0]);
    assert!(r > 0.6 && g < r * 0.4 && b > r * 0.4, "{r} {g} {b}");
    let [r, g, b] = blade([0, 200, 0]);
    assert!(g > 0.6 && r > b && r < g * 0.5, "{r} {g} {b}");
    let [r, g, b] = blade([128, 128, 128]);
    assert!((r - g).abs() < 1e-5 && (g - b).abs() < 1e-5);
    assert_eq!(blade([0, 0, 0]), [0.0; 3]);
    let own = blade([106, 127, 63]);
    assert!((0..3).all(|c| (own[c] - BLADE[c]).abs() < 1e-5));
}

/// Slots a script sets are drawn as what they are made of, in their own
/// colour, and one it resets in magenta.
#[test]
fn a_places_own_slots_are_drawn_as_their_base() {
    let custom = Material::from_slot(30).unwrap();
    let mut grid = VoxelGrid::new();
    for x in 0..4 {
        grid.set([x, 0, 0], Cell::full(custom));
    }
    let mut dom = place(Some(&grid));
    let database = database();
    let mut scene = crate::scene::Scene::from_dom(&dom, &database).unwrap();
    // Nobody set it: the same as one that was reset.
    let terrain = scene.terrain().unwrap();
    let drawn = terrain.slots(scene.materials(), custom);
    assert!(drawn.iter().all(|slot| slot.kind == Kind::Neon));

    let mut set = |base, color| {
        let mut palette = Palette::default();
        palette.set(
            custom,
            rbx_terrain::Look {
                base,
                variant: String::new(),
                color,
            },
        );
        let raw = palette.encode().unwrap().into();
        let value = Variant::Unknown { type_id: 0x1C, raw };
        (dom.get_mut(Ref::new(2)).unwrap().properties_mut()).insert("Materials".into(), value);
        let changed = scene.resync_terrain(&dom, &database);
        let terrain = scene.terrain().unwrap();
        let slot = terrain.slots(scene.materials(), custom)[0];
        (changed, slot, terrain.tint(custom), terrain.grassy())
    };
    let (changed, slot, red, grassy) = set(Material::Grass, [255, 0, 0]);
    assert!(!changed.is_empty(), "grass grows on it now");
    assert_ne!(slot.kind, Kind::Neon);
    assert_eq!(red, [1.0, 0.0, 0.0]);
    assert_eq!(grassy, 1 << 2 | 1 << 30);
    let (changed, slot, green, _) = set(Material::Grass, [0, 255, 0]);
    assert!(changed.is_empty(), "a colour alone meshes nothing");
    assert_eq!((slot.kind, green), (slot.kind, [0.0, 1.0, 0.0]));
}
