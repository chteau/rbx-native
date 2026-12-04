//! The rows that run as the Roblox sign-in: Basic Info's Team Create
//! switch and who is in the place's live session, and Security's Allow
//! Mesh / Image APIs.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use crate::launcher::ui::{self, Weight};

use super::super::super::settings_window::kit;
use super::super::InputKey;
use super::super::{tokens, GameSettingsWindow, Loading};
use super::rows::{plain_row, row};
use rbx_cloud::Access;

const LABEL: &str = "Team Create";
const DESCRIPTION: &str = key!("gamesettings4-team-create-describe");
const SIGNED_OUT: &str = key!("gamesettings4-team-create-signed-out");

// English text is Studio's own (Studio.GameSettings.Security.EnableMeshTextureApis*).
const MESH_LABEL: &str = key!("gamesettings4-mesh-label");
const MESH_DESCRIPTION: &str = key!("gamesettings4-mesh-describe");
const MESH_NOT_OWNER: &str = key!("gamesettings4-mesh-not-owner");
const MESH_POLICY: &str =
    "https://help.roblox.com/hc/articles/115004647846-Roblox-Terms-of-Use#creators-restrictions-on-use";
const MESH_SIGNED_OUT: &str = key!("gamesettings4-mesh-signed-out");

impl GameSettingsWindow {
    /// Empty when the file isn't linked: the cloud section already says so.
    pub(super) fn team_create_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.link.is_none() {
            return Vec::new();
        }
        let tc = &self.team_create;
        if tc.web.is_none() {
            let off = kit::toggle("gs-team-create-off", false, |_, _, _| {})
                .opacity(0.4)
                .cursor_not_allowed()
                .tooltip(|window, cx| {
                    crate::shell::tooltip::text(crate::i18n::text(SIGNED_OUT), window, cx)
                });
            return vec![row(
                LABEL,
                crate::i18n::text(DESCRIPTION),
                None,
                false,
                off.into_any_element(),
                None,
            )];
        }
        let control = match (&tc.loading, tc.draft.value()) {
            (Loading::Busy, _) | (Loading::Idle, None) => {
                ui::spinner("gs-team-create-loading", 16.)
            }
            (Loading::Failed(_), _) => ui::button(
                "gs-team-create-retry",
                t!("gamesettings4-retry"),
                Weight::Secondary,
                true,
            )
            .on_click(cx.listener(|this, _, _, cx| this.load_team_create(cx)))
            .into_any_element(),
            (Loading::Idle, Some(on)) => kit::toggle(
                "gs-team-create",
                on,
                cx.listener(move |this, _, _, cx| this.set_team_create(!on, cx)),
            )
            .into_any_element(),
        };
        let error = match &tc.loading {
            Loading::Failed(message) => Some(message.clone()),
            _ => None,
        };
        vec![
            row(
                LABEL,
                crate::i18n::text(DESCRIPTION),
                None,
                tc.draft.pending().is_some(),
                control,
                error,
            ),
            self.members_row(),
            self.collaborators_row(cx),
        ]
    }

    /// Security's Allow Mesh / Image APIs; empty when the file isn't linked.
    pub(super) fn mesh_apis_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.link.is_none() {
            return Vec::new();
        }
        let tc = &self.team_create;
        let description = |owner: bool| {
            if !owner {
                return kit::text(11.5, 16.)
                    .text_color(tokens::text2())
                    .child(crate::i18n::text(MESH_NOT_OWNER))
                    .into_any_element();
            }
            v_flex()
                .child(crate::i18n::text(MESH_DESCRIPTION))
                .child(
                    h_flex()
                        .child(
                            div()
                                .id("gs-mesh-apis-terms")
                                .text_color(tokens::accent_line())
                                .cursor_pointer()
                                .child(t!("gamesettings4-mesh-terms"))
                                .on_click(|_, _, cx| cx.open_url(MESH_POLICY)),
                        )
                        .child("."),
                )
                .into_any_element()
        };
        let disabled = |id: &'static str, on: bool, why: &'static str| {
            kit::toggle(id, on, |_, _, _| {})
                .opacity(0.4)
                .cursor_not_allowed()
                .tooltip(move |window, cx| {
                    crate::shell::tooltip::text(crate::i18n::text(why), window, cx)
                })
                .into_any_element()
        };
        if tc.web.is_none() {
            let off = disabled("gs-mesh-apis-off", false, MESH_SIGNED_OUT);
            return vec![row(
                crate::i18n::text(MESH_LABEL),
                description(true),
                None,
                false,
                off,
                None,
            )];
        }
        let control = match (&tc.mesh_apis_loading, tc.mesh_apis.value()) {
            (Loading::Busy, _) | (Loading::Idle, None) => ui::spinner("gs-mesh-apis-loading", 16.),
            (Loading::Failed(_), _) => ui::button(
                "gs-mesh-apis-retry",
                t!("gamesettings4-retry"),
                Weight::Secondary,
                true,
            )
            .on_click(cx.listener(|this, _, _, cx| this.load_team_create(cx)))
            .into_any_element(),
            (Loading::Idle, Some(on)) if !tc.mesh_apis_editable => {
                disabled("gs-mesh-apis", on, MESH_NOT_OWNER)
            }
            (Loading::Idle, Some(on)) => kit::toggle(
                "gs-mesh-apis",
                on,
                cx.listener(move |this, _, _, cx| this.set_mesh_apis(!on, cx)),
            )
            .into_any_element(),
        };
        let error = match &tc.mesh_apis_loading {
            Loading::Failed(message) => Some(message.clone()),
            _ => None,
        };
        vec![row(
            crate::i18n::text(MESH_LABEL),
            description(tc.mesh_apis_editable),
            None,
            tc.mesh_apis.pending().is_some(),
            control,
            error,
        )]
    }

    fn members_row(&self) -> AnyElement {
        let quiet = |text: &'static str| {
            kit::text(11.5, 16.)
                .text_color(tokens::text3())
                .child(text)
                .into_any_element()
        };
        let body: Vec<AnyElement> = match &self.team_create.members {
            None => vec![quiet(t!("gamesettings4-checking"))],
            Some(Err(message)) => vec![kit::text(11.5, 16.)
                .text_color(ui::red())
                .child(message.clone())
                .into_any_element()],
            Some(Ok(members)) if members.is_empty() => {
                vec![quiet(t!("gamesettings4-members-empty"))]
            }
            Some(Ok(members)) => members
                .iter()
                .map(|m| {
                    h_flex()
                        .gap(px(6.))
                        .items_baseline()
                        .child(kit::text(12.5, 18.).child(m.display_name.clone()))
                        .child(
                            kit::text(11.5, 16.)
                                .text_color(tokens::text3())
                                .child(format!("@{}", m.name)),
                        )
                        .into_any_element()
                })
                .collect(),
        };
        plain_row()
            .child(
                v_flex()
                    .gap(px(4.))
                    .child(kit::text(12.5, 18.).child(t!("gamesettings4-members-title")))
                    .children(body),
            )
            .into_any_element()
    }

    /// Who the experience is shared with, with the means to change that:
    /// what Studio's Game Settings > Access lists.
    fn collaborators_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let tc = &self.team_create;
        let small = |text: String| kit::text(11.5, 16.).text_color(tokens::text3()).child(text);
        let mut list: Vec<AnyElement> = match &tc.collaborators {
            None => vec![small(t!("gamesettings4-checking").into()).into_any_element()],
            Some(Err(message)) => vec![kit::text(11.5, 16.)
                .text_color(ui::red())
                .child(message.clone())
                .into_any_element()],
            Some(Ok(people)) if people.is_empty() => {
                vec![small(t!("gamesettings4-collab-empty").into()).into_any_element()]
            }
            Some(Ok(people)) => people
                .iter()
                .map(|c| {
                    let id = c.user_id;
                    let (other, label) = match c.access {
                        Access::Edit => (Access::Play, t!("gamesettings4-collab-can-edit")),
                        Access::Play => (Access::Edit, t!("gamesettings4-collab-can-play")),
                    };
                    h_flex()
                        .gap(px(8.))
                        .items_center()
                        .child(kit::text(12.5, 18.).child(c.name.clone()))
                        .child(
                            ui::button(("gs-collab-role", id), label, Weight::Secondary, true)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_collaborator(id, Some(other), cx)
                                })),
                        )
                        .child(
                            ui::button(
                                ("gs-collab-remove", id),
                                t!("gamesettings4-collab-remove"),
                                Weight::Secondary,
                                true,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| this.set_collaborator(id, None, cx),
                            )),
                        )
                        .into_any_element()
                })
                .collect(),
        };
        let ready = !tc.share_name.is_empty() && !tc.share_busy;
        list.push(
            h_flex()
                .gap(px(8.))
                .items_center()
                .child(self.field_box(InputKey::Share, 200.))
                .child(
                    ui::button(
                        "gs-share-edit",
                        t!("gamesettings4-share-editor"),
                        Weight::Secondary,
                        ready,
                    )
                    .on_click(
                        cx.listener(|this, _, _, cx| this.share_with_typed(Access::Edit, cx)),
                    ),
                )
                .child(
                    ui::button(
                        "gs-share-play",
                        t!("gamesettings4-share-player"),
                        Weight::Secondary,
                        ready,
                    )
                    .on_click(
                        cx.listener(|this, _, _, cx| this.share_with_typed(Access::Play, cx)),
                    ),
                )
                .into_any_element(),
        );
        if let Some(message) = &tc.share_error {
            list.push(
                kit::text(11.5, 16.)
                    .text_color(ui::red())
                    .child(message.clone())
                    .into_any_element(),
            );
        }
        plain_row()
            .child(
                v_flex()
                    .gap(px(6.))
                    .child(kit::text(12.5, 18.).child(t!("gamesettings4-collab-title")))
                    .children(list),
            )
            .into_any_element()
    }
}
