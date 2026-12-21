//! How big an object comes out before a layout object places it: `Size`,
//! `AutomaticSize` over its children and its text, the size constraints, and
//! a `ScrollingFrame`'s canvas.

use rbx_dom::{Ref, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::arrange::grid_cells;
use super::{child_of, flag, float, is, item, padded, udim, udim2, ui_scale, vec2};
use crate::gui::text::Texts;

pub(super) fn is_text(db: &ReflectionDatabase, dom: &WeakDom, r: Ref) -> bool {
    ["TextLabel", "TextButton", "TextBox"]
        .iter()
        .any(|class| is(db, dom, r, class))
}

/// The `MinTextSize` and `MaxTextSize` of `r`'s `UITextSizeConstraint`.
pub(super) fn text_size_bounds(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    r: Ref,
) -> Option<(f32, f32)> {
    let limit = child_of(dom, db, r, "UITextSizeConstraint")?;
    Some((
        float(dom, db, limit, "MinTextSize"),
        float(dom, db, limit, "MaxTextSize"),
    ))
}

/// A `ScrollingFrame`'s canvas, in its own pixels (`rect` is its box):
/// `CanvasSize` with its scale taken of the frame's parent box, never smaller
/// than the frame, then grown along the `AutomaticCanvasSize` axes to hold
/// the children and the frame's `UIPadding` (Studio: a canvas of 0 on a
/// 200x150 frame is 200x150, `{0, 0}, {2, 0}` is twice the parent's height,
/// and a padded automatic list is its content plus the padding).
pub(super) fn canvas_size(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    r: Ref,
    rect: [f32; 4],
    parent: [f32; 2],
    scale: f32,
    texts: &mut Texts,
) -> [f32; 2] {
    let canvas = udim2(dom, db, r, "CanvasSize");
    let mut size = [
        (parent[0] * canvas[0] + canvas[1]).max(rect[2]),
        (parent[1] * canvas[2] + canvas[3]).max(rect[3]),
    ];
    let auto = automatic(dom, db, r, "AutomaticCanvasSize");
    if auto != [false, false] {
        let need = content_of(dom, db, r, size, size, auto, scale, texts);
        for axis in 0..2 {
            if auto[axis] {
                size[axis] = size[axis].max(need[axis]);
            }
        }
    }
    size
}

/// The axes an `AutomaticSize` property grows.
fn automatic(dom: &WeakDom, db: &ReflectionDatabase, r: Ref, name: &str) -> [bool; 2] {
    match item(dom, db, r, name, "AutomaticSize") {
        "X" => [true, false],
        "Y" => [false, true],
        "XY" => [true, true],
        _ => [false, false],
    }
}

/// `Size` against the parent's content box (`SizeConstraint`), grown by
/// `AutomaticSize`, then the object's `UIAspectRatioConstraint` and
/// `UISizeConstraint`. `scale` is every `UIScale` above `r`.
pub(super) fn size_of(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    r: Ref,
    parent: [f32; 2],
    scale: f32,
    texts: &mut Texts,
) -> [f32; 2] {
    let s = udim2(dom, db, r, "Size");
    let [pw, ph] = match item(dom, db, r, "SizeConstraint", "SizeConstraint") {
        "RelativeXX" => [parent[0], parent[0]],
        "RelativeYY" => [parent[1], parent[1]],
        _ => parent,
    };
    let mut size = [pw * s[0] + s[1], ph * s[2] + s[3]];
    let auto = automatic(dom, db, r, "AutomaticSize");
    let own = ui_scale(dom, db, r);
    if auto != [false, false] {
        let inner = scale * own.unwrap_or(1.0);
        let content = content_of(dom, db, r, size, parent, auto, inner, texts);
        for axis in 0..2 {
            if auto[axis] {
                size[axis] = size[axis].max(content[axis]);
            }
        }
    }
    let size = constrained(dom, db, r, size);
    match own {
        Some(s) => [size[0] * s, size[1] * s],
        None => size,
    }
}

/// What an `AutomaticSize` object's children need along its automatic
/// axes (the renderer's rule, GuiLayout golden): a layout's items measured
/// against the object's parent box there, a grid by its cells; children
/// placed by their own `Position`/`Size` by their offsets only; a text
/// object's own text at least. `scale` is every `UIScale` down to `r`'s
/// children, its own included.
#[allow(clippy::too_many_arguments)]
fn content_of(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    r: Ref,
    size: [f32; 2],
    parent: [f32; 2],
    auto: [bool; 2],
    scale: f32,
    texts: &mut Texts,
) -> [f32; 2] {
    let kids: Vec<Ref> = dom
        .get(r)
        .map(|i| i.children().to_vec())
        .unwrap_or_default()
        .into_iter()
        .filter(|&c| is(db, dom, c, "GuiObject") && flag(dom, db, c, "Visible"))
        .collect();
    let probe = [0, 1].map(|axis| if auto[axis] { parent[axis] } else { size[axis] });
    let padded = padded(dom, db, r, [0.0, 0.0, probe[0], probe[1]]);
    let pads = [probe[0] - padded[2], probe[1] - padded[3]];
    let inner = [padded[2], padded[3]];
    let mut need = [0.0f32; 2];
    if let Some(list) = child_of(dom, db, r, "UIListLayout") {
        let main =
            usize::from(item(dom, db, list, "FillDirection", "FillDirection") != "Horizontal");
        let pad = udim(dom, db, list, "Padding");
        let gap = inner[main] * pad[0] + pad[1];
        for &c in &kids {
            let item = size_of(dom, db, c, inner, scale, texts);
            need[main] += item[main];
            need[1 - main] = need[1 - main].max(item[1 - main]);
        }
        need[main] += gap * kids.len().saturating_sub(1) as f32;
    } else if let Some(grid) = child_of(dom, db, r, "UIGridLayout") {
        need = grid_cells(dom, db, grid, inner, kids.len()).3;
    } else {
        // Measured in a box zero wide along the automatic axes, so a scale
        // counts for nothing there, but a child's own `AutomaticSize` still
        // grows it, and that growth reaches this object too.
        let probe = [0, 1].map(|axis| if auto[axis] { 0.0 } else { inner[axis] });
        for &c in &kids {
            let s = size_of(dom, db, c, probe, scale, texts);
            let p = udim2(dom, db, c, "Position");
            need[0] = need[0].max(p[1] + s[0]);
            need[1] = need[1].max(p[3] + s[1]);
        }
    }
    if is_text(db, dom, r) {
        // The text wraps in the box it starts from, less its padding.
        let area = [0, 1].map(|axis| (size[axis] - pads[axis]).max(0.0));
        let bounds = text_size_bounds(dom, db, r);
        let text = texts.fit(dom, r, area, scale, bounds).bounds;
        need = [0, 1].map(|axis| need[axis].max(text[axis] / scale));
    }
    [need[0] + pads[0], need[1] + pads[1]]
}

/// `size` through the object's `UIAspectRatioConstraint` and then its
/// `UISizeConstraint`.
pub(super) fn constrained(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    r: Ref,
    mut size: [f32; 2],
) -> [f32; 2] {
    if let Some(aspect) = child_of(dom, db, r, "UIAspectRatioConstraint") {
        let ratio = float(dom, db, aspect, "AspectRatio").max(1e-6);
        let by_width = match item(dom, db, aspect, "DominantAxis", "DominantAxis") {
            "Height" => false,
            _ => {
                item(dom, db, aspect, "AspectType", "AspectType") == "ScaleWithParentSize"
                    || size[0] / size[1].max(1e-6) <= ratio
            }
        };
        if by_width {
            size[1] = size[0] / ratio;
        } else {
            size[0] = size[1] * ratio;
        }
    }
    if let Some(limit) = child_of(dom, db, r, "UISizeConstraint") {
        let min = vec2(dom, db, limit, "MinSize");
        let max = vec2(dom, db, limit, "MaxSize");
        for i in 0..2 {
            size[i] = size[i].max(min[i]).min(max[i].max(min[i]));
        }
    }
    size
}
