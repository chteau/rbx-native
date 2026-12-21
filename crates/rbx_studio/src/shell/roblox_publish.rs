//! File › Save to Roblox / Publish to Roblox: uploads the open place as a new
//! version of a Roblox place through `rbx_cloud::Client::publish_place`.
//! Roblox's `versionType=Saved` saves the version without publishing it;
//! `Published` saves it and publishes it (`creator-docs`,
//! `reference/cloud/universes-api/v1.json`).
//!
//! The place comes from the game picker, Home's My Games reopened over the
//! editor (`launcher::open_game_picker`), with its listing, cache, owner
//! dropdown and add-by-link, and is remembered as the file's link
//! (`home::Link`, recorded through `home::remember` like a place opened from
//! Home), so a place downloaded from Roblox needs no picking at all.
//!
//! Every upload is confirmed first, in a dialog naming the experience and
//! place and saying what the mode does: an overwrite on Roblox can't be
//! undone from here. Every outcome is a row in the Output dock and the
//! Command Bar's label, like a local save; a failure also opens a dialog
//! with Roblox's answer, because a publish the user believes went through
//! is the costly mistake.
//!
//! Roblox's API doesn't update every class (unions, SurfaceAppearance,
//! wraps, Editable*; see [`NOT_UPDATED_BY_PUBLISH`]), so a successful upload
//! of a place holding any adds a warning row naming them.
//!
//! `RBX_STUDIO_PUBLISH_MOCK=ok|<HTTP status>|network` answers the upload
//! with a canned result instead of the network, and
//! `RBX_STUDIO_ROBLOX=link|save|publish|publish-new|history` runs that File menu
//! command at open, for scripted captures.
//!
//! File › Publish as New Experience… opens the same picker on its New
//! experience form: Roblox makes a private experience (see
//! `rbx_cloud::create_experience`), the file is linked to its start place
//! like any pick, and the publish is confirmed as usual. Cancelling the
//! form leaves the picker, so an existing game can be picked instead.
//!
//! File › Version History… lists the linked place's versions and restores
//! one through this same upload; see `history`.

use gpui_kit::component::Root;
use gpui_kit::*;
use rbx_cloud::{Experience, PublishMode};

use crate::command_bar::Feedback;
use crate::home;

use super::Shell;

mod dialog;
mod history;
mod new_experience;
mod place;
mod upload;
mod view;

pub(super) use dialog::{Dialog, Failure};
pub(super) use place::upload_file;
use place::{after_pick, confirm, confirmed, link, past_check, pick_landed};
use upload::{not_updated, outcome, upload, verb};

const MOCK_VARIABLE: &str = "RBX_STUDIO_PUBLISH_MOCK";
pub(super) const OPEN_VARIABLE: &str = "RBX_STUDIO_ROBLOX";

/// The Output dock's `source` for every row this module pushes.
const SOURCE: &str = "Roblox";

/// The Roblox place a file publishes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Target {
    universe_id: u64,
    place_id: u64,
}

impl Target {
    /// A picked game's starting place, or the place it was added by.
    fn of(experience: &Experience) -> Self {
        Target {
            universe_id: experience.universe_id,
            place_id: experience.root_place_id,
        }
    }

    fn of_created(created: rbx_cloud::CreatedExperience) -> Self {
        Target {
            universe_id: created.universe_id,
            place_id: created.root_place_id,
        }
    }
}

/// The game picker that is open, and the upload it was opened for (`None`
/// when the user only relinks). A pick carries the token of the picker it
/// came from and counts only while that picker is still this one, see
/// [`pick_landed`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Picking {
    token: u64,
    then: Option<PublishMode>,
}

pub(super) struct RobloxPublish {
    pub(super) dialog: Option<Dialog>,
    /// The confirmation's, so Enter and Escape reach it and not whatever
    /// had the keyboard; handed over on the next frame, where a `Window` is
    /// at hand.
    focus: FocusHandle,
    focus_pending: bool,
    /// An upload is in flight; a second one is refused until it answers.
    busy: bool,
    picking: Option<Picking>,
    /// The last picker token handed out.
    picks: u64,
    picker: Option<WindowHandle<Root>>,
    /// Bumped when the file is linked or one of its uploads lands, so
    /// Version History knows to re-read the link and the list.
    pub(super) changes: u64,
    /// Bumped as each upload answers, with that answer: what a game's
    /// Publish All reports per place.
    pub(super) outcomes: u64,
    pub(super) last_outcome: Option<Feedback>,
}

impl RobloxPublish {
    pub(super) fn new(cx: &mut Context<Shell>) -> Self {
        RobloxPublish {
            dialog: None,
            focus: cx.focus_handle(),
            focus_pending: false,
            busy: false,
            picking: None,
            picks: 0,
            picker: None,
            changes: 0,
            outcomes: 0,
            last_outcome: None,
        }
    }
}

impl Shell {
    /// The two File menu commands. An unlinked file picks its game first
    /// and then asks to confirm `mode`.
    pub(crate) fn upload_to_roblox(&mut self, mode: PublishMode, cx: &mut Context<Self>) {
        if self.offline_refuses(t!("robloxpublish-publishing"), cx) {
            return;
        }
        match home::link_of(&self.path) {
            Some(link) => {
                let target = Target {
                    universe_id: link.universe_id,
                    place_id: link.place_id,
                };
                self.ask_to_upload(confirm(mode, target, link.name), cx);
            }
            None => self.open_roblox_link(Some(mode), cx),
        }
    }

    /// Publish All's upload of this place to its link, without the
    /// confirmation (Publish All asked once for every place).
    pub(super) fn publish_linked(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        let link = home::link_of(&self.path).ok_or(t!("robloxpublish-not-linked"))?;
        if self.roblox.busy {
            return Err(t!("robloxpublish-upload-in-progress").into());
        }
        let target = Target {
            universe_id: link.universe_id,
            place_id: link.place_id,
        };
        self.start_upload(target, PublishMode::Published, cx);
        Ok(())
    }

    /// File › Link to Roblox Place…, the first step of an unlinked upload,
    /// and a failed upload's "Change place…": brings the game picker
    /// forward, opening it if it isn't.
    pub(crate) fn open_roblox_link(&mut self, then: Option<PublishMode>, cx: &mut Context<Self>) {
        self.open_game_picker(then, false, cx);
    }

    /// File › Publish as New Experience…: the picker on its New experience
    /// form, then the publish confirmation for the new place. Signed out,
    /// says so instead: only the web sign-in can create an experience.
    pub(crate) fn publish_as_new_experience(&mut self, cx: &mut Context<Self>) {
        if self.roblox_session().is_none() {
            if self.offline_refuses(t!("robloxpublish-new-command"), cx) {
                return;
            }
            let feedback = Feedback::Error(t!("robloxpublish-new-signed-out").into());
            self.output.push(SOURCE, feedback.clone());
            self.command_bar.set_feedback(feedback);
            cx.notify();
            return;
        }
        self.open_game_picker(Some(PublishMode::Published), true, cx);
    }

    fn open_game_picker(
        &mut self,
        then: Option<PublishMode>,
        start_new: bool,
        cx: &mut Context<Self>,
    ) {
        let command = if start_new {
            t!("robloxpublish-new-command")
        } else {
            t!("robloxpublish-link-command")
        };
        if self.offline_refuses(command, cx) {
            return;
        }
        self.roblox.dialog = None;
        if let (Some(picking), Some(window)) = (&mut self.roblox.picking, self.roblox.picker) {
            // A picker already open on My Games can't be switched to its
            // form from here; a fresh one replaces it.
            let reused = if start_new {
                let _ = window.update(cx, |_, window, _| window.remove_window());
                false
            } else {
                window
                    .update(cx, |_, window, _| window.activate_window())
                    .is_ok()
            };
            if reused {
                picking.then = then;
                return;
            }
        }
        self.roblox.picks += 1;
        let token = self.roblox.picks;
        self.roblox.picking = Some(Picking { token, then });
        cx.notify();
        let shell = cx.entity().downgrade();
        // Deferred: not from inside this update, which may be a render's.
        cx.defer(move |cx| {
            let on_pick = {
                let shell = shell.clone();
                move |experience: Experience, note: Option<String>, cx: &mut App| {
                    let _ = shell.update(cx, |shell, cx| shell.picked(token, experience, note, cx));
                }
            };
            let opened =
                crate::launcher::open_game_picker(on_pick, Some(shell.clone()), start_new, cx);
            let _ = shell.update(cx, |shell, _| shell.roblox.picker = opened);
        });
    }

    /// `RBX_STUDIO_ROBLOX`; see the module doc.
    pub(super) fn apply_debug_roblox(&mut self, cx: &mut Context<Self>) {
        match std::env::var(OPEN_VARIABLE).as_deref() {
            Ok("link") => self.open_roblox_link(None, cx),
            Ok("save") => self.upload_to_roblox(PublishMode::Saved, cx),
            Ok("publish") => self.upload_to_roblox(PublishMode::Published, cx),
            Ok("publish-new") => self.publish_as_new_experience(cx),
            Ok("history") => self.open_version_history(cx),
            Ok("game-settings") => self.open_game_settings(cx),
            Ok("datastores") => self.open_data_stores(cx),
            Ok("update-planning") => self.open_update_planning(cx),
            _ => {}
        }
    }

    /// Escape's half of the dialogs; returns whether one was open.
    pub(super) fn close_roblox_dialog(&mut self) -> bool {
        self.roblox.dialog.take().is_some()
    }

    /// Runs from render, where a `Window` is at hand; see [`RobloxPublish::focus`].
    pub(super) fn focus_roblox_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.roblox.focus_pending) {
            self.roblox.focus.focus(window, cx);
        }
    }

    /// The game picker's answer: links the file, then asks to confirm the
    /// upload the picker was opened for, a pick never uploads by itself.
    /// `note` is the picker's warning about it, shown in Output.
    fn picked(
        &mut self,
        token: u64,
        experience: Experience,
        note: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(then) = pick_landed(&mut self.roblox.picking, token) else {
            return;
        };
        if let Some((target, name)) = self.link_picked(experience, note, cx) {
            if let Some(dialog) = after_pick(then, target, name) {
                self.ask_to_upload(dialog, cx);
            }
        }
        cx.notify();
    }

    /// Links the file to `experience`'s place, retitles the window and says
    /// so in Output, with `note` as a warning; the place linked and the
    /// name it was linked under, or `None` when the link couldn't be stored
    /// (also said in Output).
    fn link_picked(
        &mut self,
        mut experience: Experience,
        note: Option<String>,
        cx: &mut Context<Self>,
    ) -> Option<(Target, String)> {
        let target = Target::of(&experience);
        // Linking to the Play sandbox reads back the name Play gave it while
        // testing; the place keeps its own name, not "x (Play)".
        if self
            .play
            .sandbox
            .is_some_and(|sandbox| sandbox.place_id == target.place_id)
        {
            experience.name =
                super::play::copy_name::unmark(&self.play.copy_name, &experience.name).to_owned();
        }
        if let Err(message) = link(&self.path, target, Some(experience.name.clone())) {
            let feedback = Feedback::Error(t!(
                "robloxpublish-link-failed",
                place = target.place_id,
                message = message
            ));
            self.output.push(SOURCE, feedback.clone());
            self.command_bar.set_feedback(feedback);
            cx.notify();
            return None;
        }
        self.title = experience.name.clone().into();
        self.retitle = true;
        self.roblox.changes += 1;
        self.front_asset_place();
        self.output.push(
            SOURCE,
            Feedback::Output(t!(
                "robloxpublish-linked",
                place = target.place_id,
                name = experience.name
            )),
        );
        if let Some(note) = note {
            self.output.push_warning(&note);
        }
        Some((target, experience.name))
    }

    /// Opens `dialog`, or first the pre-publish check before a
    /// confirmation, unless that place opted out of it.
    fn ask_to_upload(&mut self, dialog: Dialog, cx: &mut Context<Self>) {
        let dialog = match dialog {
            Dialog::Confirm { mode, target, name } if self.prepublish_asks(target.place_id) => {
                Dialog::Check {
                    mode,
                    target,
                    name,
                    dont_ask: false,
                }
            }
            other => other,
        };
        let checking = matches!(dialog, Dialog::Check { .. });
        self.roblox.dialog = Some(dialog);
        self.roblox.focus_pending = true;
        if checking {
            self.check_before_upload(cx);
        }
        cx.notify();
    }

    /// The check's dialog goes on to the confirmation by itself when the
    /// check it waited on found nothing worse than notes.
    pub(super) fn prepublish_landed(&mut self, cx: &mut Context<Self>) {
        let worrying = self
            .prepublish
            .findings
            .iter()
            .any(|finding| finding.severity != rbx_audit::Severity::Low);
        if !worrying {
            self.continue_past_check(cx);
        }
    }

    /// The check's Continue and Skip, and Enter while it is open.
    pub(super) fn continue_past_check(&mut self, cx: &mut Context<Self>) {
        if let Some(stop_asking) = past_check(&mut self.roblox.dialog) {
            if let Some(place) = stop_asking {
                self.set_prepublish_asks(place, false, cx);
            }
            self.roblox.focus_pending = true;
            cx.notify();
        }
    }

    /// The check's Review: the findings in the dock, the upload dropped.
    pub(super) fn review_prepublish(&mut self, cx: &mut Context<Self>) {
        self.roblox.dialog = None;
        self.set_panel_open(super::layout::Panel::PrePublish, true, cx);
        cx.notify();
    }

    pub(super) fn toggle_prepublish_dont_ask(&mut self, cx: &mut Context<Self>) {
        if let Some(Dialog::Check { dont_ask, .. }) = &mut self.roblox.dialog {
            *dont_ask = !*dont_ask;
            cx.notify();
        }
    }

    /// The confirmation's Save/Publish button, and Enter while it is open.
    pub(super) fn confirm_roblox_upload(&mut self, cx: &mut Context<Self>) {
        if matches!(self.roblox.dialog, Some(Dialog::Check { .. })) {
            return self.continue_past_check(cx);
        }
        if let Some((target, mode)) = confirmed(&mut self.roblox.dialog) {
            self.start_upload(target, mode, cx);
        }
    }

    /// Whether uploads leave out layers and notes; see `crate::strip`.
    pub(in crate::shell) fn strip_on_publish(&self) -> bool {
        self.strip_on_publish
    }

    pub(in crate::shell) fn set_strip_on_publish(&mut self, on: bool, cx: &mut Context<Self>) {
        self.strip_on_publish = on;
        self.save_settings();
        cx.notify();
    }

    pub(super) fn start_upload(
        &mut self,
        target: Target,
        mode: PublishMode,
        cx: &mut Context<Self>,
    ) {
        if self.roblox.busy {
            let message = match mode {
                PublishMode::Saved => {
                    t!("robloxpublish-save-not-started", place = target.place_id)
                }
                PublishMode::Published => {
                    t!("robloxpublish-publish-not-started", place = target.place_id)
                }
            };
            self.output.push(SOURCE, Feedback::Error(message));
            cx.notify();
            return;
        }
        self.roblox.dialog = None;
        let (bytes, warning) = match self.encode_upload(cx) {
            Ok(encoded) => encoded,
            Err(message) => {
                let failed = Err(Failure::before_sending(message));
                return self.finish_upload(target, mode, failed, None, cx);
            }
        };
        self.roblox.busy = true;
        let progress = match mode {
            PublishMode::Saved => t!("robloxpublish-saving", place = target.place_id),
            PublishMode::Published => {
                t!("robloxpublish-publishing-place", place = target.place_id)
            }
        };
        self.command_bar.set_feedback(Feedback::Output(progress));
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { upload(target, &bytes, mode) })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.finish_upload(target, mode, result, warning, cx)
            });
        })
        .detach();
    }

    /// The place as an upload sends it, and the warning about classes the
    /// upload leaves alone.
    fn encode_upload(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Result<(Vec<u8>, Option<String>), String> {
        // What is on screen, not what the DOM held when typing last paused.
        self.flush_script_edits(cx);
        self.share_on_publish(cx);
        let bytes = if self.strip_on_publish {
            self.format.encode(&crate::strip::stripped(&self.dom))
        } else {
            self.format.encode(&self.dom)
        }?;
        // Checked on the tree that was encoded: edits made while a slow
        // upload runs aren't in it.
        Ok((bytes, not_updated(&self.dom)))
    }

    fn finish_upload(
        &mut self,
        target: Target,
        mode: PublishMode,
        result: Result<u64, Failure>,
        warning: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.roblox.busy = false;
        let feedback = outcome(target, mode, &result);
        self.roblox.outcomes += 1;
        self.roblox.last_outcome = Some(feedback.clone());
        self.output.push(SOURCE, feedback.clone());
        self.command_bar.set_feedback(feedback);
        if let Some(warning) = warning.filter(|_| result.is_ok()) {
            self.output.push(SOURCE, Feedback::Warning(warning));
        }
        self.roblox.changes += u64::from(result.is_ok());
        if result.is_ok() {
            self.front_asset_place();
        }
        if let Err(failure) = result {
            self.roblox.dialog = Some(Dialog::Failed {
                mode,
                target,
                failure,
            });
        }
        cx.notify();
    }
}

#[cfg(test)]
#[path = "roblox_publish/tests.rs"]
mod tests;
