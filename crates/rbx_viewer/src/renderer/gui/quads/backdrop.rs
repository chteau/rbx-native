//! A `UIBlur`'s quad: the element's own shape, filled with the blurred
//! backdrop instead of a texture, and the budget Studio keeps them to.

use std::ops::Range;

use super::super::gradient::Rows;
use super::super::pipeline::{VertexRaw, BACKDROP};
use super::shape::{quad, Paint, Shape, Spin, FILL, UV_WHOLE};
use super::{scissor, Run, Scissor, WHITE};
use crate::scene::{GuiElement, GuiRect, GUI_BLUR_SIGMAS};

/// "We do not support more than 10 active blurs at a time in-game, covering
/// a combined area of up to 1.5x the screen size" (Roblox's own beta notes).
/// Studio's edit view keeps the same budget: of twelve frames each with a
/// `UIBlur`, the two lowest in `ZIndex` draw sharp, and a full-screen blur
/// under one covering half the screen is dropped.
const MAX_BLURS: usize = 10;
const MAX_SCREENS: f32 = 1.5;

/// One `UIBlur` in the paint order: which preset, and the pixels it covers
/// (its shape's bounds, clipped to the target and any `ClipsDescendants`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::renderer::gui) struct Backdrop {
    /// An index into `GUI_BLUR_SIGMAS`.
    pub(in crate::renderer::gui) strength: usize,
    pub(in crate::renderer::gui) region: Scissor,
}

/// The downsampling a preset blurs at, see `super::super::backdrop`.
pub(in crate::renderer::gui) fn factor(strength: usize) -> u32 {
    1 << strength.min(GUI_BLUR_SIGMAS.len() - 1)
}

/// Which of `elements` keep their blur: from the top of the paint order
/// down, each one that still fits the count and the area, its on-screen
/// area being what counts (a frame far larger than the screen still blurs).
pub(super) fn chosen(elements: &[GuiElement], target: (u32, u32)) -> Vec<bool> {
    let screen = target.0 as f32 * target.1 as f32;
    let mut keep = vec![false; elements.len()];
    let (mut count, mut area) = (0, 0.0);
    for (index, element) in elements.iter().enumerate().rev() {
        if count == MAX_BLURS || !element.blur.as_ref().is_some_and(|blur| blur.alpha > 0.0) {
            continue;
        }
        let Some(region) = region(element, target) else {
            continue;
        };
        let covered = region.width as f32 * region.height as f32;
        if area + covered <= MAX_SCREENS * screen {
            keep[index] = true;
            count += 1;
            area += covered;
        }
    }
    keep
}

/// The run that blurs what lies under `element` and fills its shape with
/// it, tinted by `Color` and faded by `Transparency`, ahead of anything the
/// element paints itself: Studio draws an opaque `UIShadow` right over its
/// parent's blur.
pub(super) fn emit(
    element: &GuiElement,
    (shape, spin): (&Shape, &Spin),
    target: (u32, u32),
    rows: &mut Rows,
    vertices: &mut Vec<VertexRaw>,
    runs: &mut Vec<Run>,
) {
    let (Some(blur), Some(region)) = (&element.blur, region(element, target)) else {
        return;
    };
    let paint = Paint {
        color: blur.color,
        alpha: blur.alpha,
        band: FILL,
        gradient: blur
            .gradient
            .as_ref()
            .map(|gradient| (rows.row(gradient), gradient)),
    };
    let start = vertices.len();
    quad(&element.rect, UV_WHOLE, &paint, shape, spin, vertices);
    for vertex in &mut vertices[start..] {
        vertex.mode |= BACKDROP;
        vertex.uv = [factor(blur.strength) as f32, 0.0];
    }
    let range: Range<u32> = start as u32..vertices.len() as u32;
    runs.push(Run {
        texture: WHITE,
        scissor: element.clip.and_then(|clip| scissor(&clip, target)),
        range,
        particles: None,
        backdrop: Some(Backdrop {
            strength: blur.strength,
            region,
        }),
    });
}

/// The whole pixels `element`'s shape can touch, turned with its
/// `Rotation`, inside the target and its clip; `None` where that is nothing.
fn region(element: &GuiElement, target: (u32, u32)) -> Option<Scissor> {
    let rect = &element.rect;
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return None;
    }
    let spin = Spin::new(element.rotation, super::center(rect));
    let corners = [
        [rect.x, rect.y],
        [rect.x + rect.width, rect.y],
        [rect.x, rect.y + rect.height],
        [rect.x + rect.width, rect.y + rect.height],
    ]
    .map(|corner| spin.apply(corner));
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for [x, y] in corners {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    let bounds = GuiRect {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    };
    let bounds = match element.clip {
        Some(clip) => clip.intersect(&bounds),
        None => bounds,
    };
    scissor(&bounds, target)
}

#[cfg(test)]
mod tests;
