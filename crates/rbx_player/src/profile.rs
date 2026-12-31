//! What a player is to others: the name they show, and who they want
//! nothing of. Kept beside their key.

use std::path::{Path, PathBuf};

use rbx_multiplayer::clean_name;
use serde_json::{json, Value};

const FILE: &str = "player.json";
const MOST_BLOCKED: usize = 500;

#[derive(Debug, Default)]
pub(crate) struct Profile {
    /// Nowhere to keep it without.
    file: Option<PathBuf>,
    pub name: String,
    /// Player ids, with the name each had when they were blocked.
    pub blocked: Vec<(i64, String)>,
}

impl Profile {
    /// The one in `folder`, or a new player's.
    pub fn read(folder: Option<&Path>, user_id: i64) -> Profile {
        let file = folder.map(|folder| folder.join(FILE));
        let text = (file.as_ref()).and_then(|file| std::fs::read_to_string(file).ok());
        let read: Value = text
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let name = match read["name"].as_str() {
            Some(name) => clean_name(name),
            // Told apart until they say who they are.
            None => format!("Player{}", user_id.rem_euclid(9000) + 1000),
        };
        let blocked = read["blocked"].as_array().into_iter().flatten();
        Profile {
            file,
            name,
            blocked: blocked
                .filter_map(|one| {
                    Some((one["userId"].as_i64()?, clean_name(one["name"].as_str()?)))
                })
                .take(MOST_BLOCKED)
                .collect(),
        }
    }

    pub fn rename(&mut self, name: &str) {
        self.name = clean_name(name);
        self.write();
    }

    pub fn blocks(&self, user_id: i64) -> bool {
        self.blocked.iter().any(|(id, _)| *id == user_id)
    }

    pub fn block(&mut self, user_id: i64, name: &str, on: bool) {
        self.blocked.retain(|(id, _)| *id != user_id);
        if on {
            self.blocked.push((user_id, clean_name(name)));
            let extra = self.blocked.len().saturating_sub(MOST_BLOCKED);
            self.blocked.drain(..extra);
        }
        self.write();
    }

    pub fn blocked_json(&self) -> Value {
        let blocked = self.blocked.iter();
        blocked
            .map(|(id, name)| json!({ "userId": id, "name": name }))
            .collect()
    }

    /// What can't be kept is only asked again next time.
    fn write(&self) {
        let Some(file) = &self.file else {
            return;
        };
        let _ = file.parent().map(std::fs::create_dir_all);
        let kept = json!({ "name": self.name, "blocked": self.blocked_json() });
        let _ = std::fs::write(file, kept.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_and_who_is_blocked_come_back() {
        let dir = tempfile::tempdir().unwrap();
        let folder = Some(dir.path());
        let mut profile = Profile::read(folder, 4_503_599_627_370_500);
        assert!(profile.name.starts_with("Player"));
        profile.rename("  Ana\n<b>  ");
        profile.block(12, "Bo", true);
        profile.block(13, "Cy", true);
        profile.block(12, "Bo", false);

        let back = Profile::read(folder, 1);
        assert_eq!(back.name, "Ana b");
        assert_eq!(back.blocked, [(13, "Cy".to_owned())]);
        assert!(back.blocks(13) && !back.blocks(12));

        std::fs::write(dir.path().join(FILE), "[nonsense").unwrap();
        assert!(Profile::read(folder, 1).blocked.is_empty());
    }
}
