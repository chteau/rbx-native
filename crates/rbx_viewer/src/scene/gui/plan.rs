//! Reads the `ScreenGui` trees a DOM carries into resolution-independent
//! nodes. Nothing here knows the viewport: a `UDim2` stays a scale plus an
//! offset until [`super::layout`] is handed a pixel rect to resolve it
//! against.

use std::sync::Arc;

use rbx_dom::{Instance, Ref, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::style::Styled;
use crate::hash::FastMap;

mod blur;
mod constraints;
mod corner;
mod gradient;
mod group;
mod image;
mod layouts;
mod node;
mod props;
mod scrolling;
mod shadow;
mod starter;
mod stroke;
mod text;
mod viewport;

use constraints::{automatic_size, border_mode, constraints, size_axes};
pub(super) use constraints::{global_z_index, Aspect, Border, Constraints, SizeAxes};
pub(super) use corner::Corner;
pub(super) use gradient::Gradient;
pub(crate) use gradient::{GradientKind, Tile};
pub(crate) use group::GroupTint;
use image::fill;
pub(super) use image::{Fill, ScaleMode};
pub(crate) use node::Screen;
pub(in crate::scene::gui) use node::{collect_assets_of, collect_fonts_of, Group, Node, Span};
// Reaches all the way to `renderer::gui::quads::image`, unlike `Fill`/
// `ScaleMode` above, see the type's own doc comment.
pub use blur::set_ui_blur;
pub(super) use blur::Blur;
pub(crate) use blur::SIGMAS as BLUR_SIGMAS;
pub(crate) use image::{placeholder as image_placeholder, PixelRect};
pub(crate) use layouts::Align;
pub(super) use layouts::{layout_of, Flex, FlexItem, Grid, Layout, LineAlign, List, Page, Table};
use props::{alpha, color, degrees, enum_of};
pub(super) use props::{flag, float, integer, span, vector2};
#[cfg(test)]
pub(super) use scrolling::Inset;
pub(super) use scrolling::Scrolling;
pub(super) use shadow::Shadow;
pub(super) use starter::hides_contents;
pub use starter::{player_gui, set_player_gui, shows_screen, NO_PLAYER_GUI};
pub(crate) use stroke::Join;
pub(super) use stroke::{Stroke, StrokePosition};
pub(crate) use text::Span as TextSpan;
pub use text::{rich_runs, RichRun};
pub(crate) use text::{span_face, text as read_text, Text};
pub(super) use viewport::{each_viewport, find_mut as find_viewport};
pub(crate) use viewport::{ViewCamera, Viewport};

use super::space::{billboard_canvas, surface_canvas};
use crate::scene::particles::flat;
use crate::scene::Catalog;

const SCREEN_CLASS: &str = "ScreenGui";
const BILLBOARD_CLASS: &str = "BillboardGui";
const SURFACE_CLASS: &str = "SurfaceGui";
const ELEMENT_CLASS: &str = "GuiObject";
/// The one non-`GuiObject` class a GUI tree is walked through, see [`Group`].
const FOLDER_CLASS: &str = "Folder";
/// The three text classes share every text property, so one reader serves
/// all of them, and their `UIStroke` outlines glyphs rather than the box;
/// only the `TextBox` placeholder rule tells them apart.
const TEXT_CLASSES: [&str; 3] = ["TextLabel", "TextButton", "TextBox"];
const TEXT_BOX_CLASS: &str = "TextBox";
const SCROLLING_CLASS: &str = "ScrollingFrame";
/// "`CanvasGroup` always has `ClipsDescendants` set to `true`" (docs), so
/// the property is not even read for one.
const GROUP_CLASS: &str = "CanvasGroup";

/// Roblox's own default `BorderColor3`, `Color3.fromRGB(27, 42, 53)`. Only
/// ever seen on a tree built in code: a place file serializes the property.
const DEFAULT_BORDER: [f32; 3] = [27.0 / 255.0, 42.0 / 255.0, 53.0 / 255.0];

/// Every `ScreenGui` in the DOM, in the order the tree holds them, disabled
/// ones too, flagged, so an editor can still lay one out on its own (see
/// `Screen::enabled`); the overlay itself draws only the enabled. Every
/// `BillboardGui`/`SurfaceGui` comes too, as a tree for an editor's canvas
/// alone (see `Screen::space`), placed on a part or not.
///
/// The walk is its own recursion rather than [`crate::scene::descendants`]:
/// that iterator pops off a stack and so visits children backwards, while a
/// GUI's paint order among equal `ZIndex` siblings is exactly tree order.
///
/// `materials` is the scene's catalog, which a `ViewportFrame`'s parts take
/// their layers from (see [`viewport`]).
pub(crate) fn plan(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    materials: &mut Catalog,
) -> Vec<Screen> {
    #[cfg(test)]
    WHOLE_PLANS.set(WHOLE_PLANS.get() + 1);
    let styles = Styled::new(dom, database);
    let mut making = Making::new(materials);
    let mut screens = Vec::new();
    for &root in dom.root_refs() {
        gather(dom, database, &styles, &mut making, root, &mut screens);
    }
    screens
}

#[cfg(test)]
thread_local! {
    /// How many times this thread has walked a whole place for its GUI, the
    /// trees here or the canvases in `space`: what a test of a change to
    /// one tree counts to see the others left alone.
    pub(crate) static WHOLE_PLANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The one tree `root`, a `ScreenGui`, `BillboardGui` or `SurfaceGui`,
/// planned exactly as [`plan`] plans it, without walking the rest of the
/// DOM: `None` once it is not a tree [`plan`] would list at all (gone, no
/// such root, or under a `StarterGui` hiding its contents). `links` is
/// whether the place holds any styling at all (see `Styled::for_tree`), and
/// `kept` the `ViewportFrame`s it had before in which nothing changed since
/// (see `Screen::take_viewports`).
pub(crate) fn plan_root(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    materials: &mut Catalog,
    root: Ref,
    links: bool,
    kept: FastMap<Ref, Viewport>,
) -> Option<Screen> {
    let mut up = dom.parent(root);
    while let Some(ancestor) = up {
        if hides_contents(database, dom.get(ancestor)?) {
            return None;
        }
        up = dom.parent(ancestor);
    }
    let styles = Styled::for_tree(dom, database, root, links);
    let mut making = Making { materials, kept };
    let mut found = Vec::new();
    gather(dom, database, &styles, &mut making, root, &mut found);
    found.into_iter().find(|screen| screen.referent == root)
}

/// What a plan's elements are made with.
pub(super) struct Making<'a> {
    materials: &'a mut Catalog,
    kept: FastMap<Ref, Viewport>,
}

impl<'a> Making<'a> {
    /// With nothing to take over from an earlier plan.
    pub(super) fn new(materials: &'a mut Catalog) -> Self {
        Making {
            materials,
            kept: FastMap::default(),
        }
    }
}

fn gather(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    styles: &Styled,
    making: &mut Making,
    referent: Ref,
    into: &mut Vec<Screen>,
) {
    let Some(instance) = dom.get(referent) else {
        return;
    };
    // This viewer draws a place the way Studio's edit view does, so a
    // `StarterGui` told to hide its contents hides them here too.
    if hides_contents(database, instance) {
        return;
    }
    if database.is_subclass_of(instance.class(), SCREEN_CLASS) {
        // Outside `StarterGui` a screen is a run-time template, not drawn in
        // edit mode (see `starter::shows_screen`).
        if !shows_screen(dom, database, referent) {
            return;
        }
        let properties = &styles.properties_of(instance);
        let (roots, groups) = elements(dom, database, styles, making, instance.children());
        into.push(Screen {
            referent,
            enabled: flag(properties, "Enabled", true),
            auto_localize: flag(properties, "AutoLocalize", true),
            space: None,
            display_order: integer(properties, "DisplayOrder", 0),
            core: starter::in_core_gui(dom, referent),
            device_safe: constraints::device_safe(properties),
            under_topbar: starter::player_gui().is_some() && constraints::under_topbar(properties),
            in_topbar: starter::player_gui().is_some() && constraints::in_topbar(properties),
            global_z_index: constraints::global_z_index(properties),
            clip_to_safe_area: constraints::clip_to_safe_area(properties),
            list: layout_of(dom, database, styles, instance.children()),
            padding: constraints::constraints(dom, database, styles, instance.children()).padding,
            roots: Arc::new(roots),
            groups: Arc::new(groups),
        });
        // A `ScreenGui` never nests inside another, and its own children are
        // already read above.
        return;
    }
    let billboard = database.is_subclass_of(instance.class(), BILLBOARD_CLASS);
    if billboard || database.is_subclass_of(instance.class(), SURFACE_CLASS) {
        let properties = &styles.properties_of(instance);
        let (roots, groups) = elements(dom, database, styles, making, instance.children());
        // Without a part to measure, a `SurfaceGui` in its default
        // `PixelsPerStud` mode has no face to count pixels over, and falls
        // back to the default canvas; the scene's own canvas wins wherever
        // it placed one (see `renderer::gui`).
        let canvas = match billboard {
            true => billboard_canvas(span(properties, "Size")),
            false => surface_canvas(properties, [0.0, 0.0]),
        };
        into.push(Screen {
            referent,
            enabled: flag(properties, "Enabled", true),
            auto_localize: flag(properties, "AutoLocalize", true),
            space: Some(canvas),
            display_order: 0,
            core: false,
            device_safe: false,
            under_topbar: false,
            in_topbar: false,
            global_z_index: constraints::global_z_index(properties),
            clip_to_safe_area: false,
            list: layout_of(dom, database, styles, instance.children()),
            padding: None,
            roots: Arc::new(roots),
            groups: Arc::new(groups),
        });
        return;
    }
    for &child in instance.children() {
        gather(dom, database, styles, making, child, into);
    }
}

/// What one container holds: its own `GuiObject` children in tree order, and
/// a [`Group`] for every `Folder` child that holds elements of its own.
pub(super) fn elements(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    styles: &Styled,
    making: &mut Making,
    children: &[Ref],
) -> (Vec<Node>, Vec<Group>) {
    let mut nodes = Vec::new();
    let mut groups = Vec::new();
    for &child in children {
        let Some(instance) = dom.get(child) else {
            continue;
        };
        // The class is asked here rather than left to `element`, which also
        // answers `None` for a `Visible = false` element, a subtree Roblox
        // hides whole, and that must not be walked around.
        if database.is_subclass_of(instance.class(), ELEMENT_CLASS) {
            if let Some(node) = element(dom, database, styles, making, child) {
                nodes.push(node);
            }
            continue;
        }
        // A `Script`, a `Configuration`, a `Model`, anything else ends the
        // tree: Studio draws nothing hung off one, in edit view or in Play.
        if !database.is_subclass_of(instance.class(), FOLDER_CLASS) {
            continue;
        }
        let (children, groups_of) = elements(dom, database, styles, making, instance.children());
        let group = Group {
            at: nodes.len(),
            layout: layout_of(dom, database, styles, instance.children()),
            children,
            groups: groups_of,
        };
        if !group.is_empty() {
            groups.push(group);
        }
    }
    (nodes, groups)
}

/// One `GuiObject` read into a [`Node`], or `None` where it is not drawable.
///
/// A class this viewer has no special handling for still becomes a node: an
/// unknown `GuiObject` subclass draws its background like a `Frame` rather
/// than vanishing.
fn element(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    styles: &Styled,
    making: &mut Making,
    referent: Ref,
) -> Option<Node> {
    let instance = dom.get(referent)?;
    let class = instance.class();
    if !database.is_subclass_of(class, ELEMENT_CLASS) {
        return None;
    }

    let properties = &styles.properties_of(instance);
    // Roblox hides a whole subtree behind an invisible ancestor, so the
    // children never have to be read at all.
    if !flag(properties, "Visible", true) {
        return None;
    }

    let constraints = constraints(dom, database, styles, instance.children());
    let (children, groups) = elements(dom, database, styles, making, instance.children());
    let group = database
        .is_subclass_of(class, GROUP_CLASS)
        .then(|| group::group(properties));

    Some(Node {
        referent,
        name: instance.name().to_string(),
        auto_localize: flag(properties, "AutoLocalize", true),
        layout_order: integer(properties, "LayoutOrder", 0),
        position: span(properties, "Position"),
        size: span(properties, "Size"),
        anchor: vector2(properties, "AnchorPoint"),
        rotation: degrees(properties, "Rotation"),
        background: color(properties, "BackgroundColor3", [1.0, 1.0, 1.0]),
        background_alpha: alpha(properties, "BackgroundTransparency"),
        border: integer(properties, "BorderSizePixel", 1).max(0) as f32,
        border_color: color(properties, "BorderColor3", DEFAULT_BORDER),
        border_mode: border_mode(properties),
        clips: group.is_some() || flag(properties, "ClipsDescendants", false),
        z_index: integer(properties, "ZIndex", 1),
        automatic_size: automatic_size(properties),
        size_constraint: size_axes(properties),
        constraints,
        fill: fill(properties),
        text: is_text(database, class).then(|| {
            text::text(
                properties,
                database.is_subclass_of(class, TEXT_BOX_CLASS),
                constraints.text_size_bounds,
            )
        }),
        list: layout_of(dom, database, styles, instance.children()),
        flex: layouts::flex_item(dom, database, styles, instance.children()),
        corner: corner::read(dom, database, styles, instance.children()),
        strokes: stroke::read(
            dom,
            database,
            styles,
            instance.children(),
            is_text(database, class),
        ),
        shadows: shadow::read(dom, database, styles, instance.children()),
        blur: blur::read(dom, database, styles, instance.children()),
        gradient: gradient::read(dom, database, styles, instance.children()),
        particles: modifiers(dom, database, instance.children(), flat::CLASS)
            .map(|emitter| flat::read(&styles.properties_of(emitter), emitter.referent()))
            .collect(),
        viewport: viewport::read(dom, database, instance, properties, making),
        scrolling: database
            .is_subclass_of(class, SCROLLING_CLASS)
            .then(|| scrolling::scrolling(properties)),
        group,
        children,
        groups,
    })
}

fn is_text(database: &ReflectionDatabase, class: &str) -> bool {
    TEXT_CLASSES
        .iter()
        .any(|text| database.is_subclass_of(class, text))
}

/// The children of `class` (or a subclass) among `children`, in tree order,
/// the pool every "first `UICorner`/`UIStroke`/`UIGradient`" is drawn from.
fn modifiers<'a>(
    dom: &'a WeakDom,
    database: &'a ReflectionDatabase,
    children: &'a [Ref],
    class: &'a str,
) -> impl Iterator<Item = &'a Instance> + 'a {
    children.iter().filter_map(move |&child| {
        let instance = dom.get(child)?;
        database
            .is_subclass_of(instance.class(), class)
            .then_some(instance)
    })
}
