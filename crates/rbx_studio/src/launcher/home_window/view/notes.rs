//! My Games' notes and the add-by-link row: the partial-listing warning,
//! the group-off note, the empty state.

use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::launcher::home_window::{HomeWindow, LinkState};
use crate::launcher::ui::{self, Weight};
use crate::tokens;

impl HomeWindow {
    pub(super) fn partial_note(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .items_start()
            .gap(px(12.))
            .pt(px(12.))
            .px(px(14.))
            .pb(px(14.))
            .rounded(px(8.))
            .border_1()
            .border_color(tokens::border())
            .bg(ui::panel2())
            .child(
                div()
                    .pt(px(1.))
                    .text_color(tokens::warning())
                    .child(ui::icon("triangle-alert", 16.)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(10.))
                    .child(
                        h_flex()
                            .items_start()
                            .gap(px(12.))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(1.))
                                    .child(
                                        ui::text(12.5, 17.)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(tokens::text())
                                            .child(t!("launcher2-private-hidden-title")),
                                    )
                                    .child(
                                        ui::text(12., 17.)
                                            .text_color(tokens::text2())
                                            .child(t!("launcher2-private-hidden-body")),
                                    ),
                            )
                            .child(
                                ui::button(
                                    "note-manage",
                                    t!("launcher2-manage-key"),
                                    Weight::Secondary,
                                    true,
                                )
                                .on_click(cx.listener(|this, _, _, cx| this.manage_key(cx))),
                            ),
                    )
                    .child(self.link_row(cx)),
            )
    }

    /// The 420 px link field, Add, and the error line under them.
    pub(super) fn link_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.link_state.clone();
        let resolving = state == LinkState::Resolving;
        let value = self.link.read(cx).value();
        let empty = value.trim().is_empty();
        let ellipsized = !empty && (!self.link_focused || resolving);
        let border = match state {
            LinkState::Resolving => tokens::accent_line(),
            LinkState::Idle => tokens::border(),
            _ => ui::red_line(),
        };
        let error: Option<(String, bool)> = match state {
            LinkState::NotALink => Some((t!("launcher2-link-invalid").into(), false)),
            LinkState::NoPlace(id) => Some((t!("launcher2-link-no-place", id = id), false)),
            LinkState::NoAccess => Some((t!("launcher2-link-no-access").into(), true)),
            LinkState::Unreachable => Some((t!("launcher2-link-unreachable").into(), false)),
            _ => None,
        };
        v_flex()
            .child(
                h_flex()
                    .gap(px(8.))
                    .items_center()
                    .child(
                        ui::field_frame(Some(420.), ui::panel(), border, "link")
                            .child(
                                div()
                                    .id("link-field")
                                    .relative()
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    .child(
                                        Input::new(&self.link)
                                            .appearance(false)
                                            .disabled(resolving)
                                            .h_full()
                                            .px(px(0.))
                                            .font_family(tokens::font_mono())
                                            .text_size(px(11.5))
                                            .text_color(if ellipsized {
                                                gpui_kit::transparent_black().into()
                                            } else {
                                                tokens::text()
                                            }),
                                    )
                                    .when(ellipsized, |this| {
                                        this.child(
                                            div()
                                                .absolute()
                                                .inset_0()
                                                .flex()
                                                .items_center()
                                                .bg(ui::panel())
                                                .cursor_text()
                                                .child(
                                                    ui::mono(11.5, 16.)
                                                        .w_full()
                                                        .truncate()
                                                        .text_color(tokens::text())
                                                        .child(value.clone()),
                                                ),
                                        )
                                    })
                                    .on_click({
                                        let focus = self.link.read(cx).focus_handle(cx);
                                        move |_, window, cx| focus.focus(window, cx)
                                    }),
                            )
                            .when(resolving, |this| {
                                this.child(
                                    h_flex()
                                        .flex_none()
                                        .gap(px(6.))
                                        .text_size(px(11.5))
                                        .line_height(px(16.))
                                        .text_color(tokens::text2())
                                        .child(ui::spinner("link-resolving", 12.))
                                        .child(t!("launcher2-resolving")),
                                )
                            }),
                    )
                    .child(if empty || resolving || crate::offline::blocked() {
                        ui::disabled_button("link-add", t!("launcher2-add"))
                            .w(px(64.))
                            .h(px(32.))
                            .px(px(0.))
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .into_any_element()
                    } else {
                        ui::button("link-add", t!("launcher2-add"), Weight::Primary, false)
                            .w(px(64.))
                            .h(px(32.))
                            .px(px(0.))
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .on_click(cx.listener(|this, _, window, cx| this.add_link(window, cx)))
                            .into_any_element()
                    }),
            )
            .children(error.map(|(line, manage)| {
                h_flex()
                    .items_center()
                    .gap(px(6.))
                    .mt(px(6.))
                    .text_size(px(11.5))
                    .line_height(px(16.))
                    .text_color(ui::red())
                    .child(ui::icon("circle-alert", 12.))
                    .child(line)
                    .when(manage, |this| {
                        this.child(
                            div()
                                .id("link-manage")
                                .ml(px(4.))
                                .text_color(ui::accent())
                                .font_weight(FontWeight::SEMIBOLD)
                                .cursor_pointer()
                                .child(t!("launcher2-manage-key"))
                                .on_click(cx.listener(|this, _, _, cx| this.manage_key(cx))),
                        )
                    })
            }))
    }

    pub(super) fn groups_off_note(
        &self,
        width: Option<f32>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        h_flex()
            .when_some(width, |this, w| this.w(px(w)))
            .items_center()
            .gap(px(12.))
            .py(px(12.))
            .px(px(14.))
            .rounded(px(8.))
            .border_1()
            .border_color(tokens::border())
            .bg(ui::panel2())
            .child(div().text_color(ui::accent()).child(ui::icon("users", 16.)))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(1.))
                    .child(
                        ui::text(12.5, 17.)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(tokens::text())
                            .child(t!("launcher2-groups-off-title")),
                    )
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap(px(4.))
                            .text_size(px(12.))
                            .line_height(px(17.))
                            .text_color(tokens::text2())
                            .child(t!("launcher2-groups-off-before-scope"))
                            .child(
                                ui::mono(11., 17.)
                                    .text_color(tokens::text())
                                    .child("legacy-group:manage"),
                            )
                            .child(t!("launcher2-groups-off-after-scope")),
                    ),
            )
            .child(
                ui::button(
                    "groups-manage",
                    t!("launcher2-manage-key"),
                    Weight::Secondary,
                    true,
                )
                .on_click(cx.listener(|this, _, _, cx| this.manage_key(cx))),
            )
    }

    pub(super) fn empty_state(
        &self,
        title: &'static str,
        text: String,
        with_link: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        v_flex()
            .gap(px(20.))
            .child(
                v_flex()
                    .flex_none()
                    .items_center()
                    .gap(px(12.))
                    .pt(px(64.))
                    .pb(px(8.))
                    .child(
                        h_flex()
                            .size(px(56.))
                            .rounded(px(14.))
                            .bg(ui::panel2())
                            .border_1()
                            .border_color(tokens::border())
                            .items_center()
                            .justify_center()
                            .text_color(tokens::text2())
                            .child(ui::icon("folder", 22.)),
                    )
                    .child(
                        ui::text(16., 22.)
                            .font_weight(FontWeight::BOLD)
                            .text_color(tokens::text())
                            .child(title),
                    )
                    .child(
                        ui::text(12.5, 19.)
                            .max_w(px(480.))
                            .text_center()
                            .text_color(tokens::text2())
                            .child(text),
                    )
                    .when(with_link, |this| {
                        this.child(div().mt(px(6.)).child(self.link_row(cx)))
                    })
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .mt(px(4.))
                            .child(
                                ui::icon_button(
                                    "empty-manage",
                                    "key-round",
                                    t!("launcher2-manage-key"),
                                    Weight::Secondary,
                                    false,
                                )
                                .on_click(cx.listener(|this, _, _, cx| this.manage_key(cx))),
                            )
                            .child(
                                ui::external_button(
                                    "empty-dashboard",
                                    t!("launcher2-open-dashboard"),
                                    Weight::Secondary,
                                    false,
                                )
                                .on_click(|_, _, cx| {
                                    cx.open_url(rbx_cloud::DASHBOARD_API_KEYS_URL)
                                }),
                            ),
                    ),
            )
            .when(self.groups_off(), |this| {
                this.child(
                    h_flex()
                        .justify_center()
                        .child(self.groups_off_note(Some(640.), cx)),
                )
            })
    }
}
