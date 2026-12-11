//! The sign-in window's body: the Quick Log In code flow, and what a
//! finished sign-in shows.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use super::ui;
use super::Wizard;
use crate::launcher::old_key::{self, OldKey};
use crate::login_flow::{LoginEvent, LoginFlow};
use crate::tokens;

/// `RBX_STUDIO_LAUNCHER_SIGNIN=code|linked|failed|done`: the sign-in
/// window's state for a capture; set, nothing is fetched or saved.
pub(super) const SIGNIN_VARIABLE: &str = "RBX_STUDIO_LAUNCHER_SIGNIN";

/// Who the `done` fixture shows as signed in.
pub(super) const FIXTURE_NAME: &str = "Builderman (@builderman)";

impl Wizard {
    /// Creates the code flow the first time the window draws.
    pub(super) fn ensure_login(&mut self, cx: &mut Context<Self>) {
        if self.login.is_some() || self.signed_in.is_some() {
            return;
        }
        let flow = cx.new(LoginFlow::new);
        self.login_subscriptions = vec![
            cx.observe(&flow, |_, _, cx| cx.notify()),
            cx.subscribe(&flow, |this, _, event: &LoginEvent, cx| {
                let LoginEvent::SignedIn(cookie, _) = event;
                this.signed_in(cookie.clone(), cx);
            }),
        ];
        self.login = Some(flow);
    }

    /// Stores the session (`key_store::sign_in`), then names who signed in.
    fn signed_in(&mut self, cookie: rbx_cloud::heartbeats::SessionCookie, cx: &mut Context<Self>) {
        if std::env::var(SIGNIN_VARIABLE).is_ok() {
            self.signed_in = Some(FIXTURE_NAME.into());
            cx.notify();
            return;
        }
        self.saving = true;
        self.session_error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = crate::key_store::sign_in(cookie, cx).await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                match result {
                    Ok(who) => {
                        let name = crate::key_store::accounts::label(&who.name, &who.display_name);
                        this.signed_in = Some(t!("launcher5-sign-in-as", name = name).into());
                        this.look_for_old_key(cx);
                    }
                    // Signed in for this run; the store couldn't keep it.
                    Err(err) if rbx_cloud::session::current().is_some() => {
                        this.signed_in = Some(t!("launcher5-sign-in-done").into());
                        this.session_error = Some(t!("launcher5-sign-in-not-kept", err = err));
                    }
                    Err(err) => {
                        this.session_error = Some(err.to_string());
                        if let Some(flow) = &this.login {
                            flow.update(cx, |flow, cx| flow.restart(cx));
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn look_for_old_key(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let found = crate::launcher::old_key::find(cx).await;
            let _ = this.update(cx, |this, cx| {
                this.old_key = found;
                cx.notify();
            });
        })
        .detach();
    }

    fn remove_old_key(&mut self, cx: &mut Context<Self>) {
        self.old_key = Some(OldKey::Removing);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let state = crate::launcher::old_key::remove(cx).await;
            let _ = this.update(cx, |this, cx| {
                this.old_key = Some(state);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn login_failed(&self, cx: &App) -> bool {
        self.signed_in.is_none()
            && !self.saving
            && self
                .login
                .as_ref()
                .is_some_and(|flow| flow.read(cx).failed())
    }

    pub(super) fn retry_login(&mut self, cx: &mut Context<Self>) {
        if let Some(flow) = &self.login {
            flow.update(cx, |flow, cx| flow.restart(cx));
        }
    }

    /// The why-it-opened-again row, when the sign-in expired.
    pub(super) fn reasons_row(&self) -> Option<AnyElement> {
        let reason = self.plan.reason()?;
        Some(
            h_flex()
                .items_center()
                .gap(px(10.))
                .py(px(10.))
                .px(px(14.))
                .rounded(px(8.))
                .border_1()
                .border_color(ui::red_line())
                .bg(ui::red_soft())
                .text_color(ui::red())
                .child(ui::icon("triangle-alert", 16.).flex_none())
                .child(ui::text(12.5, 18.).child(reason))
                .into_any_element(),
        )
    }

    pub(super) fn sign_in(&self, cx: &mut Context<Self>) -> AnyElement {
        let old_key = self.old_key.as_ref().map(|state| {
            old_key::note(state, cx.listener(|this, _, _, cx| this.remove_old_key(cx)))
        });
        let content: AnyElement = match &self.signed_in {
            Some(who) => {
                let text: SharedString = match &self.session_error {
                    Some(error) => error.clone().into(),
                    None => t!("launcher5-sign-in-kept").into(),
                };
                h_flex()
                    .items_start()
                    .gap(px(12.))
                    .py(px(14.))
                    .px(px(16.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(tokens::border())
                    .bg(ui::panel2())
                    .child(
                        h_flex()
                            .size(px(32.))
                            .flex_none()
                            .rounded(px(7.))
                            .bg(ui::green_soft())
                            .text_color(ui::green())
                            .items_center()
                            .justify_center()
                            .child(ui::icon("check", 16.)),
                    )
                    .child(
                        v_flex()
                            .gap(px(2.))
                            .child(
                                ui::text(12.5, 17.)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(tokens::text())
                                    .child(who.clone()),
                            )
                            .child(ui::text(12., 18.).text_color(tokens::text2()).child(text)),
                    )
                    .into_any_element()
            }
            None => v_flex()
                .gap(px(14.))
                .children(self.login.as_ref().map(|flow| {
                    div()
                        .p(px(20.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(tokens::border())
                        .bg(ui::panel2())
                        .child(flow.read(cx).body(cx))
                }))
                .children(self.session_error.clone().map(|error| {
                    ui::text(12., 17.)
                        .text_color(tokens::text_error())
                        .child(error)
                }))
                .child(
                    ui::text(11.5, 17.)
                        .text_color(tokens::text3())
                        .child(t!("launcher5-sign-in-skip-note")),
                )
                .into_any_element(),
        };
        v_flex()
            .gap(px(18.))
            .child(Self::big_glyph(
                "log-in",
                ui::accent(),
                tokens::accent_soft(),
                false,
            ))
            .child(match self.signed_in {
                Some(_) => Self::heading(
                    t!("launcher5-sign-in-done"),
                    t!("launcher5-rail-note"),
                    None,
                ),
                None => Self::heading(
                    t!("launcher5-sign-in-title"),
                    t!("launcher5-sign-in-body"),
                    None,
                ),
            })
            .child(content)
            .children(old_key)
            .into_any_element()
    }
}
