//! The Android app that games with a store or ads are made from, and every
//! game's app bundle: Google's libraries are Java and come with resources, so
//! CI builds an app with them once (`android/`), without a game and without
//! a player. Exporting puts those in, and writes the game's own name, id,
//! icon and version over the stand-ins.

use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::path::Path;

/// The folder of them, beside the players.
pub const FOLDER: &str = "templates";

const ID: &str = "rbxnative.placeholder.app";
const TITLE: &str = "RBXNATIVE_TITLE";
const VERSION: &str = "RBXNATIVE_VERSION";
const ADMOB: &str = "RBXNATIVE_ADMOB";
/// It is known by its bytes: what the build calls it is Google's business.
const ICON: &[u8] = include_bytes!("../../android/app/src/main/res/mipmap-xxxhdpi/rbx_icon.png");
/// What a game that neither sells nor plays with others can do without.
const NETWORK: [&str; 2] = [
    "android.permission.INTERNET",
    "android.permission.ACCESS_NETWORK_STATE",
];

/// What of Google's is in an app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flavor {
    Plain,
    Shop,
    Ads,
}

impl Flavor {
    pub fn name(self) -> &'static str {
        match self {
            Flavor::Plain => "plain",
            Flavor::Shop => "shop",
            Flavor::Ads => "ads",
        }
    }
}

/// What a game writes over the stand-ins.
#[derive(Debug, Clone, Copy)]
pub struct Names<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub version: &'a str,
    pub code: u32,
    /// The app's id at AdMob.
    pub admob: &'a str,
    /// It uses the network, or something of Google's in it does.
    pub network: bool,
}

impl Names<'_> {
    /// `text` with the game's own in it, or `None` when there is nothing to
    /// change.
    pub(super) fn swap(&self, text: &str) -> Option<String> {
        let own = [
            (ID, self.id),
            (TITLE, self.title),
            (VERSION, self.version),
            (ADMOB, self.admob),
        ];
        // The id is also the start of longer names: a permission, a provider.
        let (from, to) = own.into_iter().find(|(from, _)| text.contains(from))?;
        Some(text.replace(from, to))
    }

    /// Whether the app does without the permission `name`.
    pub(super) fn drops(&self, name: &str) -> bool {
        !self.network && NETWORK.contains(&name)
    }
}

/// The notices of the libraries in `flavor`'s templates, as
/// `.github/release/android-licenses.py` wrote them.
pub(super) fn licences(folder: &Path, flavor: Flavor) -> Result<Option<String>, String> {
    if flavor == Flavor::Plain {
        return Ok(None);
    }
    let file = format!("{}-licenses.txt", flavor.name());
    let file = folder.join(FOLDER).join(file);
    let text = std::fs::read_to_string(&file).map_err(|why| missing(&file, &why))?;
    Ok(Some(text))
}

fn missing(file: &Path, why: &std::io::Error) -> String {
    format!(
        "{} is missing ({why}). It comes with a released player; docs/shop-and-ads.md says how \
         to build one",
        file.display()
    )
}

/// A built app, as its files.
pub struct Template(BTreeMap<String, Vec<u8>>);

impl Template {
    /// Reads `<flavor>.<ending>` from the templates beside the players in
    /// `folder`.
    pub fn open(folder: &Path, flavor: Flavor, ending: &str) -> Result<Template, String> {
        let file = folder
            .join(FOLDER)
            .join(format!("{}.{ending}", flavor.name()));
        let bytes = std::fs::read(&file).map_err(|why| missing(&file, &why))?;
        Template::read(bytes).ok_or_else(|| format!("{} is damaged", file.display()))
    }

    pub(super) fn read(bytes: Vec<u8>) -> Option<Template> {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
        let mut files = BTreeMap::new();
        for at in 0..zip.len() {
            let mut file = zip.by_index(at).ok()?;
            if file.is_dir() {
                continue;
            }
            let mut inside = Vec::new();
            file.read_to_end(&mut inside).ok()?;
            files.insert(file.name().to_owned(), inside);
        }
        // A signature, if somebody signed it, is of what it was.
        files.retain(|name, _| {
            let ends = [".MF", ".SF", ".RSA", ".EC"];
            !(name.starts_with("META-INF/") && ends.iter().any(|end| name.ends_with(end)))
        });
        Some(Template(files))
    }

    /// Changes the file `name`, which has to be there.
    pub(super) fn change(
        &mut self,
        name: &str,
        with: impl FnOnce(&[u8]) -> Option<Vec<u8>>,
    ) -> Result<(), String> {
        let file = self.0.get_mut(name);
        let file = file.ok_or_else(|| format!("the app's template has no {name}"))?;
        *file = with(file).ok_or_else(|| format!("{name} in the app's template is damaged"))?;
        Ok(())
    }

    /// Puts `icon` in, unless there is none.
    pub(super) fn icon(&mut self, icon: &[u8]) -> Result<(), String> {
        if icon.is_empty() {
            return Ok(());
        }
        let mut found = self.0.values_mut().filter(|file| *file == ICON);
        let file = found.next().ok_or("the app's template has no icon")?;
        *file = icon.to_vec();
        Ok(())
    }

    /// A template with these files, as Google's tools would have packed it.
    #[cfg(test)]
    pub(super) fn made_up(files: &[(&str, Vec<u8>)]) -> Template {
        let mut zip = super::zip::Zip::default();
        for (name, bytes) in files {
            zip.add(name, bytes, 4).unwrap();
        }
        zip.add("META-INF/OLD.SF", b"somebody's", 4).unwrap();
        zip.add("base/res/mipmap-xxxhdpi-v4/x.png", ICON, 4)
            .unwrap();
        let parts = zip.finish().unwrap();
        let bytes = [parts.files, parts.directory, parts.end].concat();
        Template::read(bytes).unwrap()
    }

    pub(super) fn into_files(self) -> BTreeMap<String, Vec<u8>> {
        self.0
    }
}
