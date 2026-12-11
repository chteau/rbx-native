//! Where "Shared with me" comes from: the experiences other creators gave
//! the signed-in account access to (`rbx_cloud::shared_experiences`), read
//! with the editor's Roblox web sign-in rather than the API key. The last
//! list shows at once from disk, offline too, while Roblox is asked again.

use rbx_cloud::heartbeats::SessionCookie;
use rbx_cloud::{Experience, Owner, SharedExperience, Visibility};

use gpui_kit::*;

use super::HomeWindow;
use crate::launcher::cache::SharedCache;

/// `RBX_STUDIO_LAUNCHER_SHARED=list|loading|empty|signedout|failed`
/// answers "Shared with me" for captures, as `RBX_STUDIO_LAUNCHER_GAMES`
/// does My Games.
pub(super) const SHARED_VARIABLE: &str = "RBX_STUDIO_LAUNCHER_SHARED";

pub(in crate::launcher) enum Shared {
    /// No web sign-in: Roblox only lists shares to a signed-in account.
    SignedOut,
    Loading,
    Loaded(Vec<SharedExperience>),
    Failed(String),
}

impl HomeWindow {
    /// The cached list first, then Roblox's; called whenever the sign-in
    /// read from the keyring changes.
    pub(super) fn reload_shared(&mut self, cx: &mut Context<Self>) {
        if let Ok(which) = std::env::var(SHARED_VARIABLE) {
            self.shared = fixture(&which);
            cx.notify();
            return;
        }
        let Some(cookie) = self.session.clone() else {
            self.shared = Shared::SignedOut;
            self.shared_refreshing = false;
            cx.notify();
            return;
        };
        if !matches!(self.shared, Shared::Loaded(_)) {
            self.shared = match SharedCache::load() {
                Some(cached) => {
                    self.load_icons_of(shared_ids(&cached.experiences), cx);
                    Shared::Loaded(cached.experiences)
                }
                None => Shared::Loading,
            };
        }
        self.shared_refreshing = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let listed = cx.background_spawn(async move { list(&cookie) }).await;
            let _ = this.update(cx, |this, cx| {
                this.shared_refreshing = false;
                match listed {
                    Ok((user_id, experiences)) => {
                        let ids = shared_ids(&experiences);
                        SharedCache {
                            user_id,
                            experiences: experiences.clone(),
                        }
                        .save();
                        this.shared = Shared::Loaded(experiences);
                        this.refresh_facts(ids.clone(), cx);
                        this.refresh_icons(ids, cx);
                    }
                    // A failed refresh keeps what the cache showed.
                    Err(reason) => {
                        if !matches!(this.shared, Shared::Loaded(_)) {
                            this.shared = Shared::Failed(reason);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The shared experience with this universe, when it is one: opening it
    /// goes through the sign-in, and a play-only one doesn't open at all.
    pub(super) fn shared_entry(&self, universe_id: u64) -> Option<&SharedExperience> {
        match &self.shared {
            Shared::Loaded(list) => list
                .iter()
                .find(|s| s.experience.universe_id == universe_id),
            _ => None,
        }
    }
}

fn shared_ids(list: &[SharedExperience]) -> Vec<u64> {
    list.iter().map(|s| s.experience.universe_id).collect()
}

/// The signed-in account and what is shared with it.
fn list(cookie: &SessionCookie) -> Result<(u64, Vec<SharedExperience>), String> {
    let user_id =
        rbx_cloud::heartbeats::authenticated_user_id(cookie).map_err(|err| match err {
            rbx_cloud::heartbeats::PulseError::Other(reason) => reason,
            _ => t!("launcher3-shared-expired").to_string(),
        })?;
    let list = rbx_cloud::shared_experiences(cookie, user_id).map_err(|err| err.to_string())?;
    Ok((user_id, list))
}

fn fixture(which: &str) -> Shared {
    let shared = |universe_id, root_place_id, name: &str, owner: &str, updated: &str, can_edit| {
        SharedExperience {
            experience: Experience {
                universe_id,
                root_place_id,
                name: name.to_string(),
                visibility: Visibility::Private,
                owner: Owner::User(1),
            },
            owner_name: owner.to_string(),
            updated: Some(updated.to_string()),
            team_create: can_edit,
            can_edit,
        }
    };
    match which {
        "loading" => Shared::Loading,
        "empty" => Shared::Loaded(Vec::new()),
        "signedout" => Shared::SignedOut,
        "failed" => {
            Shared::Failed("HTTP 500 from https://apis.roblox.com/universes/v1/search".into())
        }
        _ => Shared::Loaded(vec![
            shared(
                7100000001,
                71000000010,
                "Harbor Heist",
                "PixelFoundry",
                "2026-12-09T18:20:00Z",
                true,
            ),
            shared(
                7100000002,
                71000000020,
                "Skyline Racers",
                "Mossbyte",
                "2026-11-28T09:05:00Z",
                true,
            ),
            shared(
                7100000003,
                71000000030,
                "Lantern Trials",
                "QuietOrbit",
                "2026-10-14T21:40:00Z",
                false,
            ),
        ]),
    }
}
