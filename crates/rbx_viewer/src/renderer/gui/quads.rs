//! Turns the resolved rectangles of `crate::scene::gui` into vertices and the
//! draw runs they are issued in, for a target of any pixel size: the screen
//! for a `ScreenGui`, an offscreen canvas for a `BillboardGui`/`SurfaceGui`.
//!
//! Runs are merged only between *consecutive* elements sharing a texture and a
//! scissor: the pass is a painter's algorithm with no depth buffer, so
//! regrouping by texture the way the ribbon passes do would reorder the paint
//! and is not available here.

mod backdrop;
mod text;

use std::collections::HashMap;
use std::ops::Range;

use rbx_assets::AssetRef;

use super::atlas::Slot;
use super::gradient::Rows;
use super::pipeline::VertexRaw;
use super::text::Typesetter;
use crate::scene::{gui_image_placeholder, GuiElement, GuiParticles, GuiRect};

mod image;
mod shape;

pub(super) use backdrop::{factor as backdrop_factor, Backdrop};
use shape::{center, grown, outline, quad, Paint, Shape, Spin, FILL, UV_WHOLE};

/// The slot every untextured rectangle, a background, a border, samples: a
/// single white texel, so one pipeline covers both.
pub(super) const WHITE: usize = 0;

/// A scissor rectangle in the integer pixels `wgpu` wants, y down from the
/// target's top-left corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Scissor {
    pub(super) x: u32,
    pub(super) y: u32,
    pub(super) width: u32,
    pub(super) height: u32,
}

/// One contiguous slice of the vertex buffer sharing a texture and a scissor,
/// or, with `particles`, the place in the paint order one
/// `ParticleEmitter2D`'s particles are drawn at, from a buffer of their own
/// rebuilt every frame (see `super::particles`); its `range` is then empty.
/// With `backdrop`, the range is a `UIBlur`'s quad, drawn over a blurred
/// copy of everything painted before it (see `super::backdrop`).
pub(super) struct Run {
    pub(super) texture: usize,
    pub(super) scissor: Option<Scissor>,
    pub(super) range: Range<u32>,
    pub(super) particles: Option<Box<GuiParticles>>,
    pub(super) backdrop: Option<Backdrop>,
}

/// Every rectangle of every element, in paint order, and the gradient ramps
/// their vertices refer to by row.
pub(super) fn build(
    elements: &[GuiElement],
    textures: &HashMap<AssetRef, Slot>,
    target: (u32, u32),
    fonts: &mut Typesetter,
) -> (Vec<VertexRaw>, Vec<Run>, Rows) {
    loop {
        let generation = fonts.atlas.generation();
        let built = build_once(elements, textures, target, fonts);
        // The glyph atlas grew part-way through and every UV handed out
        // before that names the old packing: once more over the same
        // elements, every glyph now cached. Growth is bounded, so this ends.
        if fonts.atlas.generation() == generation {
            return built;
        }
    }
}

fn build_once(
    elements: &[GuiElement],
    textures: &HashMap<AssetRef, Slot>,
    target: (u32, u32),
    fonts: &mut Typesetter,
) -> (Vec<VertexRaw>, Vec<Run>, Rows) {
    let mut vertices = Vec::new();
    let mut runs: Vec<Run> = Vec::new();
    let mut rows = Rows::default();
    let blurs = backdrop::chosen(elements, target);

    for (element, blurred) in elements.iter().zip(blurs) {
        let scissor = match &element.clip {
            Some(clip) => match scissor(clip, target) {
                Some(scissor) => Some(scissor),
                // Clipped away to nothing: `wgpu` rejects a zero-sized scissor
                // anyway, and there would be nothing to see through it.
                None => continue,
            },
            None => None,
        };
        if element.rect.width <= 0.0 || element.rect.height <= 0.0 {
            // Nothing of its own to paint, but a `Point` emitter still has a
            // centre to emit from.
            particles(element, target, &mut runs);
            continue;
        }

        let spin = Spin::new(element.rotation, center(&element.rect));
        let fill = Shape::fill_of(element);
        let gradient = element
            .gradient
            .as_ref()
            .map(|gradient| (rows.row(gradient), gradient));

        if blurred {
            let shape = (&fill, &spin);
            backdrop::emit(element, shape, target, &mut rows, &mut vertices, &mut runs);
        }

        // Under everything the element draws: the docs put every shadow
        // "below the parent", lowest `ZIndex` first, and turn it with the
        // parent's `Rotation`: about the parent's own centre, so an
        // `Offset` turns with it.
        let start = vertices.len();
        for shadow in &element.shadows {
            if shadow.alpha > 0.0 {
                let paint = Paint {
                    color: shadow.color,
                    alpha: shadow.alpha,
                    band: FILL,
                    gradient: None,
                };
                let shape = Shape::shadow(element, shadow);
                quad(
                    &shape.bounds(),
                    UV_WHOLE,
                    &paint,
                    &shape,
                    &spin,
                    &mut vertices,
                );
            }
        }
        extend(&mut runs, WHITE, scissor, start..vertices.len());

        let start = vertices.len();
        if let Some((group, slot)) = element
            .group
            .and_then(|group| group.texture.map(|slot| (group, slot)))
        {
            // A flattened `CanvasGroup`: its background and whole subtree
            // are already the texture (see `super::group`), drawn once with
            // the group's own tint, and shaped and shaded like any image,
            // which is how a `UICorner`/`UIGradient` under a group "apply
            // to the whole group" (docs).
            let paint = Paint {
                color: group.tint.color,
                alpha: group.tint.alpha,
                band: FILL,
                gradient,
            };
            quad(&element.rect, UV_WHOLE, &paint, &fill, &spin, &mut vertices);
            extend(&mut runs, slot, scissor, start..vertices.len());
        } else if element.background_alpha > 0.0 {
            let paint = Paint {
                color: element.background,
                alpha: element.background_alpha,
                band: FILL,
                gradient,
            };
            quad(&element.rect, UV_WHOLE, &paint, &fill, &spin, &mut vertices);
            // Roblox ties the outline to `BackgroundTransparency`: a frame
            // with no background shows no border either.
            if let Some((width, color)) = element.border {
                let paint = Paint { color, ..paint };
                // The bands are rotated about the element's own centre, same
                // as the background, not each band's own, or a rotated
                // border would fly apart from the box it outlines.
                for side in outline(&inset(&element.rect, element.border_inset), width) {
                    quad(&side, UV_WHOLE, &paint, &fill, &spin, &mut vertices);
                }
            }
            extend(&mut runs, WHITE, scissor, start..vertices.len());
        }

        if let Some(image) = &element.image {
            // Never downloaded, failed, or still on its way: the placeholder
            // Studio gives an image-less label stands in, and where even
            // that has not landed, nothing draws.
            let slot = textures
                .get(&image.asset)
                .or_else(|| textures.get(&gui_image_placeholder()));
            if let Some(slot) = slot {
                if image.alpha > 0.0 {
                    let texture = match image.pixelated {
                        true => slot.nearest,
                        false => slot.linear,
                    };
                    let start = vertices.len();
                    let paint = Paint {
                        color: image.tint,
                        alpha: image.alpha,
                        band: FILL,
                        gradient,
                    };
                    image::build(
                        &element.rect,
                        image,
                        slot.size,
                        &paint,
                        &fill,
                        &spin,
                        &mut vertices,
                    );
                    extend(&mut runs, texture, scissor, start..vertices.len());
                }
            }
        }

        // Over the image, and, unlike the border, independent of the
        // background: the docs give `UIStroke.Transparency` its own life so
        // a box can be "hollow", an outline and nothing else.
        for stroke in &element.strokes {
            if !stroke.on_text && stroke.alpha > 0.0 {
                let start = vertices.len();
                let paint = Paint {
                    color: stroke.color,
                    alpha: stroke.alpha,
                    band: stroke.band,
                    gradient: stroke
                        .gradient
                        .as_ref()
                        .map(|gradient| (rows.row(gradient), gradient)),
                };
                let shape = Shape {
                    join: stroke.join,
                    ..Shape::of(element)
                };
                let rect = grown(&element.rect, stroke.band);
                quad(&rect, UV_WHOLE, &paint, &shape, &spin, &mut vertices);
                extend(&mut runs, WHITE, scissor, start..vertices.len());
            }
        }

        // Last, over the background and the image, as Roblox layers a text
        // object. A `UIStroke` in `ApplyStrokeMode.Contextual` on a text
        // object outlines the glyphs like `TextStrokeColor3` does, at its
        // own `Thickness`.
        if let Some(typeset) = &element.text {
            // `ClipsDescendants` text, or the `TextBox` being typed in,
            // stops at the object's own box. Any other text spills past
            // it, a resting `TextBox`'s text and placeholder included, as
            // the real client draws them (the `text_boxes` fidelity scene).
            let editing = fonts
                .edit
                .as_ref()
                .is_some_and(|edit| edit.referent == element.referent);
            let scissor = match typeset.text.clipped || editing {
                true => {
                    let own = element
                        .clip
                        .map_or(element.rect, |c| c.intersect(&element.rect));
                    match self::scissor(&own, target) {
                        Some(s) => Some(s),
                        None => continue,
                    }
                }
                false => scissor,
            };
            let mut strokes = text::strokes(&typeset.text);
            for stroke in &element.strokes {
                if stroke.on_text && stroke.alpha > 0.0 {
                    strokes.push(text::Stroke {
                        color: stroke.color,
                        alpha: stroke.alpha,
                        // `StrokeSizingMode.ScaledSize`: "if stroke is on
                        // text, thickness is relative to font size".
                        thickness: match stroke.scaled {
                            true => stroke.thickness * typeset.size,
                            false => stroke.thickness,
                        },
                    });
                }
            }
            let paint = Paint {
                color: typeset.text.color,
                alpha: typeset.text.alpha,
                band: FILL,
                gradient,
            };
            text::emit(
                element.referent,
                &typeset.area(&element.rect),
                typeset,
                &strokes,
                (&paint, &Shape::text_of(element), &spin),
                scissor,
                fonts,
                &mut vertices,
                &mut runs,
            );
        }

        // Over everything the element paints, strokes and text included,
        // and under its children, which come later in `elements`.
        particles(element, target, &mut runs);
    }

    (vertices, runs, rows)
}

/// A run for each of `element`'s `ParticleEmitter2D`s, in tree order, so a
/// later sibling emitter's particles land over an earlier one's (measured).
fn particles(element: &GuiElement, target: (u32, u32), runs: &mut Vec<Run>) {
    for emitter in &element.particles {
        let scissor = match &emitter.clip {
            Some(clip) => match scissor(clip, target) {
                Some(scissor) => Some(scissor),
                None => continue,
            },
            None => None,
        };
        runs.push(Run {
            texture: WHITE,
            scissor,
            range: 0..0,
            particles: Some(Box::new(emitter.clone())),
            backdrop: None,
        });
    }
}

/// Appends to the last run where it shares this one's texture and scissor,
/// which is the common case: most elements are a plain background in a row.
fn extend(runs: &mut Vec<Run>, texture: usize, scissor: Option<Scissor>, range: Range<usize>) {
    if range.is_empty() {
        return;
    }
    let range = range.start as u32..range.end as u32;
    match runs.last_mut() {
        Some(last)
            if last.texture == texture
                && last.scissor == scissor
                && last.particles.is_none()
                && last.backdrop.is_none() =>
        {
            last.range.end = range.end;
        }
        _ => runs.push(Run {
            texture,
            scissor,
            range,
            particles: None,
            backdrop: None,
        }),
    }
}

/// The box a border's bands are grown outward from: the element's own rect
/// for `BorderMode.Outline`, pulled in half a width for `Middle` and a full
/// width for `Inset`, so the bands straddle or sit inside the edge instead.
fn inset(rect: &GuiRect, by: f32) -> GuiRect {
    GuiRect {
        x: rect.x + by,
        y: rect.y + by,
        width: (rect.width - 2.0 * by).max(0.0),
        height: (rect.height - 2.0 * by).max(0.0),
    }
}

/// A clip rectangle rounded out to whole pixels and clamped to the target,
/// `None` where nothing of it is left on screen.
///
/// Rounded *outwards* rather than to the nearest pixel: a scissor that cut
/// half a pixel short would leave a visible seam along a clipping frame's own
/// edge, while half a pixel of overdraw is invisible.
fn scissor(clip: &GuiRect, target: (u32, u32)) -> Option<Scissor> {
    let left = clip.x.floor().max(0.0);
    let top = clip.y.floor().max(0.0);
    let right = (clip.x + clip.width).ceil().min(target.0 as f32);
    let bottom = (clip.y + clip.height).ceil().min(target.1 as f32);

    if right <= left || bottom <= top {
        return None;
    }
    Some(Scissor {
        x: left as u32,
        y: top as u32,
        width: (right - left) as u32,
        height: (bottom - top) as u32,
    })
}

#[cfg(test)]
mod tests;
