//! Where a client's `ScreenGui`s put their objects, in window pixels: our
//! own layout from the GuiObject, UDim2 and layout-object docs, for
//! `AbsolutePosition`/`AbsoluteSize` and for finding what the mouse is
//! over. Covers `Position`/`Size`/`AnchorPoint`/`SizeConstraint`,
//! `UIPadding`, `UIListLayout`, `UIGridLayout`, `UISizeConstraint`,
//! `UIAspectRatioConstraint`, `ScrollingFrame` canvases, `ClipsDescendants`,
//! `DisplayOrder` and both `ZIndexBehavior`s, and the read-only properties
//! that come out of it: `TextBounds`/`TextFits` (text sizes `AutomaticSize`
//! too), layouts' `AbsoluteContentSize` and `AbsoluteCanvasSize` with
//! `AutomaticCanvasSize`. The editor's renderer lays the same trees out for
//! drawing with its own, fuller engine.

mod arrange;
mod sizing;

use rbx_dom::{Ref, Variant, Vector2Data, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::text::Texts;
use arrange::{grid_layout, list_layout};
use sizing::{canvas_size, constrained, is_text, size_of, text_size_bounds};

/// `GuiService:GetGuiInset()`'s top: the top bar's height (GuiRuntime
/// golden: `0,58 0,0`).
pub(crate) const TOPBAR_INSET: f32 = 58.0;
/// The top bar's free strip starts right of the logo and the menu and chat
/// buttons, and stops 12 px short of the right edge (as `gui.luau`'s
/// `GuiService.TopbarInset`).
const TOPBAR_LEFT: f32 = 12.0 + 44.0 + 12.0 + 44.0 + 44.0 + 12.0;
const TOPBAR_RIGHT: f32 = 12.0;

/// One laid out `ScreenGui` or `GuiObject`.
#[derive(Clone, Debug)]
pub(crate) struct Laid {
    pub referent: Ref,
    /// x, y, width, height in window pixels.
    pub rect: [f32; 4],
    /// The part of the window clipping ancestors leave it.
    pub clip: [f32; 4],
    /// Visible itself and all the way up, in an enabled screen.
    pub shown: bool,
    pub rotation: f32,
    pub screen: bool,
}

/// A read-only property a layout settles besides the boxes.
pub(crate) type Write = (Ref, &'static str, Variant);

/// What a layout carries down the tree besides the boxes.
struct Pass<'t> {
    texts: &'t mut Texts,
    writes: Vec<Write>,
}

fn v2([x, y]: [f32; 2]) -> Variant {
    Variant::Vector2(Vector2Data { x, y })
}

fn get(dom: &WeakDom, db: &ReflectionDatabase, r: Ref, name: &str) -> Option<Variant> {
    db.stored_or_default(dom.get(r)?, name)
        .map(|(_, v)| v.clone())
}

fn udim2(dom: &WeakDom, db: &ReflectionDatabase, r: Ref, name: &str) -> [f32; 4] {
    match get(dom, db, r, name) {
        Some(Variant::UDim2(u)) => [u.x.scale, u.x.offset as f32, u.y.scale, u.y.offset as f32],
        _ => [0.0; 4],
    }
}

fn udim(dom: &WeakDom, db: &ReflectionDatabase, r: Ref, name: &str) -> [f32; 2] {
    match get(dom, db, r, name) {
        Some(Variant::UDim(u)) => [u.scale, u.offset as f32],
        _ => [0.0; 2],
    }
}

fn vec2(dom: &WeakDom, db: &ReflectionDatabase, r: Ref, name: &str) -> [f32; 2] {
    match get(dom, db, r, name) {
        Some(Variant::Vector2(v)) => [v.x, v.y],
        _ => [0.0; 2],
    }
}

fn float(dom: &WeakDom, db: &ReflectionDatabase, r: Ref, name: &str) -> f32 {
    match get(dom, db, r, name) {
        Some(Variant::Float32(x)) => x,
        Some(Variant::Float64(x)) => x as f32,
        Some(Variant::Int32(x)) => x as f32,
        Some(Variant::Int64(x)) => x as f32,
        _ => 0.0,
    }
}

pub(crate) fn flag(dom: &WeakDom, db: &ReflectionDatabase, r: Ref, name: &str) -> bool {
    matches!(get(dom, db, r, name), Some(Variant::Bool(true)))
}

/// The item name an enum property holds, "" when unset.
pub(crate) fn item<'a>(
    dom: &WeakDom,
    db: &'a ReflectionDatabase,
    r: Ref,
    name: &str,
    enum_name: &str,
) -> &'a str {
    let Some(Variant::Enum(value)) = get(dom, db, r, name) else {
        return "";
    };
    db.enum_items(enum_name)
        .and_then(|items| items.iter().find(|(_, v)| *v == value))
        .map_or("", |(n, _)| n.as_str())
}

fn is(db: &ReflectionDatabase, dom: &WeakDom, r: Ref, class: &str) -> bool {
    dom.get(r)
        .is_some_and(|i| db.is_subclass_of(i.class(), class))
}

fn child_of(dom: &WeakDom, db: &ReflectionDatabase, r: Ref, class: &str) -> Option<Ref> {
    dom.get(r)?
        .children()
        .iter()
        .copied()
        .find(|c| is(db, dom, *c, class))
}

fn intersect(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let x0 = a[0].max(b[0]);
    let y0 = a[1].max(b[1]);
    let x1 = (a[0] + a[2]).min(b[0] + b[2]);
    let y1 = (a[1] + a[3]).min(b[1] + b[3]);
    [x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0)]
}

pub(crate) fn inside(rect: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= rect[0] && p[1] >= rect[1] && p[0] < rect[0] + rect[2] && p[1] < rect[1] + rect[3]
}

/// Every `ScreenGui` under `root` (a `PlayerGui`) and the objects in it,
/// in paint order: screens by `DisplayOrder`, then each screen's objects
/// bottom to top. `safe` is the device's safe-area insets (left, top,
/// right, bottom), which `ScreenInsets` keeps screens clear of, as the
/// renderer does. `texts` keeps the text measured between layouts.
pub(crate) fn layout(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    root: Ref,
    viewport: [f32; 2],
    safe: [f32; 4],
    texts: &mut Texts,
) -> (Vec<Laid>, Vec<Write>) {
    texts.begin(dom);
    let mut pass = Pass {
        texts,
        writes: Vec::new(),
    };
    let mut screens: Vec<(i64, Ref)> = dom
        .get(root)
        .map(|i| i.children().to_vec())
        .unwrap_or_default()
        .into_iter()
        .filter(|c| is(db, dom, *c, "ScreenGui"))
        .map(|c| (float(dom, db, c, "DisplayOrder") as i64, c))
        .collect();
    screens.sort_by_key(|(order, _)| *order);
    let window = [0.0, 0.0, viewport[0], viewport[1]];
    let mut out = Vec::new();
    for (_, screen) in screens {
        let ignore_inset = flag(dom, db, screen, "IgnoreGuiInset");
        let insets = item(dom, db, screen, "ScreenInsets", "ScreenInsets");
        let [left, top, right, bottom] = match ignore_inset || insets != "None" {
            true => safe,
            false => [0.0; 4],
        };
        let top = match ignore_inset || matches!(insets, "None" | "DeviceSafeInsets") {
            true => top,
            false => top.max(TOPBAR_INSET),
        };
        let frame = match insets {
            // The top bar's free strip, `GuiService.TopbarInset`.
            "TopbarSafeInsets" => [
                TOPBAR_LEFT,
                0.0,
                (viewport[0] - TOPBAR_LEFT - TOPBAR_RIGHT).max(0.0),
                TOPBAR_INSET,
            ],
            _ => [
                left,
                top,
                (viewport[0] - left - right).max(0.0),
                (viewport[1] - top - bottom).max(0.0),
            ],
        };
        let shown = flag(dom, db, screen, "Enabled");
        out.push(Laid {
            referent: screen,
            rect: frame,
            clip: window,
            shown,
            rotation: 0.0,
            screen: true,
        });
        let global = item(dom, db, screen, "ZIndexBehavior", "ZIndexBehavior") == "Global";
        let mut objects = Vec::new();
        children(
            dom,
            db,
            screen,
            Parent {
                // A `UIPadding` under the screen pads its canvas.
                content: padded(dom, db, screen, frame),
                clip: window,
                shown,
                rotation: 0.0,
                scale: 1.0,
            },
            &mut objects,
            &mut pass,
        );
        if global {
            // Global: by ZIndex across the whole screen, tree order among
            // equals (a stable sort of the sibling-ordered list).
            objects.sort_by_key(|(z, _)| *z);
        }
        out.extend(objects.into_iter().map(|(_, laid)| laid));
    }
    billboards(dom, db, root, viewport, &mut out, &mut pass);
    (out, pass.writes)
}

/// The `BillboardGui`s in the `PlayerGui`, straight under it or in one of
/// its screens (where a ProximityPrompt's default look goes), each laid
/// out at its adornee as the camera sees it: its `Size` in pixels (Scale
/// in studs at that distance), centred there and moved by `SizeOffset`.
fn billboards(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    root: Ref,
    viewport: [f32; 2],
    out: &mut Vec<Laid>,
    pass: &mut Pass,
) {
    let kids = |r: Ref| {
        dom.get(r)
            .map(|i| i.children().to_vec())
            .unwrap_or_default()
    };
    let found: Vec<Ref> = kids(root)
        .into_iter()
        .flat_map(|c| {
            let mut under = vec![c];
            if is(db, dom, c, "ScreenGui") {
                under.extend(kids(c));
            }
            under
        })
        .filter(|c| is(db, dom, *c, "BillboardGui"))
        .collect();
    if found.is_empty() {
        return;
    }
    let camera = crate::input::camera(dom);
    let window = [0.0, 0.0, viewport[0], viewport[1]];
    for gui in found {
        let adornee = match get(dom, db, gui, "Adornee") {
            Some(Variant::Ref(r)) if dom.get(r).is_some() => Some(r),
            _ => dom.parent(gui),
        };
        // Where it is on screen, and how many pixels a stud is there.
        let seen = adornee
            .and_then(|a| world_position(dom, db, a))
            .zip(camera)
            .and_then(|(at, (cf, fov))| {
                let d = [
                    at[0] - cf.position.x,
                    at[1] - cf.position.y,
                    at[2] - cf.position.z,
                ];
                let m = cf.rotation;
                let rel: [f32; 3] =
                    std::array::from_fn(|i| (0..3).map(|row| m[row * 3 + i] * d[row]).sum());
                let depth = -rel[2];
                let focal = viewport[1] / 2.0 / (fov.to_radians() / 2.0).tan();
                (depth > 0.0).then(|| {
                    let x = viewport[0] / 2.0 + rel[0] / depth * focal;
                    let y = viewport[1] / 2.0 - rel[1] / depth * focal;
                    ([x, y], focal / depth)
                })
            });
        let per_stud = seen.map_or(0.0, |(_, p)| p);
        let size = udim2(dom, db, gui, "Size");
        let (w, h) = (
            (size[0] * per_stud + size[1]).max(0.0),
            (size[2] * per_stud + size[3]).max(0.0),
        );
        let shift = vec2(dom, db, gui, "SizeOffset");
        let centre = seen.map_or([0.0, 0.0], |(c, _)| c);
        let rect = [
            centre[0] - w / 2.0 + shift[0] * w,
            centre[1] - h / 2.0 - shift[1] * h,
            w,
            h,
        ];
        let shown = seen.is_some() && flag(dom, db, gui, "Enabled");
        out.push(Laid {
            referent: gui,
            rect,
            clip: window,
            shown,
            rotation: 0.0,
            screen: true,
        });
        let mut objects = Vec::new();
        children(
            dom,
            db,
            gui,
            Parent {
                content: padded(dom, db, gui, rect),
                clip: window,
                shown,
                rotation: 0.0,
                scale: 1.0,
            },
            &mut objects,
            pass,
        );
        out.extend(objects.into_iter().map(|(_, laid)| laid));
    }
}

/// Where a billboard's adornee is: a part's or a model's primary part's
/// centre, an attachment's world position.
fn world_position(dom: &WeakDom, db: &ReflectionDatabase, r: Ref) -> Option<[f32; 3]> {
    let cframe = |r: Ref| match get(dom, db, r, "CFrame") {
        Some(Variant::CFrame(c)) => Some(c),
        _ => None,
    };
    if is(db, dom, r, "BasePart") {
        return cframe(r).map(|c| [c.position.x, c.position.y, c.position.z]);
    }
    if is(db, dom, r, "Attachment") {
        let part = cframe(dom.parent(r)?)?;
        let local = cframe(r)?.position;
        let m = part.rotation;
        let p = [local.x, local.y, local.z];
        let at = [part.position.x, part.position.y, part.position.z];
        return Some(std::array::from_fn(|row| {
            at[row] + (0..3).map(|col| m[row * 3 + col] * p[col]).sum::<f32>()
        }));
    }
    match get(dom, db, r, "PrimaryPart") {
        Some(Variant::Ref(p)) if dom.get(p).is_some() => world_position(dom, db, p),
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct Parent {
    content: [f32; 4],
    clip: [f32; 4],
    shown: bool,
    rotation: f32,
    /// Every `UIScale` above, multiplied: what turns the subtree's own
    /// pixels into the screen's.
    scale: f32,
}

/// Lays out `parent`'s GuiObject children against its content box, each
/// followed by its own children (Sibling order: by ZIndex, then child
/// order; children above their parent).
fn children(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    parent: Ref,
    within: Parent,
    out: &mut Vec<(i64, Laid)>,
    pass: &mut Pass,
) {
    let mut kids: Vec<Ref> = dom
        .get(parent)
        .map(|i| i.children().to_vec())
        .unwrap_or_default()
        .into_iter()
        .filter(|c| is(db, dom, *c, "GuiObject"))
        .collect();
    let [px, py, pw, ph] = within.content;
    let mut rects: Vec<(Ref, [f32; 4])> = kids
        .iter()
        .map(|&c| {
            let [w, h] = size_of(dom, db, c, [pw, ph], within.scale, pass.texts);
            let p = udim2(dom, db, c, "Position");
            let anchor = vec2(dom, db, c, "AnchorPoint");
            let x = px + pw * p[0] + p[1] - anchor[0] * w;
            let y = py + ph * p[2] + p[3] - anchor[1] * h;
            (c, [x, y, w, h])
        })
        .collect();
    let content = if let Some(list) = child_of(dom, db, parent, "UIListLayout") {
        Some((list, list_layout(dom, db, list, within.content, &mut rects)))
    } else {
        child_of(dom, db, parent, "UIGridLayout")
            .map(|grid| (grid, grid_layout(dom, db, grid, within.content, &mut rects)))
    };
    // In screen pixels, as Studio gives it under a `UIScale`.
    if let Some((layout, extent)) = content {
        let size = extent.map(|length| length * within.scale);
        pass.writes.push((layout, "AbsoluteContentSize", v2(size)));
    }
    kids.sort_by_key(|c| float(dom, db, *c, "ZIndex") as i64);
    for c in kids {
        let Some(&(_, rect)) = rects.iter().find(|(r, _)| *r == c) else {
            continue;
        };
        let shown = within.shown && flag(dom, db, c, "Visible");
        let rotation = within.rotation + float(dom, db, c, "Rotation");
        out.push((
            float(dom, db, c, "ZIndex") as i64,
            Laid {
                referent: c,
                rect,
                clip: within.clip,
                shown,
                rotation,
                screen: false,
            },
        ));
        let clips = flag(dom, db, c, "ClipsDescendants");
        let clip = if clips {
            intersect(within.clip, rect)
        } else {
            within.clip
        };
        // A `UIScale` lays the subtree out at the element's unscaled size,
        // then scales all of it about the element's top-left corner, as the
        // renderer draws it (an Offset child, padding and all come out
        // times `Scale`).
        let scale = ui_scale(dom, db, c);
        let (rect, clip) = match scale {
            Some(s) => (
                [rect[0], rect[1], rect[2] / s, rect[3] / s],
                scaled_in(clip, [rect[0], rect[1]], s),
            ),
            None => (rect, clip),
        };
        let total = within.scale * scale.unwrap_or(1.0);
        let mut content = padded(dom, db, c, rect);
        if is_text(db, dom, c) {
            let bounds = text_size_bounds(dom, db, c);
            let fit = pass
                .texts
                .fit(dom, c, [content[2], content[3]], total, bounds);
            let size = fit.bounds;
            pass.writes.push((c, "TextBounds", v2(size)));
            pass.writes.push((c, "TextFits", Variant::Bool(fit.fits)));
        }
        if is(db, dom, c, "ScrollingFrame") {
            let own = scale.unwrap_or(1.0);
            let parent = [pw / own, ph / own];
            let canvas = canvas_size(dom, db, c, rect, parent, total, pass.texts);
            let size = canvas.map(|length| length * total);
            pass.writes.push((c, "AbsoluteCanvasSize", v2(size)));
            let at = vec2(dom, db, c, "CanvasPosition");
            let scrolled = [rect[0] - at[0], rect[1] - at[1], canvas[0], canvas[1]];
            content = padded(dom, db, c, scrolled);
        }
        let start = out.len();
        children(
            dom,
            db,
            c,
            Parent {
                content,
                clip,
                shown,
                rotation,
                scale: total,
            },
            out,
            pass,
        );
        if let Some(s) = scale {
            let origin = [rect[0], rect[1]];
            for (_, laid) in &mut out[start..] {
                laid.rect = scaled_out(laid.rect, origin, s);
                laid.clip = scaled_out(laid.clip, origin, s);
            }
        }
    }
}

/// The `Scale` of `r`'s `UIScale`, when it has one that changes anything.
fn ui_scale(dom: &WeakDom, db: &ReflectionDatabase, r: Ref) -> Option<f32> {
    let scale = child_of(dom, db, r, "UIScale").map(|s| float(dom, db, s, "Scale"))?;
    (scale >= 1e-3 && (scale - 1.0).abs() > 1e-6).then_some(scale)
}

/// A screen rect seen from a subtree scaled by `s` about `origin`.
fn scaled_in(rect: [f32; 4], origin: [f32; 2], s: f32) -> [f32; 4] {
    [
        origin[0] + (rect[0] - origin[0]) / s,
        origin[1] + (rect[1] - origin[1]) / s,
        rect[2] / s,
        rect[3] / s,
    ]
}

/// A rect laid out in a subtree scaled by `s` about `origin`, on the screen.
fn scaled_out(rect: [f32; 4], origin: [f32; 2], s: f32) -> [f32; 4] {
    [
        origin[0] + (rect[0] - origin[0]) * s,
        origin[1] + (rect[1] - origin[1]) * s,
        rect[2] * s,
        rect[3] * s,
    ]
}

/// `rect` less its `UIPadding`, each side a UDim of the rect's own size.
fn padded(dom: &WeakDom, db: &ReflectionDatabase, r: Ref, rect: [f32; 4]) -> [f32; 4] {
    let Some(pad) = child_of(dom, db, r, "UIPadding") else {
        return rect;
    };
    let side = |name: &str, length: f32| {
        let u = udim(dom, db, pad, name);
        length * u[0] + u[1]
    };
    let left = side("PaddingLeft", rect[2]);
    let right = side("PaddingRight", rect[2]);
    let top = side("PaddingTop", rect[3]);
    let bottom = side("PaddingBottom", rect[3]);
    [
        rect[0] + left,
        rect[1] + top,
        (rect[2] - left - right).max(0.0),
        (rect[3] - top - bottom).max(0.0),
    ]
}

/// The objects under `point`, topmost first: shown, inside their box and
/// their clip. Screens themselves never count.
/// `GetGuiObjectsAtPosition`'s test, unlike input's: the object's box
/// turned by its rotation about its centre, right and bottom edges in.
pub(crate) fn objects_at(laid: &[Laid], point: [f32; 2]) -> Vec<Ref> {
    let within = |l: &Laid| {
        let [x, y, w, h] = l.rect;
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        let (sin, cos) = (-l.rotation).to_radians().sin_cos();
        let (dx, dy) = (point[0] - cx, point[1] - cy);
        let (u, v) = (dx * cos - dy * sin, dx * sin + dy * cos);
        u.abs() <= w / 2.0 + 1e-3 && v.abs() <= h / 2.0 + 1e-3
    };
    laid.iter()
        .rev()
        .filter(|l| !l.screen && l.shown && within(l) && inside(l.clip, point))
        .map(|l| l.referent)
        .collect()
}

pub(crate) fn hits(laid: &[Laid], point: [f32; 2]) -> Vec<Ref> {
    laid.iter()
        .rev()
        .filter(|l| !l.screen && l.shown && inside(l.rect, point) && inside(l.clip, point))
        .map(|l| l.referent)
        .collect()
}
