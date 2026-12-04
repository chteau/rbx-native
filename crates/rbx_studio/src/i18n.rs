//! The editor's own text, in the user's language.
//!
//! Every user-visible string lives in a catalog, `i18n/<language>/*.ftl`,
//! compiled in by `build/i18n.rs` (`i18n/README.md` says how to add a
//! language). Code names a message by its key:
//!
//! - `t!("menu-file")` is the text, a `&'static str`;
//! - `t!("output-saved", path = shown)` is a `String` with its `{ $path }`
//!   placeable filled in;
//! - `tn!(count, "explorer-selected")` is `explorer-selected-one` or
//!   `-other` for that count, with `{ $n }` filled in;
//! - a table that holds its text before anything is drawn stores the key,
//!   `key!("tool-move")`, and draws [`text`] of it.
//!
//! The tests check every key the code names against the English catalog, so
//! keys are always literals. English is the source: a key another language
//! lacks falls back to it. The language follows the OS until the user picks
//! one in Settings; [`apply`] switches at once and the caller redraws.
//!
//! Roblox's own names (classes, properties, enums, services, Luau) and the
//! user's content stay as they are in every language.

use std::cell::Cell;
use std::fmt::Display;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

include!(concat!(env!("OUT_DIR"), "/i18n.rs"));

/// One catalog: messages sorted by key.
type Catalog = &'static [(&'static str, &'static str)];

/// The catalog the UI draws from, as an index into [`CATALOGS`] (whose
/// entry 0 is English).
static CURRENT: AtomicUsize = AtomicUsize::new(0);

/// Bumped by every [`apply`], for text cached outside a draw (dropdown rows,
/// window titles) to notice it is stale.
static GENERATION: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// Set while [`in_source`] runs: this thread reads English whatever the
    /// UI is in.
    static SOURCE: Cell<bool> = const { Cell::new(false) };
}

/// The text of a catalog message, `t!` for a literal key.
macro_rules! t {
    ($key:literal) => {
        $crate::i18n::text($key)
    };
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::i18n::fill(
            $crate::i18n::text($key),
            &[$((stringify!($name), &$value as &dyn ::std::fmt::Display)),+],
        )
    };
}

/// The singular or plural form of a message for a count: the catalog has
/// `<key>-one` and `<key>-other`, and both may use `{ $n }`.
macro_rules! tn {
    ($n:expr, $key:literal $(, $name:ident = $value:expr)* $(,)?) => {{
        let n = $n;
        let text = match $crate::i18n::is_one(n as f64) {
            true => $crate::i18n::text(concat!($key, "-one")),
            false => $crate::i18n::text(concat!($key, "-other")),
        };
        $crate::i18n::fill(
            text,
            &[("n", &n as &dyn ::std::fmt::Display) $(, (stringify!($name), &$value as &dyn ::std::fmt::Display))*],
        )
    }};
}

/// A catalog key held for later: what a table stores where it used to hold
/// text, drawn with [`text`]. Only a marker for the tests' key check.
macro_rules! key {
    ($key:literal) => {
        $key
    };
}

/// The message `key` in the UI's language, else in English, else the key
/// itself (which the tests make sure never happens).
pub(crate) fn text(key: &'static str) -> &'static str {
    let current = match SOURCE.get() {
        true => 0,
        false => CURRENT.load(Relaxed),
    };
    lookup(CATALOGS, current, key)
}

/// `f`'s result with every message in English: for text that names
/// something on disk (a toolbar button saved by its command's label), which
/// must not change with the UI language.
pub(crate) fn in_source<R>(f: impl FnOnce() -> R) -> R {
    let was = SOURCE.replace(true);
    let result = f();
    SOURCE.set(was);
    result
}

fn lookup(catalogs: &[(&str, Catalog)], current: usize, key: &'static str) -> &'static str {
    let find = |catalog: Catalog| {
        catalog
            .binary_search_by(|(probe, _)| (*probe).cmp(key))
            .ok()
            .map(|at| catalog[at].1)
    };
    catalogs
        .get(current)
        .and_then(|(_, catalog)| find(catalog))
        .or_else(|| find(catalogs[0].1))
        .unwrap_or(key)
}

/// The English text of each message shown as `shown` in the UI's language,
/// then `shown` itself: for code that recognises a label by its English
/// spelling (Settings' search finding a row by its `settings.json` key).
pub(crate) fn english(shown: &str) -> impl Iterator<Item = &str> {
    english_in(
        CATALOGS[CURRENT.load(Relaxed).min(CATALOGS.len() - 1)].1,
        shown,
    )
}

fn english_in(current: Catalog, shown: &str) -> impl Iterator<Item = &str> {
    current
        .iter()
        .filter(move |(_, text)| *text == shown)
        .map(|(key, _)| lookup(CATALOGS, 0, key))
        .chain(std::iter::once(shown))
}

/// `text` with each `{ $name }` placeable replaced by its value; one with no
/// value is left as written.
pub(crate) fn fill(text: &str, values: &[(&str, &dyn Display)]) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('}') else {
            break;
        };
        let inner = &rest[start..start + end + 1];
        let name = inner[1..inner.len() - 1].trim().trim_start_matches('$');
        match values.iter().find(|(key, _)| *key == name) {
            Some((_, value)) => out.push_str(&value.to_string()),
            None => out.push_str(inner),
        }
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    out
}

/// Whether `n` takes the singular form in the UI's language: French counts
/// 0 and 1 as singular, English only 1.
pub(crate) fn is_one(n: f64) -> bool {
    one_in(current(), n)
}

fn one_in(language: &str, n: f64) -> bool {
    match language {
        "fr" => n.abs() < 2. && n.fract() == 0.,
        _ => n == 1.,
    }
}

/// The UI's language code (`"en"`, `"fr"`).
pub(crate) fn current() -> &'static str {
    CATALOGS[CURRENT.load(Relaxed).min(CATALOGS.len() - 1)].0
}

/// Changes whenever the language does.
pub(crate) fn generation() -> usize {
    GENERATION.load(Relaxed)
}

/// Whether the language changed since `seen` was last updated, updating it:
/// for a holder of text cached outside a draw (an input's placeholder, a
/// dropdown's rows) to refresh it once per switch.
pub(crate) fn changed(seen: &mut usize) -> bool {
    let now = generation();
    std::mem::replace(seen, now) != now
}

/// The OS's language by its own name, English when no catalog covers it:
/// what "System" stands for in the language picker.
pub(crate) fn system_name() -> &'static str {
    let index = system(sys_locale::get_locales()).unwrap_or(0);
    languages().nth(index).map_or("English", |(_, name)| name)
}

/// Every language this build has, as its code and its own name for itself
/// (`Français`), in catalog order with English first.
pub(crate) fn languages() -> impl Iterator<Item = (&'static str, &'static str)> {
    CATALOGS
        .iter()
        .map(|&(code, catalog)| (code, lookup(&[(code, catalog)], 0, "language-name")))
}

/// Switches the UI to the language `choice` names, or to the OS's when it is
/// `None` or names one this build does not have. Windows redraw on their
/// own next frame; the caller refreshes them for an immediate switch.
pub(crate) fn apply(choice: Option<&str>) {
    let index = choice
        .and_then(position)
        .or_else(|| system(sys_locale::get_locales()))
        .unwrap_or(0);
    CURRENT.store(index, Relaxed);
    GENERATION.fetch_add(1, Relaxed);
}

/// The first of the OS's preferred locales (most preferred first, BCP 47
/// or POSIX spelling) that a catalog covers.
fn system(locales: impl IntoIterator<Item = String>) -> Option<usize> {
    locales.into_iter().find_map(|locale| matching(&locale))
}

/// The catalog for one locale: `fr_FR.UTF-8`, `fr-CA` and `fr` all pick
/// `fr`; a region-specific catalog (`pt-br`) wins over its language's.
fn matching(locale: &str) -> Option<usize> {
    let tag = locale
        .split(['.', '@'])
        .next()
        .unwrap_or_default()
        .replace('_', "-")
        .to_ascii_lowercase();
    if tag.is_empty() || tag == "c" || tag == "posix" {
        return None;
    }
    position(&tag).or_else(|| position(tag.split('-').next()?))
}

fn position(code: &str) -> Option<usize> {
    CATALOGS
        .iter()
        .position(|(have, _)| have.eq_ignore_ascii_case(code))
}

#[cfg(test)]
mod tests;
