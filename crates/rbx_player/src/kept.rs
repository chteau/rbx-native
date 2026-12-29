//! What the player set in the menu, and what the game's own settings there
//! keep, from one run to the next: a small file beside the game's saves.

use std::path::{Path, PathBuf};

use rbx_lua::server::UserSettings;
use rbx_sim::own::{read_settings, settings_json};
use serde_json::{json, Value};

#[derive(Debug, Default)]
pub struct Kept {
    /// Nowhere to keep it without.
    file: Option<PathBuf>,
    pub settings: UserSettings,
    pub own: Value,
}

impl Kept {
    /// What the last run kept, given where its DataStores are; the defaults
    /// where that is nothing, or not to be read.
    pub fn read(saves: Option<&Path>) -> Kept {
        let file = saves.map(|saves| saves.with_file_name("settings.json"));
        let mut settings = UserSettings {
            master_volume: 1.,
            ..UserSettings::default()
        };
        let text = file
            .as_ref()
            .and_then(|at| std::fs::read_to_string(at).ok());
        let mut read: Value = text
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        read_settings(&mut settings, &read["settings"]);
        Kept {
            file,
            settings,
            own: read["game"].take(),
        }
    }

    /// A choice that can't be kept is only made again next time.
    pub fn write(&self) {
        let Some(file) = &self.file else {
            return;
        };
        let _ = file.parent().map(std::fs::create_dir_all);
        let kept = json!({ "settings": settings_json(&self.settings), "game": self.own });
        let _ = std::fs::write(file, kept.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_come_back_and_a_broken_file_is_no_trouble() {
        let dir = tempfile::tempdir().unwrap();
        let saves = dir.path().join("game/saves.json");
        let mut kept = Kept::read(Some(&saves));
        assert_eq!(kept.settings.master_volume, 1.);
        kept.settings.master_volume = 0.25;
        kept.settings.reduced_motion = true;
        kept.own = json!({ "music": 0.5 });
        kept.write();

        let back = Kept::read(Some(&saves));
        assert_eq!(back.settings, kept.settings);
        assert_eq!(back.own["music"], 0.5);

        std::fs::write(saves.with_file_name("settings.json"), "{ nope").unwrap();
        assert_eq!(Kept::read(Some(&saves)).settings.master_volume, 1.);
    }
}
