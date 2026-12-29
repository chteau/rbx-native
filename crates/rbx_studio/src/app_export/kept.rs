//! What was chosen for a place's app, for the next export of it: an update
//! has to have the same id and name as the app it updates.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rbx_player::export::Target;
use rbx_player::together::{Login, Mode};
use rbx_sim::own::Style;
use serde::{Deserialize, Serialize};

use super::stores::Chosen;

const FILE: &str = "app-exports.json";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Kept {
    pub(crate) title: String,
    pub(crate) id: String,
    pub(crate) icon: Option<PathBuf>,
    pub(crate) out: Option<PathBuf>,
    pub(crate) seats: String,
    pub(crate) servers: String,
    pub(crate) play: String,
    pub(crate) target: String,
    pub(crate) style: String,
    /// Empty for the one the place is set to.
    pub(crate) body: String,
    pub(crate) logins: Vec<String>,
    pub(crate) not_keys: Vec<String>,
    pub(crate) stores: Chosen,
}

impl Kept {
    pub(crate) fn target(&self) -> Target {
        Target::parse(&self.target).unwrap_or_else(Target::here)
    }

    pub(crate) fn style(&self) -> Style {
        Style::parse(&self.style).unwrap_or_default()
    }

    pub(crate) fn play(&self) -> Mode {
        Mode::parse(&self.play).unwrap_or_default()
    }

    pub(crate) fn logins(&self) -> Vec<Login> {
        let names = self.logins.iter();
        names.filter_map(|name| Login::parse(name)).collect()
    }

    pub(crate) fn with(mut self, target: Target, style: Style, play: Mode) -> Kept {
        self.target = target.name().to_owned();
        self.style = style.name().to_owned();
        self.play = play.name().to_owned();
        self
    }

    pub(crate) fn of(place: &Path) -> Option<Kept> {
        read(&crate::settings::default_config_dir()?.join(FILE)).remove(&key(place))
    }

    pub(crate) fn keep(self, place: &Path) {
        let Some(folder) = crate::settings::default_config_dir() else {
            return;
        };
        if let Err(why) = keep_in(&folder.join(FILE), place, self) {
            eprintln!("rbxstudio: the app's settings weren't kept: {why}");
        }
    }
}

fn key(place: &Path) -> String {
    let full = place.canonicalize();
    full.as_deref()
        .unwrap_or(place)
        .to_string_lossy()
        .into_owned()
}

fn read(file: &Path) -> BTreeMap<String, Kept> {
    std::fs::read(file)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn keep_in(file: &Path, place: &Path, kept: Kept) -> Result<(), String> {
    let mut all = read(file);
    all.insert(key(place), kept);
    let json = serde_json::to_vec_pretty(&all).map_err(|err| err.to_string())?;
    crate::settings::write_atomic(file, &json).map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::super::stores::AdsFrom;
    use super::*;

    #[test]
    fn each_place_keeps_its_own_app() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE);
        let app = |title: &str, target, style| {
            let kept = Kept {
                title: title.into(),
                logins: vec!["Google".into(), "Friendster".into()],
                stores: Chosen {
                    ads: AdsFrom::File("ads.toml".into()),
                    ..Chosen::default()
                },
                ..Kept::default()
            };
            kept.with(target, style, Mode::Friends)
        };
        let one = app("One", Target::Android, Style::Classic);
        let two = app("Two", Target::Windows, Style::RbxNative);
        keep_in(&file, Path::new("one.rbxl"), one.clone()).unwrap();
        keep_in(&file, Path::new("two.rbxl"), two.clone()).unwrap();
        let mut all = read(&file);
        let read = all.remove("one.rbxl").unwrap();
        assert_eq!(read, one);
        assert_eq!(read.target(), Target::Android);
        assert_eq!(read.style(), Style::Classic);
        assert_eq!(read.play(), Mode::Friends);
        assert_eq!(read.logins(), [Login::Google]);
        assert_eq!(all.remove("two.rbxl"), Some(two));
    }

    #[test]
    fn a_damaged_file_starts_over() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE);
        std::fs::write(&file, b"{").unwrap();
        assert!(read(&file).is_empty());
        assert_eq!(Kept::default().target(), Target::here());
    }
}
