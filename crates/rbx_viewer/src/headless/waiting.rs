//! Parts a running game streams in, put into the picture over a few frames.
//!
//! A stretch of map comes in one step of the game, thousands of parts at
//! once, and drawing them all in the frame that follows holds it up. So a
//! host that draws a game gives each frame a moment to take changes in, and
//! what is new past that moment waits here for the next ones. What is
//! already shown never waits, nor does a character or what the camera
//! carries, and one taken out while it waits is never drawn.

use std::collections::VecDeque;

use rbx_dom::{Change, Ref, WeakDom};

use super::Headless;
use crate::changes::{fold, Applied};
use crate::hash::FastSet;
use web_time::Instant;

#[derive(Default)]
pub(super) struct Waiting {
    /// As they came. One taken out since is still listed, and skipped.
    order: VecDeque<Ref>,
    parts: FastSet<Ref>,
    /// Canvases planned while something waited: one can hang off a part
    /// that wasn't there, and is planned again once all of them are.
    canvases: FastSet<Ref>,
    /// Something waited, and what may hang off it was not planned again yet.
    unsettled: bool,
}

impl Waiting {
    pub(super) fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    pub(super) fn len(&self) -> usize {
        self.parts.len()
    }

    pub(super) fn holds(&self, part: Ref) -> bool {
        self.parts.contains(&part)
    }

    pub(super) fn add(&mut self, part: Ref) {
        self.unsettled = true;
        if self.parts.insert(part) {
            self.order.push_back(part);
        }
    }

    pub(super) fn take_out(&mut self, part: Ref) {
        self.parts.remove(&part);
    }

    pub(super) fn next(&mut self) -> Option<Ref> {
        while let Some(part) = self.order.pop_front() {
            if self.parts.remove(&part) {
                return Some(part);
            }
        }
        None
    }

    pub(super) fn note_canvas(&mut self, canvas: Ref) {
        self.canvases.insert(canvas);
    }

    /// Whether nothing waits and nothing is left to do about what did.
    pub(super) fn is_settled(&self) -> bool {
        self.is_empty() && !self.unsettled
    }

    /// The canvases to plan again, once nothing waits any more.
    pub(super) fn settle(&mut self) -> FastSet<Ref> {
        self.unsettled = false;
        self.order.clear();
        std::mem::take(&mut self.canvases)
    }
}

impl Headless {
    /// [`Headless::apply_changes`] for a game on screen: once `until` has
    /// passed, new parts wait for [`Headless::put_in_waiting`]. Everything
    /// else in `changes` is drawn right away.
    ///
    /// Any other way to bring the picture up to date, `apply_changes` and a
    /// reload among them, puts in all that waits.
    pub fn apply_changes_until(
        &mut self,
        dom: &WeakDom,
        changes: &[Change],
        until: Instant,
    ) -> Result<Applied, String> {
        self.playing = true;
        let touched = fold(changes);
        let ran = self.patcher(dom, Some(until)).run(&touched);
        self.patched(dom, ran)
    }

    /// Puts in the parts that wait, first come first served, until `until`
    /// and at least one. Whether there were any.
    pub fn put_in_waiting(&mut self, dom: &WeakDom, until: Instant) -> Result<bool, String> {
        if self.waiting.is_settled() {
            return Ok(false);
        }
        let mut patcher = self.patcher(dom, Some(until));
        let ran = patcher.put_in(true).and_then(|()| patcher.finish());
        self.patched(dom, ran)?;
        Ok(true)
    }

    /// How many parts wait to be put into the picture.
    pub fn parts_waiting(&self) -> usize {
        self.waiting.len()
    }
}
