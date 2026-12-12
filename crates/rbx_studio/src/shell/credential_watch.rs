//! An expired Roblox sign-in during an editor session: any signed request
//! Roblox answers with 401 (`rbx_cloud::session`) signs out everywhere and
//! puts up a notice whose button opens the sign-in window again.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::h_flex;
use gpui_kit::*;

use super::Shell;
use crate::launcher::setup::SetupPlan;
use crate::launcher::ui::{self, Weight};
use crate::tokens;

/// How often the client's refusal flags are read; a local read only.
const POLL: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(super) struct CredentialWatch {
    notice: Option<SetupPlan>,
    wizard: Option<WindowHandle<gpui_kit::component::Root>>,
    poll: Option<Task<()>>,
}

impl Shell {
    pub(super) fn start_credential_watch(&mut self, cx: &mut Context<Self>) {
        if std::env::var("RBX_STUDIO_CREDENTIAL_NOTICE").is_ok() {
            self.credential_watch.notice = Some(EXPIRED);
        }
        let mut net = rbx_net::status();
        self.credential_watch.poll = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(POLL).await;
            // The title bar's Offline pill follows the network the same way,
            // and so does everything greyed out while offline.
            let now = rbx_net::status();
            if now != net {
                let back = net.offline() && !now.offline();
                net = now;
                let followed = this.update(cx, |shell, cx| {
                    crate::menu_bar::follow_network(
                        shell.script_templates.extras(),
                        &shell.plugins.menus,
                        cx,
                    );
                    if back {
                        shell.viewport.read(cx).refetch_assets();
                        shell.toolbox_back_online(cx);
                    }
                    cx.notify();
                });
                if followed.is_err() {
                    return;
                }
            }
            if !rbx_cloud::expiry::take_session_refused() {
                continue;
            }
            if this
                .update(cx, |shell, cx| shell.sign_in_expired(cx))
                .is_err()
            {
                return;
            }
        }));
    }

    /// Roblox refused the sign-in: signed out everywhere, and the notice
    /// offers the sign-in window again.
    fn sign_in_expired(&mut self, cx: &mut Context<Self>) {
        self.roblox_sign_out(cx);
        self.credential_watch.notice = Some(EXPIRED);
        cx.notify();
    }

    pub(super) fn credential_notice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let plan = self.credential_watch.notice?;
        let text = plan.reason().unwrap_or_default();
        let weak = cx.entity().downgrade();
        let setup = {
            ui::button(
                "credential-setup",
                t!("misc5-credential-sign-in-again"),
                Weight::Primary,
                true,
            )
            .on_click(cx.listener(move |shell, _, _, cx| {
                if let Some(handle) = shell.credential_watch.wizard {
                    if handle
                        .update(cx, |_, window, _| window.activate_window())
                        .is_ok()
                    {
                        return;
                    }
                }
                let weak = weak.clone();
                cx.defer(move |cx| {
                    let finish_weak = weak.clone();
                    let on_finish: crate::launcher::Finish = Rc::new(move |cx: &mut App| {
                        let _ = finish_weak.update(cx, |shell, cx| {
                            shell.credential_watch.notice = None;
                            shell.credential_watch.wizard = None;
                            shell.restore_roblox_session(cx);
                            cx.notify();
                        });
                    });
                    let handle = crate::launcher::open_wizard(
                        Rc::new(RefCell::new(None)),
                        plan,
                        Some(on_finish),
                        false,
                        cx,
                    );
                    let _ = weak.update(cx, |shell, _| {
                        shell.credential_watch.wizard = handle;
                    });
                });
            }))
        };
        let dismiss = ui::button(
            "credential-dismiss",
            t!("misc5-credential-dismiss"),
            Weight::Ghost,
            true,
        )
        .on_click(cx.listener(|shell, _, _, cx| {
            shell.credential_watch.notice = None;
            cx.notify();
        }));
        Some(
            h_flex()
                .w_full()
                .h(px(32.))
                .flex_none()
                .px(px(12.))
                .gap(px(10.))
                .items_center()
                .bg(ui::panel())
                .border_b_1()
                .border_color(tokens::border())
                .child(ui::icon("triangle-alert", 14.).text_color(ui::red()))
                .child(ui::text(12., 16.).child(text))
                .child(div().flex_1())
                .child(setup)
                .child(dismiss)
                .into_any_element(),
        )
    }
}

const EXPIRED: SetupPlan = SetupPlan {
    session_expired: true,
};
