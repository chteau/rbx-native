//! The parts of Export as App about games on a server and what must never
//! leave it: the logins players are offered, and keys left in the place.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_player::export::{Leak, Target};
use rbx_player::together::Login;

use super::view::{card, choice, note};
use super::AppWindow;
use crate::launcher::ui::{self, Weight};
use crate::tokens;

impl AppWindow {
    /// Turned on and off one by one; none is fine.
    pub(super) fn logins_row(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.busy();
        let logins = Login::ALL.map(|login| {
            choice(login.name(), self.logins.contains(&login), busy)
                .flex_1()
                .h(px(34.))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    ui::text(12.5, 17.)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(login.name()),
                )
                .when(!busy, |el| {
                    el.on_click(cx.listener(move |this, _, _, cx| {
                        match this.logins.iter().position(|on| *on == login) {
                            Some(at) => {
                                this.logins.remove(at);
                            }
                            None => this.logins.push(login),
                        }
                        cx.notify();
                    }))
                })
        });
        let alone = !self.logins.is_empty() && !self.logins.contains(&Login::Apple);
        let apple = alone && self.target == Target::Ios;
        v_flex()
            .gap(px(8.))
            .child(
                ui::text(12., 16.)
                    .text_color(tokens::text2())
                    .child(t!("appexport-logins")),
            )
            .child(h_flex().gap(px(8.)).children(logins))
            .child(note("info", tokens::text3(), t!("appexport-logins-about")))
            .when(apple, |el| {
                el.child(note("info", ui::accent(), t!("appexport-logins-apple")))
            })
    }

    /// Only there when something looks like a key.
    pub(super) fn keys_card(&self, cx: &mut Context<Self>) -> Option<Div> {
        let leaks = &self.found.as_ref()?.leaks;
        if leaks.is_empty() {
            return None;
        }
        let rows = leaks.iter().enumerate().map(|(at, leak)| {
            let label = t!("appexport-keys-not");
            let not = match self.busy() {
                true => ui::disabled_button(("app-export-not-a-key", at), label),
                false => {
                    let mark = leak.mark.clone();
                    let id = ("app-export-not-a-key", at);
                    ui::button(id, label, Weight::Secondary, true)
                        .on_click(cx.listener(move |this, _, _, cx| this.no_key(&mark, cx)))
                }
            };
            row(leak).child(not)
        });
        Some(card(
            t!("appexport-card-keys"),
            t!("appexport-card-keys-hint"),
            v_flex()
                .id("app-export-keys")
                .max_h(px(264.))
                .overflow_y_scroll()
                .rounded(px(6.))
                .border_1()
                .border_color(tokens::border())
                .bg(ui::panel2())
                .children(rows),
        ))
    }

    /// The same text may be in the place more than once.
    fn no_key(&mut self, mark: &str, cx: &mut Context<Self>) {
        if !self.not_keys.iter().any(|known| known == mark) {
            self.not_keys.push(mark.to_owned());
        }
        if let Some(found) = &mut self.found {
            found.leaks.retain(|leak| leak.mark != mark);
        }
        cx.notify();
    }
}

fn row(leak: &Leak) -> Div {
    let place = match leak.line {
        Some(line) => t!("appexport-keys-line", place = leak.place, line = line),
        None => format!("{}, {}", leak.place, leak.part),
    };
    h_flex()
        .flex_none()
        .gap(px(10.))
        .px(px(10.))
        .py(px(7.))
        .border_b_1()
        .border_color(tokens::border())
        .child(
            div()
                .flex_none()
                .text_color(ui::red())
                .child(ui::icon("triangle-alert", 14.)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    ui::mono(11.5, 16.)
                        .truncate()
                        .text_color(tokens::text())
                        .child(place),
                )
                .child(
                    ui::text(11., 15.)
                        .truncate()
                        .text_color(tokens::text3())
                        .child(leak.name()),
                ),
        )
}
