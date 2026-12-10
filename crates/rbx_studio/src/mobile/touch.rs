//! The touch gestures GPUI can't recognize on its own (it follows one finger
//! at a time), as the Android host hands them over, and what each does in
//! the editor:
//!
//! - two fingers dragging pan the camera (the pinch between them still
//!   zooms, through GPUI's own `PinchEvent`);
//! - a two-finger tap undoes, a three-finger tap redoes;
//! - a tap selects the part under it, and tapping it again climbs to the
//!   model around it, then the one around that.
//!
//! The host runs on the Java UI thread; [`gesture`] queues each one for the
//! editor's own thread, where [`install`]'s task hands it to the editor on
//! screen.

use std::sync::OnceLock;

use futures::channel::mpsc::{unbounded, UnboundedSender};
use futures::StreamExt as _;
use gpui_kit::App;
use rbx_dom::{Ref, WeakDom};

/// A gesture the host recognized. Positions and distances are in the
/// surface's physical pixels; the editor divides by the window's scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Gesture {
    /// Two fingers moved together this far; `phase` 0 starts the pan, 1
    /// ends it, 2 is a step. `x`/`y` is the fingers' midpoint.
    Pan {
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
        phase: u32,
    },
    /// Every finger lifted quickly without travelling: a tap by this many.
    Tap { fingers: u8 },
    /// This many fingers held still (three toggle the performance HUD).
    LongPress { fingers: u8 },
}

/// What a multi-finger tap does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TapAction {
    Undo,
    Redo,
}

pub(crate) fn tap_action(fingers: u8) -> Option<TapAction> {
    match fingers {
        2 => Some(TapAction::Undo),
        3 => Some(TapAction::Redo),
        _ => None,
    }
}

type Deliver = fn(Gesture, &mut App);

static QUEUE: OnceLock<UnboundedSender<Gesture>> = OnceLock::new();

/// Called by the Android host, from any thread.
pub fn gesture(gesture: Gesture) {
    if let Some(queue) = QUEUE.get() {
        let _ = queue.unbounded_send(gesture);
    }
}

/// Starts the task that hands queued gestures to `deliver` on the UI thread.
pub(crate) fn install(deliver: Deliver, cx: &mut App) {
    let (sender, mut receiver) = unbounded();
    if QUEUE.set(sender).is_err() {
        return;
    }
    cx.spawn(async move |cx| {
        while let Some(gesture) = receiver.next().await {
            cx.update(|cx| deliver(gesture, cx));
        }
    })
    .detach();
}

/// The `Model`s around `part`, nearest first, up to the first service.
pub(crate) fn models_above(dom: &WeakDom, part: Ref) -> Vec<Ref> {
    let mut models = Vec::new();
    let mut at = dom.parent(part);
    while let Some(parent) = at.and_then(|reference| dom.get(reference)) {
        match parent.class() {
            "Model" => models.push(parent.referent()),
            "Workspace" => break,
            _ => {}
        }
        at = dom.parent(parent.referent());
    }
    models
}

/// What a tap on `hit` selects, `current` being the selection: the part
/// itself, or, tapped again, the model one level further out each time,
/// starting over at the part past the outermost. `models` is
/// [`models_above`] of `hit`.
pub(crate) fn tap_target(hit: Ref, current: Option<Ref>, models: &[Ref]) -> Ref {
    let Some(current) = current else {
        return hit;
    };
    if current == hit {
        return models.first().copied().unwrap_or(hit);
    }
    match models.iter().position(|model| *model == current) {
        Some(index) => models.get(index + 1).copied().unwrap_or(hit),
        None => hit,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_fingers_undo_and_three_redo() {
        assert_eq!(tap_action(2), Some(TapAction::Undo));
        assert_eq!(tap_action(3), Some(TapAction::Redo));
        assert_eq!(tap_action(1), None);
        assert_eq!(tap_action(4), None);
    }

    #[test]
    fn tapping_again_climbs_the_models_and_wraps_around() {
        let mut dom = WeakDom::new();
        let game = dom.new_instance("DataModel", "Game", None);
        let workspace = dom.new_instance("Workspace", "Workspace", Some(game));
        let outer = dom.new_instance("Model", "Outer", Some(workspace));
        let folder = dom.new_instance("Folder", "Folder", Some(outer));
        let inner = dom.new_instance("Model", "Inner", Some(folder));
        let part = dom.new_instance("Part", "Part", Some(inner));
        let other = dom.new_instance("Part", "Other", Some(workspace));

        let models = models_above(&dom, part);
        assert_eq!(models, vec![inner, outer]);
        assert!(models_above(&dom, other).is_empty());

        assert_eq!(tap_target(part, None, &models), part);
        assert_eq!(tap_target(part, Some(other), &models), part);
        assert_eq!(tap_target(part, Some(part), &models), inner);
        assert_eq!(tap_target(part, Some(inner), &models), outer);
        assert_eq!(tap_target(part, Some(outer), &models), part);
        // A loose part tapped twice stays selected.
        assert_eq!(tap_target(other, Some(other), &[]), other);
    }
}
