//! Compiles the UI string catalogs in `i18n/<language>/*.ftl` into sorted
//! tables (`$OUT_DIR/i18n.rs`) that `src/i18n.rs` looks keys up in.
//!
//! The files are a subset of Project Fluent, so translation tools that know
//! Fluent open them as they are: `# comments`, `key = text` messages, indented
//! continuation lines (joined with a newline) and `{ $name }` placeables.
//! Terms, attributes and selectors are not supported; plurals are two keys
//! (`-one` / `-other`, see `tn!`). A malformed line or a key defined twice
//! fails the build with its file and line, so a broken catalog never ships.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub(crate) fn generate(manifest: &Path, out: &Path) {
    let root = manifest.join("i18n");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut languages: Vec<(String, BTreeMap<String, String>)> = Vec::new();
    let mut dirs: Vec<_> = fs::read_dir(&root)
        .expect("crates/rbx_studio/i18n exists")
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .collect();
    dirs.sort_by_key(|entry| entry.file_name());
    for dir in dirs {
        println!("cargo:rerun-if-changed={}", dir.path().display());
        let code = dir.file_name().to_string_lossy().into_owned();
        let mut files: Vec<_> = fs::read_dir(dir.path())
            .expect("a language folder is readable")
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "ftl"))
            .collect();
        files.sort();
        let mut messages = BTreeMap::new();
        for file in files {
            println!("cargo:rerun-if-changed={}", file.display());
            let text = fs::read_to_string(&file).expect("a catalog file is UTF-8");
            if let Err(err) = parse(&text, &mut messages) {
                panic!("{}: {err}", file.display());
            }
        }
        languages.push((code, messages));
    }
    // The source language first: `src/i18n.rs` falls back to entry 0.
    let source = languages
        .iter()
        .position(|(code, _)| code == "en")
        .expect("i18n/en is the source catalog");
    let en = languages.remove(source);
    languages.insert(0, en);

    let mut code = String::from("pub(crate) static CATALOGS: &[(&str, &[(&str, &str)])] = &[\n");
    for (language, messages) in &languages {
        code.push_str(&format!("    ({language:?}, &[\n"));
        for (key, text) in messages {
            code.push_str(&format!("        ({key:?}, {text:?}),\n"));
        }
        code.push_str("    ]),\n");
    }
    code.push_str("];\n");
    fs::write(out.join("i18n.rs"), code).expect("OUT_DIR is writable");
}

/// Adds one file's messages to `messages`.
fn parse(text: &str, messages: &mut BTreeMap<String, String>) -> Result<(), String> {
    let mut last: Option<String> = None;
    for (number, line) in text.lines().enumerate() {
        let number = number + 1;
        if line.trim().is_empty() || line.starts_with('#') {
            last = None;
            continue;
        }
        if line.starts_with([' ', '\t']) {
            let Some(key) = &last else {
                return Err(format!("line {number}: indented line outside a message"));
            };
            let value = messages.get_mut(key).expect("the message was just added");
            if !value.is_empty() {
                value.push('\n');
            }
            value.push_str(line.trim());
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("line {number}: expected `key = text`"));
        };
        let key = key.trim();
        let valid = key.starts_with(|c: char| c.is_ascii_lowercase())
            && key
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !valid {
            return Err(format!(
                "line {number}: `{key}` is not a key (lowercase letters, digits and `-`)"
            ));
        }
        let value = value.trim();
        check_placeables(value).map_err(|err| format!("line {number}: {err}"))?;
        if messages.insert(key.to_owned(), value.to_owned()).is_some() {
            return Err(format!("line {number}: `{key}` is defined twice"));
        }
        last = Some(key.to_owned());
    }
    Ok(())
}

/// Every `{` opens a `{ $name }` placeable.
fn check_placeables(value: &str) -> Result<(), String> {
    let mut rest = value;
    while let Some(start) = rest.find('{') {
        let Some(end) = rest[start..].find('}') else {
            return Err("unclosed `{`".to_owned());
        };
        let inner = rest[start + 1..start + end].trim();
        let name = inner.strip_prefix('$').unwrap_or_default();
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(format!("`{{{inner}}}` is not a `{{ $name }}` placeable"));
        }
        rest = &rest[start + end + 1..];
    }
    if rest.contains('}') {
        return Err("`}` without a `{`".to_owned());
    }
    Ok(())
}
