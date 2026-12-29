//! An Android app around a player library: a zip with the system's own
//! activity in the manifest, so there is no Java to compile, and nothing of
//! Google's tools is needed to make one. A game that sells something does need
//! Java, and is made from a [`Template`].

mod manifest;
mod patch;
mod signing;

use super::template::{Names, Template};
pub use signing::{pem, Key};

/// The library's name in the app, as the manifest gives it to the system.
pub(super) const LIBRARY: &str = "rbx_player";
const ICON: &str = "res/icon.png";
const MANIFEST: &str = "AndroidManifest.xml";
const TABLE: &str = "resources.arsc";
/// Libraries are run from the app as they are, so they start on a page; the
/// biggest pages a phone has are 16 KB.
const PAGE: usize = 16 * 1024;

pub struct App<'a> {
    pub id: &'a str,
    pub title: &'a str,
    /// A PNG, or empty.
    pub icon: &'a [u8],
    /// Player libraries, one per kind of processor.
    pub players: &'a [Vec<u8>],
    pub game: &'a [u8],
    /// The game is played with others: it may use the network.
    pub network: bool,
    /// The version people see, and the number the system compares.
    pub version: &'a str,
    pub code: u32,
    /// Files' names and texts.
    pub licences: &'a [(&'a str, &'a str)],
}

/// The folder Android looks in for a library made for `program`'s
/// processor, or `None` when it is no 64-bit library.
pub fn abi(program: &[u8]) -> Option<&'static str> {
    if program.get(..5)? != b"\x7fELF\x02" {
        return None;
    }
    // `e_type`: a shared object, then `e_machine`.
    if program.get(16..18)? != [3, 0] {
        return None;
    }
    match program.get(18..20)? {
        [0xb7, 0] => Some("arm64-v8a"),
        [0x3e, 0] => Some("x86_64"),
        _ => None,
    }
}

/// Whether a phone with 16 KB pages can load `program`: Google Play takes no
/// other. Every piece of it that is loaded has to start on such a page.
pub fn fits_pages(program: &[u8]) -> bool {
    const LOADED: u32 = 1;
    let read = |at: usize, count: usize| {
        let bytes = program.get(at..at.checked_add(count)?)?;
        Some((bytes.iter().rev()).fold(0u64, |sum, byte| (sum << 8) | u64::from(*byte)))
    };
    let check = || {
        let table = usize::try_from(read(32, 8)?).ok()?;
        let (size, count) = (read(54, 2)? as usize, read(56, 2)? as usize);
        for n in 0..count {
            let at = table.checked_add(n * size)?;
            let loaded = read(at, 4)? == u64::from(LOADED);
            if loaded && read(at.checked_add(48)?, 8)? < PAGE as u64 {
                return None;
            }
        }
        Some(())
    };
    check().is_some()
}

/// The folder of each player in `players`.
pub(super) fn abis(players: &[Vec<u8>]) -> Result<Vec<&'static str>, String> {
    let abis = players.iter().map(|player| abi(player));
    let abis: Option<Vec<_>> = abis.collect();
    abis.ok_or_else(|| "a player isn't a 64-bit Android library".to_owned())
}

pub fn write(app: &App, key: &Key) -> Result<Vec<u8>, String> {
    let mut zip = super::zip::Zip::default();
    zip.add(MANIFEST, &manifest::manifest(app, LIBRARY), 4)?;
    if !app.icon.is_empty() {
        zip.add(TABLE, &manifest::resources(app.id, ICON), 4)?;
        zip.add(ICON, app.icon, 4)?;
    }
    finish(zip, app, key)
}

/// The app made from a `template`, with `admob` as its id there.
pub fn write_from(
    mut template: Template,
    app: &App,
    admob: &str,
    key: &Key,
) -> Result<Vec<u8>, String> {
    let names = app.names(admob);
    template.change(MANIFEST, |file| patch::manifest(file, &names))?;
    template.change(TABLE, |file| patch::resources(file, &names))?;
    template.icon(app.icon)?;
    let mut zip = super::zip::Zip::default();
    for (name, bytes) in template.into_files() {
        zip.add(&name, &bytes, 4)?;
    }
    finish(zip, app, key)
}

fn finish(mut zip: super::zip::Zip, app: &App, key: &Key) -> Result<Vec<u8>, String> {
    for (abi, player) in abis(app.players)?.iter().zip(app.players) {
        zip.add(&format!("lib/{abi}/lib{LIBRARY}.so"), player, PAGE)?;
    }
    zip.add(&format!("assets/{}", super::SIDECAR), app.game, 4)?;
    for (name, text) in app.licences {
        zip.add(&format!("assets/licenses/{name}"), text.as_bytes(), 4)?;
    }
    signing::sign(zip.finish()?, key)
}

impl App<'_> {
    pub(super) fn names<'a>(&'a self, admob: &'a str) -> Names<'a> {
        Names {
            id: self.id,
            title: self.title,
            version: self.version,
            code: self.code,
            admob,
            network: self.network,
        }
    }
}

#[cfg(test)]
mod tests;
