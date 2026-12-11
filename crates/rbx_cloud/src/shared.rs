//! "Shared with me": the experiences other creators gave the signed-in user
//! access to, the list Studio's Experiences › Shared with me shows.
//!
//! Studio's start page and the Creator Hub both list experiences through
//! the universes search, `GET apis.roblox.com/universes/v1/search`, Studio
//! with `surface=StudioStartPage` (its log shows the own-experiences
//! query). The Creator Hub's Shared experiences filter sends the same
//! query with `creatorType=Team` instead of `User`, and that is the list
//! Studio's Shared with me shows (checked against it on a real account).
//! Pages follow `nextResultIndex`, as the Creator Hub's do. It needs the
//! sign-in: Roblox lists shares only to the account itself. Whether each one can be edited or only played comes from
//! `GET develop.roblox.com/v1/universes/multiget/permissions`.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::client::Client;
use crate::error::CloudError;
use crate::experiences::Experience;
use crate::heartbeats::SessionCookie;
use crate::universes::{parse_visibility, Owner};
use crate::web::{self, Method, DEVELOP};

const SEARCH: &str = "https://apis.roblox.com/universes/v1/search";
/// Studio's own page size for this list.
const PAGE: usize = 30;
/// Far past any real account; stops a server that never runs out.
const MAX_PAGES: usize = 40;
/// Ids the permissions multiget takes at once.
const MULTIGET: usize = 100;

/// One experience shared with the signed-in user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedExperience {
    pub experience: Experience,
    /// Its owner's name, a user's or a group's.
    pub owner_name: String,
    /// When it was last saved or published, RFC 3339.
    pub updated: Option<String>,
    pub team_create: bool,
    /// Edit access; without it the user can only play it.
    pub can_edit: bool,
}

impl Client {
    /// Every experience shared with `user_id`, the signed-in account, most
    /// recently edited first.
    pub fn shared_experiences(&self, user_id: u64) -> Result<Vec<SharedExperience>, CloudError> {
        shared_at(SEARCH, DEVELOP, &self.require_session()?, user_id)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: u64,
    name: String,
    root_place_id: u64,
    #[serde(default)]
    privacy_type: String,
    #[serde(default)]
    creator_type: String,
    #[serde(default)]
    creator_target_id: u64,
    #[serde(default)]
    creator_name: String,
    #[serde(default)]
    updated: Option<String>,
    #[serde(default)]
    is_team_create_enabled: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    #[serde(default)]
    data: Vec<Row>,
    /// Where the next page starts, counted in rows; absent on the last.
    #[serde(default)]
    next_result_index: Option<usize>,
}

fn shared_at(
    search: &str,
    develop: &str,
    cookie: &SessionCookie,
    user_id: u64,
) -> Result<Vec<SharedExperience>, CloudError> {
    let user = user_id.to_string();
    let size = PAGE.to_string();
    let mut rows: Vec<Row> = Vec::new();
    let mut index = 0;
    for _ in 0..MAX_PAGES {
        let page_index = index.to_string();
        let query = [
            ("creatorType", "Team"),
            ("creatorTargetId", user.as_str()),
            ("isArchived", "false"),
            ("isTemplates", "false"),
            ("search", ""),
            ("sortParam", "LastUpdated"),
            ("sortOrder", "Desc"),
            ("surface", "StudioStartPage"),
            ("pageSize", size.as_str()),
            ("PageIndex", page_index.as_str()),
        ];
        let body = web::send(cookie, Method::Get, search, &query)?;
        let page: Page = serde_json::from_slice(&body)?;
        let empty = page.data.is_empty();
        for row in page.data {
            if !rows.iter().any(|r| r.id == row.id) {
                rows.push(row);
            }
        }
        match page.next_result_index {
            Some(next) if !empty && next / PAGE > index => index = next / PAGE,
            _ => break,
        }
    }
    let ids: Vec<u64> = rows.iter().map(|r| r.id).collect();
    let editable = edit_access(develop, cookie, &ids)?;
    Ok(rows
        .into_iter()
        .map(|row| SharedExperience {
            experience: Experience {
                universe_id: row.id,
                root_place_id: row.root_place_id,
                name: row.name,
                visibility: parse_visibility(&row.privacy_type),
                owner: match row.creator_type.as_str() {
                    "Group" => Owner::Group(row.creator_target_id),
                    _ => Owner::User(row.creator_target_id),
                },
            },
            owner_name: row.creator_name,
            updated: row.updated,
            team_create: row.is_team_create_enabled,
            // Listed but left out of the permissions answer: Roblox shared
            // it, and an open that isn't allowed says so itself.
            can_edit: editable.get(&row.id).copied().unwrap_or(true),
        })
        .collect())
}

/// Universe id → whether the signed-in user may edit it.
fn edit_access(
    develop: &str,
    cookie: &SessionCookie,
    ids: &[u64],
) -> Result<HashMap<u64, bool>, CloudError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Permission {
        universe_id: u64,
        #[serde(default)]
        can_manage: bool,
        #[serde(default)]
        can_cloud_edit: bool,
    }
    #[derive(Deserialize)]
    struct Reply {
        data: Vec<Permission>,
    }
    let url = format!("{develop}/v1/universes/multiget/permissions");
    let mut editable = HashMap::new();
    for chunk in ids.chunks(MULTIGET) {
        let chunk: Vec<String> = chunk.iter().map(u64::to_string).collect();
        let query: Vec<(&str, &str)> = chunk.iter().map(|id| ("ids", id.as_str())).collect();
        let body = web::send(cookie, Method::Get, &url, &query)?;
        let reply: Reply = serde_json::from_slice(&body)?;
        editable.extend(
            reply
                .data
                .into_iter()
                .map(|p| (p.universe_id, p.can_manage || p.can_cloud_edit)),
        );
    }
    Ok(editable)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::universes::Visibility;
    use crate::web::serve::serve;

    /// `serve` takes `'static` bodies.
    fn leak(body: String) -> &'static str {
        Box::leak(body.into_boxed_str())
    }

    const ROW: &str = r#"{"id":7,"name":"Untitled Brainrot Game","description":"I know","isArchived":false,"rootPlaceId":70,"privacyType":"Private","creatorType":"User","creatorTargetId":99,"creatorName":"ExperiencingMore","created":"2026-03-12T21:41:00Z","updated":"2026-05-22T05:57:00Z","isFriendsOnly":false,"isTeamCreateEnabled":true}"#;

    #[test]
    fn the_shared_search_reads_rows_and_their_edit_access() {
        let (root, served) = serve(vec![
            (
                200,
                "",
                leak(format!(r#"{{"data":[{ROW}],"totalResults":1}}"#)),
            ),
            (
                200,
                "",
                r#"{"data":[{"universeId":7,"canManage":false,"canCloudEdit":true}]}"#,
            ),
        ]);
        let cookie = SessionCookie::mock();
        let shared = shared_at(&format!("{root}/v1/search"), &root, &cookie, 5).unwrap();
        assert_eq!(
            shared,
            vec![SharedExperience {
                experience: Experience {
                    universe_id: 7,
                    root_place_id: 70,
                    name: "Untitled Brainrot Game".into(),
                    visibility: Visibility::Private,
                    owner: Owner::User(99),
                },
                owner_name: "ExperiencingMore".into(),
                updated: Some("2026-05-22T05:57:00Z".into()),
                team_create: true,
                can_edit: true,
            }]
        );
        let requests = served.join().unwrap();
        let search = &requests[0];
        assert!(search.starts_with("GET /v1/search?"), "{search}");
        for part in [
            "creatorType=Team",
            "creatorTargetId=5",
            "surface=StudioStartPage",
            "PageIndex=0",
        ] {
            assert!(search.contains(part), "{part} missing: {search}");
        }
        assert!(search
            .to_lowercase()
            .contains("cookie: .roblosecurity=rbx-native-mock-session"));
        assert!(requests[1].starts_with("GET /v1/universes/multiget/permissions?ids=7 "));
    }

    #[test]
    fn a_play_only_share_is_marked_and_the_next_page_follows_the_index() {
        let rows: Vec<String> = (1..=PAGE as u64)
            .map(|id| ROW.replace(r#""id":7"#, &format!(r#""id":{id}"#)))
            .collect();
        let (root, served) = serve(vec![
            (
                200,
                "",
                leak(format!(
                    r#"{{"data":[{}],"nextResultIndex":{PAGE}}}"#,
                    rows.join(",")
                )),
            ),
            (200, "", r#"{"data":[]}"#),
            (
                200,
                "",
                r#"{"data":[{"universeId":1,"canManage":false,"canCloudEdit":false}]}"#,
            ),
        ]);
        let cookie = SessionCookie::mock();
        let shared = shared_at(&format!("{root}/v1/search"), &root, &cookie, 5).unwrap();
        assert_eq!(shared.len(), PAGE);
        assert!(!shared[0].can_edit);
        assert!(shared[1].can_edit);
        let requests = served.join().unwrap();
        assert!(requests[1].contains("PageIndex=1"), "{}", requests[1]);
    }

    #[test]
    fn a_refused_session_is_an_error() {
        let (root, served) = serve(vec![(
            401,
            "",
            r#"{"errors":[{"code":0,"message":"Authorization has been denied for this request."}]}"#,
        )]);
        let cookie = SessionCookie::mock();
        let err = shared_at(&format!("{root}/v1/search"), &root, &cookie, 5).unwrap_err();
        assert_eq!(served.join().unwrap().len(), 1);
        assert!(
            matches!(err, CloudError::Refused { status: 401, .. }),
            "{err:?}"
        );
    }

    #[test]
    fn signed_out_asks_nothing() {
        let err = Client::anonymous().shared_experiences(5).unwrap_err();
        assert!(matches!(err, CloudError::NotSignedIn), "{err:?}");
    }
}
