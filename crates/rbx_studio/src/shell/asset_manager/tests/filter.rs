use rbx_assets::AssetRef;
use rbx_cloud::AssetPresence;
use rbx_dom::WeakDom;

use super::super::facts::tests::facts;
use super::super::facts::Size;
use super::*;

/// A place with a sound used twice, one of a stranger's, a Roblox image, a
/// group's model and an id only a comment has.
fn assets() -> Vec<Asset> {
    let mut dom = WeakDom::new();
    let user = dom.new_instance("Folder", "User", None);
    let used = |id, kind, name: &str, times| Asset {
        users: vec![user; times],
        ..Asset::new(AssetRef::Id(id), kind, name.to_owned())
    };
    vec![
        used(101, Kind::Sound, "Pickup", 2),
        used(102, Kind::Sound, "Explosion", 7),
        used(103, Kind::Image, "Sky", 1),
        used(104, Kind::Model, "Oak", 1),
        Asset {
            texts: vec![user],
            idle: true,
            ..Asset::new(AssetRef::Id(105), Kind::Other, String::new())
        },
    ]
}

fn found(query: &str) -> Vec<u64> {
    let assets = assets();
    let mut facts = facts();
    facts.presence.insert(105, AssetPresence::Missing);
    order(
        &assets,
        &facts,
        Folder::All,
        &Query::parse(query),
        Sort::default(),
    )
    .into_iter()
    .filter_map(|at| assets[at].id())
    .collect()
}

#[::core::prelude::v1::test]
fn words_look_at_the_name_the_place_s_name_and_the_id() {
    assert_eq!(found("coin"), [101]);
    assert_eq!(found("PICKUP"), [101]);
    assert_eq!(found("103"), [103]);
    assert_eq!(found("coin sky"), Vec::<u64>::new());
    assert_eq!(found("").len(), 5);
}

#[::core::prelude::v1::test]
fn filters_narrow_it_down_and_combine() {
    assert_eq!(found("t:sound"), [102, 101]);
    assert_eq!(found("t:aud"), [102, 101]);
    assert_eq!(found("by:me"), [101]);
    assert_eq!(found("by:others"), [102, 103]);
    assert_eq!(found("by:sam"), [102]);
    assert_eq!(found("by:roblox"), [103]);
    assert_eq!(found("by:unknown"), [105, 104]);
    assert_eq!(found("used:0"), [105]);
    assert_eq!(found("used:>1"), [102, 101]);
    assert_eq!(found("used:<2 t:model"), [104]);
    assert_eq!(found("is:missing"), [105]);
    assert_eq!(found("t:sound by:me used:2"), [101]);
}

#[::core::prelude::v1::test]
fn half_typed_filters_hide_nothing_and_odd_ones_are_text() {
    assert_eq!(found("t:").len(), 5);
    assert_eq!(found("by: used:").len(), 5);
    assert!(found("used:many").is_empty());
    assert!(found("colour:red").is_empty());
    assert_eq!(
        Query::parse("by:\"the wood shop\" oak"),
        Query(vec![
            Term::By("the wood shop".into()),
            Term::Word("oak".into())
        ])
    );
    assert_eq!(Query::parse("  "), Query::default());
}

#[::core::prelude::v1::test]
fn folders_count_what_they_show() {
    let assets = assets();
    let mut facts = facts();
    facts.presence.insert(105, AssetPresence::Missing);
    let size = Size {
        bytes: 5 << 20,
        pixels: None,
    };
    facts.sizes.insert(AssetRef::Id(102), size);
    let counts = counts(&assets, &facts);
    for (folder, expected) in [
        (Folder::All, 5),
        (Folder::Kind(Kind::Sound), 2),
        (Folder::Kind(Kind::Image), 1),
        (Folder::Scripts, 1),
        (Folder::NotYours, 2),
        (Folder::Idle, 1),
        (Folder::Missing, 1),
        (Folder::Large, 1),
    ] {
        assert_eq!(counts.get(&folder), Some(&expected), "{folder:?}");
        let shown = order(&assets, &facts, folder, &Query::default(), Sort::default());
        assert_eq!(shown.len(), expected, "{folder:?}");
    }
    assert_eq!(counts.get(&Folder::Kind(Kind::Video)), None);
}

#[::core::prelude::v1::test]
fn a_column_sorts_both_ways_and_unknown_makers_stay_last() {
    let assets = assets();
    let facts = facts();
    let ids = |sort| -> Vec<u64> {
        order(&assets, &facts, Folder::All, &Query::default(), sort)
            .into_iter()
            .filter_map(|at| assets[at].id())
            .collect()
    };
    let uses = Sort::default().clicked(SortBy::Uses);
    assert!(uses.descending);
    // Ties go by name: Sky, then Tree.
    assert_eq!(ids(uses), [102, 101, 103, 104, 105]);
    assert_eq!(ids(uses.clicked(SortBy::Uses)), [105, 103, 104, 101, 102]);
    let maker = uses.clicked(SortBy::Maker);
    assert_eq!(ids(maker), [101, 103, 102, 105, 104]);
    assert_eq!(ids(maker.clicked(SortBy::Maker)), [102, 103, 101, 105, 104]);
}
