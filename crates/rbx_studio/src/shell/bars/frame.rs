//! The ribbon's frame away from the top: a side column (grip, layout
//! switcher, the tabs as a grid, the groups going down) and the floating
//! box (Row B over the strip, on a raised card).

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::super::layout::BarPlace;
use super::super::ribbon::{column_width, tab_grid, Tab};
use super::super::Shell;
use super::{grip, BarId};
use crate::tokens;

/// The least width a side ribbon's tab cell may have; "Plugins" at the
/// tab text size fits with room on either side.
const TAB_CELL: f32 = 72.;

impl Shell {
    pub(super) fn side_ribbon(&mut self, place: BarPlace, cx: &mut Context<Self>) -> AnyElement {
        let width = column_width(
            f32::from(tokens::tile_width()),
            f32::from(tokens::stack_width()),
        );
        let inner = width - 16.;
        let (columns, _) = tab_grid(Tab::ALL.len(), inner, f32::from(tokens::scaled(TAB_CELL)));
        self.ribbon_tabs_nav
            .begin(&self.tab_order, Some(Tab::ALL.len()), cx);
        let mut cells = self.ribbon_tab_buttons(true, cx).into_iter().peekable();
        let mut rows = Vec::new();
        while cells.peek().is_some() {
            let row: Vec<AnyElement> = cells.by_ref().take(columns).collect();
            let missing = columns - row.len();
            // A short last row keeps the cells the width of the rows above.
            rows.push(
                h_flex()
                    .w_full()
                    .gap(px(4.))
                    .children(row)
                    .children((0..missing).map(|_| div().flex_1())),
            );
        }
        let anchor = match place {
            BarPlace::Right => Anchor::TopRight,
            _ => Anchor::TopLeft,
        };
        let header = v_flex()
            .flex_none()
            .w_full()
            .gap(px(6.))
            .px(px(8.))
            .pt(px(4.))
            .pb(px(8.))
            .border_b(px(1.))
            .border_color(tokens::border())
            .on_key_down(cx.listener(|shell, event: &KeyDownEvent, window, cx| {
                if shell.ribbon_tabs_nav.key(&event.keystroke, window, cx) {
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(grip(BarId::Ribbon, true, cx))
            .child(
                h_flex()
                    .w_full()
                    .justify_center()
                    .child(self.layout_switcher(anchor, cx)),
            )
            .children(rows);
        let ribbon = self.ribbon(place, cx);
        v_flex()
            .id("side-ribbon")
            .flex_none()
            .w(px(width))
            .h_full()
            .bg(tokens::chrome())
            .map(|this| match place {
                BarPlace::Right => this.border_l(px(1.)),
                _ => this.border_r(px(1.)),
            })
            .border_color(tokens::border())
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|shell, event: &MouseDownEvent, window, cx| {
                    shell.open_ribbon_menu(event.position, window, cx);
                }),
            )
            .child(header)
            .child(ribbon)
            .into_any_element()
    }

    /// The ribbon floating over the window: Row B over the strip, on a
    /// raised card no wider than the room right of where it sits.
    pub(in crate::shell) fn floating_ribbon(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.layout.bars().ribbon != BarPlace::Floating {
            return None;
        }
        let corner = self.float_corner(&BarId::Ribbon, self.layout.bars().ribbon_at, window);
        let room = window.viewport_size().width - corner.x - px(8.);
        let tabs = self.ribbon_tabs(true, cx);
        let strip = self.ribbon(BarPlace::Floating, cx);
        Some(
            v_flex()
                .id("floating-ribbon")
                .absolute()
                .left(corner.x)
                .top(corner.y)
                .max_w(room)
                .bg(tokens::chrome())
                .border_1()
                .border_color(tokens::border2())
                .rounded(tokens::radius())
                .shadow(tokens::elevation())
                .overflow_hidden()
                .occlude()
                .child(self.measure_float(&BarId::Ribbon, cx))
                .child(tabs)
                .child(strip)
                .with_animation(
                    "floating-ribbon-in",
                    Animation::new(tokens::DURATION_MENU).with_easing(tokens::easing_soft),
                    |this, delta| this.opacity(delta),
                )
                .into_any_element(),
        )
    }
}
