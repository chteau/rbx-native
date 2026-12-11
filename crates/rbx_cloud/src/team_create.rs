//! Team Create's switch for an experience and who is in a place's session
//! right now, from develop.roblox.com with the web sign-in (see `web`).

use std::collections::HashMap;

use serde::Deserialize;

use crate::error::CloudError;
use crate::heartbeats::SessionCookie;
use crate::web::{self, Method, DEVELOP};

/// Someone in a place's live Team Create session.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SessionMember {
    pub id: u64,
    pub name: String,
    #[serde(rename = "displayName")]
    pub display_name: String,
}

#[derive(Deserialize)]
struct Page<T> {
    data: Vec<T>,
    #[serde(rename = "nextPageCursor", default)]
    next_page_cursor: Option<String>,
}

#[derive(Deserialize)]
struct Switch {
    #[serde(rename = "isEnabled")]
    enabled: bool,
}

#[derive(Deserialize)]
struct UniverseSwitch {
    id: u64,
    #[serde(rename = "isEnabled")]
    enabled: bool,
}

/// Whether Team Create is on for a universe
/// (`GET /v1/universes/{id}/teamcreate`).
pub fn team_create_enabled(cookie: &SessionCookie, universe_id: u64) -> Result<bool, CloudError> {
    enabled_at(DEVELOP, cookie, universe_id)
}

/// The universe's start place (`GET /v1/universes/{id}`), for universes the
/// signed-in user can see on the develop API.
pub fn universe_root_place(cookie: &SessionCookie, universe_id: u64) -> Result<u64, CloudError> {
    #[derive(Deserialize)]
    struct Root {
        #[serde(rename = "rootPlaceId")]
        id: u64,
    }
    let url = format!("{DEVELOP}/v1/universes/{universe_id}");
    let body = web::send(cookie, Method::Get, &url, &[])?;
    Ok(serde_json::from_slice::<Root>(&body)?.id)
}

/// Turns Team Create on or off for a universe the signed-in user can edit
/// (`PATCH /v1/universes/{id}/teamcreate {"isEnabled":…}`).
pub fn set_team_create_enabled(
    cookie: &SessionCookie,
    universe_id: u64,
    on: bool,
) -> Result<(), CloudError> {
    set_enabled_at(DEVELOP, cookie, universe_id, on)
}

/// Team Create on or off for several universes in one call
/// (`GET /v1/universes/multiget/teamcreate`).
pub fn team_create_enabled_many(
    cookie: &SessionCookie,
    universe_ids: &[u64],
) -> Result<HashMap<u64, bool>, CloudError> {
    enabled_many_at(DEVELOP, cookie, universe_ids)
}

/// Everyone in the place's live Team Create session, every page of them
/// (`GET /v1/places/{id}/teamcreate/active_session/members`).
pub fn team_create_members(
    cookie: &SessionCookie,
    place_id: u64,
) -> Result<Vec<SessionMember>, CloudError> {
    members_at(DEVELOP, cookie, place_id)
}

fn enabled_at(root: &str, cookie: &SessionCookie, universe_id: u64) -> Result<bool, CloudError> {
    let url = format!("{root}/v1/universes/{universe_id}/teamcreate");
    let body = web::send(cookie, Method::Get, &url, &[])?;
    Ok(serde_json::from_slice::<Switch>(&body)?.enabled)
}

fn set_enabled_at(
    root: &str,
    cookie: &SessionCookie,
    universe_id: u64,
    on: bool,
) -> Result<(), CloudError> {
    let url = format!("{root}/v1/universes/{universe_id}/teamcreate");
    let body = serde_json::json!({ "isEnabled": on });
    web::send(cookie, Method::Patch(&body), &url, &[]).map(|_| ())
}

fn enabled_many_at(
    root: &str,
    cookie: &SessionCookie,
    universe_ids: &[u64],
) -> Result<HashMap<u64, bool>, CloudError> {
    if universe_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let ids: Vec<String> = universe_ids.iter().map(u64::to_string).collect();
    let query: Vec<(&str, &str)> = ids.iter().map(|id| ("ids", id.as_str())).collect();
    let url = format!("{root}/v1/universes/multiget/teamcreate");
    let body = web::send(cookie, Method::Get, &url, &query)?;
    let page: Page<UniverseSwitch> = serde_json::from_slice(&body)?;
    Ok(page.data.into_iter().map(|u| (u.id, u.enabled)).collect())
}

fn members_at(
    root: &str,
    cookie: &SessionCookie,
    place_id: u64,
) -> Result<Vec<SessionMember>, CloudError> {
    let url = format!("{root}/v1/places/{place_id}/teamcreate/active_session/members");
    let mut members = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let mut query = vec![("limit", "100")];
        if let Some(cursor) = &cursor {
            query.push(("cursor", cursor.as_str()));
        }
        let body = web::send(cookie, Method::Get, &url, &query)?;
        let page: Page<SessionMember> = serde_json::from_slice(&body)?;
        members.extend(page.data);
        match page.next_page_cursor.filter(|c| !c.is_empty()) {
            Some(next) => cursor = Some(next),
            None => return Ok(members),
        }
    }
}

/// gamejoin answers `500` to an unknown User-Agent, so the join says it is
/// Studio.
const STUDIO_UA: &str =
    "RobloxStudio/WinInet RobloxApp/0.749.0.7491024 (GlobalDist; RobloxDirectDownload)";

/// One answer of `POST gamejoin.roblox.com/v1/team-create`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloudEditJoin {
    /// `0`/`1` while the server starts, `2` once it's ready.
    pub status: Option<i64>,
    /// The join script (the reply's `settings`, as JSON text), once ready.
    pub settings: Option<String>,
    pub message: String,
}

impl crate::Client {
    /// Starts (or finds) `place_id`'s Team Create server, signed in: one
    /// ask; the caller polls while `status` says it is starting. This
    /// changes server state.
    pub fn team_create_join(
        &self,
        place_id: u64,
        attempt_id: &str,
    ) -> Result<CloudEditJoin, CloudError> {
        let url = self.web_url("gamejoin", "/v1/team-create");
        let body = serde_json::json!({ "placeId": place_id, "gameJoinAttemptId": attempt_id });
        let bytes = serde_json::to_vec(&body)?;
        let response = self.write(
            crate::client::Auth::Session,
            &url,
            |agent| {
                agent
                    .post(&url)
                    .content_type("application/json")
                    .header("User-Agent", STUDIO_UA)
            },
            |req| req.send(&bytes[..]),
        )?;
        let value = crate::create_asset::answer(&url, response)?;
        Ok(parse_join(&value))
    }
}

fn parse_join(value: &serde_json::Value) -> CloudEditJoin {
    CloudEditJoin {
        status: value["status"].as_i64(),
        settings: match &value["settings"] {
            serde_json::Value::Null => None,
            serde_json::Value::String(s) => Some(s.clone()),
            other => Some(other.to_string()),
        },
        message: value["message"].as_str().unwrap_or_default().to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::serve::serve;

    fn cookie() -> SessionCookie {
        SessionCookie::mock()
    }

    #[test]
    fn the_switch_is_read_with_the_cookie() {
        let (root, served) = serve(vec![(200, "", r#"{"isEnabled":true}"#)]);
        assert!(enabled_at(&root, &cookie(), 42).unwrap());
        let request = &served.join().unwrap()[0];
        assert!(
            request.starts_with("GET /v1/universes/42/teamcreate "),
            "{request}"
        );
        assert!(request
            .to_lowercase()
            .contains("cookie: .roblosecurity=rbx-native-mock-session"));
    }

    #[test]
    fn turning_it_on_patches_after_the_csrf_retry() {
        let (root, served) = serve(vec![
            (
                403,
                "x-csrf-token: fresh\r\n",
                r#"{"errors":[{"code":0,"message":"Token Validation Failed"}]}"#,
            ),
            (200, "", "{}"),
        ]);
        set_enabled_at(&root, &cookie(), 42, true).unwrap();
        let requests = served.join().unwrap();
        for request in &requests {
            assert!(
                request.starts_with("PATCH /v1/universes/42/teamcreate "),
                "{request}"
            );
            let body: serde_json::Value =
                serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
            assert_eq!(body, serde_json::json!({ "isEnabled": true }));
        }
        assert!(!requests[0].to_lowercase().contains("x-csrf-token"));
        assert!(requests[1].to_lowercase().contains("x-csrf-token: fresh"));
    }

    #[test]
    fn a_refusal_carries_roblox_s_own_message() {
        let (root, served) = serve(vec![(
            401,
            "",
            r#"{"errors":[{"code":0,"message":"Authorization has been denied for this request."}]}"#,
        )]);
        let err = enabled_at(&root, &cookie(), 42).unwrap_err();
        assert_eq!(served.join().unwrap().len(), 1);
        assert!(
            matches!(&err, CloudError::Refused { status: 401, message } if message == "Authorization has been denied for this request."),
            "{err:?}"
        );
    }

    #[test]
    fn the_batch_call_sends_every_id_once() {
        let (root, served) = serve(vec![(
            200,
            "",
            r#"{"data":[{"id":1,"isEnabled":true},{"id":2,"isEnabled":false}]}"#,
        )]);
        let on = enabled_many_at(&root, &cookie(), &[1, 2]).unwrap();
        assert_eq!(on, HashMap::from([(1, true), (2, false)]));
        let request = &served.join().unwrap()[0];
        assert!(
            request.starts_with("GET /v1/universes/multiget/teamcreate?ids=1&ids=2 "),
            "{request}"
        );
        assert!(enabled_many_at(&root, &cookie(), &[]).unwrap().is_empty());
    }

    #[test]
    fn members_follow_the_cursor_to_the_last_page() {
        let (root, served) = serve(vec![
            (
                200,
                "",
                r#"{"data":[{"id":1,"name":"builderman","displayName":"Builder"}],"nextPageCursor":"a+b/c="}"#,
            ),
            (
                200,
                "",
                r#"{"data":[{"id":2,"name":"mara","displayName":"Mara"}],"nextPageCursor":null}"#,
            ),
        ]);
        let members = members_at(&root, &cookie(), 7).unwrap();
        assert_eq!(
            members.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(),
            ["builderman", "mara"]
        );
        let requests = served.join().unwrap();
        let path = "GET /v1/places/7/teamcreate/active_session/members?limit=100";
        assert!(
            requests[0].starts_with(&format!("{path} ")),
            "{}",
            requests[0]
        );
        assert!(
            requests[1].starts_with(&format!("{path}&cursor=a%2Bb%2Fc%3D ")),
            "{}",
            requests[1]
        );
    }

    /// Roblox's real refusals for a sign-in it doesn't know: `401` on the
    /// reads, and the write still passes the CSRF retry before refusing.
    #[test]
    #[ignore]
    fn live_refusals_for_a_stale_sign_in() {
        let stale = SessionCookie::new("stale");
        let (universe, place) = (10771044762, 104688317714596);
        let reads = [
            team_create_enabled(&stale, universe).map(|_| ()),
            team_create_enabled_many(&stale, &[universe]).map(|_| ()),
            team_create_members(&stale, place).map(|_| ()),
            set_team_create_enabled(&stale, universe, true),
        ];
        for read in reads {
            let err = read.unwrap_err();
            assert!(
                matches!(&err, CloudError::Refused { status: 401, message } if message == "User is not authenticated"),
                "{err:?}"
            );
        }
    }

    #[test]
    fn a_team_create_join_asks_as_studio_and_reads_the_script() {
        let (root, served) = serve(vec![(
            200,
            "",
            r#"{"status":2,"settings":{"ClientPort":0},"message":""}"#,
        )]);
        let client = crate::Client::with_session(SessionCookie::mock()).with_web_root(&root);
        let join = client.team_create_join(5, "a1").unwrap();
        assert_eq!(join.status, Some(2));
        assert_eq!(join.settings.as_deref(), Some(r#"{"ClientPort":0}"#));
        let request = served.join().unwrap().remove(0);
        assert!(
            request.starts_with("POST /gamejoin/v1/team-create "),
            "{request}"
        );
        assert!(request.contains("RobloxStudio/WinInet"), "{request}");
        let body: serde_json::Value =
            serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(
            body,
            serde_json::json!({"gameJoinAttemptId": "a1", "placeId": 5})
        );
    }
}

/// What a collaborator may do with an experience.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Can play the experience (Studio's "Playtest").
    Play,
    /// Can play and edit it (and so join Team Create).
    Edit,
}

impl Access {
    fn name(self) -> &'static str {
        match self {
            Access::Play => "Play",
            Access::Edit => "Edit",
        }
    }
}

/// Someone the experience has been shared with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collaborator {
    pub user_id: u64,
    pub name: String,
    /// The highest level they hold.
    pub access: Access,
}

/// Everyone the experience is shared with, as Game Settings > Permissions
/// lists them (`GET /v2/universes/{id}/permissions`).
pub fn collaborators(
    cookie: &SessionCookie,
    universe_id: u64,
) -> Result<Vec<Collaborator>, CloudError> {
    #[derive(Deserialize)]
    struct Row {
        #[serde(rename = "userId")]
        user_id: String,
        #[serde(rename = "userName")]
        name: String,
        action: String,
    }
    #[derive(Deserialize)]
    struct Reply {
        data: Vec<Row>,
    }
    let url = format!("{DEVELOP}/v2/universes/{universe_id}/permissions");
    let body = web::send(cookie, Method::Get, &url, &[])?;
    Ok(serde_json::from_slice::<Reply>(&body)?
        .data
        .into_iter()
        .filter_map(|r| {
            Some(Collaborator {
                user_id: r.user_id.parse().ok()?,
                name: r.name,
                access: if r.action == "Edit" {
                    Access::Edit
                } else {
                    Access::Play
                },
            })
        })
        .collect())
}

/// Shares the experience with a user at `access`
/// (`POST /v2/universes/{id}/permissions_batched`); Edit also grants Play,
/// as Studio's dialog sends both.
pub fn grant_access(
    cookie: &SessionCookie,
    universe_id: u64,
    user_id: u64,
    access: Access,
) -> Result<(), CloudError> {
    let actions: &[Access] = match access {
        Access::Play => &[Access::Play],
        Access::Edit => &[Access::Play, Access::Edit],
    };
    send_batch(cookie, universe_id, user_id, actions, false)
}

/// Takes a user's access back: both levels, so a user who was an editor
/// goes entirely.
pub fn revoke_access(
    cookie: &SessionCookie,
    universe_id: u64,
    user_id: u64,
) -> Result<(), CloudError> {
    send_batch(
        cookie,
        universe_id,
        user_id,
        &[Access::Edit, Access::Play],
        true,
    )
}

/// Moves a user to `access` (an editor made a player loses Edit only).
pub fn set_access(
    cookie: &SessionCookie,
    universe_id: u64,
    user_id: u64,
    access: Access,
) -> Result<(), CloudError> {
    match access {
        Access::Edit => grant_access(cookie, universe_id, user_id, Access::Edit),
        Access::Play => {
            send_batch(cookie, universe_id, user_id, &[Access::Edit], true)?;
            grant_access(cookie, universe_id, user_id, Access::Play)
        }
    }
}

fn send_batch(
    cookie: &SessionCookie,
    universe_id: u64,
    user_id: u64,
    actions: &[Access],
    remove: bool,
) -> Result<(), CloudError> {
    let body: Vec<_> = actions
        .iter()
        .map(|a| serde_json::json!({"action": a.name(), "subjectType": "User", "subjectId": user_id}))
        .collect();
    let body = serde_json::Value::Array(body);
    let url = format!("{DEVELOP}/v2/universes/{universe_id}/permissions_batched");
    let method = if remove {
        Method::DeleteJson(&body)
    } else {
        Method::Post(&body)
    };
    web::send(cookie, method, &url, &[]).map(|_| ())
}

/// Looks a Roblox username up (`POST users.roblox.com/v1/usernames/users`),
/// giving the user's id and exact spelling.
pub fn user_by_name(
    cookie: &SessionCookie,
    name: &str,
) -> Result<Option<(u64, String)>, CloudError> {
    #[derive(Deserialize)]
    struct Row {
        id: u64,
        name: String,
    }
    #[derive(Deserialize)]
    struct Reply {
        data: Vec<Row>,
    }
    let body = serde_json::json!({"usernames": [name], "excludeBannedUsers": true});
    let url = "https://users.roblox.com/v1/usernames/users";
    let reply = web::send(cookie, Method::Post(&body), url, &[])?;
    Ok(serde_json::from_slice::<Reply>(&reply)?
        .data
        .into_iter()
        .next()
        .map(|r| (r.id, r.name)))
}
