//! What the export window asks about the stores, kept with the rest of a
//! place's app.

use std::path::{Path, PathBuf};

use rbx_player::export::{Format, Stores, Target, Version, TEST_ADS};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Chosen {
    /// The list of what the game sells.
    pub(crate) products: Option<PathBuf>,
    /// It is sold in the made-up store.
    pub(crate) test_store: bool,
    pub(crate) ads: AdsFrom,
    pub(crate) kids: bool,
    /// As typed: empty for the usual one.
    pub(crate) version: String,
    pub(crate) code: String,
    /// An app bundle for Google Play, and the key it is signed with.
    pub(crate) bundle: bool,
    pub(crate) key: Option<PathBuf>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum AdsFrom {
    #[default]
    Nowhere,
    Test,
    File(PathBuf),
}

pub(crate) fn is_phone(target: Target) -> bool {
    matches!(target, Target::Android | Target::Ios)
}

impl Chosen {
    /// Whether the app is an app bundle.
    pub(crate) fn bundled(&self, target: Target) -> bool {
        self.bundle && target == Target::Android
    }

    /// Reads the files, leaving out what isn't asked for `target`.
    pub(crate) fn read(&self, target: Target) -> Result<Stores, String> {
        let ads = match &self.ads {
            _ if self.kids || !is_phone(target) => None,
            AdsFrom::Nowhere => None,
            AdsFrom::Test => Some(Path::new(TEST_ADS)),
            AdsFrom::File(file) => Some(file.as_path()),
        };
        let mut version = Version::default();
        if !self.version.is_empty() {
            version.name = self.version.clone();
        }
        if !self.code.is_empty() {
            let code = self.code.parse();
            version.code = code.map_err(|_| t!("appexport-code-wrong").to_owned())?;
        }
        let mut stores = Stores {
            kids: self.kids,
            format: match self.bundled(target) {
                true => Format::Aab,
                false => Format::Apk,
            },
            version,
            ..Stores::default()
        };
        stores.shop.test = self.test_store && self.products.is_some();
        stores.with_files(self.products.as_deref(), ads)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_system_can_have_is_asked_for() {
        let chosen = Chosen {
            ads: AdsFrom::Test,
            bundle: true,
            code: "12".into(),
            // Without products there is nothing to try out.
            test_store: true,
            ..Chosen::default()
        };
        let phone = chosen.read(Target::Android).unwrap();
        assert!(phone.ads.on && !phone.shop.test);
        assert_eq!(phone.format, Format::Aab);
        assert_eq!(
            (phone.version.name.as_str(), phone.version.code),
            ("1.0", 12)
        );
        let computer = chosen.read(Target::Windows).unwrap();
        assert!(!computer.ads.on);
        assert_eq!(computer.format, Format::Apk);
        let kids = Chosen {
            kids: true,
            ..chosen.clone()
        };
        assert!(!kids.read(Target::Ios).unwrap().ads.on);
        let wrong = Chosen {
            code: "1.2".into(),
            ..chosen
        };
        assert!(wrong.read(Target::Ios).is_err());
    }
}
