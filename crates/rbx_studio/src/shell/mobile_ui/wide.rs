//! A phone on its side and a tablet: the rail of pane tiles down the left
//! edge, the docks the screen has room for (one on a phone, one each side
//! on a tablet) and the 3D view between them, Undo, Redo and Play floating
//! over its corner.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::mobile::layout::{Form, Pane, Prefs, Side};
use crate::tokens;

use super::super::Shell;
use super::walkthrough::{self, Spot};
use super::{kit, pane_face, DOCK_LANDSCAPE, DOCK_TABLET, RAIL, SLIDE};

impl Shell {
    /// A phone on its side or a tablet: the rail, the docks the layout has
    /// room for, and the 3D view between them.
    pub(super) fn m_wide(
        &mut self,
        form: Form,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let prefs = self.mobile.prefs().clone();
        let (left, right) = match form {
            Form::Tablet => (prefs.left, prefs.right),
            _ => (prefs.dock, None),
        };
        let left = left.map(|pane| self.m_dock(form, pane, Side::Left, window, cx));
        let right = right.map(|pane| self.m_dock(form, pane, Side::Right, window, cx));
        let scene = self.mobile_scene(window, cx);
        h_flex()
            .size_full()
            .when(!prefs.rail_hidden, |this| {
                this.child(self.m_rail(form, &prefs, cx))
            })
            .children(left)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .relative()
                    .child(scene)
                    .child(
                        // A running game keeps its own buttons along the top
                        // and in the bottom corners (the menu and chat, the
                        // thumbstick and Jump): Stop waits at the bottom's
                        // middle, where the tools were.
                        div()
                            .absolute()
                            .map(|this| match self.mobile_playing() {
                                true => this
                                    .bottom(px(12.))
                                    .left_0()
                                    .right_0()
                                    .flex()
                                    .justify_center(),
                                false => this.top(px(8.)).left(px(8.)),
                            })
                            .child(self.m_view_bar(prefs.rail_hidden, cx)),
                    ),
            )
            .children(right)
            .into_any_element()
    }

    /// Undo, Redo and Play over the 3D view's top left corner (the axis
    /// indicator keeps the right), behind the button that brings the rail
    /// back when it is put away; only Stop while a game runs.
    pub(super) fn m_view_bar(
        &mut self,
        rail_hidden: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        kit::bar()
            .id("m-view-bar")
            .occlude()
            .when(rail_hidden, |this| {
                this.child(
                    kit::icon_button("m-rail-show", IconName::PanelLeftOpen).on_click(cx.listener(
                        |shell, _, _, cx| {
                            shell.mobile.prefs().rail_hidden = false;
                            shell.mobile.save();
                            cx.notify();
                        },
                    )),
                )
                .child(kit::bar_divider())
            })
            .when(!self.mobile_playing(), |this| {
                this.child(self.m_undo_redo(cx)).child(kit::bar_divider())
            })
            .child(self.m_play_button(cx))
    }

    /// The ribbon's tiles on their side: a tile per pane, lit while its dock
    /// shows, then Settings and the button that puts the rail away.
    pub(super) fn m_rail(
        &mut self,
        form: Form,
        prefs: &Prefs,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let spots = self.mobile.walk.spots();
        v_flex()
            .id("m-rail")
            .w(px(RAIL))
            .flex_none()
            .h_full()
            .p(px(4.))
            .gap(px(2.))
            .bg(tokens::chrome())
            .border_r_1()
            .border_color(tokens::border())
            .overflow_y_scroll()
            .children(Pane::ALL.into_iter().map(|pane| {
                let (glyph, label) = pane_face(pane);
                kit::toggle_tile(
                    ("m-rail", pane as usize),
                    glyph,
                    label,
                    prefs.showing(form, pane),
                )
                // A phone on its side is short: the rail's tiles keep to
                // the finger target so all of it fits.
                .w_full()
                .min_h(kit::target())
                .py(px(3.))
                .child(walkthrough::measure(&spots, Spot::Tab(pane.tab())))
                .on_click(cx.listener(move |shell, _, _, cx| {
                    shell.mobile.prefs().toggle(form, pane);
                    shell.mobile.save();
                    cx.notify();
                }))
            }))
            .child(div().flex_1().min_h(px(4.)))
            .child(
                kit::tile(
                    "m-rail-settings",
                    IconName::Settings,
                    t!("ribbon3-settings"),
                )
                .w_full()
                .min_h(kit::target())
                .py(px(3.))
                .on_click(cx.listener(|shell, _, _, cx| shell.open_settings(cx))),
            )
            .child(h_flex().justify_center().child(
                kit::icon_button("m-rail-hide", IconName::PanelLeftClose).on_click(cx.listener(
                    |shell, _, _, cx| {
                        shell.mobile.prefs().rail_hidden = true;
                        shell.mobile.save();
                        cx.notify();
                    },
                )),
            ))
    }

    /// A dock beside the view: the pane's title strip and its body, with a
    /// hairline seam towards the view.
    pub(super) fn m_dock(
        &mut self,
        form: Form,
        pane: Pane,
        side: Side,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let body = self.m_pane_body(pane, window, cx);
        let width = if form == Form::Tablet {
            DOCK_TABLET
        } else {
            DOCK_LANDSCAPE.min(f32::from(window.viewport_size().width) * 0.4)
        };
        let close = kit::icon_button(("m-dock-close", pane as usize), IconName::Close).on_click(
            cx.listener(move |shell, _, _, cx| {
                shell.mobile.prefs().toggle(form, pane);
                shell.mobile.save();
                cx.notify();
            }),
        );
        v_flex()
            .id(("m-dock", pane as usize))
            .w(px(width))
            .flex_none()
            .h_full()
            .bg(tokens::dock())
            .map(|this| match side {
                Side::Left => this.border_r_1(),
                Side::Right => this.border_l_1(),
            })
            .border_color(tokens::border())
            .child(kit::dock_header(pane_face(pane).1, close))
            .child(div().flex_1().min_h_0().relative().child(body))
            .with_animation(
                ("m-dock-in", pane as usize),
                Animation::new(SLIDE).with_easing(tokens::easing_soft),
                move |this, delta| {
                    let shift = px(24. * (1. - delta));
                    match side {
                        Side::Left => this.opacity(delta).ml(-shift),
                        Side::Right => this.opacity(delta).mr(-shift),
                    }
                },
            )
            .into_any_element()
    }
}
