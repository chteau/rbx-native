//! What Play (local)'s loading screen says of the experience: its name,
//! creator and icon, as the real client's loading screen has them. Asked of
//! Roblox, the last answer kept (`experiences.json` beside the avatar
//! cache, the icon in Home's icon cache) so an offline run still shows
//! them. A place that isn't published has no experience: its file's name
//! stands in for the name and the signed-in player for the creator (the
//! real client can't join one, so there is nothing to match). Where the
//! real client would show Roblox's placeholder icon, the card gets no icon
//! and RbxNative's logo stands in.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use rbx_cloud::{ApiKey, Client, ExperienceCard};

use super::avatars::Player;
use super::badges::{load, store};
use crate::launcher::cache;
use crate::workspace_view::core_gui::loading::Card;

const CACHE: &str = "experiences.json";

/// The last answer for an experience, kept for offline runs.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct Known {
    #[serde(flatten)]
    card: ExperienceCard,
    /// The experience has an icon of its own. Home's icon cache keeps
    /// Roblox's placeholder too, so the cached icon is only shown when the
    /// last answer said so.
    #[serde(default)]
    custom_icon: bool,
}

/// The card for `universe` (0 when the place isn't published), the place
/// at `path` played by `player`, verified or not.
pub(super) fn resolve(universe: u64, path: &Path, player: &Player, verified: bool) -> Arc<Card> {
    if universe == 0 {
        let (name, creator) = unpublished(path, player, verified);
        return Arc::new(Card::new(name, creator, None));
    }
    let client = Client::new(ApiKey::from_env_or_config());
    let mut known: HashMap<u64, Known> = load(CACHE);
    let icon_url = client.custom_game_icon_url(universe).ok();
    let card = client.experience_card(universe).ok();
    let now = remember(known.remove(&universe), card, icon_url.as_ref());
    if let Some(now) = &now {
        known.insert(universe, now.clone());
        store(CACHE, &known);
    }
    let icon = match icon_url {
        Some(Some(url)) => client
            .download_image(&url)
            .ok()
            .inspect(|png| cache::write_icon(universe, png))
            .or_else(|| cache::read_icon(universe)),
        Some(None) => None,
        None => now
            .as_ref()
            .filter(|known| known.custom_icon)
            .and_then(|_| cache::read_icon(universe)),
    };
    let (name, creator) = match now {
        Some(Known { card, .. }) => (card.name, Some((card.creator, card.verified))),
        None => unpublished(path, player, verified),
    };
    Arc::new(Card::new(name, creator, icon.as_deref()))
}

/// What is known of an experience after this run's answers (`None` where
/// Roblox didn't answer; `Some(None)` for the icon is its placeholder) over
/// what was kept from the last one.
fn remember(
    kept: Option<Known>,
    card: Option<ExperienceCard>,
    icon_url: Option<&Option<String>>,
) -> Option<Known> {
    let custom_icon = match icon_url {
        Some(url) => url.is_some(),
        None => kept.as_ref().is_some_and(|known| known.custom_icon),
    };
    let card = card.or(kept.map(|known| known.card))?;
    Some(Known { card, custom_icon })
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

    fn card(name: &str) -> ExperienceCard {
        ExperienceCard {
            name: name.into(),
            creator: "Builder".into(),
            verified: false,
        }
    }

    fn known(name: &str, custom_icon: bool) -> Known {
        Known {
            card: card(name),
            custom_icon,
        }
    }

    #[test]
    fn the_last_answer_on_the_icon_is_kept_for_offline_runs() {
        let own = Some("https://tr.rbxcdn.com/180DAY-a/512/512/Image/Png/noFilter".to_owned());
        // Online: the answer wins over what was kept.
        let placeholder = remember(Some(known("Old", true)), Some(card("Obby")), Some(&None));
        assert_eq!(placeholder, Some(known("Obby", false)));
        assert_eq!(
            remember(None, Some(card("Obby")), Some(&own)),
            Some(known("Obby", true))
        );
        // Offline: the kept card and icon answer stand.
        assert_eq!(
            remember(Some(known("Obby", true)), None, None),
            Some(known("Obby", true))
        );
        assert_eq!(
            remember(Some(known("Obby", false)), None, None),
            Some(known("Obby", false))
        );
        // Only the icon answered: the kept card with the new icon answer.
        assert_eq!(
            remember(Some(known("Obby", false)), None, Some(&own)),
            Some(known("Obby", true))
        );
        // Nothing kept and no card: nothing to remember.
        assert_eq!(remember(None, None, Some(&own)), None);
    }

    #[test]
    fn a_card_kept_before_the_icon_was_tracked_reads_as_no_icon_of_its_own() {
        let old: HashMap<u64, Known> =
            serde_json::from_str(r#"{"7":{"name":"Obby","creator":"Builder","verified":false}}"#)
                .unwrap();
        assert_eq!(old[&7], known("Obby", false));
    }
}
