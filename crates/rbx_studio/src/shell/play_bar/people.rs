//! The play bar's right-hand group: the update notice, who is here,
//! Collaborate and Share, the layout switcher and the account.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::square;
use crate::shell::layout::Panel;
use crate::shell::Shell;
use crate::tokens;

/// A labelled button of the right-hand group, in the fields' language.
fn labelled(id: &'static str, icon: IconName, label: &'static str) -> Stateful<Div> {
    h_flex()
        .id(id)
        .flex_none()
        .h(tokens::hit_target())
        .px(px(8.))
        .gap(px(6.))
        .items_center()
        .rounded(tokens::radius())
        .cursor_pointer()
        .bg(tokens::field_select())
        .text_size(tokens::text_sm())
        .text_color(tokens::text_label())
        .hover(|this| {
            tokens::hover_fx(this)
                .bg(tokens::hover())
                .text_color(tokens::text_full())
        })
        .active(|this| this.bg(tokens::ribbon_tab_active()))
        .focus_visible(|this| this.shadow(tokens::focus_ring(tokens::black())))
        .child(Icon::new(icon).size(tokens::text_md()))
        .child(label)
}

impl Shell {
    pub(super) fn play_bar_people(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(6.))
                    .items_center()
                    .justify_end()
                    .children(self.update_pill(cx))
                    .children(crate::shell::chrome::offline_indicator(cx))
                    .children(self.presence_strip(cx))
                    .child(
                        labelled(
                            "play-bar-collaborate",
                            IconName::Users,
                            t!("topbar-collaborate"),
                        )
                        .track_focus(&self.tab_order.claim(cx))
                        .tooltip(|window, cx| {
                            crate::shell::tooltip::text(t!("topbar-collaborate-tooltip"), window, cx)
                        })
                        .on_click(cx.listener(|shell, _, _, cx| {
                            shell.set_panel_open(Panel::Collaborators, true, cx);
                        })),
                    )
                    .child(
                        square(
                            "play-bar-share",
                            IconName::Share2,
                            None,
                            true,
                            t!("topbar-share-tooltip").into(),
                        )
                        .track_focus(&self.tab_order.claim(cx))
                        .on_click(cx.listener(|shell, _, _, cx| shell.open_game_sharing(cx))),
                    )
                    .child(self.layout_switcher(Anchor::TopRight, cx))
                    .child(self.account_button(cx)),
    }

    /// "Restart to update", once an update is installed and waiting for
    /// the next launch.
    fn update_pill(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let crate::updater::Status::Installed(version) = crate::updater::status() else {
            return None;
        };
        let tip: SharedString = t!("topbar-restart-update-tooltip", version = version).into();
        Some(
            h_flex()
                .id("play-bar-update")
                .flex_none()
                .h(tokens::hit_target())
                .px(px(10.))
                .items_center()
                .rounded(tokens::radius())
                .cursor_pointer()
                .bg(tokens::check_on())
                .hover(|this| tokens::hover_fx(this).bg(tokens::accent_hover()))
                .text_color(tokens::black())
                .text_size(tokens::text_sm())
                .font_weight(tokens::WEIGHT_SEMIBOLD)
                .track_focus(&self.tab_order.claim(cx))
                .focus_visible(|this| this.shadow(tokens::focus_ring(tokens::black())))
                .tooltip(move |window, cx| crate::shell::tooltip::text(tip.clone(), window, cx))
                .on_click(cx.listener(|shell, _, _, cx| shell.request_restart(cx)))
                .child(t!("topbar-restart-update"))
                .into_any_element(),
        )
    }

    /// The signed-in account's round headshot (a person glyph when signed
    /// out), opening Settings › Account.
    fn account_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let presence = &self.studio_presence;
        let user_id = presence.session.is_some().then(|| {
            presence.user_id.or(crate::key_store::accounts()
                .active_account()
                .map(|account| account.user_id))
        });
        let name = presence
            .user_names
            .as_ref()
            .map(|(name, _)| name.clone())
            .unwrap_or_default();
        let user_id = user_id.flatten();
        let image = user_id.and_then(|id| crate::headshot::headshot(id, cx));
        let face = match user_id {
            Some(_) => {
                let accent = tokens::check_on();
                let ring = [accent.r, accent.g, accent.b].map(|c| (c * 255.).round() as u8);
                crate::shell::team_presence::avatar(image, ring.into(), &name, 22.).into_any_element()
            }
            None => Icon::new(IconName::CircleUser)
                .size(px(16.))
                .into_any_element(),
        };
        div()
            .id("play-bar-account")
            .flex_none()
            .size(tokens::hit_target())
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .text_color(tokens::text_label())
            .hover(|this| tokens::hover_fx(this).bg(tokens::hover()))
            .focus_visible(|this| this.shadow(tokens::focus_ring(tokens::black())))
            .track_focus(&self.tab_order.claim(cx))
            .tooltip(|window, cx| crate::shell::tooltip::text(t!("topbar-account"), window, cx))
            .on_click(cx.listener(|shell, _, _, cx| shell.open_settings_on("account", cx)))
            .child(face)
            .into_any_element()
    }
}
