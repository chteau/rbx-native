//! The touch editor's controls: the desktop's own, drawn for a finger.
//!
//! Nothing here is a new look. A tile is the ribbon's tile, a dock header is
//! a dock's solo title, a field is the Properties field box, a switch is
//! its pill, a panel is a dock on the ground with the desktop's hairlines.
//! Every colour, radius, weight and font is the desktop's token, so the
//! active theme drives the touch layout exactly as it drives the desktop,
//! Light and High Contrast and installed themes included, and nothing in it
//! belongs to one phone platform. Only the sizes change: type is the
//! desktop's step times [`TOUCH`], and anything a finger has to hit stands
//! on [`target`], WCAG 2.5.5's 44 that grows with the UI scale.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::tokens;

/// How much larger than the desktop the touch layout sets its type: held at
/// arm's length rather than read off a monitor, and tapped rather than
/// pointed at.
pub(super) const TOUCH: f32 = 1.25;

/// The square every touch control at least fills.
pub(super) fn target() -> Pixels {
    tokens::primary_target()
}

/// Body text: a row's name, a value.
pub(super) fn text() -> Pixels {
    tokens::text_md() * TOUCH
}

/// A dock's title, a section's name, a hint.
pub(super) fn text_small() -> Pixels {
    tokens::text_sm() * TOUCH
}

/// A tile's label.
pub(super) fn label() -> Pixels {
    tokens::text_xs() * TOUCH
}

/// The ribbon's icon set, colour or outline as Settings says.
pub(super) fn icon(name: IconName, size: Pixels) -> AnyElement {
    crate::ribbon_icons::glyph(name, size)
}

/// The glyph size inside an icon button.
pub(super) fn glyph() -> Pixels {
    tokens::ribbon_icon() * 0.9
}

/// The desktop's chrome icon button (`chrome::icon_button`), finger-sized:
/// a bare glyph in the label colour that lights on press. Icon-only buttons
/// keep to glyphs everyone reads the same (undo, close, settings).
pub(super) fn icon_button(id: impl Into<ElementId>, name: IconName) -> Stateful<Div> {
    div()
        .id(id.into())
        .flex_none()
        .size(target())
        .flex()
        .items_center()
        .justify_center()
        .rounded(tokens::radius())
        .text_color(tokens::text_label())
        .active(|this| {
            this.bg(tokens::ribbon_tab_active())
                .text_color(tokens::text_full())
        })
        .child(icon(name, glyph()))
}

/// A ribbon tile, icon over label, a finger tall. It grows with its label
/// where it has room; where its width is set (the rail), a label longer
/// than the tile ends in an ellipsis, as on the desktop ribbon.
pub(super) fn tile(
    id: impl Into<ElementId>,
    name: IconName,
    label_text: impl Into<SharedString>,
) -> Stateful<Div> {
    v_flex()
        .id(id.into())
        .relative()
        .flex_none()
        .min_w(target())
        .min_h(target() + px(10.))
        .px(px(4.))
        .py(px(6.))
        .gap(tokens::ribbon_tile_gap())
        .items_center()
        .justify_center()
        .rounded(tokens::radius())
        .when_some(
            tokens::on_surface(tokens::tile(), tokens::chrome()),
            |this, bg| this.bg(bg),
        )
        .text_size(label())
        .line_height(label() * 1.25)
        .text_color(tokens::text_label())
        .active(|this| {
            this.bg(tokens::ribbon_tab_active())
                .text_color(tokens::text_full())
        })
        .child(icon(name, tokens::ribbon_icon()))
        .child(
            div()
                .max_w_full()
                .text_center()
                .truncate()
                .child(label_text.into()),
        )
}

/// A tile for a pane or a mode, lit while it shows: the desktop's dock
/// toggle tile.
pub(super) fn toggle_tile(
    id: impl Into<ElementId>,
    name: IconName,
    label_text: impl Into<SharedString>,
    on: bool,
) -> Stateful<Div> {
    super::super::Shell::lit(tile(id, name, label_text), on)
}

/// A transform tool's tile, in the tool's own accent while it is the one in
/// use: the ribbon's three cues (wash, border, tinted icon).
pub(super) fn tool_tile(
    id: impl Into<ElementId>,
    name: IconName,
    label_text: impl Into<SharedString>,
    accent: Option<Rgba>,
) -> Stateful<Div> {
    let tile = tile(id, name, label_text);
    match accent {
        Some(accent) => super::super::ribbon::selected(tile, accent),
        None => tile,
    }
}

/// What floating tools over the 3D view sit on: the ribbon's surface, a
/// hairline, the desktop's container radius.
pub(super) fn bar() -> Div {
    h_flex()
        .p(px(4.))
        .gap(px(2.))
        .items_center()
        .bg(tokens::chrome())
        .border_1()
        .border_color(tokens::border())
        .rounded(tokens::radius_container())
}

/// The hairline between groups in a [`bar`], as between ribbon groups.
pub(super) fn bar_divider() -> Div {
    div()
        .flex_none()
        .w(px(1.))
        .h(target() * 0.6)
        .mx(px(2.))
        .bg(tokens::border())
}

/// A dock's header strip: its title as a solo dock tab wears it, bold on
/// the dock's own ground, then `trailing` (the dock's buttons), over the
/// hairline the desktop closes a toolbar strip with.
pub(super) fn dock_header(title: impl Into<SharedString>, trailing: impl IntoElement) -> Div {
    h_flex()
        .w_full()
        .h(target() + px(4.))
        .flex_none()
        .items_center()
        .pl(px(14.))
        .pr(px(2.))
        .gap(px(2.))
        .border_b_1()
        .border_color(tokens::border())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(text_small())
                .font_weight(tokens::WEIGHT_BOLD)
                .text_color(tokens::text_strong())
                .child(title.into()),
        )
        .child(trailing)
}

/// A property section's header, the desktop's chevron and caps name, as a
/// row a finger can fold.
pub(super) fn section_header(id: impl Into<ElementId>, name: &str, open: bool) -> Stateful<Div> {
    h_flex()
        .id(id.into())
        .w_full()
        .h(target())
        .flex_none()
        .items_center()
        .gap(px(6.))
        .px(px(12.))
        .text_size(label())
        .font_weight(tokens::WEIGHT_BOLD)
        .text_color(tokens::text3())
        .active(|this| this.bg(tokens::hover()))
        .child(icon(
            if open {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            },
            label(),
        ))
        .child(div().flex_1().truncate().child(name.to_uppercase()))
}

/// The Properties field box, a finger tall: what a value to type, an enum
/// to pick or a stepper sits in.
pub(super) fn field() -> Div {
    super::super::rows::field_box()
        .w_auto()
        .h(target())
        .text_size(text())
}

/// A segmented control's track, the Settings window's (dock ground, a
/// hairline): [`segment`]s go in it.
pub(super) fn segmented() -> Div {
    h_flex()
        .flex_none()
        .gap(px(2.))
        .p(px(2.))
        .border_1()
        .border_color(tokens::border())
        .rounded(tokens::radius())
        .bg(tokens::dock())
}

/// One choice in a [`segmented`] track, lit while chosen.
pub(super) fn segment(
    id: impl Into<ElementId>,
    label_text: impl Into<SharedString>,
    on: bool,
) -> Stateful<Div> {
    h_flex()
        .id(id.into())
        .flex_1()
        .h(target() - px(6.))
        .px(px(14.))
        .items_center()
        .justify_center()
        .rounded(tokens::radius_segment())
        .text_size(text_small())
        .map(|this| {
            if on {
                this.bg(tokens::accent_soft())
                    .text_color(tokens::check_on())
                    .font_weight(tokens::WEIGHT_SEMIBOLD)
            } else {
                this.text_color(tokens::text2())
                    .active(|this| this.bg(tokens::hover()))
            }
        })
        .child(label_text.into())
}

/// The Properties switch, at touch size.
pub(super) fn switch(on: bool) -> Div {
    super::super::rows::toggle_pill_at(Some(on), TOUCH * 1.3)
}

/// The Properties slider's rail and grip for `value` (0 to 1), at touch
/// size; the row around it takes the finger.
pub(super) fn slider_rail(value: f32) -> Div {
    let thumb = tokens::slider_thumb() * TOUCH * 1.4;
    div()
        .relative()
        .w_full()
        .h(target())
        .flex()
        .items_center()
        .child(
            div()
                .w_full()
                .h(tokens::slider_rail())
                .rounded_full()
                .bg(tokens::track())
                .child(
                    div()
                        .h_full()
                        .w(relative(value.clamp(0., 1.)))
                        .rounded_full()
                        .bg(tokens::check_on()),
                ),
        )
        .child(
            // The grip's travel stops flush inside both ends, as the
            // desktop slider's does.
            div().absolute().inset_0().right(thumb).child(
                div()
                    .absolute()
                    .left(relative(value.clamp(0., 1.)))
                    .top(relative(0.5))
                    .mt(-(thumb / 2.))
                    .size(thumb)
                    .rounded_full()
                    .bg(tokens::text_full()),
            ),
        )
}

/// A dock's empty state: a glyph and a line of muted text, centred.
pub(super) fn empty(name: IconName, line: &'static str) -> AnyElement {
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .p(px(24.))
        .text_color(tokens::text3())
        .child(icon(name, tokens::ribbon_icon() * 1.4))
        .child(
            div()
                .text_center()
                .text_size(text_small())
                .child(line),
        )
        .into_any_element()
}
