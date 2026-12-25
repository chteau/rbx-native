//! What a model collides as, worked out beside the window: seconds for a
//! detailed one, which used to hold the editor up on every edit. Until it's
//! there the model collides as its hull.

use gpui_kit::*;
use rbx_dom::Ref;

use super::Shell;
use crate::modeling::{self as keep, Model};

impl Shell {
    pub(super) fn settle_model(&mut self, r: Ref, model: &Model, cx: &mut Context<Self>) {
        let Some(text) = keep::text_of(&self.dom, r) else {
            return;
        };
        let (corners, pieces) = (model.corners.clone(), model.pieces.clone());
        let work = cx
            .background_executor()
            .spawn(async move { keep::collision(&corners, &pieces) });
        let task = cx.spawn(async move |shell, cx| {
            let collision = work.await;
            let _ = shell.update(cx, |shell, cx| {
                shell.modeling.settling.remove(&r);
                // A running game's tree is not the place's.
                if shell.live_shown() || shell.local_run_shown() {
                    return;
                }
                if keep::settle(&mut shell.dom, &shell.database, r, &text, collision) {
                    // No undo step of its own: it belongs to the edit that
                    // made the shape.
                    let changes = shell.dom.take_changes();
                    shell.reflect_changes(&changes, cx);
                }
            });
        });
        // A newer shape drops the one still being worked out.
        self.modeling.settling.insert(r, task);
    }

    /// The shown model's, after a drag.
    pub(super) fn settle_shown(&mut self, cx: &mut Context<Self>) {
        if let Some(r) = self.modeling.target {
            let model = std::mem::take(&mut self.modeling.model);
            self.settle_model(r, &model, cx);
            self.modeling.model = model;
        }
    }
}
