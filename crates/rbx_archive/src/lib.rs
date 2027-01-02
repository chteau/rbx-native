//! Roblox Archives (`.rbx`): a zip with a `manifest.jsonl` and, under
//! `objects/`, the content it lists by digest. The place itself is still an
//! `.rbxl` in there. Written from Roblox's own description of the format:
//! <https://create.roblox.com/docs/format/rbx>.
//!
//! Studio saves places to Roblox this way from January 2027 on, so a
//! downloaded place may be either. [`unpack`] gives back the file every
//! parser here already reads.
//!
//! Object digests are not checked: the page names the algorithms but not how
//! a digest is written down, and a wrong guess would refuse good places. The
//! zip's own CRC-32 still catches a damaged download.

mod apart;

use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{Cursor, Read};

use rbx_dom::Variant;
use serde::Deserialize;

const MANIFEST: &str = "manifest.jsonl";
/// The only manifest version there is.
const VERSION: u64 = 1;

/// What one archive may ask for: the page tells readers to set limits, since
/// a small zip can unpack to anything.
const MAX_ENTRIES: usize = 500_000;
const MAX_MANIFEST: u64 = 256 << 20;
const MAX_FILE: u64 = 2 << 30;
const MAX_SCRIPTS: u64 = 1 << 30;

#[derive(Debug, thiserror::Error)]
pub enum ArchiveError {
    #[error("the Roblox Archive is damaged: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("the Roblox Archive is damaged: {0}")]
    Io(#[from] std::io::Error),
    #[error("the Roblox Archive's manifest is damaged at line {line}: {why}")]
    Manifest { line: usize, why: String },
    #[error("this Roblox Archive has version {0}, which RbxNative can't read yet")]
    Version(u64),
    #[error("the Roblox Archive is too big to open: {0}")]
    TooBig(&'static str),
    #[error("there is no place or model in this Roblox Archive")]
    Empty,
    #[error(
        "this Roblox Archive keeps the source of {0} outside its place file, which RbxNative can't read yet"
    )]
    ScriptsApart(String),
    #[error("this Roblox Archive keeps {0} outside its place file in a way RbxNative can't read")]
    Apart(String),
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Record {
    Header {
        version: u64,
    },
    Package {
        #[serde(rename = "type", default)]
        kind: String,
        /// `place` holds the path of the place; a model has no such field
        /// on the page, so one named after the type is taken when present.
        #[serde(flatten)]
        rest: HashMap<String, serde_json::Value>,
    },
    Content(Content),
}

#[derive(Deserialize)]
struct Content {
    path: Option<String>,
    #[serde(rename = "objectDigest")]
    object: Option<String>,
    asset: Option<serde_json::Value>,
}

type Zip<'a> = zip::ZipArchive<Cursor<&'a [u8]>>;

/// Whether `bytes` are a Roblox Archive, and not just any zip.
pub fn is_archive(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04")
        && Zip::new(Cursor::new(bytes)).is_ok_and(|zip| zip.index_for_name(MANIFEST).is_some())
}

/// The place or model file inside `bytes` when they are a Roblox Archive,
/// and `bytes` as they are when they aren't.
pub fn unpack(bytes: &[u8]) -> Result<Cow<'_, [u8]>, ArchiveError> {
    if !is_archive(bytes) {
        return Ok(Cow::Borrowed(bytes));
    }
    let mut zip = Zip::new(Cursor::new(bytes))?;
    if zip.len() > MAX_ENTRIES {
        return Err(ArchiveError::TooBig("too many files"));
    }
    let manifest = entry(&mut zip, MANIFEST, MAX_MANIFEST, "its manifest")?;
    let (main, contents) = read_manifest(&manifest)?;
    let file = main_file(&mut zip, main.as_deref(), &contents)?;
    let file = apart::inline(&mut zip, &file)?.into_owned();
    check_scripts(&mut zip, &file, &contents)?;
    Ok(Cow::Owned(file))
}

fn entry(
    zip: &mut Zip,
    name: &str,
    limit: u64,
    what: &'static str,
) -> Result<Vec<u8>, ArchiveError> {
    let mut bytes = Vec::new();
    // The size a zip states for an entry is not to be trusted either.
    zip.by_name(name)?.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(ArchiveError::TooBig(what));
    }
    Ok(bytes)
}

fn object(zip: &mut Zip, digest: &str) -> Result<Vec<u8>, ArchiveError> {
    entry(
        zip,
        &format!("objects/{digest}"),
        MAX_FILE,
        "a file inside it",
    )
}

/// The path of the package's own file, when it names one, and every content
/// record.
fn read_manifest(bytes: &[u8]) -> Result<(Option<String>, Vec<Content>), ArchiveError> {
    let damaged = |line: usize, why: String| ArchiveError::Manifest { line, why };
    let text = std::str::from_utf8(bytes).map_err(|err| damaged(1, err.to_string()))?;
    let mut lines = text
        .lines()
        .enumerate()
        .map(|(at, line)| (at + 1, line.trim()))
        .filter(|(_, line)| !line.is_empty());
    let parse = |(line, text): (usize, &str)| {
        serde_json::from_str::<Record>(text)
            .map(|record| (line, record))
            .map_err(|err| damaged(line, err.to_string()))
    };
    match lines.next().map(parse).transpose()? {
        Some((_, Record::Header { version: VERSION })) => {}
        Some((_, Record::Header { version })) => return Err(ArchiveError::Version(version)),
        _ => return Err(damaged(1, "no header".into())),
    }
    let main = match lines.next().map(parse).transpose()? {
        Some((_, Record::Package { kind, rest })) => rest
            .get(&kind)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
        _ => return Err(damaged(2, "no package".into())),
    };
    let mut contents = Vec::new();
    for record in lines.map(parse) {
        match record? {
            (_, Record::Content(content)) => contents.push(content),
            (line, _) => return Err(damaged(line, "expected a content record".into())),
        }
    }
    Ok((main, contents))
}

fn main_file(
    zip: &mut Zip,
    main: Option<&str>,
    contents: &[Content],
) -> Result<Vec<u8>, ArchiveError> {
    if let Some(main) = main {
        let digest = contents
            .iter()
            .find(|content| content.path.as_deref() == Some(main))
            .and_then(|content| content.object.as_deref())
            .ok_or(ArchiveError::Empty)?;
        return object(zip, digest);
    }
    // No name: the one file in there that is a place or a model. Something
    // that is an asset of its own is a dependency, not the package.
    let own = contents.iter().filter(|content| content.asset.is_none());
    for digest in own.filter_map(|content| content.object.as_deref()) {
        let mut start = [0; 7];
        let read = zip
            .by_name(&format!("objects/{digest}"))?
            .read_exact(&mut start);
        if read.is_ok() && &start == b"<roblox" {
            return object(zip, digest);
        }
    }
    Err(ArchiveError::Empty)
}

/// Refuses an archive whose place has empty scripts while their source sits
/// in a `.luau` beside it, as the page's example could be read. Studio has
/// its own way ([`apart`]), but opening one as if nothing was missing, then publishing it back, would
/// wipe the game's code.
fn check_scripts(zip: &mut Zip, file: &[u8], contents: &[Content]) -> Result<(), ArchiveError> {
    let sources: Vec<(&str, &str)> = contents
        .iter()
        .filter_map(|content| Some((content.path.as_deref()?, content.object.as_deref()?)))
        .filter(|(path, _)| path.ends_with(".luau") || path.ends_with(".lua"))
        .collect();
    if sources.is_empty() || !file.starts_with(b"<roblox!") {
        return Ok(());
    }
    // A file that doesn't parse gets its own message from whoever opens it.
    let Ok(dom) = rbx_binary::deserialize(file) else {
        return Ok(());
    };
    let mut empty = std::collections::HashSet::new();
    let mut next: Vec<_> = dom.root_refs().to_vec();
    while let Some(referent) = next.pop() {
        let Some(instance) = dom.get(referent) else {
            continue;
        };
        next.extend_from_slice(instance.children());
        let script = matches!(instance.class(), "Script" | "LocalScript" | "ModuleScript");
        let has_source = matches!(
            instance.properties().get("Source"),
            Some(Variant::String(source)) if !source.trim().is_empty()
        );
        if script && !has_source {
            empty.insert(instance.name());
        }
    }
    let mut left = MAX_SCRIPTS;
    for (path, digest) in sources {
        let file = path.rsplit('/').next().unwrap_or(path);
        let name = file.split_once('.').map_or(file, |(name, _)| name);
        if !empty.contains(name) {
            continue;
        }
        let source = entry(zip, &format!("objects/{digest}"), left, "its scripts")?;
        left -= source.len() as u64;
        if !source.trim_ascii().is_empty() {
            return Err(ArchiveError::ScriptsApart(path.to_owned()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
