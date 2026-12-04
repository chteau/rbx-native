//! The box shown when the same account joining the place elsewhere ends
//! this editor's session, like Studio's "Multiple Sessions Detected": the
//! session is gone, so it asks instead of leaving only a line in the dock.

use gpui_kit::component::v_flex;
use gpui_kit::*;

use crate::launcher::ui::{self, Weight};
use crate::shell::Shell;
use crate::tokens;

use super::TcStatus;

impl Shell {
    /// Close's and Escape's half: the dock keeps its status line and Rejoin.
    /// Returns whether the box was open.
    pub(in crate::shell) fn dismiss_tc_kicked(&mut self) -> bool {
        match &mut self.native_tc_status {
            Some(TcStatus::Ended { kicked, .. }) => kicked.take().is_some(),
            _ => false,
        }
    }

    pub(in crate::shell) fn tc_kicked_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(TcStatus::Ended {
            kicked: Some(place),
            ..
        }) = self.native_tc_status
        else {
            return None;
        };
        let detail = |line: String| ui::text(12., 18.).text_color(tokens::text3()).child(line);
        // Lined up under the header's text: past the 20px inset, the 44px
        // glyph and the 14px gap `ui::dialog` puts before it.
        let why = v_flex()
            .pl(px(20. + 44. + 14.))
            .pr(px(20.))
            .pt(px(10.))
            .gap(px(10.))
            .child(
                ui::text(12.5, 19.)
                    .text_color(tokens::text2())
                    .child(t!("nativetc-kicked-why")),
            )
            .child(
                v_flex()
                    .child(detail(t!("nativetc-kicked-place", place = place)))
                    .child(detail(t!("nativetc-kicked-code").into())),
            );
        Some(
            ui::dialog(
                460.,
                ui::dialog_glyph("unplug", ui::red(), ui::red_soft()),
                t!("nativetc-kicked-title"),
                t!("nativetc-kicked-body"),
                Some(why.into_any_element()),
                vec![
                    ui::button(
                        "tc-kicked-close",
                        t!("nativetc-kicked-close"),
                        Weight::Ghost,
                        false,
                    )
                    .on_click(cx.listener(|shell, _, _, cx| {
                        shell.dismiss_tc_kicked();
                        cx.notify();
                    }))
                    .into_any_element(),
                    ui::button(
                        "tc-kicked-rejoin",
                        t!("nativetc-kicked-rejoin"),
                        Weight::Primary,
                        false,
                    )
                    .on_click(cx.listener(|shell, _, _, cx| {
                        shell.native_tc_status = None;
                        shell.join_team_create(cx);
                    }))
                    .into_any_element(),
                ],
            )
            .into_any_element(),
        )
    }
}
