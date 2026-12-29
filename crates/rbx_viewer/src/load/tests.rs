use super::*;
use rbx_dom::{CFrameData, Instance, Variant, Vector3Data};

/// A `Workspace` with one `Part` carrying a `Decal` whose `Texture` names a
/// package `rbxasset://` never groups its content under, resolving it
/// fails locally (`AssetError::UnknownNativePackage`, see
/// `rbx_assets::native::package_candidates_for_path`) before any network
/// call would be attempted, which is what keeps this test offline-safe.
fn dom_with_unresolvable_decal() -> WeakDom {
    let mut dom = WeakDom::new();
    let workspace = Ref::new(9100);
    dom.insert(Instance::new(workspace, "Workspace", "Workspace"));
    dom.set_parent(workspace, None);

    let part_ref = Ref::new(9101);
    let mut part = Instance::new(part_ref, "Part", "Part");
    part.properties_mut().insert(
        "size".into(),
        Variant::Vector3(Vector3Data {
            x: 4.0,
            y: 4.0,
            z: 4.0,
        }),
    );
    part.properties_mut().insert(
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
    dom.set_parent(part_ref, Some(workspace));

    let decal_ref = Ref::new(9102);
    let mut decal = Instance::new(decal_ref, "Decal", "Decal");
    let properties = decal.properties_mut();
    properties.insert(
        "Texture".into(),
        Variant::String("rbxasset://unknown-native-package/none.png".to_string()),
    );
    properties.insert("Face".into(), Variant::Enum(0));
    dom.insert(decal);
    dom.set_parent(decal_ref, Some(part_ref));

    dom
}

/// The same place, with a `ParticleEmitter` in place of the `Decal`. An
/// emitter's texture is fetched down a different branch of `Loaded::resolve`
/// from every other image (`resolve_effect_images`), because the render pass
/// reads a pre-computed answer rather than resolving one itself.
fn dom_with_unresolvable_particle_emitter() -> WeakDom {
    let mut dom = dom_with_unresolvable_decal();
    let decal = Ref::new(9102);
    dom.remove(decal);

    let emitter_ref = Ref::new(9103);
    let mut emitter = Instance::new(emitter_ref, "ParticleEmitter", "ParticleEmitter");
    emitter.properties_mut().insert(
        "Texture".into(),
        Variant::String("rbxasset://unknown-native-package/none.png".to_string()),
    );
    dom.insert(emitter);
    dom.set_parent(emitter_ref, Some(Ref::new(9101)));

    dom
}

fn textures_only() -> Toggles {
    Toggles {
        textures: true,
        materials: false,
        lights: false,
        clock_time: None,
        show_development_gui: false,
    }
}

#[test]
fn from_dom_surfaces_a_warning_for_a_decal_that_cannot_resolve() {
    let database = ReflectionDatabase::embedded();
    let dom = dom_with_unresolvable_decal();

    let mut loaded = Loaded::from_dom(&dom, &database, textures_only(), &mut Resident::default())
        .expect("scene should still load");
    let warnings = loaded.take_warnings();

    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("unknown-native-package")),
        "expected a warning naming the failed asset, got {warnings:?}"
    );
    // A second drain finds nothing: a `Loaded` yields its warnings once.
    assert!(loaded.take_warnings().is_empty());
}

/// An emitter's texture reaches the pass as `Some(None)`: "tried, and there
/// is no image", with the reason already thrown away, so if the warning is
/// not carried out of `resolve_effect_images` it is lost for good and the
/// dock shows nothing at all for a texture that will never resolve.
#[test]
fn from_dom_surfaces_a_warning_for_an_emitter_texture_that_cannot_resolve() {
    let database = ReflectionDatabase::embedded();
    let dom = dom_with_unresolvable_particle_emitter();

    let mut loaded = Loaded::from_dom(&dom, &database, textures_only(), &mut Resident::default())
        .expect("scene should still load");
    let warnings = loaded.take_warnings();

    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("unknown-native-package")),
        "expected a warning naming the failed asset, got {warnings:?}"
    );
}

// The failure that is nobody's in particular, no resolver could be built
// at all, still has to land in the dock, not only on stderr.
#[test]
fn from_dom_surfaces_a_warning_when_no_resolver_can_be_built() {
    let _failure = crate::assets::tests::ResolverFailure::new("cache dir is a file");
    let database = ReflectionDatabase::embedded();
    let dom = dom_with_unresolvable_decal();

    let mut loaded = Loaded::from_dom(&dom, &database, textures_only(), &mut Resident::default())
        .expect("scene should still load");
    let warnings = loaded.take_warnings();

    assert_eq!(
        warnings,
        vec!["rbxview: no textures (cache dir is a file)".to_string()]
    );
}

// A transient failure is retried by the next load, not remembered for the
// life of the `Resident`: once the machine is fixed, the reload fetches what
// the load could not, here the warning changes from "no resolver" to the
// asset's own, which only a second fetch can produce.
#[test]
fn a_reload_retries_what_the_previous_load_failed_to_fetch() {
    let database = ReflectionDatabase::embedded();
    let dom = dom_with_unresolvable_decal();
    let mut resident = Resident::default();

    let no_resolver = crate::assets::tests::ResolverFailure::new("cache dir is a file");
    let mut first =
        Loaded::from_dom(&dom, &database, textures_only(), &mut resident).expect("load");
    assert_eq!(
        first.take_warnings(),
        vec!["rbxview: no textures (cache dir is a file)".to_string()]
    );
    drop(no_resolver);

    let mut again =
        Loaded::from_dom(&dom, &database, textures_only(), &mut resident).expect("reload");
    let warnings = again.take_warnings();

    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("unknown-native-package")),
        "expected the asset to be fetched again, got {warnings:?}"
    );
}

// The streaming counterpart: the same place comes back drawable with the
// fetch still running, and the warning arrives from the loader's own poll
// once the resolve has failed for good rather than from the build.
#[test]
fn a_streaming_build_returns_before_the_warning_exists() {
    let database = ReflectionDatabase::embedded();
    let dom = dom_with_unresolvable_decal();
    let mut resident = Resident::streaming();

    let mut loaded = Loaded::from_dom(&dom, &database, textures_only(), &mut resident)
        .expect("scene should still load");

    assert!(
        loaded.take_warnings().is_empty(),
        "a streaming build never waits long enough to have a warning"
    );
    assert_eq!(loaded.scene().parts().len(), 1, "the part is drawable now");

    // A second's work, but many times that with every test running at once.
    let settled = resident.settle(std::time::Duration::from_secs(60));
    assert!(
        settled
            .warnings
            .iter()
            .any(|warning| warning.contains("unknown-native-package")),
        "the failure is reported once it is one, got {:?}",
        settled.warnings
    );
    // And the reference the place is waiting on is recognised as its own.
    assert!(loaded.wants_any(&settled.references));
}

#[test]
fn a_landing_for_an_asset_the_place_never_named_is_ignored() {
    let database = ReflectionDatabase::embedded();
    let dom = dom_with_unresolvable_decal();
    let mut resident = Resident::streaming();
    let loaded =
        Loaded::from_dom(&dom, &database, textures_only(), &mut resident).expect("scene loads");

    assert!(!loaded.wants_any(&[rbx_assets::AssetRef::Id(987_654_321)]));
}

#[test]
fn read_place_sniffs_xml_and_builds_a_part() {
    let xml = r#"<roblox version="4"><Item class="Workspace" referent="RBX0"><Properties><string name="Name">Workspace</string></Properties><Item class="Part" referent="RBX1"><Properties><string name="Name">P</string><Vector3 name="size"><X>4</X><Y>1</Y><Z>2</Z></Vector3><CoordinateFrame name="CFrame"><X>0</X><Y>0</Y><Z>0</Z><R00>1</R00><R01>0</R01><R02>0</R02><R10>0</R10><R11>1</R11><R12>0</R12><R20>0</R20><R21>0</R21><R22>1</R22></CoordinateFrame></Properties></Item></Item></roblox>"#;

    // Per-process name: concurrent test runs (parallel worktrees) share /tmp.
    let path = std::env::temp_dir().join(format!(
        "rbx_viewer_read_place_test_{}.rbxlx",
        std::process::id()
    ));
    std::fs::write(&path, xml).expect("write temp fixture");

    let dom = read_place(&path).expect("xml place should parse");
    std::fs::remove_file(&path).ok();

    let workspace = dom.get(dom.root_refs()[0]).expect("root instance");
    assert_eq!(workspace.class(), "Workspace");
    let part = dom.get(workspace.children()[0]).expect("part instance");
    assert_eq!(part.class(), "Part");
    assert_eq!(part.name(), "P");
}

// Stands in for `Headless::reload`, which needs a GPU: this is the shared
// pipeline it calls, so proving it reacts to a mutated DOM is proving the
// reload path works without one.
#[test]
fn from_dom_reflects_a_property_mutated_after_the_file_was_read() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/tests/TestPlace.rbxl");
    let mut dom = read_place(&fixture).expect("fixture should parse");
    let toggles = Toggles {
        textures: false,
        materials: false,
        lights: false,
        clock_time: None,
        show_development_gui: false,
    };

    let part = crate::scene::descendants(&dom)
        .find(|referent| {
            dom.get(*referent)
                .is_some_and(|instance| instance.properties().contains_key("size"))
        })
        .expect("fixture should have a sized part");

    let database = ReflectionDatabase::embedded();
    let mut resident = Resident::default();
    let before = Loaded::from_dom(&dom, &database, toggles, &mut resident).expect("first load");
    let before_corners = before.world().scene.bounds().corners();

    // Grown far past whatever the fixture already spans, so the bounds
    // change is unambiguous however the part sat in the scene.
    dom.set_property(
        part,
        "size",
        rbx_dom::Variant::Vector3(rbx_dom::Vector3Data {
            x: 500.0,
            y: 500.0,
            z: 500.0,
        }),
    )
    .expect("the fixture part should still exist");

    let after =
        Loaded::from_dom(&dom, &database, toggles, &mut resident).expect("reload after mutation");
    let after_corners = after.world().scene.bounds().corners();

    assert_eq!(
        before.world().scene.parts().len(),
        after.world().scene.parts().len(),
        "mutating a property must not add or remove parts"
    );
    assert_ne!(before_corners, after_corners);
}

// Re-resolving must be a no-op when nothing new has landed: the place is
// joined to the same assets again and must come out unchanged, not with a
// union's recovered pieces or a decal group drawn twice.
#[test]
fn resolving_again_with_nothing_new_changes_nothing() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/tests/TestPlace.rbxl");
    let dom = read_place(&fixture).expect("fixture should parse");
    let database = ReflectionDatabase::embedded();
    let toggles = Toggles {
        textures: false,
        materials: false,
        lights: false,
        clock_time: None,
        show_development_gui: false,
    };
    let mut resident = Resident::default();
    let mut loaded = Loaded::from_dom(&dom, &database, toggles, &mut resident).expect("load");

    let parts = loaded.scene().parts().len();
    let instances = loaded.scene().resolved_file_meshes().instances.len();
    let groups = loaded.world().decor.groups.len();

    for _ in 0..3 {
        loaded.resolve(&mut resident);
    }

    assert_eq!(loaded.scene().parts().len(), parts);
    assert_eq!(
        loaded.scene().resolved_file_meshes().instances.len(),
        instances
    );
    assert_eq!(loaded.world().decor.groups.len(), groups);
}

/// A source with one font family in it and nothing else: the family JSON
/// under its `rbxasset://` path and the single face it names.
struct FontShelf;

impl Source for FontShelf {
    fn image(&self, reference: &AssetRef) -> Result<crate::assets::Image, crate::assets::Failure> {
        Err(not_here(reference))
    }

    fn mesh(&self, reference: &AssetRef) -> Result<rbx_mesh::SkinnedMesh, crate::assets::Failure> {
        Err(not_here(reference))
    }

    fn bytes(&self, reference: &AssetRef) -> Result<Vec<u8>, crate::assets::Failure> {
        match reference {
            AssetRef::Native(path) if path == "fonts/families/Shelf.json" => Ok(br#"{
                "name": "Shelf",
                "faces": [
                    {"name": "Regular", "weight": 400, "style": "normal", "assetId": "rbxasset://fonts/Shelf-Regular.ttf"},
                    {"name": "Bold", "weight": 700, "style": "normal", "assetId": "rbxasset://fonts/Shelf-Bold.ttf"},
                    {"name": "Extra Bold", "weight": 800, "style": "normal", "assetId": "rbxasset://fonts/Shelf-ExtraBold.ttf"}
                ]
            }"#
            .to_vec()),
            AssetRef::Native(path) if path == "fonts/families/SourceSansPro.json" => Ok(br#"{
                "name": "Source Sans Pro",
                "faces": [
                    {"name": "Bold", "weight": 700, "style": "normal", "assetId": "rbxasset://fonts/SourceSansPro-Bold.ttf"}
                ]
            }"#
            .to_vec()),
            AssetRef::Native(path) if path == "fonts/Shelf-Bold.ttf" => Ok(vec![7, 0, 0]),
            AssetRef::Native(path) if path == "fonts/SourceSansPro-Bold.ttf" => Ok(vec![9, 0, 0]),
            _ => Err(not_here(reference)),
        }
    }
}

fn not_here(reference: &AssetRef) -> crate::assets::Failure {
    crate::assets::Failure {
        warning: format!("{reference:?}: not on the shelf"),
        transient: false,
    }
}

/// [`dom_with_unresolvable_decal`] plus a `ScreenGui` holding one bold
/// `TextLabel` in the shelf's family.
fn dom_with_a_text_label() -> WeakDom {
    dom_with_a_text_label_at(700)
}

fn dom_with_a_text_label_at(weight: u16) -> WeakDom {
    dom_with_a_text_label_in("Shelf", weight)
}

fn dom_with_a_text_label_in(family: &str, weight: u16) -> WeakDom {
    let mut dom = dom_with_unresolvable_decal();
    let starter = Ref::new(9200);
    dom.insert(Instance::new(starter, "StarterGui", "StarterGui"));
    dom.set_parent(starter, None);
    let screen = Ref::new(9201);
    dom.insert(Instance::new(screen, "ScreenGui", "ScreenGui"));
    dom.set_parent(screen, Some(starter));
    let label = Ref::new(9202);
    let mut label_instance = Instance::new(label, "TextLabel", "TextLabel");
    let properties = label_instance.properties_mut();
    properties.insert("Text".into(), Variant::String("bold".to_string()));
    properties.insert(
        "FontFace".into(),
        Variant::Font(rbx_dom::Font {
            family: format!("rbxasset://fonts/families/{family}.json"),
            weight,
            style: rbx_dom::FontStyle::Normal,
            cached_face_id: None,
        }),
    );
    dom.insert(label_instance);
    dom.set_parent(label, Some(screen));
    dom
}

// Studio sets a family it can't find in Source Sans Pro, bold and italic as
// asked, so a mistyped family must not end in the system's sans-serif.
#[test]
fn a_family_that_is_nowhere_is_set_in_the_default_one() {
    let database = ReflectionDatabase::embedded();
    let dom = dom_with_a_text_label_in("Nowhere", 900);
    let mut resident = Resident::fed_by(std::sync::Arc::new(FontShelf));
    let nothing = Toggles {
        textures: false,
        materials: false,
        lights: false,
        clock_time: None,
        show_development_gui: false,
    };
    let asked = crate::fonts::Face::named("Nowhere", 900, false);

    let mut loaded = Loaded::from_dom(&dom, &database, nothing, &mut resident).expect("load");
    // The missing family, the default one, its face.
    for _ in 0..3 {
        let landed = resident.settle(std::time::Duration::from_secs(5));
        let landed = landed.references.iter().collect();
        assert!(loaded.gui_shows(&landed), "the text is set again");
        loaded.resolve(&mut resident);
    }
    let fonts = loaded.world().fonts;
    let (_, bytes) = fonts.bytes_of(&asked).expect("a face stands in");
    assert_eq!(**bytes, vec![9, 0, 0]);
}

// A font is two fetches deep, the family's JSON, then the face it names,
// and a streaming loader has to carry the request across two landings: the
// first resolve asks for the family, the resolve after it lands asks for the
// face, and only the resolve after *that* has bytes for the renderer.
#[test]
fn a_streaming_load_lands_a_font_family_and_then_its_face() {
    let database = ReflectionDatabase::embedded();
    let dom = dom_with_a_text_label();
    let mut resident = Resident::fed_by(std::sync::Arc::new(FontShelf));
    let nothing = Toggles {
        textures: false,
        materials: false,
        lights: false,
        clock_time: None,
        show_development_gui: false,
    };
    let bold = crate::fonts::Face::named("Shelf", 700, false);
    let patience = std::time::Duration::from_secs(5);

    let mut loaded = Loaded::from_dom(&dom, &database, nothing, &mut resident).expect("load");
    assert!(loaded.world().fonts.families.is_empty());
    assert!(loaded.world().fonts.bytes_of(&bold).is_none());

    let landed = resident.settle(patience);
    assert!(
        loaded.wants_any(&landed.references),
        "the family was asked for"
    );
    loaded.resolve(&mut resident);
    assert_eq!(loaded.world().fonts.families.len(), 1);
    assert!(loaded.world().fonts.bytes_of(&bold).is_none());

    let landed = resident.settle(patience);
    assert!(
        loaded.wants_any(&landed.references),
        "the face was asked for"
    );
    loaded.resolve(&mut resident);
    let (asset, bytes) = loaded
        .world()
        .fonts
        .bytes_of(&bold)
        .expect("the face is in");
    assert_eq!(asset, &AssetRef::Native("fonts/Shelf-Bold.ttf".to_string()));
    assert_eq!(bytes.as_slice(), &[7, 0, 0]);
    assert_eq!(resident.in_flight(), 0, "the regular face was never wanted");
}

/// [`dom_with_unresolvable_decal`] plus a `ScreenGui` holding one
/// `ImageLabel` that names no image of its own yet, and that label's
/// referent.
fn dom_with_an_image_label() -> (WeakDom, Ref) {
    let mut dom = dom_with_unresolvable_decal();
    let screen = Ref::new(9300);
    dom.insert(Instance::new(screen, "ScreenGui", "ScreenGui"));
    dom.set_parent(screen, None);
    let label = Ref::new(9301);
    dom.insert(Instance::new(label, "ImageLabel", "ImageLabel"));
    dom.set_parent(label, Some(screen));
    (dom, label)
}

// An `ImageLabel` pointed at an asset the place never showed: the re-plan
// names the reference, and only this asks the loader for it. A reference
// nobody asked for never lands (see `Headless::take_landed_assets`), so
// without this the label draws the placeholder for the rest of the session.
#[test]
fn an_image_a_gui_edit_first_named_is_asked_for() {
    let database = ReflectionDatabase::embedded();
    let (mut dom, label) = dom_with_an_image_label();
    let mut resident = Resident::fed_by(std::sync::Arc::new(FontShelf));
    let mut loaded =
        Loaded::from_dom(&dom, &database, textures_only(), &mut resident).expect("load");

    let edited = AssetRef::parse("rbxassetid://424242").expect("a reference");
    assert!(
        !loaded.wants_any(std::slice::from_ref(&edited)),
        "nothing in the place as loaded names it"
    );

    dom.set_property(
        label,
        "Image",
        Variant::String("rbxassetid://424242".to_string()),
    )
    .unwrap();
    loaded.scene_mut().replan_gui_screens(&dom, &database);
    loaded.resolve_gui_images(&mut resident);

    assert!(
        loaded.wants_any(&[edited]),
        "the re-planned image is what the loader is now waiting on"
    );
}

// The same for a union put in a `ViewportFrame`, whose geometry is behind
// an asset.
#[test]
fn a_union_put_in_a_viewport_frame_is_asked_for() {
    let database = ReflectionDatabase::embedded();
    let (mut dom, label) = dom_with_an_image_label();
    let frame = dom.new_instance("ViewportFrame", "ViewportFrame", dom.parent(label));
    let mut resident = Resident::fed_by(std::sync::Arc::new(FontShelf));
    let mut loaded =
        Loaded::from_dom(&dom, &database, textures_only(), &mut resident).expect("load");

    let union = dom.new_instance("UnionOperation", "Union", Some(frame));
    let asset = Variant::String("rbxassetid://424243".to_string());
    dom.set_property(union, "AssetId", asset).unwrap();
    for name in ["CFrame", "size"] {
        let value = dom.get(Ref::new(9101)).unwrap().properties()[name].clone();
        dom.set_property(union, name, value).unwrap();
    }
    loaded.scene_mut().replan_gui_screens(&dom, &database);
    loaded.resolve_gui_images(&mut resident);

    let asset = AssetRef::Id(424243);
    assert!(loaded.wants_any(std::slice::from_ref(&asset)));
    assert!(loaded.gui_shows(&std::collections::HashSet::from([&asset])));
}

// A `Decal`'s own properties edited: the renderer is patched with the face
// straight away, but the decor plan is what every later asset landing
// re-assembles the decals from, a plan still naming the image the file was
// read with would undo the edit the moment anything lands, including the
// image the edit itself just asked for.
#[test]
fn a_decals_own_edits_reach_the_decor_plan() {
    let database = ReflectionDatabase::embedded();
    let mut dom = dom_with_unresolvable_decal();
    let part = Ref::new(9101);
    let decal = Ref::new(9102);
    let mut resident = Resident::fed_by(std::sync::Arc::new(FontShelf));
    let mut loaded =
        Loaded::from_dom(&dom, &database, textures_only(), &mut resident).expect("load");

    // The plan carries the default `Sky`'s six panels alongside the faces,
    // so each step asks after the decal's own image rather than the lot.
    let opened =
        AssetRef::parse("rbxasset://unknown-native-package/none.png").expect("a reference");
    let edited = AssetRef::parse("rbxassetid://424242").expect("a reference");
    assert!(loaded.decor_plan.references().contains(&opened));

    dom.set_property(
        decal,
        "Texture",
        Variant::String("rbxassetid://424242".to_string()),
    )
    .unwrap();
    loaded.replan_faces(&dom, &database, part);
    let planned = loaded.decor_plan.references();
    assert!(planned.contains(&edited), "the typed image is planned");
    assert!(!planned.contains(&opened), "and the one it replaced is not");
    assert_eq!(
        loaded.decor_plan,
        rebuilt_plan(&dom, &database, &mut resident),
        "the patched plan is the plan a reload would have built"
    );

    dom.remove(decal);
    loaded.replan_faces(&dom, &database, part);
    assert!(
        !loaded.decor_plan.references().contains(&edited),
        "a decal taken off its part leaves nothing planned for it"
    );
    assert_eq!(
        loaded.decor_plan,
        rebuilt_plan(&dom, &database, &mut resident)
    );
}

/// The decor plan a fresh read of `dom` would build, the bar a patched one
/// has to meet, since it is what every later asset landing re-assembles the
/// decals from.
fn rebuilt_plan(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    resident: &mut Resident,
) -> textures::Plan {
    Loaded::from_dom(dom, database, textures_only(), resident)
        .expect("load")
        .decor_plan
}

// The shelf's family lists an 800 face it doesn't hold, the way Roblox's
// `BuilderSans.json` names an `ExtraBold` no package ships: the request
// moves on to the 700 face, quietly.
#[test]
fn a_face_the_family_names_but_nobody_has_falls_back_to_the_nearest() {
    let database = ReflectionDatabase::embedded();
    let dom = dom_with_a_text_label_at(800);
    let mut resident = Resident::fed_by(std::sync::Arc::new(FontShelf));
    let nothing = Toggles {
        textures: false,
        materials: false,
        lights: false,
        clock_time: None,
        show_development_gui: false,
    };
    let extra_bold = crate::fonts::Face::named("Shelf", 800, false);
    let patience = std::time::Duration::from_secs(5);

    let mut loaded = Loaded::from_dom(&dom, &database, nothing, &mut resident).expect("load");
    for _ in 0..4 {
        resident.settle(patience);
        loaded.resolve(&mut resident);
    }
    let (asset, _) = loaded
        .world()
        .fonts
        .bytes_of(&extra_bold)
        .expect("the nearest face stands in");
    assert_eq!(asset, &AssetRef::Native("fonts/Shelf-Bold.ttf".to_string()));
}

// A family no source has sets its text in the default one, which
// says nothing in the warnings; `missing_fonts` is where it shows. A family
// that landed, even on its nearest face, is not missing.
#[test]
fn a_family_nobody_has_is_a_missing_font() {
    let database = ReflectionDatabase::embedded();
    let nothing = Toggles {
        textures: false,
        materials: false,
        lights: false,
        clock_time: None,
        show_development_gui: false,
    };
    let settled = |dom: WeakDom| {
        let mut resident = Resident::fed_by(std::sync::Arc::new(FontShelf));
        let mut loaded = Loaded::from_dom(&dom, &database, nothing, &mut resident).expect("load");
        for _ in 0..4 {
            resident.settle(std::time::Duration::from_secs(5));
            loaded.resolve(&mut resident);
        }
        loaded.missing_fonts()
    };

    assert_eq!(settled(dom_with_a_text_label_at(400)), Vec::new());
    assert_eq!(
        settled(dom_with_a_text_label_in("Gone", 400)),
        vec![crate::fonts::Face::named("Gone", 400, false)]
    );
}

/// A place an older build saved with `TextureID` and `TextureContent`
/// naming different assets, which Studio refuses: it opens with the two in
/// line (the `Content` half winning) and says which instance it fixed.
#[test]
fn disagreeing_content_twins_are_brought_into_line_on_open() {
    let xml = r#"<roblox version="4"><Item class="Workspace" referent="RBX0"><Properties><string name="Name">Workspace</string></Properties><Item class="MeshPart" referent="RBX1"><Properties><string name="Name">Trunk</string><Content name="TextureID"><url>rbxassetid://1</url></Content><Content name="TextureContent"><uri>rbxassetid://2</uri></Content></Properties></Item></Item></roblox>"#;
    let (dom, repaired) = super::parse(xml.as_bytes(), std::path::Path::new("t.rbxlx")).unwrap();
    assert_eq!(repaired.len(), 1);
    assert_eq!(repaired[0].1, "TextureID");
    let props = dom.get(repaired[0].0).unwrap().properties();
    let uri = |name: &str| match props.get(name) {
        Some(rbx_dom::Variant::String(s)) => s.clone(),
        Some(rbx_dom::Variant::Content(rbx_dom::Content::Uri(s))) => s.clone(),
        other => panic!("{name}: {other:?}"),
    };
    assert_eq!(uri("TextureID"), "rbxassetid://2");
    assert_eq!(uri("TextureContent"), "rbxassetid://2");
}
