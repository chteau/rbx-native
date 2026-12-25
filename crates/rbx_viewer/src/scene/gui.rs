//! `ScreenGui` support: reading 2D overlay trees out of a DOM ([`plan`]) and
//! resolving their `UDim2` boxes against a viewport ([`layout`]), pure
//! geometry, independent of any GPU state.
//!
//! [`Scene::gui_screens`](super::Scene::gui_screens) is the only door in. The
//! split exists because the two halves change at different rates: a tree is
//! read once when the place is opened, while its pixel rects have to be
//! recomputed whenever the window is resized.
//!
//! [`space`] adds the two containers that draw the same tree somewhere other
//! than the screen: a `BillboardGui`'s canvas faces the camera in the world, a
//! `SurfaceGui`'s lies on one face of a part. Both reuse [`plan`] and
//! [`layout`] whole, the only thing that differs is the pixel rect the tree
//! resolves against, and where that rect ends up.
//!
//! [`style`] runs before all of it: a `StyleLink` applies a `StyleSheet`'s
//! rules to the tree it sits in, so [`plan`] reads each instance's properties
//! through that view rather than straight off the DOM.
//!
//! Text (`TextLabel`/`TextButton`/`TextBox`) is read into [`plan::Text`] and
//! measured through [`layout::TextMeasure`], which the renderer's typesetter
//! implements: shaping needs a font system, and none lives here. Of the
//! `UIComponent` family the layouts are read (see [`plan::Layout`]) along
//! with `UIFlexItem`, everything that changes an element's size,
//! `UIPadding`, `UIScale`, the `UIConstraint` classes, and the appearance
//! modifiers `UICorner`, `UIStroke`, `UIShadow` and `UIGradient`.

mod layout;
mod plan;
mod pseudo;
mod space;
mod style;
mod wheel;

pub(crate) use layout::script_bounds as gui_script_bounds;
pub use layout::SafeInsets;
pub(crate) use layout::{
    overflows, resolve_canvas_with, resolve_inset, screen_frame, Element, GradientPx, Grouped,
    ImageScale, Painted, ParticlesPx, PixelRect, Rect, ShadowPx, StrokePx, TextMeasure, Typeset,
};
#[cfg(test)]
pub(crate) use layout::{resolve, resolve_canvas, resolve_on_device, resolve_with, BlurPx};
pub(crate) use plan::image_placeholder as gui_image_placeholder;
pub(crate) use plan::read_text as gui_read_text;
#[cfg(test)]
pub(crate) use plan::GroupTint;
pub(crate) use plan::TextSpan;
pub(crate) use plan::BLUR_SIGMAS;
#[cfg(test)]
pub(crate) use plan::WHOLE_PLANS;
pub(crate) use plan::{
    plan, plan_root, span_face, Align, GradientKind, Join, Screen, Text, Tile, ViewCamera, Viewport,
};
pub use plan::{
    player_gui, rich_runs, set_player_gui, set_ui_blur, shows_screen, RichRun, NO_PLAYER_GUI,
};
pub use pseudo::{pseudo_localize, PseudoLocale, Translations};
pub(crate) use space::{
    placed_again, plan as plan_space, plan_one as plan_space_one, Anchor, SpaceGui, Unlisted,
};
pub(crate) use wheel::{scroll_target, ScrollWindow};
pub use wheel::{GuiScrolls, ScrollTarget, ThumbGrab};

#[cfg(test)]
mod tests;
