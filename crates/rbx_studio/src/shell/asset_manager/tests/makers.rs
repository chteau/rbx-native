use super::super::collect::{Asset, Kind};
use super::super::facts::tests::made;
use super::super::facts::Rights;
use super::*;

const ME: Owner = Owner::User(50);

/// A place that uses `ids`.
fn manager(ids: std::ops::RangeInclusive<u64>) -> AssetManager {
    let asset = |id| Asset::new(AssetRef::Id(id), Kind::Image, String::new());
    AssetManager {
        index: Arc::new(ids.map(asset).collect()),
        ..AssetManager::default()
    }
}

/// An answer that somebody else's game gets: names, and nothing to export.
fn answer(ids: &[u64], unanswered: &[u64]) -> Answer {
    let mut found: HashMap<u64, Option<Made>> = ids
        .iter()
        .map(|&id| (id, made("Coin", "Image", ME)))
        .collect();
    found.extend(unanswered.iter().map(|&id| (id, None)));
    Answer::Made {
        rights: None,
        groups: None,
        made: found,
        covers: vec![(ME, true)],
        makers: vec![(ME, "Robin".into())],
    }
}

#[::core::prelude::v1::test]
fn makers_are_asked_for_in_rounds_until_all_are_known() {
    let mut manager = manager(1001..=1060);
    let Some(Round::Makers(first)) = manager.next_round() else {
        panic!("makers come first");
    };
    assert_eq!(first.len(), ROUND);
    manager.learn(answer(&first, &[]));
    let Some(Round::Makers(rest)) = manager.next_round() else {
        panic!("ten are left");
    };
    assert_eq!(rest, (1051..=1060).collect::<Vec<u64>>());
    manager.learn(answer(&rest, &[]));
    assert_eq!(manager.next_round(), None);
    assert_eq!(manager.facts.maker(&AssetRef::Id(1001)), Some("Robin"));
}

#[::core::prelude::v1::test]
fn an_asset_nobody_answered_for_is_looked_for_once() {
    let mut manager = manager(1001..=1003);
    manager.learn(answer(&[1001], &[1002, 1003]));
    assert_eq!(
        manager.next_round(),
        Some(Round::Presence(vec![1002, 1003]))
    );
    manager.learn(Answer::Presence(vec![
        (1002, Some(AssetPresence::Missing)),
        (1003, None),
    ]));
    assert!(manager.facts.is_missing(&AssetRef::Id(1002)));
    assert_eq!(manager.next_round(), None);
}

#[::core::prelude::v1::test]
fn signed_out_nothing_is_asked_until_missing_is_opened() {
    let mut manager = manager(1001..=1002);
    manager.learn(Answer::SignedOut);
    assert_eq!(manager.facts.rights(&AssetRef::Id(1001)), Rights::Unknown);
    assert_eq!(manager.next_round(), None);
    manager.folder = Folder::Missing;
    assert_eq!(
        manager.next_round(),
        Some(Round::Presence(vec![1001, 1002]))
    );
}

#[::core::prelude::v1::test]
fn nothing_goes_in_an_app_of_somebody_else_s_game() {
    let mut manager = manager(1001..=1001);
    manager.learn(answer(&[1001], &[]));
    assert_eq!(manager.facts.account, Account::NotTheirs);
    assert_eq!(manager.facts.rights(&AssetRef::Id(1001)), Rights::Somebody);
}
