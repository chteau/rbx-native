//! File › Close Place: back to Home, asking first when there are unsaved
//! changes (Save / Don't Save / Cancel, in the launcher's dialog chrome like
//! the Roblox upload prompts).

use std::path::PathBuf;

use gpui_kit::*;

use crate::launcher::ui::{self, Weight};

use super::Shell;

/// Where the editor goes once the unsaved-changes prompt is answered.
#[derive(Clone, Default, PartialEq)]
pub(super) enum AfterClose {
    /// File › Close Place: back to Home.
    #[default]
    Home,
    /// Settings › Beta features' Restart now.
    Restart,
    /// The titlebar's Close button or the window manager's close.
    Quit,
    /// Cmd+Q: the whole app, not just this window.
    Exit,
    /// File › New: a fresh Baseplate, created once the prompt is answered
    /// so Cancel leaves no stray file.
    New,
    /// File › Open…: a window on this place instead of Home.
    Open(PathBuf),
}

impl Shell {
    /// Edits since the last save, including typing still on the script
    /// editor's debounce. Never in a repro, whose place is a throwaway copy.
    pub(super) fn has_unsaved_changes(&self) -> bool {
        !self.is_read_only_copy()
            && (self.recovery.unsaved() || self.scripts.open.values().any(|open| open.pending))
    }

    /// A repro's or an opened `.rbxnrec`'s window, whose place is a
    /// throwaway copy.
    pub(super) fn is_read_only_copy(&self) -> bool {
        self.playtests.repro.is_some() || self.play.live.local.opened.is_some()
    }

    pub(crate) fn close_place(&mut self, cx: &mut Context<Self>) {
        if self.leave_game(AfterClose::Home, cx) {
            return;
        }
        if self.has_unsaved_changes() {
            self.ask_to_save();
            cx.notify();
        } else {
            self.leave_place(cx);
        }
    }

    /// File › New: a new Baseplate in a window of its own, replacing this
    /// one once any unsaved changes are dealt with.
    pub(crate) fn request_new(&mut self, cx: &mut Context<Self>) {
        self.leave_for(AfterClose::New, cx);
    }

    /// File › Open…, with the file already picked.
    pub(super) fn request_open(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.leave_for(AfterClose::Open(path), cx);
    }

    fn leave_for(&mut self, after: AfterClose, cx: &mut Context<Self>) {
        if self.leave_game(after.clone(), cx) {
            return;
        }
        self.after_close = after;
        if self.has_unsaved_changes() {
            self.ask_to_save();
            cx.notify();
        } else {
            self.leave_place(cx);
        }
    }

    /// Restarts the editor on this place, asking first when there are
    /// unsaved changes.
    pub(crate) fn request_restart(&mut self, cx: &mut Context<Self>) {
        // Asked from the Settings window: the question shows in this one,
        // so it comes to the front instead of opening behind Settings.
        let handle = self.window_handle;
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, _| window.activate_window());
        });
        if self.leave_game(AfterClose::Restart, cx) {
            return;
        }
        if self.has_unsaved_changes() {
            self.after_close = AfterClose::Restart;
            self.ask_to_save();
            cx.notify();
        } else {
            crate::home::untitled::keep(&self.path);
            crate::relaunch(&self.path);
            cx.quit();
        }
    }

    /// Closes the editor window, asking first when there are unsaved
    /// changes; answers whether it may close right now (the window manager's
    /// close asks through `on_window_should_close`).
    pub(crate) fn request_quit(&mut self, cx: &mut Context<Self>) -> bool {
        self.ask_before_leaving(AfterClose::Quit, cx)
    }

    /// [`Shell::request_quit`] for the whole app (Cmd+Q): the same question,
    /// then everything quits rather than this window closing.
    pub(crate) fn request_exit(&mut self, cx: &mut Context<Self>) -> bool {
        self.ask_before_leaving(AfterClose::Exit, cx)
    }

    fn ask_before_leaving(&mut self, after: AfterClose, cx: &mut Context<Self>) -> bool {
        if self.leave_game(after.clone(), cx) {
            return false;
        }
        if !self.has_unsaved_changes() {
            return true;
        }
        self.after_close = after;
        self.ask_to_save();
        cx.notify();
        false
    }

    /// Hands a leave to the game this place belongs to, if any: the whole
    /// window goes, so every place with changes is asked, not just this one.
    fn leave_game(&mut self, after: AfterClose, cx: &mut Context<Self>) -> bool {
        let Some(game) = self.game.as_ref().and_then(WeakEntity::upgrade) else {
            return false;
        };
        cx.defer(move |cx| game.update(cx, |game, cx| game.begin_leave(after, cx)));
        true
    }

    fn ask_to_save(&mut self) {
        self.close_prompt = true;
        crate::activity::info("dialog opened: Save changes?");
    }

    /// Cancel, from its button or Escape; returns whether the prompt was
    /// open. A restart asked from Settings brings Settings back, since the
    /// prompt came forward over it.
    pub(super) fn cancel_close_place(&mut self, cx: &mut App) -> bool {
        if !std::mem::take(&mut self.close_prompt) {
            return false;
        }
        crate::activity::info("dialog closed: Save changes? (Cancel)");
        let restart = std::mem::take(&mut self.after_close) == AfterClose::Restart;
        if let Some(settings) = self.settings_window().filter(|_| restart) {
            cx.defer(move |cx| {
                super::bring_settings_forward(settings, cx);
            });
        }
        true
    }

    fn leave_place(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.close_prompt) {
            crate::activity::info("dialog closed: Save changes? (left the place)");
        }
        self.cancel_command_run();
        // In a game window this place's answer is one of several: the game
        // asks the next place with changes, and leaves once all have answered.
        if let Some(game) = self.game.as_ref().and_then(WeakEntity::upgrade) {
            let after = std::mem::take(&mut self.after_close);
            let me = cx.entity_id();
            cx.defer(move |cx| game.update(cx, |game, cx| game.released(me, after, cx)));
            return;
        }
        let handle = self.window_handle;
        let after = std::mem::take(&mut self.after_close);
        rbx_sim::heap::trim_soon();
        // An untitled place nobody saved goes with its window; a restart
        // reopens it, so that one stays for the next process.
        if after == AfterClose::Restart {
            crate::home::untitled::keep(&self.path);
        } else {
            crate::home::untitled::discard(&self.path);
        }
        match after {
            AfterClose::Restart => {
                crate::relaunch(&self.path);
                cx.quit();
                return;
            }
            AfterClose::Exit => {
                cx.quit();
                return;
            }
            AfterClose::Quit => {
                cx.defer(move |cx| {
                    let _ = handle.update(cx, |_, window, _| window.remove_window());
                });
                return;
            }
            AfterClose::New => match super::open_place::create_baseplate() {
                Ok(path) => return self.open_other(path, cx),
                Err(err) => return self.warn(t!("misc4-new-failed", error = err), cx),
            },
            AfterClose::Open(path) => return self.open_other(path, cx),
            AfterClose::Home => {}
        }
        // Deferred: opening Home renders it, and this runs inside a `Shell`
        // update (a menu action or a click); removing the window from inside
        // its own handler is refused the same way.
        cx.defer(move |cx| {
            let maximized = handle
                .update(cx, |_, window, _| window.is_maximized())
                .unwrap_or(false);
            crate::open_home_again(maximized, cx);
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        });
    }

    /// Opens `path` in a new editor window, and only once that worked closes
    /// this one; a place that cannot be read leaves this window as it was.
    fn open_other(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let handle = self.window_handle;
        let this = cx.weak_entity();
        // Deferred like Home above: opening renders, and this window cannot
        // be removed from inside its own handler.
        cx.defer(move |cx| match crate::open_place(&path, cx) {
            Ok(()) => {
                let _ = handle.update(cx, |_, window, _| window.remove_window());
            }
            Err(err) => {
                let _ = this.update(cx, |shell, cx| {
                    shell.warn(t!("misc4-open-failed", error = err), cx)
                });
            }
        });
    }

    pub(super) fn close_place_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.close_prompt {
            return None;
        }
        // Covers the window like the veil inside it; holds focus (see
        // `close_focus`).
        Some(
            div()
                .absolute()
                .inset_0()
                .track_focus(&self.close_focus)
                .child(ui::dialog(
                    440.,
                    ui::dialog_glyph("triangle-alert", ui::accent(), ui::wash()),
                    match self.after_close {
                        AfterClose::Restart => {
                            t!("misc4-close-title-restart", title = self.title)
                        }
                        AfterClose::New | AfterClose::Open(_) => {
                            t!("misc4-close-title-open", title = self.title)
                        }
                        _ => t!("misc4-close-title", title = self.title),
                    },
                    match self.after_close {
                        AfterClose::Restart => t!("misc4-close-body-restart"),
                        AfterClose::New | AfterClose::Open(_) => t!("misc4-close-body-open"),
                        _ => t!("misc4-close-body"),
                    }
                    .to_string(),
                    None,
                    vec![
                        ui::button(
                            "close-place-discard",
                            t!("misc4-close-discard"),
                            Weight::Ghost,
                            false,
                        )
                        .on_click(cx.listener(|shell, _, _, cx| {
                            // Nothing to recover from a choice to discard:
                            // drops this session's recovery copy as a save
                            // would.
                            shell.saved();
                            shell.leave_place(cx);
                        }))
                        .into_any_element(),
                        ui::button(
                            "close-place-cancel",
                            t!("misc4-cancel"),
                            Weight::Secondary,
                            false,
                        )
                        .on_click(cx.listener(|shell, _, _, cx| {
                            shell.cancel_close_place(cx);
                            cx.notify();
                        }))
                        .into_any_element(),
                        ui::button("close-place-save", t!("misc4-save"), Weight::Primary, false)
                            .on_click(cx.listener(|shell, _, _, cx| {
                                shell.save(cx);
                                // A failed save is in the Output dock; the prompt
                                // stays so the work is not lost.
                                if !shell.has_unsaved_changes() {
                                    shell.leave_place(cx);
                                }
                            }))
                            .into_any_element(),
                    ],
                ))
                .into_any_element(),
        )
    }
}
