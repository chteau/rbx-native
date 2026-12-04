//! The two dialogs: the restore confirmation, which names the experience,
//! place and version the way the publish confirmation does, and a failed
//! restore with Roblox's answer and Try again.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use rbx_cloud::PublishMode;

use crate::launcher::ui::{self, Weight};

use super::model::date_label;
use super::{tokens, Dialog, HistoryWindow};

impl HistoryWindow {
    pub(super) fn dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let target = self.target()?;
        Some(match self.dialog.as_ref()? {
            Dialog::Restore { version } => {
                let version = *version;
                let when = self
                    .history
                    .versions
                    .iter()
                    .find(|v| v.version == version)
                    .map(|v| {
                        t!(
                            "robloxpublish-version-dated",
                            version = version,
                            date = date_label(&v.created_time)
                        )
                    })
                    .unwrap_or_else(|| t!("robloxpublish-version", version = version));
                let name = self.link.as_ref().and_then(|l| l.name.clone());
                let body = details(vec![
                    (
                        t!("robloxpublish-experience"),
                        name.unwrap_or_else(|| {
                            t!("robloxpublish-universe", id = target.universe_id)
                        }),
                    ),
                    (t!("robloxpublish-place"), target.place_id.to_string()),
                    (t!("robloxpublish-restoring"), when),
                ]);
                let cancel = cancel(cx);
                let publish = cx.listener(move |this, _, _, cx| {
                    this.restore(version, PublishMode::Published, cx)
                });
                let save = cx
                    .listener(move |this, _, _, cx| this.restore(version, PublishMode::Saved, cx));
                ui::dialog(
                    560.,
                    ui::dialog_glyph("archive-restore", ui::accent(), ui::wash()),
                    t!("robloxpublish-restore-title", version = version),
                    t!("robloxpublish-restore-body"),
                    Some(body),
                    vec![
                        cancel,
                        ui::button(
                            "history-restore-publish",
                            t!("robloxpublish-restore-publish"),
                            Weight::Secondary,
                            false,
                        )
                        .on_click(publish)
                        .into_any_element(),
                        ui::button(
                            "history-restore-confirm",
                            t!("robloxpublish-restore"),
                            Weight::Primary,
                            false,
                        )
                        .on_click(save)
                        .into_any_element(),
                    ],
                )
                .into_any_element()
            }
            Dialog::Failed {
                version,
                mode,
                failure,
            } => {
                let (version, mode) = (*version, *mode);
                let body = ui::mono(11.5, 17.)
                    .mt(px(14.))
                    .mx(px(20.))
                    .ml(px(78.))
                    .p(px(10.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(ui::red_line())
                    .bg(ui::red_soft())
                    .child(failure.message.clone())
                    .into_any_element();
                ui::dialog(
                    560.,
                    ui::dialog_glyph("circle-alert", ui::red(), ui::red_soft()),
                    t!("robloxpublish-restore-failed-title", version = version),
                    if failure.unchanged {
                        t!("robloxpublish-place-unchanged", place = target.place_id)
                    } else {
                        t!("robloxpublish-place-unknown", place = target.place_id)
                    },
                    Some(body),
                    vec![
                        cancel(cx),
                        ui::button(
                            "history-restore-retry",
                            t!("robloxpublish-try-again"),
                            Weight::Primary,
                            false,
                        )
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.restore(version, mode, cx)),
                        )
                        .into_any_element(),
                    ],
                )
                .into_any_element()
            }
        })
    }
}

/// The publish confirmation's label/value box.
fn details(rows: Vec<(&'static str, String)>) -> AnyElement {
    v_flex()
        .mt(px(14.))
        .mx(px(20.))
        .ml(px(78.))
        .p(px(10.))
        .gap(px(4.))
        .rounded(px(6.))
        .border_1()
        .border_color(tokens::border())
        .bg(ui::panel2())
        .children(rows.into_iter().map(|(label, value)| {
            h_flex()
                .gap(px(12.))
                .child(
                    ui::text(12., 18.)
                        .w(px(84.))
                        .flex_none()
                        .text_color(tokens::text2())
                        .child(label),
                )
                .child(ui::text(12., 18.).min_w_0().truncate().child(value))
        }))
        .into_any_element()
}

fn cancel(cx: &mut Context<HistoryWindow>) -> AnyElement {
    ui::button(
        "history-cancel",
        t!("robloxpublish-cancel"),
        Weight::Secondary,
        false,
    )
    .on_click(cx.listener(|this, _, _, cx| {
        this.dialog = None;
        cx.notify();
    }))
    .into_any_element()
}
