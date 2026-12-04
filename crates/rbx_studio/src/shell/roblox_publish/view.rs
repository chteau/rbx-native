//! The upload confirmation and the failure dialog, in the launcher's own
//! dialog chrome.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_cloud::PublishMode;

use crate::launcher::ui::{self, Weight};
use crate::tokens;

use super::{verb, Dialog, Shell};

impl Shell {
    pub(in crate::shell) fn roblox_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        Some(match self.roblox.dialog.as_ref()? {
            Dialog::Confirm { mode, target, name } => {
                let (title, go, what) = match mode {
                    PublishMode::Published => (
                        t!("robloxpublish2-publish-title"),
                        t!("robloxpublish2-publish"),
                        t!("robloxpublish2-publish-body"),
                    ),
                    PublishMode::Saved => (
                        t!("robloxpublish2-save-title"),
                        t!("robloxpublish2-save"),
                        t!("robloxpublish2-save-body"),
                    ),
                };
                let row = |label: &'static str, value: String| {
                    h_flex()
                        .gap(px(12.))
                        .child(
                            ui::text(12., 18.)
                                .w(px(84.))
                                .flex_none()
                                .text_color(tokens::text2())
                                .child(label),
                        )
                        .child(
                            ui::text(12., 18.)
                                .min_w_0()
                                .truncate()
                                .text_color(tokens::text())
                                .child(value),
                        )
                };
                let body = v_flex()
                    .mt(px(14.))
                    .mx(px(20.))
                    .ml(px(78.))
                    .p(px(10.))
                    .gap(px(4.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(tokens::border())
                    .bg(ui::panel2())
                    .child(row(
                        t!("robloxpublish2-experience"),
                        name.clone().unwrap_or_else(|| {
                            t!("robloxpublish2-universe", id = target.universe_id)
                        }),
                    ))
                    .child(row(t!("robloxpublish2-place"), target.place_id.to_string()))
                    .into_any_element();
                // Covers the window like the veil inside it, so the dialog
                // is placed as it would be without the focus wrapper.
                div()
                    .absolute()
                    .inset_0()
                    .track_focus(&self.roblox.focus)
                    .child(ui::dialog(
                        520.,
                        ui::dialog_glyph("cloud-upload", ui::accent(), ui::wash()),
                        title,
                        t!("robloxpublish2-local-unchanged", what = what),
                        Some(body),
                        vec![
                            cancel(cx),
                            ui::button("roblox-confirm", go, Weight::Primary, false)
                                .on_click(
                                    cx.listener(|shell, _, _, cx| shell.confirm_roblox_upload(cx)),
                                )
                                .into_any_element(),
                        ],
                    ))
                    .into_any_element()
            }
            Dialog::Check { mode, dont_ask, .. } => self.check_dialog(*mode, *dont_ask, cx),
            Dialog::Failed {
                mode,
                target,
                failure,
            } => {
                let (mode, target) = (*mode, *target);
                let body = ui::mono(11.5, 17.)
                    .mt(px(14.))
                    .mx(px(20.))
                    .ml(px(78.))
                    .p(px(10.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(ui::red_line())
                    .bg(ui::red_soft())
                    .text_color(tokens::text())
                    .child(failure.message.clone())
                    .into_any_element();
                ui::dialog(
                    520.,
                    ui::dialog_glyph("circle-alert", ui::red(), ui::red_soft()),
                    t!("robloxpublish2-failed-title", action = verb(mode).0),
                    if failure.unchanged {
                        t!("robloxpublish2-failed-unchanged", place = target.place_id)
                    } else {
                        t!("robloxpublish2-failed-unknown", place = target.place_id)
                    },
                    Some(body),
                    vec![
                        ui::button(
                            "roblox-relink",
                            t!("robloxpublish2-change-place"),
                            Weight::Ghost,
                            false,
                        )
                        .on_click(cx.listener(move |shell, _, _, cx| {
                            shell.open_roblox_link(Some(mode), cx)
                        }))
                        .into_any_element(),
                        cancel(cx),
                        ui::button(
                            "roblox-retry",
                            t!("robloxpublish2-try-again"),
                            Weight::Primary,
                            false,
                        )
                        .on_click(
                            cx.listener(move |shell, _, _, cx| {
                                shell.start_upload(target, mode, cx)
                            }),
                        )
                        .into_any_element(),
                    ],
                )
                .into_any_element()
            }
        })
    }
}

/// How many findings the check's dialog lists before "and N more".
const LISTED: usize = 5;

impl Shell {
    /// The pre-publish check before an upload: a spinner while it runs,
    /// then the worst findings, Review, and Continue.
    fn check_dialog(
        &self,
        mode: PublishMode,
        dont_ask: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use super::super::prepublish::{checkbox, severity_icon, summary};
        let (checking, found) = match mode {
            PublishMode::Published => (
                t!("robloxpublish2-check-before-publishing"),
                t!("robloxpublish2-check-found-publishing"),
            ),
            PublishMode::Saved => (
                t!("robloxpublish2-check-before-saving"),
                t!("robloxpublish2-check-found-saving"),
            ),
        };
        let skip = |label: &'static str, cx: &mut Context<Self>| {
            ui::button("roblox-check-continue", label, Weight::Primary, false)
                .on_click(cx.listener(|shell, _, _, cx| shell.continue_past_check(cx)))
                .into_any_element()
        };
        let dont_ask_row = h_flex()
            .id("roblox-check-dont-ask")
            .mt(px(12.))
            .ml(px(78.))
            .mr(px(20.))
            .gap(px(8.))
            .cursor_pointer()
            .on_click(cx.listener(|shell, _, _, cx| shell.toggle_prepublish_dont_ask(cx)))
            .child(checkbox(dont_ask))
            .child(
                ui::text(12., 18.)
                    .text_color(tokens::text2())
                    .child(t!("robloxpublish2-dont-ask")),
            )
            .into_any_element();
        let findings = &self.prepublish.findings;
        if self.prepublish.at != Some(self.edit_dom().mutations()) {
            let body = v_flex()
                .child(
                    h_flex()
                        .mt(px(14.))
                        .ml(px(78.))
                        .gap(px(8.))
                        .text_color(tokens::text2())
                        .child(ui::spinner("roblox-check-spinner", 14.))
                        .child(ui::text(12., 18.).child(t!("robloxpublish2-checking"))),
                )
                .child(dont_ask_row)
                .into_any_element();
            return self.check_frame(
                ui::dialog_glyph("list-checks", ui::accent(), ui::wash()),
                checking.to_string(),
                t!("robloxpublish2-check-scope").to_string(),
                body,
                vec![cancel(cx), skip(t!("robloxpublish2-skip-check"), cx)],
            );
        }
        let mut worst: Vec<&rbx_audit::Finding> = findings.iter().collect();
        worst.sort_by_key(|finding| finding.severity);
        let more = worst.len().saturating_sub(LISTED);
        let rows = worst.into_iter().take(LISTED).map(|finding| {
            h_flex()
                .gap(px(8.))
                .min_w_0()
                .child(severity_icon(finding.severity, cx))
                .child(
                    ui::text(12., 18.)
                        .flex_none()
                        .text_color(tokens::text())
                        .child(finding.check.title()),
                )
                .child(
                    ui::text(12., 18.)
                        .min_w_0()
                        .truncate()
                        .text_color(tokens::text2())
                        .child(match finding.line {
                            Some(line) => format!("{}:{line}", finding.path),
                            None => finding.path.clone(),
                        }),
                )
        });
        let list = v_flex()
            .mt(px(14.))
            .mx(px(20.))
            .ml(px(78.))
            .p(px(10.))
            .gap(px(4.))
            .rounded(px(6.))
            .border_1()
            .border_color(tokens::border())
            .bg(ui::panel2())
            .children(rows)
            .when(more > 0, |this| {
                this.child(
                    ui::text(12., 18.)
                        .text_color(tokens::text3())
                        .child(tn!(more, "robloxpublish2-more")),
                )
            });
        let body = v_flex().child(list).child(dont_ask_row).into_any_element();
        let errors = findings
            .iter()
            .any(|finding| finding.severity == rbx_audit::Severity::High);
        let (glyph, fg, fill) = if errors {
            ("circle-alert", ui::red(), ui::red_soft())
        } else {
            ("triangle-alert", tokens::warning(), ui::wash())
        };
        self.check_frame(
            ui::dialog_glyph(glyph, fg, fill),
            summary(findings),
            found.to_string(),
            body,
            vec![
                ui::button(
                    "roblox-check-review",
                    t!("robloxpublish2-review"),
                    Weight::Secondary,
                    false,
                )
                .on_click(cx.listener(|shell, _, _, cx| shell.review_prepublish(cx)))
                .into_any_element(),
                cancel(cx),
                skip(t!("robloxpublish2-continue"), cx),
            ],
        )
    }

    fn check_frame(
        &self,
        glyph: AnyElement,
        title: String,
        text: String,
        body: AnyElement,
        buttons: Vec<AnyElement>,
    ) -> AnyElement {
        div()
            .absolute()
            .inset_0()
            .track_focus(&self.roblox.focus)
            .child(ui::dialog(560., glyph, title, text, Some(body), buttons))
            .into_any_element()
    }
}

fn cancel(cx: &mut Context<Shell>) -> AnyElement {
    ui::button(
        "roblox-cancel",
        t!("robloxpublish2-cancel"),
        Weight::Secondary,
        false,
    )
    .on_click(cx.listener(|shell, _, _, cx| {
        shell.close_roblox_dialog();
        cx.notify();
    }))
    .into_any_element()
}
