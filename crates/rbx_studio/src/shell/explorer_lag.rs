//! Keeping the Explorer's rows in line with the DataModel: at once for an
//! edit ([`Shell::sync_explorer`]), a little later for a running game.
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
use rbx_dom::{Change, Ref, Snapshot};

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
        super::local_run::mirror_shown(&mut self.dom, snapshots);
        // A mirror logs nothing in this copy: what it did is in `changes`.
        self.trust_explorer_log(changes);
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

    /// Brings the Explorer's rows in line with `self.dom` after an edit whose
    /// log is `changes`, at the cost of what it changed: nothing at all for
    /// one no row shows. The log may have been drained from the DOM already
    /// or still be in it, or be the one an undo takes back; one that does not
    /// account for everything since the rows were last right is not trusted
    /// (see `Explorer::catch_up`), so no caller can leave a row behind.
    ///
    /// What is shown afterwards is what [`Shell::rebuild_explorer`] would
    /// show, but that the keyboard cursor stays on its row.
    pub(super) fn sync_explorer(&mut self, changes: &[Change], cx: &mut Context<Self>) {
        self.note_explorer(changes);
        let stale = &mut self.explorer_lag.stale;
        stale.retain_listed(&self.explorer, &self.dom);
        if stale.whole() {
            self.rebuild_explorer(cx);
            return;
        }
        if !stale.is_empty() {
            let stale = std::mem::take(stale);
            self.refresh_rows(&stale, cx);
            self.reselect_row(cx);
        }
        #[cfg(test)]
        self.explorer
            .assert_as_rebuilt(&self.dom, &self.folder_colors, &self.path);
    }

    /// The first half of [`Shell::sync_explorer`], for a write that drains
    /// its log and shows itself nowhere: kept for the next edit's refresh,
    /// which would otherwise go looking for what it was not told of.
    pub(super) fn note_explorer(&mut self, changes: &[Change]) {
        self.explorer
            .catch_up(&self.dom, changes, &mut self.explorer_lag.stale);
    }

    /// Takes `changes` as all that has reached `self.dom` since the rows were
    /// last in line with it, where the DOM's own log cannot say so: a run's
    /// mirror writes none, and a plugin's dispatch logs what it did to its
    /// own windows too. The rows follow at the next refresh.
    pub(super) fn trust_explorer_log(&mut self, changes: &[Change]) {
        self.explorer_lag.stale.note(changes);
        self.explorer.accept(&self.dom);
    }

    /// Rebuilds the rows `stale` names and hands the tree the result.
    fn refresh_rows(&mut self, stale: &Stale, cx: &mut Context<Self>) {
        self.explorer
            .refresh(&self.dom, stale, &self.folder_colors, &self.path);
        self.refresh_explorer_icons(cx);
        let items = self.explorer_items();
        self.tree
            .update(cx, |tree, cx| tree.refresh_items(items, cx));
    }

    /// Puts the tree's one selected row back on the selection's anchor after
    /// its rows changed, opening the way to it, or on nothing if the anchor
    /// is gone.
    pub(super) fn reselect_row(&mut self, cx: &mut Context<Self>) {
        let anchor = self
            .selected()
            .filter(|reference| self.dom.get(*reference).is_some());
        self.point_tree_at(anchor, cx);
    }

    /// Makes `reference`'s row the tree's selected one, expanding whatever
    /// hides it; `None`, or an instance with no row, selects none.
    pub(super) fn point_tree_at(&mut self, reference: Option<Ref>, cx: &mut Context<Self>) {
        let item = reference.and_then(|reference| self.explorer.item(reference));
        if item.is_some() {
            self.open_way_to(reference, cx);
        }
        self.tree
            .update(cx, |tree, cx| tree.set_selected_item(item.as_ref(), cx));
    }

    /// Expands the rows above `reference`'s, so the tree lists it. By the
    /// path the Explorer knows: left to look for the row itself, the tree
    /// goes through every instance in the place.
    pub(super) fn open_way_to(&mut self, reference: Option<Ref>, cx: &mut Context<Self>) {
        let Some(path) = reference.and_then(|reference| self.explorer.path(reference)) else {
            return;
        };
        self.tree.update(cx, |tree, cx| tree.open_path(&path, cx));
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
            self.refresh_rows(&stale, cx);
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
        lag.stale.note(&changes);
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
            lag.stale.note(&changes);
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
        lag.stale.note(&changes);
        assert!(lag.take(true, start + Duration::from_millis(900)).is_none());
        assert!(lag
            .take(true, start + Duration::from_millis(1100))
            .is_some());
    }
}
