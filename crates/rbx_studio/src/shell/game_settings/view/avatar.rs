//! Avatar's live row: the experience's own Avatar Settings, which Roblox
//! applies over every place's, beside this place's. Studio saves the
//! experience copy from its Avatar Settings dock; this editor's dock edits
//! the place, so the row hands the place's rules to the experience on
//! Save, or brings the experience's into the place as one undo step.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::avatar_settings;
use crate::launcher::ui::{self, Weight};

use super::super::super::settings_window::kit;
use super::super::catalog::CloudField;
use super::super::model::CloudValue;
use super::super::{tokens, GameSettingsWindow};

impl GameSettingsWindow {
    pub(super) fn live_avatar_control(&self, text: &str, cx: &mut Context<Self>) -> AnyElement {
        let (ours, same, set) = {
            let s = self.shell.read(cx);
            (
                avatar_settings::to_engine_json(&s.dom, &s.database),
                avatar_settings::engine_matches(text, &s.dom, &s.database),
                avatar_settings::engine_is_set(text),
            )
        };
        let edited = self.cloud.is_edited(CloudField::LiveAvatar);
        let status = if edited {
            t!("gamesettings5-avatar-pending")
        } else if !set {
            t!("gamesettings5-avatar-unset")
        } else if same {
            t!("gamesettings5-avatar-same")
        } else {
            t!("gamesettings5-avatar-differs")
        };
        let live = text.to_owned();
        let buttons = h_flex()
            .gap(px(8.))
            .when(set && !same && !edited, |d| {
                d.child(
                    ui::button(
                        "gs-avatar-pull",
                        t!("gamesettings5-avatar-pull"),
                        Weight::Secondary,
                        true,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.shell.update(cx, |shell, cx| {
                            let writes =
                                avatar_settings::engine_writes(&live, &shell.dom, &shell.database);
                            shell.apply_avatar_writes(writes, cx);
                        });
                        cx.notify();
                    })),
                )
            })
            .when(!same && !edited, |d| {
                d.child(
                    ui::button(
                        "gs-avatar-push",
                        t!("gamesettings5-avatar-push"),
                        Weight::Secondary,
                        true,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_cloud(CloudField::LiveAvatar, CloudValue::Avatar(ours.clone()), cx)
                    })),
                )
            });
        v_flex()
            .gap(px(6.))
            .items_end()
            .child(buttons)
            .child(
                kit::text(11.5, 16.)
                    .text_color(tokens::text2())
                    .child(status),
            )
            .into_any_element()
    }
}
