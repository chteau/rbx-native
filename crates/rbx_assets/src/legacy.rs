//! Classic `rbxasset://` paths no content package holds any more.
//!
//! The gear and hats of 2008-era places name files such as
//! `rbxasset://fonts/sword.mesh` or `rbxasset://textures/SwordTexture.png`.
//! No Studio or client package on `setup.rbxcdn.com` has carried them for
//! years (checked back to 2021 builds, older ones are purged): Roblox
//! uploaded each one as a public catalogue asset owned by the Roblox
//! account, and the engine keeps a table from the old path to that asset id
//! (the asset's own description still reads `\fonts\sword.mesh`).
//!
//! Nothing of that table is written down here. It is read at run time out
//! of the Studio build [`crate::native`] already resolves: from a local
//! install of that build when there is one, otherwise by streaming the
//! `RobloxStudioBeta.exe` entry of the build's `RobloxStudio.zip` through
//! HTTP range requests and stopping once the table is past (about 60 MB of
//! the 105 MB package). In the binary each pair is two NUL-padded string
//! literals, the decimal id right before its `rbxasset://` path, which is
//! what [`scan`] looks for; the layout is observed, not documented. The
//! result is kept as `<version>-legacy-content.tsv` beside the cached
//! packages, so this happens once, and the newest table answers offline or
//! for a later build until a path it lacks makes a fresh one worth reading.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const SUFFIX: &str = "-legacy-content.tsv";
/// The engine's table has a few hundred entries; a scan that found fewer
/// than this read something else and is not kept.
const MIN_TABLE: usize = 64;
/// How far past the last pair a scan keeps reading before calling the table
/// done: the entries sit together, and the rest of the binary is not needed.
const READ_PAST_TABLE: u64 = 1 << 20;
const SCHEME: &[u8] = b"rbxasset://";

pub(crate) type Table = HashMap<String, u64>;

/// Path to asset id, cached on disk and in memory.
pub(crate) struct LegacyTable {
    dir: PathBuf,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    table: Option<Table>,
    /// A fresh table is read at most once per run, found or not.
    refreshed: bool,
}

impl LegacyTable {
    pub(crate) fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            state: Mutex::default(),
        }
    }

    /// The asset id standing in for `path`. Looks in the newest cached
    /// table, then, once per run, asks `refresh` for a fresh one as
    /// `(studio version, table)` and keeps it.
    pub(crate) fn id_for(
        &self,
        path: &str,
        refresh: impl FnOnce() -> Option<(String, Table)>,
    ) -> Option<u64> {
        let key = normalize(path);
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let table = state
            .table
            .get_or_insert_with(|| self.newest_cached().unwrap_or_default());
        if let Some(id) = table.get(&key) {
            return Some(*id);
        }
        if std::mem::replace(&mut state.refreshed, true) {
            return None;
        }
        let (version, fresh) = refresh().filter(|(_, t)| t.len() >= MIN_TABLE)?;
        let _ = crate::native::write_atomic(&self.path_for(&version), format(&fresh).as_bytes());
        let id = fresh.get(&key).copied();
        state.table = Some(fresh);
        id
    }

    /// Whether the table of Studio build `version` is already cached.
    pub(crate) fn has(&self, version: &str) -> bool {
        self.path_for(version).is_file()
    }

    fn path_for(&self, version: &str) -> PathBuf {
        self.dir.join(format!("{version}{SUFFIX}"))
    }

    fn newest_cached(&self) -> Option<Table> {
        let newest = std::fs::read_dir(&self.dir)
            .ok()?
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(SUFFIX))
            .max_by_key(|entry| entry.metadata().and_then(|meta| meta.modified()).ok())?;
        Some(parse(&std::fs::read_to_string(newest.path()).ok()?))
    }
}

/// Case-blind and separator-blind, like Studio on Windows.
fn normalize(path: &str) -> String {
    path.replace('\\', "/").to_ascii_lowercase()
}

fn format(table: &Table) -> String {
    let mut lines: Vec<String> = table
        .iter()
        .map(|(path, id)| format!("{path}\t{id}\n"))
        .collect();
    lines.sort();
    lines.concat()
}

fn parse(text: &str) -> Table {
    text.lines()
        .filter_map(|line| {
            let (path, id) = line.split_once('\t')?;
            Some((path.to_string(), id.parse().ok()?))
        })
        .collect()
}

/// Every `id` string literal directly followed (NUL padding only between)
/// by an `rbxasset://path` literal in `reader`, as `path -> id`. Stops
/// [`READ_PAST_TABLE`] bytes after the last pair once a whole table is in.
pub(crate) fn scan(mut reader: impl Read) -> Table {
    let mut table = Table::new();
    let mut current = Vec::new();
    let mut previous_id: Option<u64> = None;
    let (mut pos, mut last_pair) = (0u64, 0u64);
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        for &byte in &buf[..n] {
            match byte {
                0 if current.is_empty() => {}
                0 => {
                    if let (Some(path), Some(id)) = (current.strip_prefix(SCHEME), previous_id) {
                        table.insert(normalize(&String::from_utf8_lossy(path)), id);
                        last_pair = pos;
                    }
                    previous_id = std::str::from_utf8(&current)
                        .ok()
                        .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
                        .and_then(|s| s.parse().ok());
                    current.clear();
                }
                0x20..=0x7e if current.len() < 512 => current.push(byte),
                _ => {
                    current.clear();
                    previous_id = None;
                }
            }
        }
        pos += n as u64;
        if table.len() >= MIN_TABLE && pos - last_pair > READ_PAST_TABLE {
            break;
        }
    }
    table
}

pub(crate) fn scan_file(path: &Path) -> Option<Table> {
    let file = std::fs::File::open(path).ok()?;
    Some(scan(std::io::BufReader::with_capacity(1 << 20, file))).filter(|t| t.len() >= MIN_TABLE)
}

/// The table out of build `version`'s Studio binary on the CDN.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn scan_cdn(cdn: &str, version: &str) -> Option<Table> {
    let reader = range::RangeReader::open(format!("{cdn}/{version}-RobloxStudio.zip"))?;
    let mut archive = zip::ZipArchive::new(reader).ok()?;
    let entry = archive.by_name("RobloxStudioBeta.exe").ok()?;
    Some(scan(entry)).filter(|t| t.len() >= MIN_TABLE)
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn scan_cdn(_cdn: &str, _version: &str) -> Option<Table> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
mod range {
    use std::io::{Error, Read, Seek, SeekFrom};

    /// Fetched per request: the zip's directory sits in the last one, and
    /// the binary entry streams through a few dozen.
    const CHUNK: u64 = 4 << 20;

    /// A remote file read through HTTP range requests, so a zip's directory
    /// and the start of one entry come down without the rest of it.
    pub(super) struct RangeReader {
        url: String,
        len: u64,
        pos: u64,
        chunk_start: u64,
        chunk: Vec<u8>,
    }

    impl RangeReader {
        pub(super) fn open(url: String) -> Option<Self> {
            let response = rbx_net::agent().head(&url).call().ok()?;
            let len = response
                .headers()
                .get(ureq::http::header::CONTENT_LENGTH)?
                .to_str()
                .ok()?
                .parse()
                .ok()?;
            Some(Self {
                url,
                len,
                pos: 0,
                chunk_start: 0,
                chunk: Vec::new(),
            })
        }

        fn fetch_chunk(&mut self) -> std::io::Result<()> {
            let end = (self.pos + CHUNK).min(self.len) - 1;
            let mut response = rbx_net::agent()
                .get(&self.url)
                .header("Range", format!("bytes={}-{end}", self.pos))
                .call()
                .map_err(Error::other)?;
            if response.status() != 206 {
                return Err(Error::other("range request not honoured"));
            }
            self.chunk = response
                .body_mut()
                .with_config()
                .limit(CHUNK + 1)
                .read_to_vec()
                .map_err(Error::other)?;
            self.chunk_start = self.pos;
            Ok(())
        }
    }

    impl Read for RangeReader {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            if self.pos >= self.len {
                return Ok(0);
            }
            let in_chunk = self.pos >= self.chunk_start
                && self.pos < self.chunk_start + self.chunk.len() as u64;
            if !in_chunk {
                self.fetch_chunk()?;
            }
            let offset = (self.pos - self.chunk_start) as usize;
            let n = out.len().min(self.chunk.len() - offset);
            out[..n].copy_from_slice(&self.chunk[offset..offset + n]);
            self.pos += n as u64;
            Ok(n)
        }
    }

    impl Seek for RangeReader {
        fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
            let pos = match to {
                SeekFrom::Start(p) => Some(p),
                SeekFrom::End(d) => self.len.checked_add_signed(d),
                SeekFrom::Current(d) => self.pos.checked_add_signed(d),
            };
            self.pos = pos.ok_or_else(|| Error::other("seek out of range"))?;
            Ok(self.pos)
        }
    }
}

#[cfg(test)]
mod tests;
