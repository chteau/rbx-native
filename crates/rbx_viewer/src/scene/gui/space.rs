//! `BillboardGui` and `SurfaceGui`: the same `GuiObject` tree a `ScreenGui`
//! carries, but painted into an offscreen canvas that is then placed in the
//! world rather than over the frame.
//!
//! Only the placement differs, so everything below stops at the canvas: how
//! many pixels it is ([`SpaceGui::canvas`]) and where its rectangle lives
//! ([`Anchor`]). The tree itself is read by [`super::plan`] and resolved by
//! [`super::layout`], unchanged.

use std::cell::RefCell;
use std::collections::HashMap;

use glam::Vec3;
use rbx_assets::AssetRef;
use rbx_dom::{Instance, Ref, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::plan::Making;
use super::plan::{
    collect_assets_of, collect_fonts_of, elements, flag, float, global_z_index, hides_contents,
    layout_of, Group, Layout, Node,
};
use super::style::Styled;
use crate::fonts::Face;
use crate::scene::Catalog;
use crate::scene::Placements;
use hook::{Hanging, Hook};

const BILLBOARD_CLASS: &str = "BillboardGui";
const SURFACE_CLASS: &str = "SurfaceGui";
const ATTACHMENT_CLASS: &str = "Attachment";

/// `SurfaceGui.CanvasSize`'s own default, which only a tree built in code ever
/// falls back to: a place file always serializes the property.
pub(super) const DEFAULT_CANVAS: [f32; 2] = [200.0, 50.0];

/// How finely a canvas with no pixel count of its own is rasterised, matching
/// `SurfaceGui.PixelsPerStud`'s default. A `BillboardGui` has no such property
/// at all, so this is the only density it can be drawn at.
const PIXELS_PER_STUD: f32 = 50.0;

/// `Enum.SurfaceGuiSizingMode.FixedSize`. The other value, `PixelsPerStud`
/// (1), is Roblox's default: a `SurfaceGui` only honours `CanvasSize` when
/// this one is set.
const FIXED_SIZE: u32 = 0;

/// Ceiling on either canvas axis: a huge `Size` would otherwise ask for a
/// texture no adapter will allocate, and nothing is legible past this anyway.
const MAX_CANVAS: f32 = 2048.0;

/// `Brightness`'s own documented ceiling: "can be set to any number between 0
/// and 1000".
const MAX_BRIGHTNESS: f32 = 1000.0;

/// `SurfaceGui.MaxDistance`'s default, which a tree built in code falls back
/// to; a `BillboardGui` has no limit by default.
const SURFACE_MAX_DISTANCE: f32 = 1000.0;

/// Where a canvas' rectangle sits in the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Anchor {
    /// A camera-facing quad centred on `origin`. The renderer finishes it:
    /// only it knows the eye the quad has to turn towards, and `view_offset`
    /// is expressed in that same basis.
    Billboard {
        origin: Vec3,
        /// World width and height in studs, see [`studs`].
        size: [f32; 2],
        /// Width and height added on top of `size` in screen pixels, see
        /// [`pixels`]: constant on screen, so its stud size depends on the
        /// eye's distance.
        pixels: [f32; 2],
        /// `StudsOffset`, in the camera's own right/up/forward basis.
        view_offset: Vec3,
        /// `StudsOffsetWorldSpace`, along the global axes.
        world_offset: Vec3,
        /// `SizeOffset`: a shift in units of the billboard's own size, along
        /// the camera's right and up axes, "a 2D offset in size-relative
        /// units that acts like an anchor point" (`BillboardGui.SizeOffset`).
        size_offset: [f32; 2],
    },
    /// A fixed quad on one face of a part: exactly the rectangle a stretched
    /// `Decal` on that face covers (see [`crate::textures`]), pushed out along
    /// the face normal by `ZOffset`.
    ///
    /// Corners in image order: top-left, top-right, bottom-right, bottom-left.
    Surface { corners: [Vec3; 4] },
}

/// One `BillboardGui`/`SurfaceGui` reduced to a canvas and a placement.
#[derive(Clone)]
pub(crate) struct SpaceGui {
    /// The `BillboardGui`/`SurfaceGui` itself.
    pub(crate) referent: Ref,
    /// What the canvas hangs off (see `Hook::adornee`), so an edit that moves
    /// that part knows to re-place the canvas, wherever in the tree the
    /// container itself sits.
    pub(crate) adornee: Ref,
    /// The offscreen texture's size in pixels, which is also the viewport the
    /// tree's top-level `UDim2`s resolve against.
    pub(crate) canvas: [f32; 2],
    /// `AlwaysOnTop`: drawn without a depth test, over the whole scene.
    pub(crate) always_on_top: bool,
    /// What the canvas' colour is scaled by before it is composited, see
    /// [`brightness`].
    pub(crate) brightness: f32,
    /// `MaxDistance`: how far the eye may be before the canvas stops being
    /// drawn at all. Infinite where the property means "no limit".
    pub(crate) max_distance: f32,
    pub(crate) anchor: Anchor,
    /// What `anchor` was worked out from, see [`placed_again`].
    hook: Hook,
    /// `ZIndexBehavior.Global`, which a `BillboardGui`/`SurfaceGui` carries
    /// like any other `LayerCollector`.
    pub(super) global_z_index: bool,
    pub(super) list: Option<Layout>,
    pub(super) roots: Vec<Node>,
    pub(super) groups: Vec<Group>,
    /// New each time the canvas is read from the DOM and kept when it is
    /// only hung somewhere else, so a layout of the canvas stands for as
    /// long as its stamp does.
    pub(crate) stamp: u64,
}

/// Why [`plan`] lists no canvas for a container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unlisted {
    /// Switched off, hidden or painting nothing: only an edit to the
    /// container or what is in it changes that, wherever it hangs.
    Blank,
    /// What it hangs off is not in the picture, or gives it no size.
    Unplaced,
}

/// The next [`SpaceGui::stamp`].
fn stamp() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl SpaceGui {
    /// Every image the canvas wants, in first-seen paint order.
    pub(crate) fn assets(&self, into: &mut Vec<AssetRef>) {
        collect_assets_of(&self.roots, &self.groups, into);
    }

    /// Every font face the canvas' text wants, in first-seen paint order.
    pub(crate) fn fonts(&self, into: &mut Vec<Face>) {
        collect_fonts_of(&self.roots, &self.groups, into);
    }

    /// The `ViewportFrame` `referent` names, if it is planned on this canvas.
    pub(crate) fn viewport_mut(&mut self, referent: Ref) -> Option<&mut super::Viewport> {
        super::plan::find_viewport(&mut self.roots, &mut self.groups, referent)
    }

    /// Every `ViewportFrame` on the canvas, see `Screen::viewports`.
    pub(crate) fn viewports(&mut self, apply: &mut impl FnMut(&mut super::Viewport)) {
        super::plan::each_viewport(&mut self.roots, &mut self.groups, &mut |_, slot| {
            slot.iter_mut().for_each(&mut *apply);
        });
    }
}

/// Every enabled `BillboardGui`/`SurfaceGui` that could be placed and has
/// something to draw.
///
/// `placements` is what both are measured against: a canvas hangs off the part
/// as the scene actually drew it, so a part that never made it in (a
/// `MeshPart` replaced by real geometry, say) carries no canvas.
pub(crate) fn plan(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    placements: &dyn Placements,
    materials: &mut Catalog,
) -> Vec<SpaceGui> {
    #[cfg(test)]
    super::plan::WHOLE_PLANS.set(super::plan::WHOLE_PLANS.get() + 1);
    let kinds = RefCell::new(HashMap::new());
    let styles = Styled::new(dom, database);
    let context = Context {
        dom,
        database,
        styles: &styles,
        placements,
        kinds: &kinds,
    };
    let mut found = Vec::new();
    for &root in dom.root_refs() {
        gather(context, materials, root, None, &mut found);
    }
    found
}

/// The one canvas `root` as [`plan`] would list it, without walking the rest
/// of the DOM. `links` is whether the place holds any styling at all (see
/// `Styled::for_tree`).
pub(crate) fn plan_one(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    placements: &dyn Placements,
    materials: &mut Catalog,
    root: Ref,
    links: bool,
) -> Result<SpaceGui, Unlisted> {
    let parent = dom.parent(root);
    let mut up = parent;
    while let Some(ancestor) = up {
        if (dom.get(ancestor)).is_none_or(|above| hides_contents(database, above)) {
            return Err(Unlisted::Blank);
        }
        up = dom.parent(ancestor);
    }
    let kinds = RefCell::new(HashMap::new());
    let styles = Styled::for_tree(dom, database, root, links);
    let context = Context {
        dom,
        database,
        styles: &styles,
        placements,
        kinds: &kinds,
    };
    let instance = dom.get(root).ok_or(Unlisted::Blank)?;
    let (billboard, surface) = kind_of(context, instance.class());
    if !(billboard || surface) {
        return Err(Unlisted::Blank);
    }
    read(context, materials, instance, parent, billboard)
}

/// Everything the walk carries unchanged, bundled so [`gather`] keeps to the
/// arguments that actually move.
#[derive(Clone, Copy)]
struct Context<'a> {
    dom: &'a WeakDom,
    database: &'a ReflectionDatabase,
    styles: &'a Styled<'a>,
    placements: &'a dyn Placements,
    /// Each class met so far, as `(billboard, surface)`: the walk asks the
    /// question of every instance in the place, and a superclass chain is
    /// several hash lookups per answer, memoised, a place of tens of
    /// thousands of instances asks it a few dozen times.
    kinds: &'a RefCell<HashMap<String, (bool, bool)>>,
}

/// Its own recursion rather than [`crate::scene::descendants`] for the same
/// reason [`super::plan::plan`] walks itself, paint order is tree order,
/// and because a container's *parent* is what it hangs off when `Adornee` is
/// unset, which a flat iterator cannot hand back.
///
/// `materials` rides beside [`Context`] rather than inside it: the context
/// is copied down the walk, and a catalog a `ViewportFrame` adds layers to
/// cannot be.
fn gather(
    context: Context<'_>,
    materials: &mut Catalog,
    referent: Ref,
    parent: Option<Ref>,
    into: &mut Vec<SpaceGui>,
) {
    let Some(instance) = context.dom.get(referent) else {
        return;
    };
    // "The contents of `StarterGui`" a hidden development GUI covers is the
    // whole subtree, canvases included, see `plan::starter`.
    if hides_contents(context.database, instance) {
        return;
    }
    let (billboard, surface) = kind_of(context, instance.class());
    if billboard || surface {
        if let Ok(gui) = read(context, materials, instance, parent, billboard) {
            into.push(gui);
        }
        // Neither nests inside the other, and the children are the GUI tree.
        return;
    }
    for &child in instance.children() {
        gather(context, materials, child, Some(referent), into);
    }
}

/// Whether `class` is a `BillboardGui`, a `SurfaceGui`, or neither, see
/// `Context::kinds`.
fn kind_of(context: Context<'_>, class: &str) -> (bool, bool) {
    if let Some(&known) = context.kinds.borrow().get(class) {
        return known;
    }
    let kind = (
        context.database.is_subclass_of(class, BILLBOARD_CLASS),
        context.database.is_subclass_of(class, SURFACE_CLASS),
    );
    context.kinds.borrow_mut().insert(class.to_string(), kind);
    kind
}

fn read(
    context: Context<'_>,
    materials: &mut Catalog,
    instance: &Instance,
    parent: Option<Ref>,
    billboard: bool,
) -> Result<SpaceGui, Unlisted> {
    let properties = &context.styles.properties_of(instance);
    if !flag(properties, "Enabled", true) {
        return Err(Unlisted::Blank);
    }
    let hook = Hook::read(properties, billboard);
    let adornee = (hook.adornee(context.dom, parent)).ok_or(Unlisted::Unplaced)?;
    let (roots, groups) = elements(
        context.dom,
        context.database,
        context.styles,
        &mut Making::new(materials),
        instance.children(),
    );
    // A tree that paints nothing is every `SurfaceGui` holding only
    // transparent text in practice; allocating it a canvas is pure waste.
    if !roots.iter().any(Node::paints) && !groups.iter().any(Group::paints) {
        return Err(Unlisted::Blank);
    }

    let scene = Hanging {
        dom: context.dom,
        database: context.database,
        placements: context.placements,
    };
    let (canvas, anchor) = (hook.hang(scene, adornee)).ok_or(Unlisted::Unplaced)?;
    if canvas.iter().any(|axis| *axis < 1.0) {
        return Err(Unlisted::Unplaced);
    }

    Ok(SpaceGui {
        referent: instance.referent(),
        adornee,
        canvas,
        always_on_top: always_on_top(properties),
        brightness: brightness(properties),
        max_distance: max_distance(properties, billboard),
        anchor,
        hook,
        global_z_index: global_z_index(properties),
        list: layout_of(
            context.dom,
            context.database,
            context.styles,
            instance.children(),
        ),
        roots,
        groups,
        stamp: stamp(),
    })
}

/// Where `gui`, as planned, hangs now that what it hangs off was written
/// to, or `None` where more than that changed (what it hangs off, its
/// canvas' size, the texels a surface's face is baked at), which only a new
/// plan answers. Nothing of the canvas is read from the DOM: a name tag on
/// a moving character asks this every frame.
pub(crate) fn placed_again(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    placements: &dyn Placements,
    gui: &SpaceGui,
) -> Option<Anchor> {
    dom.get(gui.referent)?;
    if gui.hook.adornee(dom, dom.parent(gui.referent)) != Some(gui.adornee) {
        return None;
    }
    let scene = Hanging {
        dom,
        database,
        placements,
    };
    let (canvas, anchor) = gui.hook.hang(scene, gui.adornee)?;
    let same_face = match (anchor, gui.anchor) {
        (Anchor::Surface { corners }, Anchor::Surface { corners: was }) => {
            let sides = |c: [Vec3; 4]| [c[0].distance(c[1]), c[0].distance(c[3])];
            (sides(corners).iter().zip(sides(was))).all(|(a, b)| (a - b).abs() <= 1e-3 * b.max(1.0))
        }
        _ => true,
    };
    (canvas == gui.canvas && same_face).then_some(anchor)
}

fn always_on_top(properties: &rbx_dom::Properties) -> bool {
    flag(properties, "AlwaysOnTop", false)
}

/// `Brightness` under `LightInfluence`, as the factor the canvas' colour is
/// multiplied by.
///
/// "Determines the factor by which the container's light is scaled when
/// `LightInfluence` is 0 ... `Brightness` ... has no effect when either
/// `LightInfluence` is 1 or `AlwaysOnTop` is true"
/// (`BillboardGui.Brightness`, `SurfaceGui.Brightness`), and `LightInfluence`
/// itself runs "from 0 to 1 ... 1 means that surrounding lighting has complete
/// control over the appearance". This viewer has no per-canvas light probe, so
/// full influence is taken as the canvas' own colours unscaled and the two are
/// mixed across the range.
fn brightness(properties: &rbx_dom::Properties) -> f32 {
    if always_on_top(properties) {
        return 1.0;
    }
    let influence = float(properties, "LightInfluence", 0.0).clamp(0.0, 1.0);
    let brightness = float(properties, "Brightness", 1.0).clamp(0.0, MAX_BRIGHTNESS);
    brightness + (1.0 - brightness) * influence
}

/// `MaxDistance` in studs, `f32::INFINITY` where there is no limit.
///
/// "A value of 0 ... means there is no limit and it will render infinitely far
/// away" (`BillboardGui.MaxDistance`); a billboard's own default is `inf` and
/// a `SurfaceGui`'s is 1000 ("the default value of 1000 works fine for most
/// cases").
fn max_distance(properties: &rbx_dom::Properties, billboard: bool) -> f32 {
    let default = match billboard {
        true => f32::INFINITY,
        false => SURFACE_MAX_DISTANCE,
    };
    match float(properties, "MaxDistance", default) {
        limit if limit <= 0.0 => f32::INFINITY,
        limit => limit,
    }
}

mod geometry;
mod hook;

pub(in crate::scene::gui) use geometry::{
    billboard_canvas, face, face_corners, face_studs, pixels, studs, surface_canvas,
};

#[cfg(test)]
mod tests;
