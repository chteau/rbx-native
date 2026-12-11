//! Shared with me: the page, its states (signed out, loading, failed,
//! nothing shared) and the row Home shows the top of.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use rbx_cloud::Experience;

use super::*;
use crate::launcher::home_window::{HomeWindow, Page, Shared};
use crate::launcher::ui::{self, Weight};
use crate::tokens;

impl HomeWindow {
    pub(super) fn shared_page(&mut self, grid: &Grid, cx: &mut Context<Self>) -> AnyElement {
        let head = self.page_head(t!("launcher3-shared"), grid, true, cx);
        let body: AnyElement = match &self.shared {
            Shared::SignedOut => self
                .shared_state(
                    "log-in",
                    t!("launcher3-shared-signed-out-title"),
                    t!("launcher3-shared-signed-out-body").to_string(),
                    Some(
                        ui::icon_button(
                            "shared-sign-in",
                            "log-in",
                            t!("launcher3-sign-in"),
                            Weight::Primary,
                            false,
                        )
                        .on_click(|_, _, cx| crate::open_settings_from_home(Some("account"), cx))
                        .into_any_element(),
                    ),
                )
                .into_any_element(),
            Shared::Loading => v_flex()
                .gap(px(12.))
                .child(self.section_head_busy("users", t!("launcher3-shared").into(), true))
                .child(self.skeleton_row(grid, grid.columns))
                .into_any_element(),
            Shared::Failed(reason) => self
                .shared_state(
                    "cloud-off",
                    t!("launcher3-shared-failed"),
                    reason.clone(),
                    Some(self.retry_button(cx).into_any_element()),
                )
                .into_any_element(),
            Shared::Loaded(list) if list.is_empty() => self
                .shared_state(
                    "users",
                    t!("launcher3-shared-empty-title"),
                    t!("launcher3-shared-empty-body").to_string(),
                    None,
                )
                .into_any_element(),
            Shared::Loaded(list) => {
                let query = self.search.read(cx).value().to_lowercase();
                let games: Vec<Experience> = list
                    .iter()
                    .filter(|s| {
                        query.is_empty()
                            || s.experience.name.to_lowercase().contains(&query)
                            || s.owner_name.to_lowercase().contains(&query)
                    })
                    .map(|s| s.experience.clone())
                    .collect();
                if games.is_empty() {
                    ui::text(12.5, 19.)
                        .text_color(tokens::text2())
                        .child(t!("launcher2-no-match"))
                        .into_any_element()
                } else {
                    self.games_section(
                        "users",
                        t!("launcher3-shared").into(),
                        &games,
                        self.shared_refreshing,
                        grid,
                        cx,
                    )
                    .into_any_element()
                }
            }
        };
        v_flex()
            .gap(px(20.))
            .child(head)
            .child(body)
            .into_any_element()
    }

    /// Home's Shared with me row: the first few, when there are any.
    pub(super) fn shared_section(&self, grid: &Grid, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Shared::Loaded(list) = &self.shared else {
            return None;
        };
        if list.is_empty() {
            return None;
        }
        let shown = if self.list_layout { 5 } else { grid.columns };
        let games: Vec<Experience> = list
            .iter()
            .take(shown)
            .map(|s| s.experience.clone())
            .collect();
        let see_all = self.see_all("shared-see-all", Page::Shared, cx);
        Some(
            v_flex()
                .gap(px(12.))
                .child(Self::section_head(
                    t!("launcher3-shared"),
                    Some(see_all.into_any_element()),
                ))
                .child(self.games_body(&games, grid, false, cx))
                .into_any_element(),
        )
    }

    fn retry_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        if crate::offline::blocked() {
            return ui::disabled_button("shared-retry", t!("launcher3-try-again")).tooltip(
                |window, cx| crate::shell::tooltip::text(crate::offline::TIP, window, cx),
            );
        }
        ui::icon_button(
            "shared-retry",
            "rotate-cw",
            t!("launcher3-try-again"),
            Weight::Secondary,
            false,
        )
        .on_click(cx.listener(|this, _, _, cx| this.reload_shared(cx)))
    }

    /// A centred note in place of the list, with an optional button.
    fn shared_state(
        &self,
        glyph: &'static str,
        title: &'static str,
        body: String,
        button: Option<AnyElement>,
    ) -> impl IntoElement {
        v_flex()
            .flex_none()
            .items_center()
            .gap(px(12.))
            .pt(px(64.))
            .pb(px(8.))
            .child(
                h_flex()
                    .size(px(56.))
                    .rounded(px(14.))
                    .bg(ui::panel2())
                    .border_1()
                    .border_color(tokens::border())
                    .items_center()
                    .justify_center()
                    .text_color(tokens::text2())
                    .child(ui::icon(glyph, 22.)),
            )
            .child(
                ui::text(16., 22.)
                    .font_weight(FontWeight::BOLD)
                    .text_color(tokens::text())
                    .child(title),
            )
            .child(
                ui::text(12.5, 19.)
                    .max_w(px(480.))
                    .text_center()
                    .text_color(tokens::text2())
                    .child(body),
            )
            .children(button.map(|button| div().mt(px(4.)).child(button)))
    }
}
