//! The lists' drafts: edits forgotten when put back, and a save's reply
//! taken in as the new baseline.

use rbx_cloud::{Language, Localization, SaleItem, SaleKind, SupportedLanguage};

use super::*;

fn language(code: &str, translated: bool) -> SupportedLanguage {
    SupportedLanguage {
        language: Language {
            code: code.to_owned(),
            name: code.to_uppercase(),
        },
        automatic_translation: translated,
    }
}

fn pass(id: u64, price: Option<u32>) -> SaleItem {
    SaleItem {
        kind: SaleKind::Pass,
        id,
        name: format!("Pass {id}"),
        description: String::new(),
        for_sale: price.is_some(),
        price_robux: price,
        locked: false,
    }
}

fn lists() -> Lists {
    let mut lists = Lists::default();
    lists.reset(Some(ListsRemote {
        localization: Localization {
            source: Some("en".to_owned()),
            supported: vec![language("en", false), language("fr", true)],
        },
        items: vec![pass(1, Some(100)), pass(2, None)],
    }));
    lists
}

#[test]
fn a_language_put_back_is_no_edit() {
    let mut l = lists();
    l.set_source("fr");
    assert!(l.source_edited());
    l.set_source("en");
    assert!(!l.is_dirty());
    l.remove_language("fr");
    assert_eq!(l.languages().len(), 1);
    l.add_language("fr");
    assert!(!l.is_dirty());
    l.add_language("de");
    assert_eq!(l.languages().last().unwrap(), &(l.language("de"), true));
    l.remove_language("de");
    assert!(!l.is_dirty());
    l.set_translation("fr", false);
    assert!(l.translation_edited("fr") && !l.translation("fr"));
    l.set_translation("fr", true);
    assert!(!l.is_dirty());
}

#[test]
fn removing_a_language_drops_its_translation_edit() {
    let mut l = lists();
    l.set_translation("fr", false);
    l.remove_language("fr");
    assert!(!l.translation_edited("fr"));
}

#[test]
fn an_item_edit_back_to_roblox_s_value_is_forgotten() {
    let mut l = lists();
    l.edit_item(SaleKind::Pass, 1, |u| u.price_robux = Some(150));
    assert_eq!(l.item_value(&l.items()[0]).price_robux, Some(150));
    l.edit_item(SaleKind::Pass, 1, |u| u.price_robux = Some(100));
    assert!(!l.is_dirty());
    l.edit_item(SaleKind::Pass, 2, |u| u.for_sale = Some(true));
    assert!(l.item_edits(SaleKind::Pass, 2).is_some());
    l.edit_item(SaleKind::Pass, 99, |u| u.for_sale = Some(true));
    assert!(l.item_edits(SaleKind::Pass, 99).is_none());
}

#[test]
fn a_mock_save_lands_every_part_as_the_new_baseline() {
    let mut l = lists();
    l.set_source("fr");
    l.add_language("de");
    l.remove_language("en");
    l.set_translation("fr", false);
    l.edit_item(SaleKind::Pass, 2, |u| u.name = Some("Radio".into()));
    let link = crate::home::Link {
        place_id: 1,
        universe_id: 2,
        name: None,
    };
    let pending = l
        .pending(
            Some(&crate::shell::game_settings::team_create::Web::Mock),
            Some(&link),
        )
        .unwrap();
    let mut refusals = Vec::new();
    l.saved(save(&pending), &mut refusals);
    assert!(refusals.is_empty());
    assert!(!l.is_dirty(), "every edit landed");
    assert_eq!(l.source(), Some("fr"));
    let codes: Vec<String> = l.languages().into_iter().map(|(x, _)| x.code).collect();
    assert_eq!(codes, ["fr", "de"]);
    assert!(!l.translation("fr"));
    assert_eq!(l.items()[1].name, "Radio");
}

#[test]
fn signed_out_or_unlinked_sends_nothing() {
    let mut l = lists();
    l.set_source("fr");
    assert!(l.pending(None, None).is_none());
}

#[test]
fn item_boxes_check_like_the_creator_hub() {
    assert_eq!(
        parse_item_text(ItemPart::Name, "  VIP "),
        Ok(ItemText::Name("VIP".into()))
    );
    assert!(parse_item_text(ItemPart::Name, " ").is_err());
    assert!(parse_item_text(ItemPart::Name, &"x".repeat(NAME_MAX + 1)).is_err());
    assert!(parse_item_text(ItemPart::Description, &"x".repeat(DESCRIPTION_MAX + 1)).is_err());
    assert_eq!(
        parse_item_text(ItemPart::Price, "25"),
        Ok(ItemText::Price(25))
    );
    assert!(parse_item_text(ItemPart::Price, "0").is_err());
    assert!(parse_item_text(ItemPart::Price, "1000000001").is_err());
}
