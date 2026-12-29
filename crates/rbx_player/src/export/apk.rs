//! An Android app around a player library: a zip with the system's own
//! activity in the manifest, so there is no Java to compile, and nothing of
//! Google's tools is needed to make one.

mod manifest;
mod signing;

pub use signing::Key;

/// The library's name in the app, as the manifest gives it to the system.
const LIBRARY: &str = "rbx_player";
const ICON: &str = "res/icon.png";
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

pub fn write(app: &App, key: &Key) -> Result<Vec<u8>, String> {
    let icon = !app.icon.is_empty();
    let manifest = manifest::manifest(app.id, app.title, LIBRARY, icon, app.network);
    let mut zip = super::zip::Zip::default();
    zip.add("AndroidManifest.xml", &manifest, 4)?;
    if icon {
        zip.add("resources.arsc", &manifest::resources(app.id, ICON), 4)?;
        zip.add(ICON, app.icon, 4)?;
    }
    for player in app.players {
        let abi = abi(player).ok_or("a player isn't a 64-bit Android library")?;
        zip.add(&format!("lib/{abi}/lib{LIBRARY}.so"), player, PAGE)?;
    }
    zip.add(&format!("assets/{}", super::SIDECAR), app.game, 4)?;
    for (name, text) in app.licences {
        zip.add(&format!("assets/licenses/{name}"), text.as_bytes(), 4)?;
    }
    signing::sign(zip.finish()?, key)
}

#[cfg(test)]
mod tests;
