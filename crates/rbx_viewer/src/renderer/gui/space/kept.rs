//! Bakes a rebuild keeps. A rebuild follows any edit to any GUI, and a game
//! whose name tags count something changes one canvas a step while every
//! other one paints exactly what it painted before: a canvas laid out to
//! the same elements, at the same sizes, against the same images, keeps the
//! texture it was baked into.

use std::collections::HashMap;
use std::sync::Arc;

use rbx_dom::Ref;

use super::{Canvas, Sizes};
use crate::scene::GuiElement;

/// What one canvas was baked from.
#[derive(PartialEq)]
pub(super) struct Baked {
    /// The canvas it was baked for, the first of those sharing it.
    pub(super) canvas: Ref,
    pub(super) elements: Arc<[GuiElement]>,
    pub(super) sizes: Sizes,
    /// The image atlas as it stood, see `Atlas::generation`: an image that
    /// lands after the bake draws in none of it.
    pub(super) images: (usize, usize),
}

impl Baked {
    /// Whether a later rebuild may keep it: a `ViewportFrame` draws a world
    /// the elements do not describe.
    fn keepable(&self) -> bool {
        self.elements
            .iter()
            .all(|element| element.viewport.is_none())
    }
}

/// The last rebuild's bakes, by the canvas they were baked for.
#[derive(Default)]
pub(super) struct Kept(HashMap<Ref, (Baked, Canvas)>);

impl Kept {
    pub(super) fn new(bakes: impl Iterator<Item = (Baked, Canvas)>) -> Kept {
        Kept(
            bakes
                .filter(|(baked, _)| baked.keepable())
                .map(|(baked, canvas)| (baked.canvas, (baked, canvas)))
                .collect(),
        )
    }

    /// The bake of exactly `baked`, if the last rebuild made it.
    pub(super) fn take(&mut self, baked: &Baked) -> Option<Canvas> {
        let (was, canvas) = self.0.remove(&baked.canvas)?;
        (was == *baked).then_some(canvas)
    }
}
