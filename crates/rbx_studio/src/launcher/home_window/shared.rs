//! Where "Shared with me" comes from: the experiences other creators gave
//! the signed-in account access to (`Client::shared_experiences`), asked
//! once the sign-in check knows the account. The last list shows at once
//! from disk, offline too, while Roblox is asked again.

use rbx_cloud::{Client, Experience, Owner, SharedExperience, Visibility};

use gpui_kit::*;

use super::{HomeWindow, SignIn};
use crate::launcher::cache::SharedCache;

/// `RBX_STUDIO_LAUNCHER_SHARED=list|loading|empty|signedout|failed`
/// answers "Shared with me" for captures, as `RBX_STUDIO_LAUNCHER_GAMES`
/// does My Games.
pub(super) const SHARED_VARIABLE: &str = "RBX_STUDIO_LAUNCHER_SHARED";

pub(in crate::launcher) enum Shared {
    /// Signed out: Roblox only lists shares to a signed-in account.
    SignedOut,
    Loading,
    Loaded(Vec<SharedExperience>),
    Failed(String),
}

impl HomeWindow {
    /// Follows the sign-in check ([`HomeWindow::reload`]): signed out says
    /// so, while checking the cached list shows, and once the account is
    /// known Roblox is asked for the fresh one. Try again after a check
    /// that failed runs the check again.
    pub(super) fn reload_shared(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        if let Ok(which) = std::env::var(SHARED_VARIABLE) {
            self.shared = fixture(&which);
            return;
        }
        if matches!(self.account, SignIn::Missing) {
            self.shared = Shared::SignedOut;
            self.shared_refreshing = false;
            return;
        }
        if !matches!(self.shared, Shared::Loaded(_)) {
            let user_id = self.user_id;
            self.shared = match SharedCache::load()
                .filter(|cached| user_id.is_none_or(|id| id == cached.user_id))
            {
                Some(cached) => {
                    self.load_icons_of(shared_ids(&cached.experiences), cx);
                    Shared::Loaded(cached.experiences)
                }
                None => Shared::Loading,
            };
        }
        let user_id = match (&self.account, self.user_id) {
            (SignIn::Ready { .. }, Some(user_id)) => user_id,
            (SignIn::Unchecked, _) => return self.reload(cx),
            // Still checking: called again with the answer.
            _ => {
                self.shared_refreshing = true;
                return;
            }
        };
        self.shared_refreshing = true;
        let client = Client::signed_in();
        cx.spawn(async move |this, cx| {
            let listed = cx
                .background_spawn(async move { client.shared_experiences(user_id) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.shared_refreshing = false;
                match listed {
                    Ok(experiences) => {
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
                    Err(err) => {
                        if !matches!(this.shared, Shared::Loaded(_)) {
                            this.shared = Shared::Failed(err.to_string());
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The sign-in check couldn't reach Roblox: a cached list stays.
    pub(super) fn shared_unchecked(&mut self) {
        self.shared_refreshing = false;
        if !matches!(self.shared, Shared::Loaded(_)) {
            self.shared = Shared::Failed(t!("launcher3-sign-in-unchecked").to_string());
        }
    }

    /// The shared experience with this universe, when it is one: a
    /// play-only one doesn't open at all.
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
