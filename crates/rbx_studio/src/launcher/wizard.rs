//! The "Sign in with Roblox" window: the first launch's one step, and what
//! an expired sign-in brings back. The Quick Log In code, its link and its
//! QR (`crate::login_flow`); "Skip for now" goes to Home signed out.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use super::ui;
use super::Boot;
use crate::tokens;

mod frame;
mod parts;
mod sign_in;

pub(super) struct Wizard {
    pub(super) boot: Boot,
    pub(super) plan: super::setup::SetupPlan,
    pub(super) on_finish: Option<super::Finish>,
    /// Opened from Home: closing it goes back to Home rather than quitting.
    from_home: bool,
    pub(super) login: Option<Entity<crate::login_flow::LoginFlow>>,
    pub(super) login_subscriptions: Vec<Subscription>,
    pub(super) signed_in: Option<SharedString>,
    pub(super) saving: bool,
    pub(super) session_error: Option<String>,
    /// An older build's key, found once signed in (`launcher::old_key`).
    pub(super) old_key: Option<crate::launcher::old_key::OldKey>,
}

impl Wizard {
    pub(super) fn new(
        boot: Boot,
        plan: super::setup::SetupPlan,
        on_finish: Option<super::Finish>,
        from_home: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Self {
        let signed_in = (std::env::var(sign_in::SIGNIN_VARIABLE).as_deref() == Ok("done"))
            .then(|| sign_in::FIXTURE_NAME.into());
        Wizard {
            boot,
            plan,
            on_finish,
            from_home,
            login: None,
            login_subscriptions: Vec::new(),
            signed_in,
            saving: false,
            session_error: None,
            old_key: None,
        }
    }

    pub(super) fn title(&self) -> &'static str {
        t!("launcher5-sign-in-title")
    }

    /// Hands over to whoever opened the window (Home by default) and closes it.
    pub(super) fn finish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.on_finish {
            Some(on_finish) => on_finish(cx),
            None => super::open_home(self.boot.clone(), cx),
        }
        window.remove_window();
    }

    /// "Skip for now": remembered, so the next launch signed out goes to
    /// Home instead of back here.
    pub(super) fn skip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let _ = crate::home::skip_sign_in();
        self.finish(window, cx);
    }
}

impl Render for Wizard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_login(cx);
        let body = v_flex()
            .gap(px(18.))
            .children(self.reasons_row())
            .child(self.sign_in(cx));
        let on_finish = self.on_finish.clone();
        let from_home = self.from_home;
        let this = cx.entity().downgrade();
        v_flex()
            .size_full()
            .bg(ui::panel())
            .font_family(tokens::font_ui())
            .text_color(tokens::text())
            .text_size(px(13.))
            .child(crate::shell::chrome::window_topbar(
                self.title().into(),
                false,
                move |window, cx| match &on_finish {
                    Some(on_finish) => {
                        on_finish(cx);
                        window.remove_window();
                    }
                    None if from_home => {
                        let _ = this.update(cx, |wizard, cx| wizard.finish(window, cx));
                    }
                    None => cx.quit(),
                },
            ))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .child(self.rail())
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                v_flex()
                                    .id("wizard-body")
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .pt(px(28.))
                                    .px(px(32.))
                                    .pb(px(20.))
                                    .child(body),
                            )
                            .child(self.footer(cx)),
                    ),
            )
    }
}
