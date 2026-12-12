//! A run's slow start, off the editor's thread: the place's collision
//! geometry (a big map's mesh decompositions take seconds) is worked out
//! on threads of its own while the loading screen plays, then the session
//! starts on its own thread (see `worker`), its Luau VMs made there.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use futures::future::{select, Either};
use gpui_kit::*;

use super::{avatars, TICK};
use crate::shell::Shell;
use crate::workspace_view::core_gui::loading::{Card, LoadingScreen};
use crate::workspace_view::core_gui::CoreAction;

/// One tick of a start under way: the loading screen's actions. False
/// once the start was called off or the window went.
fn shell_ticks(this: &WeakEntity<Shell>, cancel: &AtomicBool, cx: &mut AsyncApp) -> bool {
    !cancel.load(Ordering::Relaxed)
        && this
            .update(cx, |shell, cx| shell.local_run_start_actions(cx))
            .is_ok()
}

impl Shell {
    /// A start is under way; Stop sets what this returns to call it off.
    pub(super) fn local_run_begin_start(&mut self) -> Arc<AtomicBool> {
        let cancel = Arc::new(AtomicBool::new(false));
        self.play.live.local.starting = true;
        self.play.live.local.cancel = cancel.clone();
        cancel
    }

    /// `start_local`, once the collision shapes building its worlds would
    /// make on this thread are made, and the place written for its
    /// recording. The run starts from the place as it was here. Play's loading screen is up meanwhile,
    /// and its close button, as Stop, calls the start off.
    pub(super) fn start_local_warm(
        &mut self,
        cancel: Arc<AtomicBool>,
        player: Option<(avatars::Player, avatars::StudioAvatars)>,
        windows: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        self.play.live.local.starting = true;
        if player.is_some() && windows.is_none() {
            self.show_loading_screen(cx);
        }
        let place = self
            .play
            .live
            .local
            .arriving
            .as_ref()
            .and_then(|a| a.place.clone())
            .unwrap_or_else(|| self.dom.clone());
        let template = player.as_ref().and_then(|(p, _)| p.character.clone());
        let warming = cancel.clone();
        cx.spawn(async move |this, cx| {
            let mut warm = std::pin::pin!(cx.background_executor().spawn(async move {
                for dom in std::iter::once(&place).chain(template.as_ref()) {
                    rbx_sim::physics::warm(dom, &warming);
                }
                let held = rbx_sim::replay::held(&place);
                (place, held)
            }));
            let warmed = loop {
                let tick = cx.background_executor().timer(TICK);
                if let Either::Left((warmed, _)) = select(warm.as_mut(), tick).await {
                    break warmed;
                }
                if !shell_ticks(&this, &cancel, cx) {
                    return;
                }
            };
            let begun = this.update(cx, |shell, _| {
                (!cancel.load(Ordering::Relaxed))
                    .then(|| shell.start_local(player, windows, warmed))
            });
            let Ok(Some((worker, mut started, plan))) = begun else {
                return;
            };
            // The world builds and the server runs its first frame on the
            // session's thread; the loading screen plays on meanwhile.
            let started = loop {
                let tick = cx.background_executor().timer(TICK);
                if let Either::Left((started, _)) = select(&mut started, tick).await {
                    break started.unwrap_or_else(|_| Err(t!("localrun-session-lost").to_owned()));
                }
                if !shell_ticks(&this, &cancel, cx) {
                    return;
                }
            };
            let _ = this.update(cx, |shell, cx| {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                shell.play.live.local.starting = false;
                shell.local_run_started(worker, plan, started, cx);
            });
        })
        .detach();
    }

    /// Play's loading screen, unless it's already up.
    pub(super) fn show_loading_screen(&mut self, cx: &mut Context<Self>) {
        let card = self.play.live.local.card.clone().unwrap_or_else(|| {
            let name = self.path.file_stem().unwrap_or_default();
            Arc::new(Card::new(name.to_string_lossy().into_owned(), None, None))
        });
        self.viewport.update(cx, |viewport, _| {
            viewport
                .core_gui
                .loading
                .get_or_insert_with(|| LoadingScreen::new(card));
        });
    }

    /// The loading screen's close button, before the session runs.
    fn local_run_start_actions(&mut self, cx: &mut Context<Self>) {
        // The loading screen plays on, though nothing else changes.
        let actions = self.viewport.update(cx, |viewport, cx| {
            cx.notify();
            viewport.core_gui.take_actions()
        });
        if actions.contains(&CoreAction::Leave) {
            self.local_run_cancel_start(cx);
        }
    }

    /// Calls the start under way off: nothing of it runs, and what still
    /// works out its shapes stops at the next mesh.
    pub(super) fn local_run_cancel_start(&mut self, cx: &mut Context<Self>) {
        self.play.live.local.cancel.store(true, Ordering::Relaxed);
        self.play.live.local.starting = false;
        self.play.live.local.arriving = None;
        self.viewport
            .update(cx, |viewport, _| viewport.core_gui.loading = None);
        crate::activity::info("Local Run stopped");
        cx.notify();
    }
}
