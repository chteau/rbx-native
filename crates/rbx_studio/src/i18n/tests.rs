use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::{category, english_in, fill, lookup, matching, plural_in, Catalog, Plural, CATALOGS};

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

/// The plural messages' names: English has `<base>-one` and `<base>-other`.
fn plural_bases() -> BTreeSet<&'static str> {
    let en = catalog("en");
    en.keys()
        .filter_map(|key| key.strip_suffix("-one"))
        .filter(|base| en.contains_key(format!("{base}-other").as_str()))
        .collect()
}

/// The English message a translated key stands for: itself, or a plural's
/// `-other` for the `-two`, `-few` and `-many` forms only some languages have.
fn source_of(en: &BTreeMap<&str, &'static str>, key: &str) -> Option<&'static str> {
    en.get(key).copied().or_else(|| {
        let (base, form) = key.rsplit_once('-')?;
        ["two", "few", "many"].contains(&form).then_some(())?;
        plural_bases().contains(base).then_some(())?;
        en.get(format!("{base}-other").as_str()).copied()
    })
}

#[test]
fn translations_only_have_english_keys_and_placeables() {
    let en = catalog("en");
    for (code, messages) in &CATALOGS[1..] {
        for (key, text) in messages.iter() {
            let Some(source) = source_of(&en, key) else {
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
    let at = |code: &str| CATALOGS.iter().position(|(have, _)| *have == code);
    assert_eq!(matching("de_DE.UTF-8"), at("de"));
    assert_eq!(matching("es-MX"), at("es"));
    assert_eq!(matching("br_FR"), at("br"));
    assert!(at("pt-br").is_some());
    assert_eq!(matching("pt_BR.UTF-8"), at("pt-br"));
    assert_eq!(matching("pt-PT"), at("pt-br"));
}

#[test]
fn pirate_is_only_picked_by_hand() {
    let pirate = CATALOGS.iter().position(|(code, _)| *code == "en-x-pirate");
    assert!(pirate.is_some());
    assert_eq!(matching("en-x-pirate"), None);
    assert_eq!(matching("en_GB"), Some(0));
    assert_eq!(super::position("en-x-pirate"), pirate);
}

/// A translated plural has every form its language's rule picks, so no
/// count falls back to `-other` by accident.
#[test]
fn translated_plurals_have_every_form_their_language_uses() {
    let samples = [
        0., 1., 2., 3., 4., 5., 9., 11., 21., 22., 23., 1.5, 1e6, 2e6,
    ];
    let forms = ["one", "two", "few", "many", "other"];
    for (code, messages) in &CATALOGS[1..] {
        let messages: BTreeMap<_, _> = messages.iter().copied().collect();
        let used: BTreeSet<_> = samples
            .iter()
            .map(|&n| category(code, n) as usize)
            .collect();
        for base in plural_bases() {
            if !messages.contains_key(format!("{base}-other").as_str()) {
                continue;
            }
            for form in used.iter().map(|&at| forms[at]) {
                assert!(
                    messages.contains_key(format!("{base}-{form}").as_str()),
                    "i18n/{code} has `{base}-other` but not `{base}-{form}`"
                );
            }
        }
    }
}

#[test]
fn plural_categories_follow_cldr() {
    use Plural::*;
    let of = |code: &str, ns: &[f64]| ns.iter().map(|&n| category(code, n)).collect::<Vec<_>>();
    for code in ["en", "de", "en-x-pirate"] {
        assert_eq!(
            of(code, &[0., 1., 2., 1.5, 1e6]),
            [Other, One, Other, Other, Other]
        );
    }
    for code in ["fr", "pt-br"] {
        assert_eq!(
            of(code, &[0., 1., 1.5, 2., 1e6, 1_000_001.]),
            [One, One, One, Other, Many, Other]
        );
    }
    assert_eq!(
        of("es", &[0., 1., 1.5, 2., 1e6, 3e6]),
        [Other, One, Other, Other, Many, Many]
    );
    assert_eq!(
        of("br", &[1., 21., 11., 71., 91., 101.]),
        [One, One, Other, Other, Other, One]
    );
    assert_eq!(
        of("br", &[2., 22., 12., 72., 92., 102.]),
        [Two, Two, Other, Other, Other, Two]
    );
    assert_eq!(
        of("br", &[3., 4., 9., 23., 29., 13., 19., 74., 99., 109.]),
        [Few, Few, Few, Few, Few, Other, Other, Other, Other, Few]
    );
    assert_eq!(of("br", &[0., 5., 8., 10., 70., 100., 1.5]), [Other; 7]);
    assert_eq!(of("br", &[1e6, 2e6, 1_000_001.]), [Many, Many, One]);
}

#[test]
fn a_missing_plural_form_falls_back_to_other_then_english() {
    static EN: Catalog = &[("k-one", "1 thing"), ("k-other", "{ $n } things")];
    static BR: Catalog = &[("k-one", "unan"), ("k-other", "lies"), ("k-two", "daou")];
    static ES: Catalog = &[];
    let catalogs = [("en", EN), ("br", BR), ("es", ES)];
    let keys = ["k-one", "k-two", "k-few", "k-many", "k-other"];
    assert_eq!(plural_in(&catalogs, 1, 2., keys), "daou");
    assert_eq!(plural_in(&catalogs, 1, 3., keys), "lies");
    assert_eq!(plural_in(&catalogs, 1, 21., keys), "unan");
    assert_eq!(plural_in(&catalogs, 2, 1., keys), "1 thing");
    assert_eq!(plural_in(&catalogs, 2, 1e6, keys), "{ $n } things");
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
