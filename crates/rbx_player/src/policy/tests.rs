use rbx_dom::Content;

use super::*;

fn uri(text: &str) -> Variant {
    Variant::Content(Content::Uri(text.into()))
}

/// A workspace with one part carrying a decal that shows `texture`.
fn place(texture: &str) -> WeakDom {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let part = dom.new_instance("Part", "Sign", Some(workspace));
    let decal = dom.new_instance("Decal", "Picture", Some(part));
    dom.set_property(decal, "Texture", uri(texture)).unwrap();
    dom
}

fn entry<'a>(sorted: &'a Sorted, name: &str) -> &'a Entry {
    sorted
        .report
        .entries
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("{name} is not in the report"))
}

#[test]
fn an_id_alone_is_never_proof_of_ownership() {
    let sorted = sort(&place("rbxassetid://9001"), &Claims::default());
    let found = entry(&sorted, "rbxassetid://9001");
    assert_eq!(found.verdict, Verdict::Blocked(Reason::Unconfirmed));
    assert_eq!(found.users.first, ["Workspace.Sign.Picture"]);
    assert!(sorted.packed.is_empty());
}

#[test]
fn a_file_handed_over_is_packed_and_one_nothing_uses_is_not() {
    let mut claims = Claims::default();
    claims.confirm(9001, b"mine".to_vec());
    claims.confirm(9002, b"spare".to_vec());
    let sorted = sort(&place("rbxassetid://9001"), &claims);
    assert_eq!(sorted.packed, [(AssetRef::Id(9001), b"mine".to_vec())]);
    assert_eq!(entry(&sorted, "rbxassetid://9001").verdict, Verdict::Yours);
    assert_eq!(sorted.report.unused, [9002]);
}

#[test]
fn what_roblox_made_stays_out_even_when_claimed() {
    let walk = animate::animation_ids().next().unwrap();
    let grass = rbx_materials::material("Grass", Set::Current)
        .and_then(|m| m.map(rbx_materials::MapKind::Color))
        .unwrap();
    let mut claims = Claims::default();
    for id in [walk, grass] {
        claims.confirm(id, b"x".to_vec());
        let sorted = sort(&place(&format!("rbxassetid://{id}")), &claims);
        assert!(sorted.packed.is_empty());
        assert_eq!(
            entry(&sorted, &format!("rbxassetid://{id}")).verdict,
            Verdict::Blocked(Reason::Roblox)
        );
        assert!(sorted.report.refused.contains(&id));
        assert!(!may_be_packed(&AssetRef::Id(id)));
    }
}

#[test]
fn client_files_and_thumbnails_are_blocked() {
    for (name, reason) in [
        ("rbxasset://textures/face.png", Reason::Roblox),
        ("rbxasset://sounds/electronicpingshort.wav", Reason::Roblox),
        ("rbxasset://rbxnative/not-a-file", Reason::Roblox),
        ("rbxthumb://type=Asset&id=1&w=150&h=150", Reason::RobloxWeb),
    ] {
        let sorted = sort(&place(name), &Claims::default());
        assert_eq!(entry(&sorted, name).verdict, Verdict::Blocked(reason));
    }
}

#[test]
fn a_model_handed_over_answers_for_what_is_inside_it() {
    let mut inner = WeakDom::new();
    let decal = inner.new_instance("Decal", "Decal", None);
    inner
        .set_property(decal, "Texture", uri("rbxassetid://9100"))
        .unwrap();
    let mut claims = Claims::default();
    claims.confirm(9001, rbx_binary::serialize(&inner).unwrap());
    let sorted = sort(&place("rbxassetid://9001"), &claims);
    let found = entry(&sorted, "rbxassetid://9100");
    assert_eq!(found.verdict, Verdict::Blocked(Reason::Unconfirmed));
    assert_eq!(found.users.first, ["inside rbxassetid://9001"]);
}

#[test]
fn what_the_engine_loads_by_itself_is_listed_too() {
    let mut dom = place("rbxassetid://9001");
    let part = dom.root_refs()[0];
    let part = dom.get(part).unwrap().children()[0];
    let grass = ReflectionDatabase::shared()
        .enum_value("Material", "Grass")
        .unwrap();
    dom.set_property(part, "Material", Variant::Enum(grass))
        .unwrap();
    let sorted = sort(&dom, &Claims::default());
    let material = entry(&sorted, "the Grass material");
    assert_eq!(material.users.first, ["Workspace.Sign"]);
    assert!(material.replacement.is_some());
    entry(&sorted, "rbxasset://sky/sky512_up.tex");
    entry(&sorted, "rbxasset://textures/face.png");
    let walk = animate::r15_animation("walk").unwrap();
    let walk = entry(&sorted, &format!("rbxassetid://{walk}"));
    assert_eq!(walk.replacement, Some("RbxNative's own motion"));
}

#[test]
fn our_own_files_are_ours() {
    for (name, licence) in [
        ("fonts/Manrope.json", "SIL Open Font License 1.1"),
        ("animations/r15/walk.rbxm", "MIT License"),
    ] {
        let name = format!("rbxasset://rbxnative/{name}");
        let sorted = sort(&place(&name), &Claims::default());
        assert_eq!(entry(&sorted, &name).verdict, Verdict::Ours(licence));
    }
}

#[test]
fn a_package_link_asks_for_nothing() {
    let mut dom = WeakDom::new();
    let model = dom.new_instance("Model", "Tree", None);
    let link = dom.new_instance("PackageLink", "PackageLink", Some(model));
    dom.set_property(link, "PackageId", uri("rbxassetid://9001"))
        .unwrap();
    let sorted = sort(&dom, &Claims::default());
    assert!(sorted
        .report
        .entries
        .iter()
        .all(|e| e.name != "rbxassetid://9001"));
}

#[test]
fn a_sky_left_out_has_a_stand_in_and_so_has_its_sun() {
    let mut dom = WeakDom::new();
    let lighting = dom.new_instance("Lighting", "Lighting", None);
    let sky = dom.new_instance("Sky", "Sky", Some(lighting));
    dom.set_property(sky, "SkyboxUp", uri("rbxassetid://9001"))
        .unwrap();
    dom.set_property(sky, "SkyboxBk", uri("rbxassetid://9002"))
        .unwrap();
    dom.set_property(sky, "SunTextureId", uri("rbxassetid://9003"))
        .unwrap();
    let mut claims = Claims::default();
    claims.confirm(9002, b"mine".to_vec());
    let sorted = sort(&dom, &claims);
    assert_eq!(sorted.packed, [(AssetRef::Id(9002), b"mine".to_vec())]);
    for (id, ours) in [(9001, "daytime sky"), (9003, "sun")] {
        let left_out = entry(&sorted, &format!("rbxassetid://{id}"));
        let ours = format!("RbxNative's own {ours}");
        assert_eq!(left_out.replacement, Some(ours.as_str()));
    }
}

#[test]
fn a_file_beside_the_place_goes_along_and_a_missing_one_is_told() {
    let folder = std::env::temp_dir().join(format!("rbx_player_beside_{}", std::process::id()));
    rbx_assets::beside::add(&folder, "step.ogg", b"OggS").unwrap();
    rbx_assets::beside::add(&folder, "unnamed.ogg", b"OggS").unwrap();
    let mut claims = Claims::default();
    claims.beside(&folder);
    let _ = std::fs::remove_dir_all(&folder);

    let there = "rbxasset://local/step.ogg";
    let sorted = sort(&place(there), &claims);
    assert_eq!(entry(&sorted, there).verdict, Verdict::Yours);
    let packed: Vec<String> = sorted.packed.iter().map(|(key, _)| key.uri()).collect();
    // Nothing names the second one, but a script may as it runs.
    let unnamed = "rbxasset://local/unnamed.ogg";
    assert_eq!(packed, [there, unnamed]);
    assert!(may_be_packed(&sorted.packed[0].0));

    let gone = "rbxasset://local/gone.ogg";
    let sorted = sort(&place(gone), &claims);
    assert_eq!(entry(&sorted, gone).verdict, Verdict::Blocked(Reason::Gone));
    assert!(sorted.packed.iter().all(|(key, _)| key.uri() != gone));

    let out = AssetRef::parse("rbxasset://local/../sounds/uuhhh.mp3").unwrap();
    assert!(!may_be_packed(&out));
}
