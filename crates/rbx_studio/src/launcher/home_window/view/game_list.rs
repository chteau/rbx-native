//! Experiences in Home's list layout: My Games, a group's games and Shared
//! with me as rows, the way Recent's table lays out places, with the same
//! actions as the cards.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use rbx_cloud::{Experience, Owner};

use super::*;
use crate::launcher::home_window::HomeWindow;
use crate::launcher::ui::{self};
use crate::tokens;

const OWNER: f32 = 170.;
const VISIBILITY: f32 = 120.;
const EDITED: f32 = 150.;
const ACTIONS: f32 = 24. * 2. + 2.;
const ROW: f32 = 44.;

/// Under this much room (a phone, a narrow window) the owner and
/// visibility columns are left out and the name keeps the space.
const WIDE: f32 = 800.;

fn wide(content: f32) -> bool {
    content >= WIDE
}

/// The name column's width in a table `content` wide: what the other
/// columns, the gaps and the row padding leave.
pub(super) fn name_width(content: f32) -> f32 {
    let middle = if wide(content) {
        OWNER + VISIBILITY + GAP * 2.
    } else {
        0.
    };
    (content - 2. - 28. - GAP * 2. - middle - EDITED - ACTIONS).max(96.)
}

impl HomeWindow {
    /// The cards or the rows, whichever Home's layout switch picked.
    pub(super) fn games_body(
        &self,
        games: &[Experience],
        grid: &Grid,
        header: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.list_layout {
            self.game_table(games, grid, header, cx).into_any_element()
        } else {
            self.card_row(games, grid, cx).into_any_element()
        }
    }

    /// Why a game can't be opened from here, as the tooltip that says so:
    /// shared for playing only, or offline with no copy on this computer.
    /// The picker hands a game over and downloads nothing, so offline
    /// doesn't stop it.
    pub(super) fn open_block(&self, game: &Experience) -> Option<&'static str> {
        if self
            .shared_entry(game.universe_id)
            .is_some_and(|s| !s.can_edit)
        {
            return Some(t!("launcher3-play-only-tip"));
        }
        let offline = crate::offline::blocked() && self.pick.is_none();
        (offline && crate::home::local_copy(game).is_none()).then_some(crate::offline::TIP)
    }

    /// Whose game it is: the sharer's name, the group's, or "You".
    pub(super) fn owner_label(&self, game: &Experience) -> SharedString {
        if let Some(shared) = self.shared_entry(game.universe_id) {
            return shared.owner_name.clone().into();
        }
        match game.owner {
            Owner::User(_) => t!("launcher-owner-you").into(),
            Owner::Group(id) => self
                .owner_options
                .iter()
                .find(|(o, _)| *o == Some(id))
                .map(|(_, name)| name.clone())
                .unwrap_or_else(|| t!("launcher2-group-fallback", id = id).into()),
        }
    }

    fn game_table(
        &self,
        games: &[Experience],
        grid: &Grid,
        header: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let name_w = name_width(grid.content);
        let wide = wide(grid.content);
        let last = games.len().saturating_sub(1);
        v_flex()
            .rounded(px(8.))
            .border_1()
            .border_color(tokens::border())
            .bg(ui::panel2())
            .overflow_hidden()
            .when(header, |this| {
                this.child(
                    h_flex()
                        .h(px(32.))
                        .items_center()
                        .gap(px(GAP))
                        .px(px(14.))
                        .border_b_1()
                        .border_color(tokens::border())
                        .text_size(px(10.))
                        .line_height(px(14.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(tokens::text3())
                        .child(div().w(px(name_w)).child(t!("launcher3-column-name")))
                        .when(wide, |this| {
                            this.child(div().w(px(OWNER)).child(t!("launcher3-column-owner")))
                                .child(
                                    div()
                                        .w(px(VISIBILITY))
                                        .child(t!("launcher3-column-visibility")),
                                )
                        })
                        .child(
                            div()
                                .w(px(EDITED))
                                .text_right()
                                .child(t!("launcher3-column-edited")),
                        )
                        .child(div().w(px(ACTIONS))),
                )
            })
            .children(
                games
                    .iter()
                    .enumerate()
                    .map(|(index, game)| self.game_row(game, name_w, wide, index != last, cx)),
            )
    }

    fn game_row(
        &self,
        game: &Experience,
        name_w: f32,
        wide: bool,
        divider: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let universe = game.universe_id;
        let open = game.clone();
        let blocked = self.open_block(game);
        let shared = self.shared_entry(universe);
        let (visibility, glyph) = visibility_label(&game.visibility);
        h_flex()
            .id(SharedString::from(format!("game-row-{universe}")))
            .h(px(ROW))
            .items_center()
            .gap(px(GAP))
            .px(px(14.))
            .when(divider, |this| {
                this.border_b_1().border_color(tokens::border())
            })
            .map(|this| match blocked {
                Some(tip) => this
                    .cursor_not_allowed()
                    .tooltip(move |window, cx| crate::shell::tooltip::text(tip, window, cx)),
                None => this
                    .cursor_pointer()
                    .hover(|this| tokens::hover_fx(this).bg(tokens::secondary_hover()))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.open_experience(open.clone(), cx)),
                    ),
            })
            .child(
                h_flex()
                    .w(px(name_w))
                    .min_w_0()
                    .items_center()
                    .gap(px(10.))
                    .when(blocked.is_some(), |this| this.opacity(0.5))
                    .child(self.icon_box(game, 28., 5.))
                    .child(
                        ui::text(12.5, 17.)
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(tokens::text())
                            .child(game.name.clone()),
                    )
                    .children(self.game_tags(game, false)),
            )
            .when(wide, |this| {
                this.child(
                    ui::text(11.5, 16.)
                        .w(px(OWNER))
                        .truncate()
                        .text_color(tokens::text2())
                        .child(self.owner_label(game)),
                )
                .child(
                    h_flex()
                        .w(px(VISIBILITY))
                        .child(ui::pill(visibility, Some(glyph), false)),
                )
            })
            .child(
                ui::text(11.5, 16.)
                    .w(px(EDITED))
                    .text_right()
                    .text_color(tokens::text2())
                    .child(self.edited(universe).map(opened_label).unwrap_or_default()),
            )
            .child(
                h_flex()
                    .w(px(ACTIONS))
                    .flex_none()
                    .gap(px(2.))
                    .justify_end()
                    .children(
                        shared
                            .is_none_or(|s| s.can_edit)
                            .then(|| self.open_all_button(game, cx)),
                    )
                    .child(self.page_button(game)),
            )
    }

    /// Archived, Team Create and Play only, after a game's name or
    /// visibility. On a `card` Team Create is its glyph alone, with the
    /// words as a tooltip: the card's row has no room for both.
    pub(super) fn game_tags(&self, game: &Experience, card: bool) -> Vec<AnyElement> {
        let shared = self.shared_entry(game.universe_id);
        let mut tags = Vec::new();
        if self.is_archived(game.universe_id) {
            tags.push(super::recent::archived_tag().into_any_element());
        }
        if shared.is_some_and(|s| s.team_create && s.can_edit) {
            tags.push(if card {
                h_flex()
                    .id(SharedString::from(format!("game-tc-{}", game.universe_id)))
                    .size(px(18.))
                    .flex_none()
                    .rounded(px(4.))
                    .items_center()
                    .justify_center()
                    .bg(tokens::accent_soft())
                    .text_color(ui::accent())
                    .child(ui::icon("users", 11.))
                    .tooltip(|window, cx| {
                        crate::shell::tooltip::text(t!("launcher3-team-create-tip"), window, cx)
                    })
                    .into_any_element()
            } else {
                ui::tag(
                    t!("launcher3-team-create"),
                    ui::accent(),
                    tokens::accent_soft(),
                )
                .into_any_element()
            });
        }
        if shared.is_some_and(|s| !s.can_edit) {
            tags.push(
                ui::tag(t!("launcher3-play-only"), tokens::text2(), ui::wash()).into_any_element(),
            );
        }
        tags
    }

    /// "Open every place as one game", a card's and a row's.
    pub(super) fn open_all_button(
        &self,
        game: &Experience,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let whole = game.clone();
        let offline = crate::offline::blocked() && self.pick.is_none();
        action_button(
            SharedString::from(format!("game-all-{}", game.universe_id)),
            "layers",
        )
        // Always a download: every place, fresh.
        .map(|this| match offline {
            true => this
                .opacity(0.5)
                .cursor_not_allowed()
                .tooltip(|window, cx| crate::shell::tooltip::text(crate::offline::TIP, window, cx)),
            false => this
                .hover(|this| {
                    tokens::hover_fx(this)
                        .bg(ui::wash())
                        .text_color(tokens::text())
                })
                .tooltip(|window, cx| {
                    crate::shell::tooltip::text(t!("launcher2-open-all-places"), window, cx)
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.open_whole_game(whole.clone(), cx);
                })),
        })
    }

    /// The experience's Creator Hub dashboard; its Roblox page instead for
    /// one shared for playing only, whose dashboard it can't open.
    pub(super) fn page_button(&self, game: &Experience) -> Stateful<Div> {
        let universe = game.universe_id;
        let (url, tip) = if self.shared_entry(universe).is_some_and(|s| !s.can_edit) {
            (
                format!("https://www.roblox.com/games/{}", game.root_place_id),
                t!("launcher3-open-game-page"),
            )
        } else {
            (
                format!(
                    "https://create.roblox.com/dashboard/creations/experiences/{universe}/overview"
                ),
                t!("launcher2-open-dashboard-tooltip"),
            )
        };
        action_button(
            SharedString::from(format!("game-more-{universe}")),
            "external-link",
        )
        .hover(|this| {
            tokens::hover_fx(this)
                .bg(ui::wash())
                .text_color(tokens::text())
        })
        .tooltip(move |window, cx| crate::shell::tooltip::text(tip, window, cx))
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            cx.open_url(&url)
        })
    }
}

fn action_button(id: SharedString, glyph: &'static str) -> Stateful<Div> {
    h_flex()
        .id(id)
        .size(px(24.))
        .rounded(px(5.))
        .items_center()
        .justify_center()
        .text_color(tokens::text3())
        .child(ui::icon(glyph, 12.))
}

#[cfg(test)]
mod tests {
    // Not a glob: `gpui::test` would shadow the `#[test]` attribute.
    use super::{name_width, wide, ACTIONS, EDITED, GAP, OWNER, VISIBILITY, WIDE};

    /// Everything in a row: padding and border, the name, the gaps and
    /// whichever columns the width keeps.
    fn row_width(content: f32) -> f32 {
        let middle = if wide(content) {
            OWNER + VISIBILITY + GAP * 2.
        } else {
            0.
        };
        2. + 28. + name_width(content) + GAP * 2. + middle + EDITED + ACTIONS
    }

    #[test]
    fn rows_fill_the_page_and_a_phone_drops_two_columns() {
        for content in [1144., 976., WIDE] {
            assert!(wide(content));
            assert_eq!(row_width(content), content);
        }
        // A phone in portrait keeps the name, the date and the actions.
        assert!(!wide(WIDE - 1.));
        assert!(!wide(360.));
        assert_eq!(row_width(360.), 360.);
        assert!(name_width(360.) > 90.);
    }
}
