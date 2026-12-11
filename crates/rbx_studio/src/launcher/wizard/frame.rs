//! The sign-in window's rail (what signing in gives, and where the sign-in
//! is kept) and its footer.

use super::ui::{self, Weight};
use crate::tokens;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;

use super::*;

impl Wizard {
    pub(super) fn rail(&self) -> impl IntoElement {
        let point = |glyph: &'static str, title: &'static str, text: &'static str| {
            h_flex()
                .items_start()
                .gap(px(10.))
                .px(px(10.))
                .py(px(8.))
                .child(
                    h_flex()
                        .size(px(26.))
                        .flex_none()
                        .rounded(px(6.))
                        .items_center()
                        .justify_center()
                        .bg(tokens::accent_soft())
                        .text_color(ui::accent())
                        .child(ui::icon(glyph, 14.)),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(1.))
                        .child(
                            ui::text(12.5, 17.)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(tokens::text())
                                .child(title),
                        )
                        .child(ui::text(11., 15.).text_color(tokens::text3()).child(text)),
                )
        };
        v_flex()
            .w(px(240.))
            .flex_none()
            .gap(px(4.))
            .pt(px(24.))
            .px(px(14.))
            .pb(px(20.))
            .bg(ui::bg())
            .border_r_1()
            .border_color(tokens::border())
            .child(
                v_flex()
                    .gap(px(2.))
                    .px(px(10.))
                    .pb(px(14.))
                    .child(
                        ui::text(14., 20.)
                            .font_weight(FontWeight::BOLD)
                            .text_color(tokens::text())
                            .child(self.title()),
                    )
                    .child(
                        ui::text(11.5, 16.)
                            .text_color(tokens::text2())
                            .child(t!("launcher5-rail-one-minute")),
                    ),
            )
            .child(point(
                "gamepad-2",
                t!("launcher5-open-games"),
                t!("launcher5-welcome-games-body"),
            ))
            .child(point(
                "cloud-upload",
                t!("launcher5-welcome-publish"),
                t!("launcher5-welcome-publish-body"),
            ))
            .child(point(
                "users",
                t!("signin-rail-team"),
                t!("signin-rail-team-body"),
            ))
            .child(div().flex_1())
            .child(
                h_flex()
                    .items_start()
                    .gap(px(8.))
                    .p(px(12.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(tokens::border())
                    .text_color(tokens::text2())
                    .child(ui::icon("shield-check", 14.).flex_none())
                    .child(
                        ui::text(11., 16.)
                            .flex_1()
                            .min_w_0()
                            .child(t!("launcher5-rail-note")),
                    ),
            )
    }

    pub(super) fn footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let primary: AnyElement = if self.signed_in.is_some() && !self.saving {
            ui::button(
                "wizard-next",
                t!("launcher5-continue"),
                Weight::Primary,
                false,
            )
            .min_w(px(112.))
            .on_click(cx.listener(|this, _, window, cx| this.finish(window, cx)))
            .into_any_element()
        } else {
            ui::disabled_button("wizard-next", t!("launcher5-continue"))
                .min_w(px(112.))
                .into_any_element()
        };
        h_flex()
            .h(px(64.))
            .flex_none()
            .items_center()
            .gap(px(8.))
            .px(px(32.))
            .border_t_1()
            .border_color(tokens::border())
            .when(self.signed_in.is_none(), |this| {
                this.child(
                    ui::button("wizard-skip", t!("launcher5-skip"), Weight::Ghost, false)
                        .on_click(cx.listener(|this, _, window, cx| this.skip(window, cx))),
                )
            })
            .child(div().flex_1())
            .when(self.login_failed(cx), |this| {
                this.child(
                    ui::button(
                        "wizard-retry",
                        t!("launcher5-try-again"),
                        Weight::Secondary,
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.retry_login(cx))),
                )
            })
            .child(primary)
    }
}
