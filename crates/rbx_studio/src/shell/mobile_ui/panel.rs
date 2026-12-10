//! Where a choice opens in the touch editor (the selection's More, an
//! enum, a colour, the tool options): a dock on the ground over a veil, its
//! header and hairlines, down the right edge on a wide screen and along the
//! bottom on an upright phone, and the rows a finger picks from.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::tokens;

use super::kit::{dock_header, glyph, icon, icon_button, target};

/// Where a choice opens: a dock-styled panel over a veil, docked to the
/// right edge on a wide screen and along the bottom on an upright phone,
/// the desktop's dock surface and hairlines rather than a sheet with a
/// handle.
pub(super) struct Panel {
    pub(super) id: &'static str,
    pub(super) title: SharedString,
    pub(super) bottom: bool,
    pub(super) max_height: Pixels,
}

impl Panel {
    pub(super) fn render(
        self,
        body: AnyElement,
        on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + Clone + 'static,
    ) -> AnyElement {
        let Panel {
            id,
            title,
            bottom,
            max_height,
        } = self;
        let close = icon_button(SharedString::from(format!("{id}-close")), IconName::Close)
            .on_click(on_close.clone());
        let surface = v_flex()
            .id(id)
            .occlude()
            .bg(tokens::dock())
            .border_1()
            .border_color(tokens::border2())
            .rounded(tokens::radius_container())
            .shadow(tokens::elevation())
            .overflow_hidden()
            .map(|this| {
                if bottom {
                    this.w_full().max_h(max_height)
                } else {
                    this.w(px(360.)).max_w(relative(0.6)).h_full()
                }
            })
            .child(dock_header(title, close))
            .child(
                div()
                    .id(SharedString::from(format!("{id}-body")))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(6.))
                    .child(body),
            );
        div()
            .absolute()
            .inset_0()
            .child(
                div()
                    .id(SharedString::from(format!("{id}-veil")))
                    .absolute()
                    .inset_0()
                    .occlude()
                    .bg(tokens::veil())
                    .on_click(on_close),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .p(px(6.))
                    .flex()
                    .map(|this| {
                        if bottom {
                            this.flex_col().justify_end()
                        } else {
                            this.justify_end()
                        }
                    })
                    .child(surface)
                    .with_animation(
                        SharedString::from(format!("{id}-in")),
                        Animation::new(super::SLIDE).with_easing(tokens::easing_soft),
                        move |this, delta| {
                            let shift = px(24. * (1. - delta));
                            let this = this.opacity(delta);
                            if bottom {
                                this.mb(-shift)
                            } else {
                                this.mr(-shift)
                            }
                        },
                    ),
            )
            .into_any_element()
    }
}

/// A full-width row in a panel: an icon and a label, a finger tall.
pub(super) fn row(
    id: impl Into<ElementId>,
    name: IconName,
    label_text: impl Into<SharedString>,
) -> Stateful<Div> {
    h_flex()
        .id(id.into())
        .w_full()
        .h(target())
        .px(px(12.))
        .gap(px(12.))
        .items_center()
        .rounded(tokens::radius())
        .text_color(tokens::text())
        .active(|this| this.bg(tokens::hover()))
        .child(
            div()
                .text_color(tokens::text_label())
                .child(icon(name, glyph())),
        )
        .child(div().flex_1().truncate().child(label_text.into()))
}
