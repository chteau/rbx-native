//! The place's `LocalizationTable`s as the Escape menu's Game Language and
//! the GUI's automatic translation read them: which locales they hold, and
//! each source text's translation into one (`Contents` is the JSON list
//! `LocalizationTable:SetEntries` keeps, a `values` map per entry).

use std::collections::{BTreeSet, HashMap};

use rbx_dom::{Ref, Variant, WeakDom};

/// The tables under `LocalizationService`, the ones the client's
/// automatic translation reads.
fn tables(dom: &WeakDom) -> Vec<Ref> {
    let mut found = Vec::new();
    let mut stack: Vec<Ref> = dom
        .root_refs()
        .iter()
        .copied()
        .filter(|r| {
            dom.get(*r)
                .is_some_and(|i| i.class() == "LocalizationService")
        })
        .collect();
    while let Some(r) = stack.pop() {
        let Some(instance) = dom.get(r) else { continue };
        if instance.class() == "LocalizationTable" {
            found.push(r);
        }
        stack.extend_from_slice(instance.children());
    }
    found
}

fn entries(dom: &WeakDom, table: Ref) -> Vec<serde_json::Value> {
    match dom.get(table).and_then(|i| i.properties().get("Contents")) {
        Some(Variant::String(raw)) => serde_json::from_str(raw).unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// Every locale an entry has a translation for, lower-case, sorted.
pub fn locales(dom: &WeakDom) -> Vec<String> {
    let mut found = BTreeSet::new();
    for table in tables(dom) {
        for entry in entries(dom, table) {
            if let Some(values) = entry["values"].as_object() {
                found.extend(
                    values
                        .iter()
                        .filter(|(_, text)| text.as_str().is_some_and(|t| !t.is_empty()))
                        .map(|(locale, _)| locale.to_lowercase()),
                );
            }
        }
    }
    found.into_iter().collect()
}

/// Source text to its translation into `locale` (the language alone when
/// the exact locale has none, as `Translator:Translate` does).
pub fn translations(dom: &WeakDom, locale: &str) -> HashMap<String, String> {
    let locale = locale.to_lowercase();
    let language = locale
        .split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_owned();
    let mut out = HashMap::new();
    for table in tables(dom) {
        for entry in entries(dom, table) {
            let (Some(source), Some(values)) =
                (entry["source"].as_str(), entry["values"].as_object())
            else {
                continue;
            };
            let pick = |want: &dyn Fn(&str) -> bool| {
                values
                    .iter()
                    .find(|(name, text)| {
                        want(&name.to_lowercase()) && text.as_str().is_some_and(|t| !t.is_empty())
                    })
                    .and_then(|(_, text)| text.as_str())
            };
            let found = pick(&|name| name == locale)
                .or_else(|| pick(&|name| name.split(['-', '_']).next() == Some(language.as_str())));
            if let (false, Some(text)) = (source.is_empty(), found) {
                out.entry(source.to_owned())
                    .or_insert_with(|| text.to_owned());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locales_and_translations_come_from_the_tables() {
        let mut dom = WeakDom::new();
        let service = dom.new_instance("LocalizationService", "LocalizationService", None);
        let table = dom.new_instance("LocalizationTable", "Strings", Some(service));
        let contents = r#"[{"key":"","source":"Play","context":"","examples":"","values":{"fr-fr":"Jouer","es":"Jugar","de":""}}]"#;
        let _ = dom.set_property(table, "Contents", Variant::String(contents.into()));
        assert_eq!(locales(&dom), ["es", "fr-fr"]);
        assert_eq!(translations(&dom, "fr-ca")["Play"], "Jouer");
        assert_eq!(translations(&dom, "es-es")["Play"], "Jugar");
        assert!(translations(&dom, "de-de").is_empty());
    }
}
