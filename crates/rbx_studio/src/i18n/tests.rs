use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::{english_in, fill, lookup, matching, one_in, Catalog, CATALOGS};

/// Every key the code names: `t!("…")`, `key!("…")`, and both forms of a
/// `tn!(n, "…")`.
fn code_keys() -> BTreeSet<String> {
    let plain = regex::Regex::new(r#"\b(?:t|key)!\(\s*"([^"]+)""#).unwrap();
    let plural = regex::Regex::new(r#"\btn!\((?s:[^;]*?),\s*"([^"]+)""#).unwrap();
    let mut keys = BTreeSet::new();
    let mut stack = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    while let Some(path) = stack.pop() {
        if path.is_dir() {
            stack.extend(std::fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
            continue;
        }
        if path.extension().is_none_or(|ext| ext != "rs") {
            continue;
        }
        let code: String = std::fs::read_to_string(&path)
            .unwrap()
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        keys.extend(plain.captures_iter(&code).map(|c| c[1].to_owned()));
        for c in plural.captures_iter(&code) {
            keys.insert(format!("{}-one", &c[1]));
            keys.insert(format!("{}-other", &c[1]));
        }
    }
    keys
}

fn catalog(code: &str) -> BTreeMap<&'static str, &'static str> {
    let (_, messages) = CATALOGS.iter().find(|(have, _)| *have == code).unwrap();
    messages.iter().copied().collect()
}

fn placeables(text: &str) -> BTreeSet<&str> {
    text.split('{')
        .skip(1)
        .filter_map(|part| part.split_once('}'))
        .map(|(inner, _)| inner.trim())
        .collect()
}

#[test]
fn every_key_the_code_names_is_in_english() {
    let en = catalog("en");
    let missing: Vec<_> = code_keys()
        .into_iter()
        .filter(|key| !en.contains_key(key.as_str()))
        .collect();
    assert!(missing.is_empty(), "missing from i18n/en: {missing:?}");
}

#[test]
fn every_english_message_is_used() {
    let used = code_keys();
    let unused: Vec<_> = catalog("en")
        .into_keys()
        .filter(|key| *key != "language-name" && !used.contains(*key))
        .collect();
    assert!(unused.is_empty(), "never named in code: {unused:?}");
}

#[test]
fn translations_only_have_english_keys_and_placeables() {
    let en = catalog("en");
    for (code, messages) in &CATALOGS[1..] {
        for (key, text) in messages.iter() {
            let Some(source) = en.get(key) else {
                panic!("i18n/{code} has `{key}`, which i18n/en lacks");
            };
            assert_eq!(
                placeables(text),
                placeables(source),
                "i18n/{code} `{key}` fills different placeables than English"
            );
        }
    }
}

#[test]
fn every_catalog_names_its_language() {
    for (code, messages) in CATALOGS {
        assert!(
            messages.iter().any(|(key, _)| *key == "language-name"),
            "i18n/{code} has no `language-name`"
        );
    }
    assert_eq!(CATALOGS[0].0, "en");
}

/// French puts a no-break space before `:` `;` `?` `!` (and inside
/// « »), so the mark never wraps onto a line of its own. A URL's `://` and
/// a time's `12:30` are not punctuation.
#[test]
fn french_punctuation_has_its_no_break_space() {
    let mut wrong = Vec::new();
    for (key, text) in catalog("fr") {
        let chars: Vec<char> = text.chars().collect();
        for (at, &c) in chars.iter().enumerate() {
            let before = at.checked_sub(1).map(|i| chars[i]);
            let after = chars.get(at + 1).copied();
            // Inside a word (`127.0.0.1:{ $port }`, `asset:read`,
            // `Animator:LoadAnimation`) a mark isn't punctuation.
            let in_word = after.is_some_and(|a| !a.is_whitespace() && !"»\"”)…,.;:?!".contains(a));
            let ok = match c {
                ':' | ';' | '?' | '!' if in_word => true,
                ':' | ';' | '?' | '!' | '»' => before.is_none() || before == Some('\u{a0}'),
                '«' => after == Some('\u{a0}'),
                _ => true,
            };
            if !ok {
                wrong.push(key);
                break;
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "i18n/fr punctuation without U+00A0: {wrong:?}"
    );
}

#[test]
fn a_missing_translation_falls_back_to_english() {
    static EN: Catalog = &[("a", "Apple"), ("b", "Banana")];
    static FR: Catalog = &[("a", "Pomme")];
    let catalogs = [("en", EN), ("fr", FR)];
    assert_eq!(lookup(&catalogs, 1, "a"), "Pomme");
    assert_eq!(lookup(&catalogs, 1, "b"), "Banana");
    assert_eq!(lookup(&catalogs, 0, "a"), "Apple");
    assert_eq!(lookup(&catalogs, 1, "zz"), "zz");
}

#[test]
fn placeables_are_filled_by_name() {
    let name = "Baseplate";
    assert_eq!(
        fill("Saved { $name } ({$n})", &[("name", &name), ("n", &3)]),
        "Saved Baseplate (3)"
    );
    assert_eq!(fill("Left { $other } alone", &[]), "Left { $other } alone");
}

#[test]
fn os_locales_pick_their_catalog() {
    let fr = CATALOGS.iter().position(|(code, _)| *code == "fr");
    assert!(fr.is_some());
    assert_eq!(matching("fr_FR.UTF-8"), fr);
    assert_eq!(matching("fr-CA"), fr);
    assert_eq!(matching("fr_BE@euro"), fr);
    assert_eq!(matching("en-US"), Some(0));
    assert_eq!(matching("C"), None);
    assert_eq!(matching("POSIX"), None);
    assert_eq!(matching("xx-YY"), None);
    let first = super::system(["xx-YY".to_owned(), "fr-FR".to_owned(), "en".to_owned()]);
    assert_eq!(first, fr);
}

#[test]
fn french_counts_zero_as_singular() {
    assert!(one_in("fr", 0.) && one_in("fr", 1.) && !one_in("fr", 2.));
    assert!(!one_in("en", 0.) && one_in("en", 1.) && !one_in("en", 2.));
}

#[test]
fn a_shown_label_leads_back_to_its_english() {
    let (_, fr) = CATALOGS.iter().find(|(code, _)| *code == "fr").unwrap();
    let (key, shown) = fr
        .iter()
        .find(|(key, text)| lookup(CATALOGS, 0, key) != *text)
        .unwrap();
    let english: Vec<_> = english_in(fr, shown).collect();
    assert!(english.contains(&lookup(CATALOGS, 0, key)), "{english:?}");
    assert_eq!(english.last(), Some(shown));
    assert_eq!(
        english_in(fr, "not a label").collect::<Vec<_>>(),
        ["not a label"]
    );
}
