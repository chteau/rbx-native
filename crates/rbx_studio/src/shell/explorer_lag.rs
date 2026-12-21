//! The Explorer while a game runs.
//!
//! A game adds and removes instances constantly, and the rows were built
//! again, every one of them, for each frame that did: the editor's whole
//! UI thread on a big place. So a run's changes are only noted as they
//! reach the editor's copy of the DataModel, and the rows catch up
//! afterwards: a few times a second at most, only while the Explorer is on
//! screen, and only for what changed (see `explorer::update`). Hidden, it
//! costs nothing until it shows again.

use std::time::{Duration, Instant};

use gpui_kit::*;
use rbx_dom::{Change, Snapshot};

use super::layout::Panel;
use super::Shell;
use crate::explorer::Stale;

/// How often at most a running game's changes reach the rows.
const REFRESH: Duration = Duration::from_millis(250);

/// How many times a refresh's own cost the next one waits: one that took
/// long (a parent of a hundred thousand rows re-sorted) comes less often
/// rather than take more than this share of the UI thread.
const REST: u32 = 10;

/// What the Explorer's rows are behind by, and when they may catch up.
pub(super) struct ExplorerLag {
    stale: Stale,
    due: Instant,
    /// The wait for the next refresh, while anything is stale.
    waiting: Option<Task<()>>,
}

impl Default for ExplorerLag {
    fn default() -> Self {
        ExplorerLag {
            stale: Stale::default(),
            due: Instant::now(),
            waiting: None,
        }
    }
}

impl ExplorerLag {
    /// What the rows are owed at `now`, if a refresh is due: nothing while
    /// the Explorer is not `shown`, and nothing sooner than [`REFRESH`]
    /// after the last.
    fn take(&mut self, shown: bool, now: Instant) -> Option<Stale> {
        if !shown || self.stale.is_empty() || now < self.due {
            return None;
        }
        self.due = now + REFRESH;
        Some(std::mem::take(&mut self.stale))
    }

    /// The refresh that started at `began` ended at `now`.
    fn spent(&mut self, began: Instant, now: Instant) {
        self.due = self
            .due
            .max(now + now.saturating_duration_since(began) * REST);
    }

    /// The rows were built whole: they are behind by nothing.
    pub(super) fn clear(&mut self) {
        self.stale = Stale::default();
    }
}

impl Shell {
    /// Brings the editor's copy of the run's DataModel up to `snapshots`
    /// (see `frame::mirror_shown`), noting what `changes` leave the
    /// Explorer's rows behind by.
    pub(super) fn mirror_run(
        &mut self,
        changes: &[Change],
        snapshots: &mut [Snapshot],
        cx: &mut Context<Self>,
    ) {
        self.explorer_lag.stale.note(&self.dom, changes);
        super::local_run::mirror_shown(&mut self.dom, snapshots);
        self.explorer_lag.stale.note(&self.dom, changes);
        if self.explorer_lag.stale.is_empty() || self.explorer_lag.waiting.is_some() {
            return;
        }
        // Its own wait rather than the run's frames: a paused run sends
        // none, and a hidden Explorer has to catch up once it shows.
        self.explorer_lag.waiting = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(REFRESH).await;
            let behind = this.update(cx, |shell, cx| {
                shell.refresh_explorer(cx);
                let behind = !shell.explorer_lag.stale.is_empty();
                if !behind {
                    shell.explorer_lag.waiting = None;
                }
                behind
            });
            if !behind.unwrap_or(false) {
                return;
            }
        }));
    }

    /// Brings the Explorer's rows up to the run, if they are behind and a
    /// refresh is due.
    fn refresh_explorer(&mut self, cx: &mut Context<Self>) {
        let shown = self.is_panel_showing(Panel::Explorer);
        let began = Instant::now();
        let Some(stale) = self.explorer_lag.take(shown, began) else {
            return;
        };
        if stale.whole() {
            self.rebuild_explorer(cx);
        } else {
            self.explorer
                .refresh(&self.dom, &stale, &self.folder_colors, &self.path);
            self.refresh_explorer_icons(cx);
            let items = self.explorer_items();
            self.tree
                .update(cx, |tree, cx| tree.refresh_items(items, cx));
        }
        self.refresh_panels(&[Panel::Explorer], cx);
        self.explorer_lag.spent(began, Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::ExplorerLag;
    use rbx_dom::WeakDom;

    /// A lag with one instance added to `dom` noted.
    fn behind() -> ExplorerLag {
        let mut dom = WeakDom::new();
        let added = dom.new_instance("Part", "Part", None);
        let mut lag = ExplorerLag::default();
        let changes = dom.take_changes();
        lag.stale.note(&dom, &changes);
        assert!(!lag.stale.is_empty(), "{added:?} was noted");
        lag
    }

    #[test]
    fn a_hidden_explorer_is_never_refreshed_and_catches_up_once_shown() {
        let mut lag = behind();
        let start = lag.due;
        for seconds in 0..600 {
            assert!(lag
                .take(false, start + Duration::from_secs(seconds))
                .is_none());
        }
        assert!(lag
            .take(true, start + Duration::from_secs(600))
            .is_some_and(|stale| !stale.is_empty()));
    }

    #[test]
    fn a_shown_explorer_is_refreshed_at_most_every_refresh_interval() {
        let mut lag = ExplorerLag::default();
        let start = lag.due;
        let mut refreshes = 0;
        // A game changing the tree every frame for ten seconds.
        for frame in 0..600u32 {
            let mut dom = WeakDom::new();
            dom.new_instance("Part", "Part", None);
            let changes = dom.take_changes();
            lag.stale.note(&dom, &changes);
            if lag
                .take(true, start + Duration::from_secs(1) * frame / 60)
                .is_some()
            {
                refreshes += 1;
            }
        }
        assert_eq!(refreshes, 40, "four a second, not sixty");
    }

    #[test]
    fn nothing_stale_is_no_refresh() {
        let mut lag = ExplorerLag::default();
        let later = lag.due + Duration::from_secs(5);
        assert!(lag.take(true, later).is_none());
    }

    #[test]
    fn a_slow_refresh_puts_the_next_one_further_off() {
        let mut lag = behind();
        let start = lag.due;
        assert!(lag.take(true, start).is_some());
        // It took 100 ms: the next waits ten times that, not 250 ms.
        lag.spent(start, start + Duration::from_millis(100));
        let mut dom = WeakDom::new();
        dom.new_instance("Part", "Part", None);
        let changes = dom.take_changes();
        lag.stale.note(&dom, &changes);
        assert!(lag.take(true, start + Duration::from_millis(900)).is_none());
        assert!(lag
            .take(true, start + Duration::from_millis(1100))
            .is_some());
    }
}
