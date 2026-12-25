//! What an assistant does with `edit_animation`, on the editor's side:
//! which rig and animation it means, and saving one as a step of the
//! place's own undo.

use gpui_kit::Context;
use rbx_animation::motion::Motion;
use rbx_animation::{Clip, Rig};
use rbx_dom::Ref;

use super::Shell;
use crate::anim_editor::motion;
use crate::shell::chrome::Document;

impl Shell {
    /// The rig the editor shows, and the animation open in it.
    pub(in crate::shell) fn shown_rig(&self) -> Option<(Ref, String)> {
        let bound = self.anim.bound.as_ref()?;
        self.dom.get(bound.model)?;
        Some((bound.model, self.anim.editor.clip.name.clone()))
    }

    /// Saves `clip` for the rig, with what a game plays it by if `playable`,
    /// and shows it in the editor when that is up. Answers where each went.
    pub(in crate::shell) fn save_motion(
        &mut self,
        model: Ref,
        rig: &Rig,
        clip: &Clip,
        from: &Motion,
        playable: bool,
        cx: &mut Context<Self>,
    ) -> Result<(Ref, Option<Ref>), String> {
        if self.live_shown() || self.local_run_shown() {
            return Err("a game is running: stop it first, what it holds is thrown away".into());
        }
        self.unpose_rig(cx);
        let before = self.history_snapshot();
        let saved = motion::save(&mut self.dom, model, rig, clip, from);
        let copy = playable.then(|| motion::playable(&mut self.dom, model, rig, clip));
        self.push_history_snapshot(before);
        let changes = self.dom.take_changes();
        self.sync_explorer(&changes, cx);
        self.reflect_changes(&changes, cx);
        self.record_history_change(changes);
        // Never over what somebody is in the middle of by hand.
        if self.document == Document::Animation && !self.anim.editor.dirty {
            let frame = self.anim.bound.as_ref().map(|b| b.model) != Some(model);
            self.bind_rig_framed(model, frame, cx);
            self.load_animation(saved);
        }
        cx.notify();
        Ok((saved, copy))
    }
}
