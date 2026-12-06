//! What Play (local)'s loading screen says of the experience: its name,
//! creator and icon, as the real client's loading screen has them. Asked of
//! Roblox, the last answer kept (`experiences.json` beside the avatar
//! cache, the icon in Home's icon cache) so an offline run still shows
//! them. A place that isn't published has no experience: its file's name
//! stands in for the name and the signed-in player for the creator (the
//! real client can't join one, so there is nothing to match).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use rbx_cloud::{ApiKey, Client, ExperienceCard};

use super::avatars::Player;
use super::badges::{load, store};
use crate::launcher::cache;
use crate::workspace_view::core_gui::loading::Card;

const CACHE: &str = "experiences.json";

/// The card for `universe` (0 when the place isn't published), the place
/// at `path` played by `player`, verified or not.
pub(super) fn resolve(universe: u64, path: &Path, player: &Player, verified: bool) -> Arc<Card> {
    if universe == 0 {
        let (name, creator) = unpublished(path, player, verified);
        return Arc::new(Card::new(name, creator, None));
    }
    let client = Client::new(ApiKey::from_env_or_config());
    let mut known: HashMap<u64, ExperienceCard> = load(CACHE);
    if let Ok(card) = client.experience_card(universe) {
        known.insert(universe, card);
        store(CACHE, &known);
    }
    let icon = client
        .game_icon_urls(&[universe])
        .ok()
        .and_then(|urls| urls.into_iter().next())
        .and_then(|(_, url)| client.download_image(&url).ok())
        .inspect(|png| cache::write_icon(universe, png))
        .or_else(|| cache::read_icon(universe));
    let (name, creator) = match known.remove(&universe) {
        Some(card) => (card.name, Some((card.creator, card.verified))),
        None => unpublished(path, player, verified),
    };
    Arc::new(Card::new(name, creator, icon.as_deref()))
}

/// The file's name and the signed-in player (none for a noob).
fn unpublished(path: &Path, player: &Player, verified: bool) -> (String, Option<(String, bool)>) {
    let name = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let creator = (player.user_id > 0).then(|| (player.name.clone(), verified));
    (name, creator)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(user_id: i64) -> Player {
        Player {
            user_id,
            name: "Builder".into(),
            character: None,
            note: String::new(),
        }
    }

    #[test]
    fn an_unpublished_place_shows_its_file_and_the_player() {
        let path = Path::new("/places/My Obby.rbxl");
        assert_eq!(
            unpublished(path, &player(5), true),
            ("My Obby".to_owned(), Some(("Builder".to_owned(), true)))
        );
        assert_eq!(unpublished(path, &player(-1), false).1, None);
    }
}
