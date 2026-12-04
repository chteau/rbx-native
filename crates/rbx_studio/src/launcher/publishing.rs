//! Roblox publishing: the stored key's
//! status and permission table, Check again, Replace key (the wizard's
//! paste-and-check flow in place of the table, saved on Continue) and
//! Remove key (after a confirmation).

use std::rc::Rc;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::key_check::{self, KeyCheck, Status};
use super::ui::{self, Weight};
use crate::tokens;

pub(super) struct Publishing {
    current: Entity<KeyCheck>,
    /// `Some` while Replace key is open.
    replacement: Option<Entity<KeyCheck>>,
    confirm_remove: bool,
    error: Option<String>,
    on_change: Rc<dyn Fn(&mut App)>,
    _observe: Vec<Subscription>,
}

/// `RBX_STUDIO_LAUNCHER_PUBLISHING=remove|replace`: open on the remove
/// confirmation or the replace flow, for a capture.
const STATE_VARIABLE: &str = "RBX_STUDIO_LAUNCHER_PUBLISHING";

impl Publishing {
    pub(super) fn new(
        on_change: Rc<dyn Fn(&mut App)>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let current = cx.new(|cx| KeyCheck::with_key(key_check::stored_secret(), cx));
        let observe = vec![cx.observe(&current, |_, _, cx| cx.notify())];
        let mut this = Publishing {
            current,
            replacement: None,
            confirm_remove: false,
            error: None,
            on_change,
            _observe: observe,
        };
        match std::env::var(STATE_VARIABLE).as_deref() {
            Ok("remove") => this.confirm_remove = true,
            Ok("replace") => this.start_replace(cx),
            _ => {}
        }
        this
    }

    fn start_replace(&mut self, cx: &mut Context<Self>) {
        let replacement = cx.new(KeyCheck::new);
        self._observe
            .push(cx.observe(&replacement, |_, _, cx| cx.notify()));
        self.replacement = Some(replacement);
        cx.notify();
    }

    fn save_replacement(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.replacement.as_ref().and_then(|r| r.read(cx).key()) else {
            return;
        };
        let secret = key.expose_secret().to_string();
        cx.spawn(async move |this, cx| {
            let result = crate::key_store::save(key, cx).await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        this.current = cx.new(|cx| KeyCheck::with_key(secret, cx));
                        let current = this.current.clone();
                        this._observe
                            .push(cx.observe(&current, |_, _, cx| cx.notify()));
                        this.replacement = None;
                        this.error = None;
                        (this.on_change)(cx);
                    }
                    Err(err) => {
                        this.error = Some(t!("launcher5-publishing-store-failed", err = err))
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn remove(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            let result = crate::key_store::forget(cx).await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(()) => {
                    (this.on_change)(cx);
                    let _ = handle.update(cx, |_, window, _| window.remove_window());
                }
                Err(err) => {
                    this.confirm_remove = false;
                    this.error = Some(t!("launcher5-publishing-remove-failed", err = err));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn status_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let summary = key_check::summary(
            self.current.read(cx),
            t!("launcher5-publishing-checked-now"),
        );
        let tag = summary.tag.map(|tag| match tag {
            key_check::Tag::Ready => ui::tag(
                t!("launcher5-publishing-tag-ready"),
                ui::green(),
                ui::green_soft(),
            ),
            key_check::Tag::NeedsAttention => ui::tag(
                t!("launcher5-publishing-tag-attention"),
                ui::red(),
                ui::red_soft(),
            ),
            key_check::Tag::Refused => ui::tag(
                t!("launcher5-publishing-tag-refused"),
                ui::red(),
                ui::red_soft(),
            ),
        });
        let (name, meta) = (summary.name, summary.meta);
        let current = self.current.clone();
        v_flex()
            .gap(px(14.))
            .p(px(16.))
            .rounded(px(8.))
            .border_1()
            .border_color(tokens::border())
            .bg(ui::panel2())
            .child(
                h_flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        h_flex()
                            .size(px(36.))
                            .flex_none()
                            .rounded(px(8.))
                            .bg(tokens::accent_soft())
                            .text_color(ui::accent())
                            .items_center()
                            .justify_center()
                            .child(ui::icon("key-round", 17.)),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(1.))
                            .child(
                                h_flex()
                                    .gap(px(8.))
                                    .items_center()
                                    .child(
                                        ui::text(13., 18.)
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(tokens::text())
                                            .child(name),
                                    )
                                    .children(tag),
                            )
                            .child(
                                ui::text(11.5, 16.)
                                    .truncate()
                                    .text_color(tokens::text2())
                                    .child(meta),
                            ),
                    )
                    .child(
                        ui::icon_button(
                            "publishing-check",
                            "refresh-cw",
                            t!("launcher5-publishing-check-again"),
                            Weight::Secondary,
                            true,
                        )
                        .on_click(move |_, _, cx| current.update(cx, |this, cx| this.run(cx))),
                    ),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap(px(8.))
                    .pt(px(12.))
                    .border_t_1()
                    .border_color(tokens::border())
                    .text_color(tokens::text3())
                    .child(ui::icon("shield-check", 13.))
                    .child(
                        ui::text(11.5, 16.)
                            .flex_1()
                            .child(t!("launcher5-publishing-stored")),
                    )
                    .child(
                        ui::icon_button(
                            "publishing-remove",
                            "trash",
                            t!("launcher5-publishing-remove-key"),
                            Weight::Secondary,
                            true,
                        )
                        .text_color(ui::red())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.confirm_remove = true;
                            cx.notify();
                        })),
                    )
                    .child(
                        ui::button(
                            "publishing-replace",
                            t!("launcher5-publishing-replace-key"),
                            Weight::Secondary,
                            true,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.replacement.is_some() {
                                this.replacement = None;
                                cx.notify();
                            } else {
                                this.start_replace(cx);
                            }
                        })),
                    ),
            )
    }

    fn lower(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        if let Some(replacement) = &self.replacement {
            let ready = replacement.read(cx).key().is_some();
            return v_flex()
                .flex_1()
                .min_h_0()
                .gap(px(14.))
                .child(key_check::field(replacement, window, cx))
                .when(
                    matches!(replacement.read(cx).status, Status::Idle),
                    |this| {
                        this.child(
                            ui::text(12., 17.)
                                .text_color(tokens::text3())
                                .child(t!("launcher5-publishing-replace-note")),
                        )
                    },
                )
                .children(key_check::result(replacement, None, cx))
                .child(div().flex_1())
                .child(
                    h_flex()
                        .gap(px(8.))
                        .justify_end()
                        .child(
                            ui::button(
                                "replace-cancel",
                                t!("launcher5-cancel"),
                                Weight::Secondary,
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.replacement = None;
                                cx.notify();
                            })),
                        )
                        .child(if ready {
                            ui::button(
                                "replace-continue",
                                t!("launcher5-continue"),
                                Weight::Primary,
                                false,
                            )
                            .min_w(px(112.))
                            .on_click(cx.listener(|this, _, _, cx| this.save_replacement(cx)))
                            .into_any_element()
                        } else {
                            ui::disabled_button("replace-continue", t!("launcher5-continue"))
                                .min_w(px(112.))
                                .into_any_element()
                        }),
                )
                .into_any_element();
        }
        match &self.current.read(cx).status {
            Status::Done(checked) if checked.report.usable => {
                key_check::table(checked, None, &self.current.read(cx).scroll).into_any_element()
            }
            _ => key_check::result(&self.current, None, cx)
                .unwrap_or_else(|| div().into_any_element()),
        }
    }
}

impl Render for Publishing {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dialog = self.confirm_remove.then(|| {
            ui::dialog(
                460.,
                ui::dialog_glyph("trash", ui::red(), ui::red_soft()),
                t!("launcher5-publishing-remove-title"),
                t!("launcher5-publishing-remove-body"),
                None,
                vec![
                    ui::button(
                        "remove-cancel",
                        t!("launcher5-cancel"),
                        Weight::Secondary,
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.confirm_remove = false;
                        cx.notify();
                    }))
                    .into_any_element(),
                    ui::button(
                        "remove-confirm",
                        t!("launcher5-publishing-remove-key"),
                        Weight::Danger,
                        false,
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.remove(window, cx)))
                    .into_any_element(),
                ],
            )
        });
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(ui::panel())
            .font_family(tokens::font_ui())
            .text_color(tokens::text())
            .text_size(px(13.))
            .child(crate::shell::chrome::window_topbar(
                t!("launcher5-publishing-title").into(),
                true,
                |window, _| window.remove_window(),
            ))
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .gap(px(18.))
                    .pt(px(28.))
                    .px(px(32.))
                    .pb(px(24.))
                    .child(
                        v_flex()
                            .gap(px(4.))
                            .child(
                                ui::text(20., 28.)
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(tokens::text())
                                    .child(t!("launcher5-publishing-title")),
                            )
                            .child(
                                ui::text(12.5, 19.)
                                    .text_color(tokens::text2())
                                    .child(t!("launcher5-publishing-subtitle")),
                            ),
                    )
                    .child(self.status_card(cx))
                    .children(
                        self.error
                            .clone()
                            .map(|error| ui::text(11.5, 16.).text_color(ui::red()).child(error)),
                    )
                    .child(self.lower(window, cx)),
            )
            .children(dialog)
    }
}
