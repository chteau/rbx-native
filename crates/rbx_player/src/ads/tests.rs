use std::cell::RefCell;
use std::collections::VecDeque;

use serde_json::{json, Value};

use super::{Ads, Board, Kind};
use crate::native::{Line, Native};
use crate::shop::products::Side;

thread_local! {
    static ASKED: RefCell<Vec<Value>> = const { RefCell::new(Vec::new()) };
    static TOLD: RefCell<VecDeque<String>> = const { RefCell::new(VecDeque::new()) };
}

fn phone(ads: bool) -> Native {
    ASKED.take();
    TOLD.take();
    Native {
        side: Side::Google,
        ask: |text| ASKED.with_borrow_mut(|all| all.push(serde_json::from_str(text).unwrap())),
        next: || TOLD.with_borrow_mut(VecDeque::pop_front),
        shop: false,
        ads,
    }
}

fn tell(mut what: Value) {
    what["to"] = "ads".into();
    TOLD.with_borrow_mut(|all| all.push_back(what.to_string()));
}

fn asked() -> Vec<String> {
    let all = ASKED.with_borrow_mut(std::mem::take);
    let name = |ask: &Value| {
        let kind = ask["kind"].as_str().map(|kind| format!(" {kind}"));
        format!(
            "{}{}",
            ask["do"].as_str().unwrap(),
            kind.unwrap_or_default()
        )
    };
    all.iter().map(name).collect()
}

const FILE: &str = r#"
report = "mailto:ads@example.com"
interstitials = true
[android]
app = "ca-app-pub-123~456"
rewarded = "ca-app-pub-123/1"
interstitial = "ca-app-pub-123/2"
"#;

#[test]
fn the_file_is_read_and_mistakes_are_said() {
    let ads = Ads::read(FILE).unwrap();
    assert_eq!(Ads::from_json(&ads.to_json()), ads);
    assert!(ads.units(Side::Google).unwrap().app.ends_with("~456"));
    // No ids for the other phone: Google's test ads.
    let ios = ads.units(Side::Apple).unwrap();
    assert!(ios.app.contains("3940256099942544"));
    assert_eq!(Ads::from_json(&Value::Null), Ads::default());
    for (from, to) in [
        ("~456", "/456"),
        ("ca-app-pub-123/2", "ca-app-pub-x/2"),
        ("mailto:ads@example.com", "ads@example.com"),
        ("interstitials", "interstitial"),
    ] {
        assert!(Ads::read(&FILE.replacen(from, to, 1)).is_err(), "{to}");
    }
}

#[test]
fn there_are_none_for_children_or_without_the_phones_part() {
    let ads = Ads::test();
    assert!(Board::open(&ads, true, "Game", &Line::open(phone(true)), 0.).is_none());
    assert!(Board::open(&ads, false, "Game", &Line::open(phone(false)), 0.).is_none());
    let off = Ads::default();
    assert!(Board::open(&off, false, "Game", &Line::open(phone(true)), 0.).is_none());
    assert!(asked().is_empty());
}

#[test]
fn nothing_loads_before_the_consent_and_a_reward_is_for_the_whole_ad() {
    let line = Line::open(phone(true));
    let mut board = Board::open(&Ads::test(), false, "Game", &line, 0.).unwrap();
    board.step(1.);
    assert_eq!(asked(), ["ads"]);
    tell(json!({ "say": "ready", "choices": true }));
    board.step(2.);
    assert_eq!(asked(), ["load Rewarded", "load Interstitial"]);
    tell(json!({ "say": "loaded", "kind": "Rewarded" }));
    board.step(3.);
    assert!(board.has(Kind::Rewarded, 3.));

    board.show("Rewarded", 1, 3.);
    assert_eq!(asked(), ["show Rewarded"]);
    // Not two at once.
    board.show("Rewarded", 2, 3.);
    assert_eq!(
        board.state(3.)["done"],
        json!({ "id": 2, "shown": false, "earned": false })
    );
    tell(json!({ "say": "closed", "kind": "Rewarded", "shown": true, "earned": false, "ad": "a" }));
    board.step(4.);
    assert_eq!(
        board.state(4.)["done"],
        json!({ "id": 1, "shown": true, "earned": false })
    );
    assert_eq!(board.state(4.)["report"], true);
    assert_eq!(asked(), ["load Rewarded"]);
}

#[test]
fn ads_between_rounds_keep_their_distance() {
    let line = Line::open(phone(true));
    let mut board = Board::open(&Ads::test(), false, "Game", &line, 0.).unwrap();
    tell(json!({ "say": "ready", "choices": false }));
    tell(json!({ "say": "loaded", "kind": "Interstitial" }));
    board.step(1.);
    assert!(!board.has(Kind::Interstitial, 179.), "never at the start");
    assert!(board.has(Kind::Interstitial, 180.));
    board.show("Interstitial", 1, 180.);
    let closed = json!({ "say": "closed", "kind": "Interstitial", "shown": true, "earned": true });
    tell(closed);
    tell(json!({ "say": "loaded", "kind": "Interstitial" }));
    board.step(200.);
    assert_eq!(board.state(200.)["done"]["earned"], false);
    assert!(!board.has(Kind::Interstitial, 379.));
    assert!(board.has(Kind::Interstitial, 380.));

    let quiet = Ads {
        interstitials: false,
        ..Ads::test()
    };
    asked();
    let mut board = Board::open(&quiet, false, "Game", &line, 0.).unwrap();
    tell(json!({ "say": "ready", "choices": false }));
    board.step(1.);
    assert_eq!(asked(), ["ads", "load Rewarded"]);
}

#[test]
fn a_report_says_which_ad_it_is_about() {
    let line = Line::open(phone(true));
    let ads = Ads::read(FILE).unwrap();
    let mut board = Board::open(&ads, false, "My & Game", &line, 0.).unwrap();
    tell(json!({ "say": "closed", "kind": "Rewarded", "shown": true, "ad": "abc/1" }));
    board.step(1.);
    ASKED.take();
    board.report();
    let url = ASKED.take()[0]["url"].as_str().unwrap().to_owned();
    assert!(
        url.starts_with("mailto:ads@example.com?subject=My%20%26%20Game"),
        "{url}"
    );
    assert!(url.contains("abc%2F1"), "{url}");
}
