//! An experience's languages as Game Settings' Localization page shows
//! them, read and written as the signed-in user on gameinternationalization
//! (documented in its legacy v1 swagger): the source language, the
//! supported languages, and automatic translation per language. The
//! languages to pick from are locale.roblox.com's creator locales, one
//! entry per language.

use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::CloudError;
use crate::heartbeats::SessionCookie;
use crate::web::{self, Method};

const I18N: &str = "https://gameinternationalization.roblox.com";
const LOCALE: &str = "https://locale.roblox.com";

/// A language as Roblox names it: `fr`, "French".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
    pub code: String,
    pub name: String,
}

/// One of the experience's supported languages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupportedLanguage {
    pub language: Language,
    pub automatic_translation: bool,
}

/// What the Localization page reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Localization {
    /// The source language's code; `None` while unset.
    pub source: Option<String>,
    pub supported: Vec<SupportedLanguage>,
}

pub fn localization(cookie: &SessionCookie, universe_id: u64) -> Result<Localization, CloudError> {
    localization_at(I18N, cookie, universe_id)
}

/// Every language a creator may pick, in Roblox's order, each once.
pub fn creator_languages(cookie: &SessionCookie) -> Result<Vec<Language>, CloudError> {
    let url = format!("{LOCALE}/v1/locales/supported-locales-for-creators");
    let body: Value = serde_json::from_slice(&web::send(cookie, Method::Get, &url, &[])?)?;
    Ok(parse_creator_languages(&body))
}

pub fn set_source_language(
    cookie: &SessionCookie,
    universe_id: u64,
    code: &str,
) -> Result<(), CloudError> {
    let url = format!("{I18N}/v1/source-language/games/{universe_id}");
    web::send(
        cookie,
        Method::Patch(&json!({})),
        &url,
        &[("languageCode", code)],
    )?;
    Ok(())
}

/// Adds `add` to the supported languages and drops `remove`, in one call.
pub fn set_supported_languages(
    cookie: &SessionCookie,
    universe_id: u64,
    add: &[String],
    remove: &[String],
) -> Result<(), CloudError> {
    let url = format!("{I18N}/v1/supported-languages/games/{universe_id}");
    web::send(
        cookie,
        Method::Patch(&languages_patch(add, remove)),
        &url,
        &[],
    )?;
    Ok(())
}

/// Turns automatic translation for `code` on or off and returns what Roblox
/// then holds.
pub fn set_automatic_translation(
    cookie: &SessionCookie,
    universe_id: u64,
    code: &str,
    on: bool,
) -> Result<bool, CloudError> {
    let url = format!(
        "{I18N}/v1/supported-languages/games/{universe_id}/languages/{code}/automatic-translation-status"
    );
    let reply: Value = serde_json::from_slice(&web::send(
        cookie,
        Method::Patch(&Value::Bool(on)),
        &url,
        &[],
    )?)?;
    Ok(reply
        .get("isAutomaticTranslationEnabled")
        .and_then(Value::as_bool)
        .unwrap_or(on))
}

fn localization_at(
    root: &str,
    cookie: &SessionCookie,
    universe_id: u64,
) -> Result<Localization, CloudError> {
    let get = |path: &str| -> Result<Value, CloudError> {
        let url = format!("{root}/v1/{path}");
        Ok(serde_json::from_slice(&web::send(
            cookie,
            Method::Get,
            &url,
            &[],
        )?)?)
    };
    let source = get(&format!("source-language/games/{universe_id}"))?;
    let supported = get(&format!("supported-languages/games/{universe_id}"))?;
    let automatic = get(&format!(
        "supported-languages/games/{universe_id}/automatic-translation-status"
    ))?;
    Ok(parse_localization(&source, &supported, &automatic))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    #[serde(default)]
    language_code: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    is_automatic_translation_enabled: bool,
}

fn entries(body: &Value) -> Vec<Entry> {
    body.get("data")
        .and_then(|d| serde_json::from_value(d.clone()).ok())
        .unwrap_or_default()
}

fn parse_localization(source: &Value, supported: &Value, automatic: &Value) -> Localization {
    let automatic = entries(automatic);
    let source = source
        .get("languageCode")
        .and_then(Value::as_str)
        .filter(|code| !code.is_empty())
        .map(str::to_owned);
    let supported = entries(supported)
        .into_iter()
        .map(|entry| SupportedLanguage {
            automatic_translation: automatic.iter().any(|a| {
                a.language_code == entry.language_code && a.is_automatic_translation_enabled
            }),
            language: Language {
                code: entry.language_code,
                name: entry.name,
            },
        })
        .collect();
    Localization { source, supported }
}

fn parse_creator_languages(body: &Value) -> Vec<Language> {
    let mut out: Vec<Language> = Vec::new();
    let locales = body.get("data").and_then(Value::as_array);
    for language in locales
        .into_iter()
        .flatten()
        .filter_map(|l| l.pointer("/locale/language"))
    {
        let field = |name: &str| {
            language
                .get(name)
                .and_then(Value::as_str)
                .unwrap_or_default()
        };
        let code = field("languageCode");
        if !code.is_empty() && !out.iter().any(|l| l.code == code) {
            out.push(Language {
                code: code.to_owned(),
                name: field("name").to_owned(),
            });
        }
    }
    out
}

fn languages_patch(add: &[String], remove: &[String]) -> Value {
    let item = |code: &String, delete: bool| json!({"languageCodeType": "Language", "languageCode": code, "delete": delete});
    Value::Array(
        add.iter()
            .map(|c| item(c, false))
            .chain(remove.iter().map(|c| item(c, true)))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_languages_carry_their_translation_switch() {
        let parsed = parse_localization(
            &json!({"name": "English", "nativeName": "English", "languageCode": "en"}),
            &json!({"data": [
                {"name": "French", "languageCodeType": "Language", "languageCode": "fr"},
                {"name": "German", "languageCodeType": "Language", "languageCode": "de"}
            ]}),
            &json!({"data": [
                {"languageCodeType": "Language", "languageCode": "fr", "isAutomaticTranslationEnabled": true},
                {"languageCodeType": "Language", "languageCode": "de", "isAutomaticTranslationEnabled": false}
            ]}),
        );
        assert_eq!(parsed.source.as_deref(), Some("en"));
        assert_eq!(parsed.supported.len(), 2);
        assert_eq!(parsed.supported[0].language.name, "French");
        assert!(parsed.supported[0].automatic_translation);
        assert!(!parsed.supported[1].automatic_translation);
    }

    #[test]
    fn an_unset_source_reads_none() {
        let parsed = parse_localization(&json!({}), &json!({"data": []}), &Value::Null);
        assert_eq!(parsed.source, None);
        assert!(parsed.supported.is_empty());
    }

    #[test]
    fn creator_locales_collapse_to_one_entry_per_language() {
        let locale = |code: &str, name: &str| json!({"locale": {"locale": format!("{code}_xx"), "language": {"name": name, "languageCode": code}}});
        let body = json!({"data": [locale("pt", "Portuguese"), locale("fr", "French"), locale("pt", "Portuguese")]});
        let codes: Vec<_> = parse_creator_languages(&body)
            .into_iter()
            .map(|l| l.code)
            .collect();
        assert_eq!(codes, ["pt", "fr"]);
    }

    #[test]
    fn a_language_change_adds_and_deletes_in_one_list() {
        assert_eq!(
            languages_patch(&["fr".into()], &["de".into()]),
            json!([
                {"languageCodeType": "Language", "languageCode": "fr", "delete": false},
                {"languageCodeType": "Language", "languageCode": "de", "delete": true}
            ])
        );
    }

    #[test]
    fn reads_the_three_routes_as_the_session() {
        let (root, served) = web::serve::serve(vec![
            (200, "", r#"{"languageCode":"en"}"#),
            (
                200,
                "",
                r#"{"data":[{"languageCode":"fr","name":"French"}]}"#,
            ),
            (
                200,
                "",
                r#"{"data":[{"languageCode":"fr","isAutomaticTranslationEnabled":true}]}"#,
            ),
        ]);
        let read = localization_at(&root, &SessionCookie::mock(), 7).unwrap();
        assert!(read.supported[0].automatic_translation);
        let requests = served.join().unwrap();
        assert!(requests[0].starts_with("GET /v1/source-language/games/7 "));
        assert!(requests[2]
            .starts_with("GET /v1/supported-languages/games/7/automatic-translation-status "));
    }
}
