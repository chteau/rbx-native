use super::*;

pub(in super::super) const ME: Owner = Owner::User(50);
pub(in super::super) const STRANGER: Owner = Owner::User(60);

pub(in super::super) fn made(name: &str, kind: &str, by: Owner) -> Option<Made> {
    Some(Made {
        name: name.into(),
        kind: kind.into(),
        by,
    })
}

/// 101 is mine, 102 a stranger's, 103 Roblox's, 104 a group's nobody asked
/// about yet and 105 got no answer.
pub(in super::super) fn facts() -> Facts {
    let mut facts = Facts {
        account: Account::Ready,
        ..Facts::default()
    };
    facts.made.insert(101, made("Coin", "Audio", ME));
    facts.made.insert(102, made("Boom", "Audio", STRANGER));
    facts.made.insert(103, made("Sky", "Image", Owner::User(1)));
    facts
        .made
        .insert(104, made("Tree", "Model", Owner::Group(9)));
    facts.made.insert(105, None);
    facts.covers.insert(ME, true);
    facts.covers.insert(STRANGER, false);
    facts.makers.insert(ME, "Robin".into());
    facts.makers.insert(STRANGER, "Sam".into());
    facts
}

#[::core::prelude::v1::test]
fn the_maker_decides_what_goes_in_an_app() {
    let mut facts = facts();
    let rights = |facts: &Facts, id| facts.rights(&AssetRef::Id(id));
    assert_eq!(rights(&facts, 101), Rights::Goes);
    assert_eq!(rights(&facts, 102), Rights::Somebody);
    assert_eq!(rights(&facts, 103), Rights::Roblox);
    assert_eq!(rights(&facts, 104), Rights::Unknown);
    assert_eq!(rights(&facts, 105), Rights::Unknown);
    assert_eq!(rights(&facts, 999), Rights::Unknown);

    // In somebody else's game not even my own uploads go.
    facts.account = Account::NotTheirs;
    assert_eq!(rights(&facts, 101), Rights::Somebody);
    assert_eq!(rights(&facts, 103), Rights::Roblox);
}

#[::core::prelude::v1::test]
fn a_file_of_roblox_s_needs_nobody_signed_in() {
    let facts = Facts::default();
    let file = AssetRef::Native("textures/face.png".into());
    assert_eq!(facts.rights(&file), Rights::Roblox);
    assert_eq!(facts.maker(&file), Some("Roblox"));
}

#[::core::prelude::v1::test]
fn its_own_name_beats_the_one_the_place_gives_it() {
    let facts = facts();
    let named =
        |id, name: &str| facts.name(&Asset::new(AssetRef::Id(id), Kind::Sound, name.to_owned()));
    assert_eq!(named(101, "Sound"), "Coin");
    assert_eq!(named(105, "Sound"), "Sound");
    assert!(named(105, "").contains("105"));
}

#[::core::prelude::v1::test]
fn an_id_only_scripts_write_takes_roblox_s_word_for_its_kind() {
    let facts = facts();
    let kind = |id| facts.kind(&Asset::new(AssetRef::Id(id), Kind::Other, String::new()));
    assert_eq!(kind(101), Kind::Sound);
    assert_eq!(kind(104), Kind::Model);
    assert_eq!(kind(105), Kind::Other);
}

#[::core::prelude::v1::test]
fn gone_and_refused_are_two_things() {
    let mut facts = facts();
    facts.presence.insert(105, AssetPresence::Missing);
    facts.presence.insert(106, AssetPresence::Restricted);
    facts.presence.insert(101, AssetPresence::Restricted);
    assert!(facts.is_missing(&AssetRef::Id(105)));
    assert!(!facts.is_refused(&AssetRef::Id(105)));
    assert!(facts.is_refused(&AssetRef::Id(106)));
    // Its maker is known, so the account can see it.
    assert!(!facts.is_refused(&AssetRef::Id(101)));
}

#[::core::prelude::v1::test]
fn large_is_a_big_file_or_a_big_picture() {
    let size = |bytes, pixels| Size { bytes, pixels };
    assert!(size(3 * 1024 * 1024, None).is_large());
    assert!(size(10, Some((2048, 16))).is_large());
    assert!(!size(10, Some((1024, 1024))).is_large());
}
