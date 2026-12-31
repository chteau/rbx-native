use rbx_dom::{Change, Content, Font, Ref, Variant, WeakDom};

use super::*;

fn uri(text: &str) -> Variant {
    Variant::Content(Content::Uri(text.into()))
}

fn text(value: &str) -> Variant {
    Variant::String(value.into())
}

fn instance(dom: &mut WeakDom, class: &str, name: &str, set: &[(&str, Variant)]) -> Ref {
    let made = dom.new_instance(class, name, None);
    for (property, value) in set {
        dom.set_property(made, property, value.clone()).unwrap();
    }
    made
}

fn find(assets: &[Asset], id: u64) -> &Asset {
    assets
        .iter()
        .find(|asset| asset.key == AssetRef::Id(id))
        .unwrap_or_else(|| panic!("no asset {id}"))
}

#[::core::prelude::v1::test]
fn each_asset_is_listed_once_with_everything_using_it() {
    let mut dom = WeakDom::new();
    let one = instance(
        &mut dom,
        "Decal",
        "Logo",
        &[("Texture", uri("rbxassetid://5"))],
    );
    let two = instance(
        &mut dom,
        "Decal",
        "Other",
        &[("Texture", text("http://www.roblox.com/asset/?id=5"))],
    );
    let rock = instance(
        &mut dom,
        "MeshPart",
        "Rock",
        &[
            ("MeshId", uri("rbxassetid://9")),
            ("TextureID", uri("rbxasset://textures/face.png")),
        ],
    );
    let assets = collect(&dom);
    assert_eq!(assets.len(), 3);
    assert_eq!(find(&assets, 5).users, [one, two]);
    assert_eq!(find(&assets, 5).name, "Logo");
    assert!(!find(&assets, 5).idle);
    assert_eq!(find(&assets, 9).kind, Kind::Mesh);
    assert_eq!(assets[2].key, AssetRef::Native("textures/face.png".into()));
    assert_eq!(
        (assets[2].name.as_str(), assets[2].kind, &assets[2].users),
        ("face", Kind::Image, &vec![rock])
    );
}

#[::core::prelude::v1::test]
fn the_property_says_what_kind_it_is() {
    let kind = |class, property| Kind::of_property(class, property);
    assert_eq!(kind("Decal", "Texture"), Some(Kind::Image));
    assert_eq!(kind("SurfaceAppearance", "ColorMap"), Some(Kind::Material));
    assert_eq!(kind("Sound", "SoundId"), Some(Kind::Sound));
    assert_eq!(kind("Animation", "AnimationId"), Some(Kind::Animation));
    assert_eq!(
        kind("HumanoidDescription", "WalkAnimation"),
        Some(Kind::Animation)
    );
    assert_eq!(kind("HumanoidDescription", "Shirt"), Some(Kind::Model));
    assert_eq!(kind("VideoFrame", "Video"), Some(Kind::Video));
    assert_eq!(kind("TextLabel", "FontFace"), Some(Kind::Font));
    assert_eq!(kind("StringValue", "Value"), None);

    let mut dom = WeakDom::new();
    let mut font = Font::from_legacy(4).unwrap();
    font.family = "rbxassetid://12".into();
    instance(
        &mut dom,
        "TextLabel",
        "Label",
        &[("FontFace", Variant::Font(font))],
    );
    assert_eq!(find(&collect(&dom), 12).kind, Kind::Font);
}

#[::core::prelude::v1::test]
fn an_id_only_a_script_writes_has_no_user() {
    let mut dom = WeakDom::new();
    let script = instance(
        &mut dom,
        "Script",
        "Main",
        &[("Source", text("local id = \"rbxassetid://5\""))],
    );
    let assets = collect(&dom);
    let asset = find(&assets, 5);
    assert_eq!(asset.kind, Kind::Other);
    assert!(asset.users.is_empty() && !asset.idle);
    assert_eq!(asset.texts, [script]);
}

#[::core::prelude::v1::test]
fn an_id_in_a_comment_or_a_switched_off_script_is_unused() {
    let mut dom = WeakDom::new();
    let commented = "-- was rbxassetid://5\nlocal now = 'rbxassetid://6'";
    instance(&mut dom, "Script", "A", &[("Source", text(commented))]);
    instance(
        &mut dom,
        "Script",
        "Off",
        &[
            ("Source", text("x = 'rbxassetid://7'")),
            ("Disabled", Variant::Bool(true)),
        ],
    );
    let assets = collect(&dom);
    assert!(find(&assets, 5).idle);
    assert!(!find(&assets, 6).idle);
    assert!(find(&assets, 7).idle);

    // Something that really uses it settles it, whichever comes first.
    instance(
        &mut dom,
        "Decal",
        "Logo",
        &[("Texture", uri("rbxassetid://7"))],
    );
    assert!(!find(&collect(&dom), 7).idle);
}

#[::core::prelude::v1::test]
fn moving_a_part_does_not_ask_for_another_look() {
    let mut dom = WeakDom::new();
    let part = instance(
        &mut dom,
        "Part",
        "Rock",
        &[
            ("Transparency", Variant::Float32(0.5)),
            ("Name2", text("x")),
        ],
    );
    let changed = |name: &str| Change::Property {
        referent: part,
        name: name.into(),
    };
    assert!(!touches_assets(&dom, &[changed("Transparency")]));
    assert!(touches_assets(&dom, &[changed("Name2")]));
    // A property that went away may have named an asset.
    assert!(touches_assets(&dom, &[changed("Texture")]));
    assert!(touches_assets(&dom, &[Change::Added(part)]));
}

#[::core::prelude::v1::test]
fn an_asset_is_read_from_whatever_was_pasted() {
    for pasted in [
        "123",
        " rbxassetid://123 ",
        "http://www.roblox.com/asset/?id=123",
        "https://create.roblox.com/store/asset/123/Some-name",
        "https://www.roblox.com/library/123/Some-name",
    ] {
        assert_eq!(typed_asset(pasted), Some(AssetRef::Id(123)), "{pasted}");
    }
    assert_eq!(
        typed_asset("rbxasset://sounds/bass.wav"),
        Some(AssetRef::Native("sounds/bass.wav".into()))
    );
    for nothing in [
        "",
        "0",
        "hello",
        "rbxassetid://0",
        "https://example.com/asset/5",
    ] {
        assert_eq!(typed_asset(nothing), None, "{nothing}");
    }
}

#[::core::prelude::v1::test]
fn the_texture_menu_gets_the_first_images() {
    let mut dom = WeakDom::new();
    for id in 1..=4 {
        let address = uri(&format!("rbxassetid://{id}"));
        instance(&mut dom, "Decal", "D", &[("Texture", address.clone())]);
        instance(&mut dom, "Sound", "S", &[("SoundId", address)]);
    }
    let images = place_images(&dom, 3);
    assert_eq!(images.len(), 3);
    assert_eq!(images[0], (1, "D.Texture".to_owned()));
}
