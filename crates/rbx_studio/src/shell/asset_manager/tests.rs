use rbx_dom::{Content, Variant, WeakDom};

use super::{asset_id, kind_of, matching, place_assets};

#[test]
fn asset_ids_read_from_both_url_shapes_and_nothing_else() {
    assert_eq!(asset_id("rbxassetid://12345"), Some(12345));
    assert_eq!(asset_id("http://www.roblox.com/asset/?id=987"), Some(987));
    assert_eq!(asset_id("rbxasset://textures/face.png"), None);
    assert_eq!(asset_id("rbxassetid://0"), None);
    assert_eq!(asset_id(""), None);
}

#[test]
fn kinds_follow_the_property_name() {
    assert_eq!(kind_of("MeshId"), "Mesh");
    assert_eq!(kind_of("SoundId"), "Audio");
    assert_eq!(kind_of("AnimationId"), "Animation");
    assert_eq!(kind_of("TextureID"), "Image");
    assert_eq!(kind_of("Image"), "Image");
}

#[test]
fn the_place_lists_each_asset_once_with_everything_using_it() {
    let mut dom = WeakDom::new();
    let ws = dom.new_instance("Workspace", "Workspace", None);
    let a = dom.new_instance("Decal", "Logo", Some(ws));
    let b = dom.new_instance("Decal", "Logo2", Some(ws));
    let mesh = dom.new_instance("MeshPart", "Rock", Some(ws));
    let _ = dom.set_property(
        a,
        "Texture",
        Variant::Content(Content::Uri("rbxassetid://5".into())),
    );
    let _ = dom.set_property(b, "Texture", Variant::String("rbxassetid://5".into()));
    let _ = dom.set_property(
        mesh,
        "MeshId",
        Variant::Content(Content::Uri("rbxassetid://9".into())),
    );
    let _ = dom.set_property(
        mesh,
        "TextureID",
        Variant::Content(Content::Uri("rbxasset://x.png".into())),
    );
    let rows = place_assets(&dom);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].id, 5);
    assert_eq!(rows[0].kind, "Image");
    assert_eq!(rows[0].users.len(), 2);
    assert!(rows[0].users.contains(&a) && rows[0].users.contains(&b));
    assert_eq!(rows[1].id, 9);
    assert_eq!(rows[1].kind, "Mesh");
    assert_eq!(rows[1].users, vec![mesh]);
    assert_eq!(matching(&rows, "mesh").len(), 1);
    assert_eq!(matching(&rows, "9").len(), 1);
    assert_eq!(matching(&rows, "").len(), 2);
}
