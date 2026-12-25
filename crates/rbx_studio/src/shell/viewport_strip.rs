//! The strip over the 3D view, as Studio has it: the device being
//! simulated and the controller on the left, the network and graphics
//! quality on the right.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::chrome::Trigger;
use super::menu::{self, MenuId};
use super::quality::{quality_labels, quality_row};
use super::Shell;
use crate::tokens;
use rbx_viewer::QualityLevel;

/// One of the strip's dropdowns: icon, value, chevron. `on` wears the
/// accent, for a simulation that is changing what the view shows.
pub(super) fn pill(
    id: impl Into<ElementId>,
    icon: IconName,
    value: impl Into<SharedString>,
    on: bool,
) -> Stateful<Div> {
    h_flex()
        .id(id.into())
        .flex_none()
        .h(px(24.))
        .pl(px(8.))
        .pr(px(6.))
        .gap(px(6.))
        .items_center()
        .rounded(tokens::radius())
        .border_1()
        .cursor_pointer()
        .text_size(tokens::text_sm())
        .line_height(tokens::line_sm())
        .map(|this| match on {
            true => this
                .bg(tokens::accent_soft())
                .border_color(tokens::accent_line())
                .text_color(tokens::check_on()),
            false => this
                .bg(tokens::field_select())
                .border_color(tokens::border())
                .text_color(tokens::text_label()),
        })
        .hover(|this| {
            tokens::hover_fx(this)
                .bg(tokens::hover())
                .text_color(tokens::text_full())
        })
        .focus_visible(|this| this.shadow(tokens::focus_ring(tokens::chrome())))
        .child(Icon::new(icon).size(px(13.)))
        .child(value.into())
        .child(Icon::new(IconName::ChevronDown).size(px(10.)))
}

/// A square glyph button of the strip.
fn glyph(id: &'static str, icon: IconName, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .size(px(24.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(tokens::radius())
        .cursor_pointer()
        .text_color(tokens::text_label())
        .hover(|this| {
            tokens::hover_fx(this)
                .bg(tokens::hover())
                .text_color(tokens::text_full())
        })
        .focus_visible(|this| this.shadow(tokens::focus_ring(tokens::chrome())))
        .tooltip(move |window, cx| super::tooltip::text(label, window, cx))
        .child(Icon::new(icon).size(px(14.)))
}

impl Shell {
    pub(super) fn viewport_strip(&self, cx: &mut Context<Self>) -> AnyElement {
        h_flex()
            .id("viewport-strip")
            .w_full()
            .h(px(32.))
            .flex_none()
            .px(px(8.))
            .gap(px(4.))
            .items_center()
            .bg(tokens::chrome())
            .border_b_1()
            .border_color(tokens::border())
            .child(self.device_pill(cx))
            .children(self.rotate_glyph(cx))
            .child(
                glyph(
                    "viewport-controller",
                    IconName::Gamepad2,
                    t!("ribbon-controller"),
                )
                .track_focus(&self.tab_order.claim(cx))
                .on_click(cx.listener(|shell, _, _, cx| shell.open_controller_emulator(cx))),
            )
            .child(div().flex_1())
            .child(self.network_pill(cx))
            .child(self.quality_pill(cx))
            .into_any_element()
    }

    /// The graphics quality, "Auto" or Studio's "Q6", and every level in
    /// its menu.
    fn quality_pill(&self, cx: &mut Context<Self>) -> AnyElement {
        let row = quality_row(self.quality_choice);
        let value: SharedString = match row {
            0 => t!("topbar-quality-auto").into(),
            level => format!("Q{level}").into(),
        };
        let items = quality_labels()
            .into_iter()
            .enumerate()
            .map(|(index, label)| {
                let mode = label.parse::<QualityLevel>().ok();
                let item = menu::item(label).checked(index == row);
                match mode {
                    Some(mode) => item.on_click(move |shell, cx| shell.set_quality(mode, cx)),
                    None => item.disabled(),
                }
            })
            .collect();
        menu::dropdown_at(
            self,
            MenuId::Quality,
            Trigger::new(pill("viewport-quality", IconName::Gauge, value, false))
                .tooltip(t!("topbar-quality-tooltip")),
            items,
            Anchor::TopRight,
            cx,
        )
        .into_any_element()
    }
}
