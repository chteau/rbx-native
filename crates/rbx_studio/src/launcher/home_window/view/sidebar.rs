//! Home's sidebar: brand, New place, Open file, the page links, and the
//! Discord card and the key card at the bottom.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::*;
use crate::launcher::home_window::{HomeWindow, KeyState, Page};
use crate::launcher::ui::{self};
use crate::tokens;

impl HomeWindow {
    /// `compact` on a phone: icons only, the cards left to the page.
    pub(super) fn sidebar(&self, compact: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let nav = |id: &'static str,
                   glyph: &'static str,
                   label: &'static str,
                   page: Page,
                   cx: &mut Context<Self>| {
            let active = self.page == page;
            h_flex()
                .id(id)
                .h(px(36.))
                .items_center()
                .gap(px(10.))
                .px(px(10.))
                .rounded(px(6.))
                .text_size(px(12.5))
                .line_height(px(17.))
                .cursor_pointer()
                .map(|this| {
                    if active {
                        this.bg(tokens::accent_soft())
                            .text_color(ui::accent())
                            .font_weight(FontWeight::SEMIBOLD)
                    } else {
                        this.text_color(tokens::text2()).hover(|this| {
                            let this = tokens::hover_fx(this);
                            this.bg(tokens::hover_subtle()).text_color(tokens::text())
                        })
                    }
                })
                .when(compact, |this| this.h(px(48.)).justify_center())
                .child(ui::icon(glyph, 16.))
                .when(!compact, |this| this.child(label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.page = page;
                    cx.notify();
                }))
        };
        v_flex()
            .id("home-sidebar")
            .w(px(if compact { SIDEBAR_COMPACT } else { SIDEBAR }))
            .flex_none()
            // A phone on its side is shorter than the cards: they scroll.
            .overflow_y_scroll()
            .gap(px(4.))
            .pt(px(18.))
            .px(px(if compact { 8. } else { 12. }))
            .pb(px(12.))
            .bg(ui::bg())
            .border_r_1()
            .border_color(tokens::border())
            .child(
                h_flex()
                    .h(px(32.))
                    .items_center()
                    .gap(px(10.))
                    .px(px(10.))
                    .mb(px(10.))
                    .child(
                        crate::shell::chrome::logo(16.)
                            .flex_none()
                            .text_color(ui::accent()),
                    )
                    .when(compact, |this| this.justify_center())
                    .when(!compact, |this| {
                        this.child(
                            ui::text(14., 20.)
                                .font_weight(FontWeight::BOLD)
                                .text_color(tokens::text())
                                .child("RbxNative"),
                        )
                    }),
            )
            .child(
                h_flex()
                    .id("home-new-place")
                    .h(px(36.))
                    .items_center()
                    .gap(px(10.))
                    .px(px(10.))
                    .rounded(px(6.))
                    .text_size(px(12.5))
                    .line_height(px(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(tokens::text())
                    .cursor_pointer()
                    .hover(|this| tokens::hover_fx(this).bg(tokens::hover_subtle()))
                    .child(
                        h_flex()
                            .size(px(20.))
                            .flex_none()
                            .rounded_full()
                            .bg(ui::accent())
                            .text_color(ui::bg())
                            .items_center()
                            .justify_center()
                            .child(ui::icon("plus", 13.)),
                    )
                    .when(compact, |this| this.h(px(48.)).justify_center())
                    .when(!compact, |this| this.child(t!("launcher3-new-place")))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.new_place(crate::home::Template::Baseplate, cx)
                    })),
            )
            .child(
                h_flex()
                    .id("home-open-file")
                    .h(px(36.))
                    .mb(px(6.))
                    .items_center()
                    .gap(px(10.))
                    .px(px(10.))
                    .rounded(px(6.))
                    .text_size(px(12.5))
                    .line_height(px(17.))
                    .text_color(tokens::text2())
                    .cursor_pointer()
                    .hover(|this| {
                        tokens::hover_fx(this)
                            .bg(tokens::hover_subtle())
                            .text_color(tokens::text())
                    })
                    .when(compact, |this| this.h(px(48.)).justify_center())
                    .child(ui::icon("folder-open", 16.))
                    .when(!compact, |this| this.child(t!("launcher3-open-file")))
                    .on_click(cx.listener(|this, _, _, cx| this.open_file(cx))),
            )
            .child(nav(
                "nav-home",
                "house",
                t!("launcher3-home"),
                Page::Home,
                cx,
            ))
            .child(nav(
                "nav-recent",
                "clock",
                t!("launcher3-recent"),
                Page::Recent,
                cx,
            ))
            .child(nav(
                "nav-games",
                "gamepad-2",
                t!("launcher3-my-games"),
                Page::MyGames,
                cx,
            ))
            .child(div().flex_1())
            .when(!compact, |this| {
                this.child(self.discord_card()).child(self.account_card(cx))
            })
    }

    /// "Join the Discord": help, feedback and release news, one click out.
    fn discord_card(&self) -> impl IntoElement {
        h_flex()
            .id("sidebar-discord")
            .mb(px(6.))
            .items_center()
            .gap(px(10.))
            .py(px(10.))
            .px(px(12.))
            .rounded(px(8.))
            .border_1()
            .border_color(tokens::border())
            .bg(ui::panel())
            .cursor_pointer()
            .hover(|this| tokens::hover_fx(this).bg(tokens::hover_subtle()))
            .child(
                h_flex()
                    .size(px(28.))
                    .flex_none()
                    .rounded_full()
                    .bg(tokens::accent_soft())
                    .items_center()
                    .justify_center()
                    .text_color(ui::accent())
                    .child(ui::icon("messages-square", 14.)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(1.))
                    .child(
                        ui::text(12., 16.)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(tokens::text())
                            .child(t!("launcher3-discord-title")),
                    )
                    .child(
                        ui::text(11., 15.)
                            .truncate()
                            .text_color(tokens::text2())
                            .child(t!("launcher3-discord-blurb")),
                    ),
            )
            .child(ui::icon("external-link", 13.).text_color(tokens::text3()))
            .on_click(|_, _, cx| cx.open_url(crate::crash_log::DISCORD_URL))
    }

    pub(super) fn account_card(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.has_key() {
            return v_flex()
                .gap(px(6.))
                .p(px(12.))
                .rounded(px(8.))
                .border_1()
                .border_color(tokens::border())
                .bg(ui::panel())
                .child(
                    h_flex()
                        .items_center()
                        .gap(px(8.))
                        .child(ui::icon("key-round", 14.).text_color(tokens::text2()))
                        .child(
                            ui::text(12., 16.)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(tokens::text())
                                .child(t!("launcher3-no-api-key")),
                        ),
                )
                .child(
                    ui::text(11., 15.)
                        .text_color(tokens::text2())
                        .child(t!("launcher3-no-api-key-body")),
                )
                .child(
                    ui::text(11.5, 16.)
                        .id("sidebar-set-up")
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ui::accent())
                        .cursor_pointer()
                        .hover(|this| tokens::hover_fx(this).text_color(tokens::text()))
                        .child(t!("launcher3-set-up-key"))
                        .on_click(cx.listener(|this, _, window, cx| this.set_up_key(window, cx))),
                )
                .into_any_element();
        }
        let (name, status, dot) = match &self.key {
            KeyState::Ready { owner, report } if report.ready() => {
                (owner.clone(), t!("launcher3-key-ready"), ui::green())
            }
            KeyState::Ready { owner, .. } => {
                (owner.clone(), t!("launcher3-key-attention"), ui::red())
            }
            other => {
                let status = match other {
                    KeyState::Checking => t!("launcher3-key-checking"),
                    _ if rbx_net::is_offline() => t!("launcher3-key-offline"),
                    _ => t!("launcher3-key-failed"),
                };
                let name = self.known_owner.clone();
                (
                    name.unwrap_or_else(|| t!("launcher3-your-key").to_string()),
                    status,
                    tokens::text3(),
                )
            }
        };
        let initial = name
            .chars()
            .next()
            .unwrap_or('?')
            .to_uppercase()
            .to_string();
        h_flex()
            .id("sidebar-account")
            .items_center()
            .gap(px(10.))
            .py(px(10.))
            .px(px(12.))
            .rounded(px(8.))
            .border_1()
            .border_color(tokens::border())
            .bg(ui::panel())
            .cursor_pointer()
            .hover(|this| tokens::hover_fx(this).bg(tokens::hover_subtle()))
            .child(
                h_flex()
                    .size(px(28.))
                    .flex_none()
                    .rounded_full()
                    .bg(tokens::avatar())
                    .items_center()
                    .justify_center()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(ui::accent())
                    .child(initial),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(1.))
                    .child(
                        ui::text(12., 16.)
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(tokens::text())
                            .child(name),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(5.))
                            .text_size(px(11.))
                            .line_height(px(15.))
                            .text_color(tokens::text2())
                            .child(div().size(px(6.)).rounded_full().bg(dot))
                            .child(status),
                    ),
            )
            .child(ui::icon("chevron-right", 14.).text_color(tokens::text3()))
            // The account is Settings › Account's, as in the editor; Roblox
            // publishing (the key alone) is a button there.
            .on_click(|_, _, cx| crate::open_settings_from_home(Some("account"), cx))
            .into_any_element()
    }
}
