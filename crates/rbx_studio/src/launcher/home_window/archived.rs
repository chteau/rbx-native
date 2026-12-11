//! What the public universe listing says of the games Home shows: which are
//! archived (Recent's menu offers Restore instead of Archive for those, and
//! every page marks them) and when each was last edited, for the list
//! layout. Public data, so asked with or without an API key, and kept in the
//! games cache when there is one.

use gpui_kit::*;

use super::HomeWindow;
use crate::home::RecentPlace;

impl HomeWindow {
    pub(super) fn refresh_facts(&mut self, mut ids: Vec<u64>, cx: &mut Context<Self>) {
        ids.sort_unstable();
        ids.dedup();
        if ids.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let Ok(facts) = cx
                .background_spawn(async move { rbx_cloud::universe_facts(&ids) })
                .await
            else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                this.cache.facts.extend(facts);
                this.save_cache();
                cx.notify();
            });
        })
        .detach();
    }

    /// After Archive or Restore went through, so the row changes at once.
    pub(super) fn set_archived(&mut self, universe_id: u64, archived: bool) {
        self.cache.facts.entry(universe_id).or_default().archived = archived;
        self.save_cache();
    }

    fn save_cache(&self) {
        if let Some(user_id) = self.user_id {
            self.cache.save(user_id);
        }
    }

    pub(super) fn is_archived(&self, universe_id: u64) -> bool {
        self.cache
            .facts
            .get(&universe_id)
            .is_some_and(|f| f.archived)
    }

    pub(super) fn place_archived(&self, place: &RecentPlace) -> bool {
        place.universe_id.is_some_and(|id| self.is_archived(id))
    }

    /// When the game was last edited, as Unix seconds, if Roblox said:
    /// the shared listing's own time first, then the public one.
    pub(super) fn edited(&self, universe_id: u64) -> Option<i64> {
        let raw = self
            .shared_entry(universe_id)
            .and_then(|s| s.updated.as_deref())
            .or_else(|| self.cache.facts.get(&universe_id)?.updated.as_deref())?;
        chrono::DateTime::parse_from_rfc3339(raw)
            .ok()
            .map(|t| t.timestamp())
    }
}
