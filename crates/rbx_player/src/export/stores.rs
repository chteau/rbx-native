//! What an app needs to be sold in a store and to sell something there.

use std::path::{Path, PathBuf};

use super::template::Flavor;
use super::{Request, Target};
use crate::ads::Ads;
use crate::shop::products::{Products, Side};
use crate::shop::Shop;
use crate::together::Mode;

/// What stands for Google's test ads where a file of ads goes.
pub const TEST_ADS: &str = "test";
/// The most Google Play takes.
const LAST_CODE: u32 = 2_100_000_000;

/// How an Android app is packed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    /// An app to put on a phone.
    #[default]
    Apk,
    /// An app bundle, for Google Play.
    Aab,
}

impl Format {
    pub fn parse(name: &str) -> Option<Format> {
        match name {
            "apk" => Some(Format::Apk),
            "aab" => Some(Format::Aab),
            _ => None,
        }
    }

    pub fn ending(self) -> &'static str {
        match self {
            Format::Apk => "apk",
            Format::Aab => "aab",
        }
    }
}

/// The version people see (`1.2.0`), and the number the stores compare: each
/// upload needs a higher one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub name: String,
    pub code: u32,
}

impl Default for Version {
    fn default() -> Version {
        Version {
            name: "1.0".to_owned(),
            code: 1,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Stores {
    pub shop: Shop,
    pub ads: Ads,
    /// Made for children: no ads in it.
    pub kids: bool,
    pub format: Format,
    pub version: Version,
}

impl Stores {
    /// These, with what the game sells and shows from the developer's files.
    /// `ads` can also be `test`, for Google's test ads.
    pub fn with_files(
        mut self,
        products: Option<&Path>,
        ads: Option<&Path>,
    ) -> Result<Stores, String> {
        let text = |path: &Path| {
            std::fs::read_to_string(path).map_err(|why| format!("{}: {why}", path.display()))
        };
        if let Some(path) = products {
            self.shop.products =
                Products::read(&text(path)?).map_err(|why| format!("{}: {why}", path.display()))?;
        }
        self.ads = match ads {
            None => Ads::default(),
            Some(name) if name == Path::new(TEST_ADS) => Ads::test(),
            Some(path) => {
                Ads::read(&text(path)?).map_err(|why| format!("{}: {why}", path.display()))?
            }
        };
        Ok(self)
    }

    /// What is wrong with them for `target`, played like `mode`.
    pub(super) fn check(&self, target: Target, mode: Mode) -> Result<(), String> {
        if self.kids && self.ads.on {
            return Err(
                "a game made for children can't have ads: leave out one of the two".to_owned(),
            );
        }
        if mode == Mode::Friends && !self.shop.is_empty() {
            return Err(
                "a game played with friends can't sell anything: whoever opens it would give \
                 the others what they paid you for. Use a server, or one player"
                    .to_owned(),
            );
        }
        if self.format == Format::Aab && target != Target::Android {
            return Err("only an Android app can be an app bundle (aab)".to_owned());
        }
        let Version { name, code } = &self.version;
        // Apple takes numbers with dots, up to three of them; so does Google.
        let numbers: Vec<&str> = name.split('.').collect();
        let number = |part: &&str| {
            !part.is_empty() && part.len() <= 9 && part.bytes().all(|b| b.is_ascii_digit())
        };
        if numbers.len() > 3 || !numbers.iter().all(number) {
            return Err(format!(
                "{name} can't be a version: write numbers with dots, like 1.2.0"
            ));
        }
        if !(1..=LAST_CODE).contains(code) {
            return Err(format!(
                "{code} can't be a version's number: it goes from 1 to {LAST_CODE}"
            ));
        }
        Ok(())
    }

    /// Which of the stores' code goes in an app for `target`. The made-up
    /// store needs none.
    pub(super) fn flavor(&self, target: Target) -> Flavor {
        let Some(side) = side(target) else {
            return Flavor::Plain;
        };
        if self.ads.on && !self.kids {
            Flavor::Ads
        } else if self.shop.products.sold_at(side) && !self.shop.test {
            Flavor::Shop
        } else {
            Flavor::Plain
        }
    }

    /// Whether the app for `target` has Google's test ads in it, which pay
    /// nothing: nobody gave ids for that phone.
    pub fn tries_ads(&self, target: Target) -> bool {
        let own = match side(target) {
            Some(Side::Google) => &self.ads.android,
            Some(Side::Apple) => &self.ads.ios,
            _ => return false,
        };
        self.ads.on && !self.kids && own.is_none()
    }

    /// The app's id at AdMob, or nothing for one without ads.
    pub(super) fn admob(&self, target: Target) -> String {
        let units = side(target).and_then(|side| self.ads.units(side));
        units
            .filter(|_| self.ads.on)
            .map_or_else(String::new, |units| units.app)
    }
}

fn side(target: Target) -> Option<Side> {
    match target {
        Target::Android => Some(Side::Google),
        Target::Ios => Some(Side::Apple),
        Target::Linux | Target::Windows | Target::MacOs => None,
    }
}

/// The player `request` is made with. An iPhone's has the store's code
/// linked in, so there is one for each flavor beside the plain one:
/// `rbxplayer-shop` and `rbxplayer-ads`.
pub(super) fn player(request: &Request) -> PathBuf {
    let flavor = request.stores.flavor(request.target);
    if request.target != Target::Ios || flavor == Flavor::Plain {
        return request.player.to_owned();
    }
    let mut name = request.player.file_name().unwrap_or_default().to_owned();
    name.push("-");
    name.push(flavor.name());
    request.player.with_file_name(name)
}

/// The folder the player came in, with what goes along with it.
pub(super) fn folder(player: &Path) -> &Path {
    match player.is_dir() {
        true => player,
        false => player.parent().unwrap_or(player),
    }
}

/// Every file under `folder`, by its path from there, in order.
pub(super) fn files_under(folder: &Path) -> std::io::Result<Vec<(String, PathBuf)>> {
    let mut found = Vec::new();
    let mut left = vec![(String::new(), folder.to_owned())];
    while let Some((name, folder)) = left.pop() {
        for file in std::fs::read_dir(folder)? {
            let file = file?;
            let name = format!("{name}{}", file.file_name().to_string_lossy());
            match file.file_type()?.is_dir() {
                true => left.push((format!("{name}/"), file.path())),
                false => found.push((name, file.path())),
            }
        }
    }
    found.sort();
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selling(list: &str) -> Stores {
        Stores {
            shop: Shop {
                products: Products::read(list).unwrap(),
                test: false,
            },
            ..Stores::default()
        }
    }

    #[test]
    fn an_app_only_has_what_it_uses() {
        let plain = Stores::default();
        assert_eq!(plain.flavor(Target::Android), Flavor::Plain);
        let mut google = selling("[[product]]\nproduct = 1\ngoogle = \"a\"\n");
        assert_eq!(google.flavor(Target::Android), Flavor::Shop);
        assert_eq!(google.flavor(Target::Ios), Flavor::Plain);
        assert_eq!(google.flavor(Target::Linux), Flavor::Plain);
        assert_eq!(google.admob(Target::Android), "");
        google.shop.test = true;
        assert_eq!(google.flavor(Target::Android), Flavor::Plain);
        google.ads = Ads::test();
        assert_eq!(google.flavor(Target::Ios), Flavor::Ads);
        assert!(google.tries_ads(Target::Ios) && !google.tries_ads(Target::Linux));
        assert!(google.admob(Target::Ios).starts_with("ca-app-pub-"));
        google.kids = true;
        assert_eq!(google.flavor(Target::Ios), Flavor::Plain);
    }

    #[test]
    fn what_a_store_would_refuse_is_refused_first() {
        let shop = selling("[[product]]\nproduct = 1\n");
        let check = |stores: &Stores, target, mode| stores.check(target, mode).is_ok();
        assert!(check(&shop, Target::Android, Mode::Solo));
        assert!(check(&shop, Target::Android, Mode::Server));
        assert!(!check(&shop, Target::Android, Mode::Friends));

        let with = |change: &dyn Fn(&mut Stores)| {
            let mut stores = Stores::default();
            change(&mut stores);
            stores
        };
        let kids = with(&|s| (s.ads, s.kids) = (Ads::test(), true));
        assert!(!check(&kids, Target::Android, Mode::Solo));
        let bundle = with(&|s| s.format = Format::Aab);
        assert!(check(&bundle, Target::Android, Mode::Friends));
        assert!(!check(&bundle, Target::Ios, Mode::Solo));
        for (name, code, fits) in [
            ("1.2.3", 7, true),
            ("2", LAST_CODE, true),
            ("1.2.3.4", 1, false),
            ("1.0-beta", 1, false),
            ("1..2", 1, false),
            ("1.0", 0, false),
            ("1.0", LAST_CODE + 1, false),
        ] {
            let version = Version {
                name: name.to_owned(),
                code,
            };
            let stores = with(&|s| s.version = version.clone());
            assert_eq!(check(&stores, Target::Linux, Mode::Solo), fits, "{name}");
        }
    }
}
