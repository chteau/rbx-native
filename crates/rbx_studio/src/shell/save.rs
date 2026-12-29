//! Ctrl+S at the window level (see `Render for Shell`, which wires
//! [`Shell::handle_shell_key`] on the outer container rather than on one
//! panel like `shell::keys` does for the Explorer, a save must go through no
//! matter which widget currently holds focus). `handle_shell_key` is also the
//! dispatch point `shell::history` reuses for Ctrl+Z/Ctrl+Y, `shell::group`
//! for Ctrl+G/Ctrl+Shift+G, and `shell::clipboard` for Ctrl+C/V/D, rather
//! than a second `on_key_down`.

use gpui_kit::{Context, Keystroke, Window};

use crate::command_bar::Feedback;
use crate::save::{self, Action};

use super::output::OutputLog;
use super::Shell;

impl Shell {
    /// The window-level `on_key_down` handler: Ctrl+S here, Ctrl+Z/Ctrl+Y
    /// delegated to `shell::history` (see this module's doc comment).
    pub(super) fn handle_shell_key(
        &mut self,
        keystroke: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Every keystroke cancels a bare Alt tap, including this one: Alt+S
        // must not leave a menu open behind it (see `menu_bar::alt_tap`).
        let menu_bar = self.menu_bar.clone();
        menu_bar.update(cx, |bar, cx| {
            bar.interrupt_alt_tap();
            // F10 is the other, explicit way in, and out again. Handled here
            // rather than as a binding because the bar's own key context only
            // covers the bar, and F10 has to work from wherever focus is.
            if crate::shortcuts::pressed(crate::shortcuts::Command::MenuBar, keystroke) {
                bar.toggle_entry(window, cx);
            }
        });
        if crate::shortcuts::pressed(crate::shortcuts::Command::NewPlace, keystroke) {
            self.request_new(cx);
        }
        if crate::shortcuts::pressed(crate::shortcuts::Command::OpenPlace, keystroke) {
            self.open_place_dialog(cx);
        }
        if crate::shortcuts::pressed(crate::shortcuts::Command::FocusPropertiesFilter, keystroke) {
            self.set_panel_open(super::layout::Panel::Properties, true, cx);
            self.filter
                .update(cx, |filter, cx| filter.focus(window, cx));
        }
        if super::view_snap::focus_key(keystroke, &window.context_stack()) {
            self.focus_selection(cx);
        }
        self.handle_test_key(keystroke, cx);
        if crate::shortcuts::pressed(crate::shortcuts::Command::Fullbright, keystroke) {
            self.set_fullbright(!self.fullbright, cx);
        }
        match save::action_for(&keystroke.key, keystroke.modifiers) {
            Some(Action::Save) => self.save(cx),
            Some(Action::SaveAs) => self.export_place(super::Export::Place, cx),
            None => {}
        }
        if let Some(scale) = crate::scale::action_for_keystroke(keystroke) {
            self.set_font_scale(scale.apply(crate::tokens::font_scale()), cx);
        }
        // No keyboard traps: Escape closes whichever menu is open, from
        // anywhere, and this handler sits on the window's own root so it
        // cannot be out of reach of one (WCAG 2.1.2).
        if keystroke.key == "escape"
            && (self.close_roblox_dialog()
                | self.cancel_close_place(cx)
                | self.cancel_live_prompt()
                | self.dismiss_tc_kicked()
                | self.cancel_rig_dialog()
                | self.close_publish_result()
                | self.close_animation_publish()
                | self.close_animation_id_prompt()
                | self.close_save_template()
                | self.close_replace_asset()
                | self.close_upload_local()
                | self.close_toolbar_editor(cx))
        {
            cx.notify();
        }
        // The Rig Builder's default button, for the same reason.
        if keystroke.key == "enter" && self.rig_dialog.is_some() {
            self.confirm_rig_dialog(cx);
        }
        // The upload confirmation's default button; it holds the keyboard
        // while open, so Enter here is never meant for anything else.
        if keystroke.key == "enter" {
            self.confirm_roblox_upload(cx);
        }
        if keystroke.key == "escape" && self.open_menu.take().is_some() {
            cx.notify();
        }
        // The Explorer's own popups are not dropdowns and are not on
        // `open_menu`, so the same key has to reach them separately (see
        // `shell::explorer_edit`).
        if keystroke.key == "escape" && self.close_explorer_popups(window, cx) {
            cx.notify();
        }
        // An armed `Ref` pick is a mode the Explorer and the 3D view are in;
        // Escape leaves it.
        if keystroke.key == "escape" && self.cancel_ref_pick(cx) {
            cx.notify();
        }
        // The same key backs out of a drag in flight, an Explorer row being
        // carried to a new parent, so a drag started by mistake is never
        // committed by letting go of it. With no active drag there is nothing
        // to stop, and a bare Escape does nothing here.
        if keystroke.key == "escape" && cx.stop_active_drag(window) {
            self.end_bar_drag(cx);
            cx.notify();
        }
        self.handle_history_key(keystroke, window, cx);
        self.handle_group_key(keystroke, cx);
        self.handle_solid_modeling_key(keystroke, cx);
        if crate::shortcuts::pressed(crate::shortcuts::Command::MoveToLayer, keystroke) {
            self.assign_selection_to_active_layer(cx);
        }
        self.handle_clipboard_key(keystroke, cx);
    }

    /// Writes the current DOM back to the file it was opened from, in the
    /// format it was opened in. `pub(crate)`: also `menu_bar`'s Save item's
    /// entry point, so a menu click runs the exact same path Ctrl+S does.
    pub(crate) fn save(&mut self, cx: &mut Context<Self>) {
        let _ = self.save_in_place(cx);
    }

    fn save_in_place(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        if self.is_read_only_copy() {
            let message = match self.playtests.repro {
                Some(_) => t!("misc3-repro-read-only"),
                None => t!("localrun3-recording-read-only"),
            };
            self.warn(message.to_owned(), cx);
            return Err(message.to_owned());
        }
        let path = self.path.clone();
        // A new place's first save gives it a home in the places folder.
        if crate::home::untitled::is_untitled(&path) {
            let places =
                crate::home::places_dir().ok_or_else(|| t!("misc3-no-places-dir").to_string())?;
            std::fs::create_dir_all(&places)
                .map_err(|err| format!("{}: {err}", places.display()))?;
            self.save_as(&crate::home::untitled::save_target(&path, &places), cx)?;
            crate::home::untitled::discard(&path);
            return Ok(());
        }
        self.write_to(&path, cx)?;
        self.saved();
        let linked = crate::home::link_of(&path).is_some();
        if let Some(note) = offline_save_note(crate::offline::blocked(), linked) {
            let note = Feedback::Output(note.to_owned());
            self.output.push(crate::i18n::text(SOURCE), note.clone());
            self.command_bar.set_feedback(note);
        }
        Ok(())
    }

    /// MCP's `save_place`: Save, or Save As to `path` (relative to the
    /// place's own folder). The file written, or why nothing was.
    pub(super) fn save_for_mcp(
        &mut self,
        path: Option<&std::path::Path>,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let Some(path) = path else {
            self.save_in_place(cx)?;
            return Ok(format!("Saved {}", self.path.display()));
        };
        let path = match self.path.parent() {
            Some(folder) if path.is_relative() => folder.join(path),
            _ => path.to_path_buf(),
        };
        let place = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                ext.eq_ignore_ascii_case("rbxl") || ext.eq_ignore_ascii_case("rbxlx")
            });
        if !place {
            return Err(format!(
                "{} is not a place file: the path must end in .rbxl or .rbxlx",
                path.display()
            ));
        }
        self.save_as(&path, cx)?;
        Ok(format!("Saved {}", path.display()))
    }

    /// File › Save to File As…: the place written to `path`, which then
    /// becomes the file this session is, as Studio does it: "Save As
    /// switches your current context in Studio. For example, if you save
    /// Place A to file as Place B, your current context in Studio switches
    /// to Place B. Ctrl+S afterward will save back to the file location for
    /// Place B." (DevForum, "Improved Save Experience in Studio!", 2021).
    /// The title, Ctrl+S's target and format, the Recent list and the
    /// folder tags follow; the new file is not linked to a Roblox place
    /// until it is linked itself.
    pub(super) fn save_as(
        &mut self,
        path: &std::path::Path,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let opened = std::mem::replace(&mut self.format, save::Format::of_path(path));
        if let Err(err) = self.write_to(path, cx) {
            self.format = opened;
            return Err(err);
        }
        let previous = std::mem::replace(&mut self.path, path.to_path_buf());
        self.folder_colors.copy_place(&previous, path);
        self.take_local_assets(&previous);
        let _ = self.folder_colors.save();
        self.title = path
            .file_name()
            .map_or_else(
                || path.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            )
            .into();
        self.retitle = true;
        if let Err(err) = crate::home::remember(crate::home::RecentPlace {
            path: dunce::canonicalize(path).unwrap_or(path.to_path_buf()),
            universe_id: None,
            place_id: None,
            name: None,
            opened: None,
        }) {
            self.output
                .push_warning(&t!("misc3-recent-failed", err = err));
        }
        self.saved();
        self.repoint_recovery();
        // A repro's place saved as a file of its own is an ordinary place now.
        if self.playtests.repro.take().is_some() {
            self.playtests_refresh(cx);
        }
        self.play.live.local.opened = None;
        cx.notify();
        Ok(())
    }

    /// `RBX_STUDIO_SAVE_AS=<path>`: documented in `save`'s module doc
    /// comment. Applied once, after `Shell::apply_debug_explorer_action`
    /// already ran (see `Shell::new`), so a script can prove Ctrl+S
    /// round-trips whatever a debug var just mutated, into a scratch path
    /// rather than overwriting the real fixture that was opened.
    pub(super) fn apply_debug_save(&mut self, cx: &mut Context<Self>) {
        if let Ok(scratch) = std::env::var(save::SAVE_AS_VARIABLE) {
            let _ = self.write_to(std::path::Path::new(&scratch), cx);
        }
    }

    /// Serializes `self.dom` in `self.format` and writes it to `path`,
    /// reporting the outcome as a row in the Output dock and through the
    /// Command Bar's own feedback label (see [`record_outcome`]). On failure
    /// the on-disk file at `path` is left exactly as it was (see
    /// `save::save`).
    fn write_to(&mut self, path: &std::path::Path, cx: &mut Context<Self>) -> Result<(), String> {
        // An open script editor's text reaches the DOM on a debounce (see
        // `shell::scripts`); saving must write what is on screen, not what
        // the DOM happened to hold when typing last paused.
        self.flush_script_edits(cx);
        // A rig the Animation Editor is posing is saved at rest; the next
        // frame poses it again. (Not during a live view: the rig is in the
        // stashed place, which is what gets saved.)
        if !self.live_shown() {
            self.unpose_rig(cx);
            // Studio opens a place at `Workspace.CurrentCamera`, and at
            // (0, 20, 20) when there is none. The pose only reaches the DOM
            // once the camera moves (and then throttled), so a place opened
            // with no Camera and saved without flying had none. The view on
            // screen is what a save keeps.
            if let Some(pose) = self.viewport.read(cx).pose() {
                crate::camera::write_pose(&mut self.dom, pose);
            }
        }
        let result = save::save(self.edit_dom(), self.format, path);
        let saved = result.is_ok();
        let feedback = record_outcome(&mut self.output, result.clone(), path);
        // An auto-rigged body not published yet points at meshes only this
        // machine's cache holds; Roblox would show it without them.
        let local = self
            .dom
            .root_refs()
            .iter()
            .any(|&r| crate::shell::rig::has_local_meshes(&self.dom, r));
        if saved && local {
            self.output.push(
                crate::i18n::text(SOURCE),
                Feedback::Warning(t!("misc3-local-meshes").into()),
            );
        }
        self.command_bar.set_feedback(feedback);
        if saved {
            self.rerun_tests_on_save(cx);
        }
        cx.notify();
        result
    }
}

/// Turns a save's result into feedback and logs it in the Output dock.
///
/// The log is not optional: the Command Bar's label is hidden while the dock
/// is open (`Feedback::shown_inline`), so a save that reported only through
/// the label would be invisible, including a failed one, which would leave
/// the user believing the file was written.
fn record_outcome(
    output: &mut OutputLog,
    result: Result<(), String>,
    path: &std::path::Path,
) -> Feedback {
    let feedback = match result {
        Ok(()) => Feedback::Output(t!("misc3-saved", path = path.display())),
        Err(message) => Feedback::Error(message),
    };
    output.push(crate::i18n::text(SOURCE), feedback.clone());
    feedback
}

/// What Ctrl+S adds on a place linked to Roblox while offline. It writes
/// the file on this computer, as it always does here (uploads are File ›
/// Save to Roblox and Publish to Roblox); Studio's Ctrl+S on a cloud place
/// saves to Roblox, so this says the upload didn't happen.
fn offline_save_note(offline: bool, linked: bool) -> Option<&'static str> {
    (offline && linked).then(|| t!("misc3-saved-offline"))
}

/// The `source` a save's row carries, where a Command Bar run's carries the
/// command that was typed.
const SOURCE: &str = key!("misc3-save-source");

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::command_bar::Feedback;
    use crate::shell::output::{ContextFilter, OutputFilter, OutputLog};

    use super::{offline_save_note, record_outcome};

    #[test]
    fn ctrl_s_offline_on_a_linked_place_says_roblox_did_not_get_it() {
        assert!(offline_save_note(true, true).is_some_and(|n| n.contains("Save to Roblox")));
        assert_eq!(offline_save_note(true, false), None);
        assert_eq!(offline_save_note(false, true), None);
    }

    /// The Command Bar hides its own label while the Output dock is open
    /// (`Feedback::shown_inline`), on the premise that every outcome is a row
    /// there. A save is the one caller that reported through the label
    /// alone, so this pins the premise: a failed save has to be findable in
    /// the log, as an error, however the dock is configured.
    #[test]
    fn a_failed_save_is_a_row_in_the_output_log() {
        let mut log = OutputLog::default();

        let feedback = record_outcome(&mut log, Err("disk full".into()), Path::new("place.rbxl"));

        assert!(feedback.is_error());
        let errors: Vec<_> = log
            .filtered(OutputFilter::Errors, ContextFilter::All, "")
            .collect();
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].source(), "Save");
        assert!(!feedback.shown_inline(false), "the label is off by default");
    }

    #[test]
    fn a_successful_save_is_a_row_in_the_output_log() {
        let mut log = OutputLog::default();

        record_outcome(&mut log, Ok(()), Path::new("place.rbxl"));

        let rows: Vec<_> = log
            .filtered(OutputFilter::Output, ContextFilter::All, "place.rbxl")
            .collect();
        assert_eq!(rows.len(), 1, "the row names the file that was written");
    }

    #[test]
    fn the_returned_feedback_is_what_the_command_bar_shows() {
        let mut log = OutputLog::default();
        let feedback = record_outcome(&mut log, Ok(()), Path::new("a.rbxl"));
        assert!(matches!(feedback, Feedback::Output(text) if text == "Saved a.rbxl"));
    }
}
