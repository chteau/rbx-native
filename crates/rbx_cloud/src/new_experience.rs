//! Creating a new experience, as Studio's Publish to Roblox As does: the
//! universe and its start place come from `apis` `POST
//! /universes/v1/universes/create` (Studio's `placesCreateUniverse`, the
//! Creator Hub's `createUniverse`), run as the web sign-in since Open Cloud
//! has no route that creates one. The group, if any, rides in the query.
//! The new place is a copy of the Baseplate template until the caller
//! publishes the open file over it.
//!
//! Who can own it comes from `creator-home-api` `GET /v1/groups`, which
//! filters the user's groups by the permission a surface needs; Studio asks
//! for `StudioPublishNewPlace`.
//!
//! The create and the configuration routes are in Roblox's published
//! reference (`creator-docs`, `reference/cloud/openapi.json`;
//! <https://create.roblox.com/docs/cloud/reference/features/universes>):
//! `POST /universes/v1/universes/create`, `PATCH
//! /v2/universes/{id}/configuration` and `PATCH /v2/places/{id}`.

use serde::Deserialize;

use crate::client::Client;
use crate::error::CloudError;
use crate::experiences::Experience;
use crate::heartbeats::SessionCookie;
use crate::universes::{Owner, Visibility};
use crate::web::{self, Method, DEVELOP};
use crate::PublishMode;

const APIS: &str = "https://apis.roblox.com";
/// Roblox's Baseplate template, what Studio's New › Baseplate opens.
const TEMPLATE_PLACE_ID: u64 = 95206881;
/// Listing pages read before giving up, 50 experiences each.
const PAGES: usize = 20;

/// The devices `playableDevices` names, in Game Settings' order.
pub const PLAYABLE_DEVICES: [&str; 5] = ["Computer", "Phone", "Tablet", "Console", "VR"];

/// What a new experience is made with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewExperience {
    /// The owning group; `None` is the signed-in user.
    pub group: Option<u64>,
    pub name: String,
    pub description: String,
    /// Some of [`PLAYABLE_DEVICES`]; empty keeps Roblox's default.
    pub devices: Vec<String>,
}

/// What [`publish_new_experience`] got done. Once `created` exists every
/// later step's failure is reported here rather than as an error, so the
/// caller can still link the file to it.
#[derive(Debug)]
pub struct PublishedNew {
    pub created: CreatedExperience,
    /// Why naming it failed; it then keeps the template's name.
    pub naming: Option<CloudError>,
    /// The uploaded version, or why the upload failed.
    pub upload: Result<u64, CloudError>,
}

/// A group the user may create experiences in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatorGroup {
    pub id: u64,
    pub name: String,
}

/// What Roblox made: the universe and its start place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreatedExperience {
    pub universe_id: u64,
    pub root_place_id: u64,
}

/// An experience of the signed-in user, with the description the listing
/// carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnExperience {
    pub experience: Experience,
    pub description: String,
}

/// The groups Studio's Publish As offers as owners.
pub fn creator_groups(cookie: &SessionCookie) -> Result<Vec<CreatorGroup>, CloudError> {
    groups_at(APIS, cookie)
}

/// Creates a private experience owned by `group` or the user. It is
/// named after the template until [`name_experience`].
pub fn create_experience(
    cookie: &SessionCookie,
    group: Option<u64>,
) -> Result<CreatedExperience, CloudError> {
    create_at(APIS, cookie, group)
}

/// Gives a new experience and its start place `details`' name,
/// description and devices. Separate from the create so a refusal here
/// can't hide that the experience exists.
pub fn name_experience(
    cookie: &SessionCookie,
    created: CreatedExperience,
    details: &NewExperience,
) -> Result<(), CloudError> {
    describe_at(DEVELOP, cookie, created, details)
}

/// Studio's Publish to Roblox As › new experience in one go: creates a
/// private experience, names it, then uploads `bytes` over its start place
/// through `client` (see [`Client::publish_place`]).
pub fn publish_new_experience(
    cookie: &SessionCookie,
    client: &Client,
    details: &NewExperience,
    bytes: &[u8],
    mode: PublishMode,
) -> Result<PublishedNew, CloudError> {
    publish_new_at(APIS, DEVELOP, cookie, client, details, bytes, mode)
}

fn publish_new_at(
    apis: &str,
    develop: &str,
    cookie: &SessionCookie,
    client: &Client,
    details: &NewExperience,
    bytes: &[u8],
    mode: PublishMode,
) -> Result<PublishedNew, CloudError> {
    let created = create_at(apis, cookie, details.group)?;
    let naming = describe_at(develop, cookie, created, details).err();
    let upload = client.publish_place(created.root_place_id, bytes, mode);
    Ok(PublishedNew {
        created,
        naming,
        upload,
    })
}

/// Every experience the signed-in user owns, private ones included
/// (`develop` `GET /v1/user/universes`, what Studio's Open from Roblox
/// lists). Open Cloud has no listing that shows private experiences.
pub fn own_experiences(cookie: &SessionCookie) -> Result<Vec<OwnExperience>, CloudError> {
    own_experiences_at(DEVELOP, cookie)
}

/// Every experience group `group_id` owns, private ones included
/// (`develop` `GET /v1/groups/{id}/universes`), for a member who can manage
/// the group's games.
pub(crate) fn group_universes(
    cookie: &SessionCookie,
    group_id: u64,
) -> Result<Vec<OwnExperience>, CloudError> {
    universe_pages(&format!("{DEVELOP}/v1/groups/{group_id}/universes"), cookie)
}

fn own_experiences_at(
    root: &str,
    cookie: &SessionCookie,
) -> Result<Vec<OwnExperience>, CloudError> {
    universe_pages(&format!("{root}/v1/user/universes"), cookie)
}

/// Every page of a develop universe listing at `url`.
fn universe_pages(url: &str, cookie: &SessionCookie) -> Result<Vec<OwnExperience>, CloudError> {
    #[derive(Deserialize)]
    struct Item {
        id: u64,
        name: String,
        #[serde(default)]
        description: Option<String>,
        #[serde(rename = "rootPlaceId")]
        root_place_id: Option<u64>,
        #[serde(rename = "privacyType")]
        privacy: String,
        #[serde(rename = "creatorType")]
        creator_type: String,
        #[serde(rename = "creatorTargetId")]
        creator_id: u64,
    }
    #[derive(Deserialize)]
    struct Page {
        data: Vec<Item>,
        #[serde(rename = "nextPageCursor")]
        next: Option<String>,
    }
    let mut found = Vec::new();
    let mut cursor = String::new();
    for _ in 0..PAGES {
        let mut query = vec![("limit", "50"), ("isArchived", "false")];
        if !cursor.is_empty() {
            query.push(("cursor", cursor.as_str()));
        }
        let page: Page = serde_json::from_slice(&web::send(cookie, Method::Get, url, &query)?)?;
        found.extend(page.data.into_iter().filter_map(|item| {
            let experience = Experience {
                universe_id: item.id,
                root_place_id: item.root_place_id?,
                name: item.name,
                visibility: match item.privacy.as_str() {
                    "Public" => Visibility::Public,
                    "Private" => Visibility::Private,
                    other => Visibility::Other(other.to_owned()),
                },
                owner: match item.creator_type.as_str() {
                    "Group" => Owner::Group(item.creator_id),
                    _ => Owner::User(item.creator_id),
                },
            };
            Some(OwnExperience {
                experience,
                description: item.description.unwrap_or_default(),
            })
        }));
        match page.next {
            Some(next) => cursor = next,
            None => break,
        }
    }
    Ok(found)
}

fn groups_at(root: &str, cookie: &SessionCookie) -> Result<Vec<CreatorGroup>, CloudError> {
    #[derive(Deserialize)]
    struct Group {
        id: u64,
        name: String,
    }
    #[derive(Deserialize)]
    struct Page {
        #[serde(default)]
        groups: Vec<Group>,
    }
    let url = format!("{root}/creator-home-api/v1/groups");
    let query = [("surface", "StudioPublishNewPlace")];
    let page: Page = serde_json::from_slice(&web::send(cookie, Method::Get, &url, &query)?)?;
    Ok(page
        .groups
        .into_iter()
        .map(|g| CreatorGroup {
            id: g.id,
            name: g.name,
        })
        .collect())
}

fn create_at(
    root: &str,
    cookie: &SessionCookie,
    group: Option<u64>,
) -> Result<CreatedExperience, CloudError> {
    #[derive(Deserialize)]
    struct Raw {
        #[serde(rename = "universeId")]
        universe_id: u64,
        #[serde(rename = "rootPlaceId")]
        root_place_id: u64,
    }
    let url = format!("{root}/universes/v1/universes/create");
    let group = group.map(|id| id.to_string());
    let query: Vec<(&str, &str)> = group.iter().map(|id| ("groupId", id.as_str())).collect();
    let body = serde_json::json!({ "templatePlaceId": TEMPLATE_PLACE_ID, "isPublish": false });
    let raw: Raw = serde_json::from_slice(&web::send(cookie, Method::Post(&body), &url, &query)?)?;
    Ok(CreatedExperience {
        universe_id: raw.universe_id,
        root_place_id: raw.root_place_id,
    })
}

/// Names the experience and its start place: the universe through
/// `PATCH /v2/universes/{id}/configuration` (with its devices), the place
/// through `PATCH /v2/places/{id}`, the two Studio's Basic Info writes.
fn describe_at(
    root: &str,
    cookie: &SessionCookie,
    created: CreatedExperience,
    details: &NewExperience,
) -> Result<(), CloudError> {
    let NewExperience {
        name,
        description,
        devices,
        ..
    } = details;
    let place_body = serde_json::json!({ "name": name, "description": description });
    let mut body = place_body.clone();
    let mut v1_body = serde_json::json!({ "name": name });
    if !devices.is_empty() {
        body["playableDevices"] = serde_json::json!(devices);
        v1_body["playableDevices"] = serde_json::json!(devices);
    }
    let universe = format!("{root}/v2/universes/{}/configuration", created.universe_id);
    match web::send(cookie, Method::Patch(&body), &universe, &[]) {
        // v2 has refused anyone but Studio before; v1 takes the name, and
        // the start place's description below is the experience's.
        Err(CloudError::Refused { status: 403, .. }) => {
            let v1 = format!("{root}/v1/universes/{}/configuration", created.universe_id);
            web::send(cookie, Method::Patch(&v1_body), &v1, &[])?;
        }
        reply => {
            reply?;
        }
    }
    let place = format!("{root}/v2/places/{}", created.root_place_id);
    web::send(cookie, Method::Patch(&place_body), &place, &[]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::serve::serve;

    fn cookie() -> SessionCookie {
        SessionCookie::mock()
    }

    fn details() -> NewExperience {
        NewExperience {
            name: "My game".into(),
            description: "Hi".into(),
            ..NewExperience::default()
        }
    }

    fn json(request: &str) -> serde_json::Value {
        serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap()
    }

    #[test]
    fn own_experiences_follow_the_cursor_and_keep_private_ones() {
        let item = |id: u64, name: &str, privacy: &str| {
            format!(
                r#"{{"id":{id},"name":"{name}","description":"d","rootPlaceId":{},"privacyType":"{privacy}","creatorType":"User","creatorTargetId":7}}"#,
                id + 1
            )
        };
        let first = format!(
            r#"{{"nextPageCursor":"abc","data":[{}]}}"#,
            item(1, "A", "Public")
        );
        let second = format!(
            r#"{{"nextPageCursor":null,"data":[{}]}}"#,
            item(2, "RbxNative Sandbox", "Private")
        );
        let leak = |text: String| -> &'static str { Box::leak(text.into_boxed_str()) };
        let (root, served) = serve(vec![(200, "", leak(first)), (200, "", leak(second))]);
        let found = own_experiences_at(&root, &cookie()).unwrap();
        let requests = served.join().unwrap();
        assert!(requests[0].starts_with("GET /v1/user/universes?limit=50&isArchived=false "));
        assert!(requests[1].contains("cursor=abc"), "{}", requests[1]);
        assert_eq!(found.len(), 2);
        let second = &found[1].experience;
        assert_eq!(second.name, "RbxNative Sandbox");
        assert_eq!(second.visibility, Visibility::Private);
        assert_eq!(second.root_place_id, 3);
        assert_eq!(second.owner, Owner::User(7));
        assert_eq!(found[1].description, "d");
    }

    #[test]
    fn groups_ask_for_the_publish_new_place_surface() {
        let (root, served) = serve(vec![(
            200,
            "",
            r#"{"groups":[{"id":5,"name":"Builders","roleSetName":"Owner","createdAt":"2020-01-01"}]}"#,
        )]);
        let groups = groups_at(&root, &cookie()).unwrap();
        let request = &served.join().unwrap()[0];
        assert!(
            request.starts_with("GET /creator-home-api/v1/groups?surface=StudioPublishNewPlace "),
            "{request}"
        );
        assert_eq!(
            groups,
            [CreatorGroup {
                id: 5,
                name: "Builders".into()
            }]
        );
    }

    #[test]
    fn a_user_owned_create_sends_the_template_and_no_group() {
        let (root, served) = serve(vec![(200, "", r#"{"universeId":11,"rootPlaceId":22}"#)]);
        let created = create_at(&root, &cookie(), None).unwrap();
        let request = &served.join().unwrap()[0];
        assert!(
            request.starts_with("POST /universes/v1/universes/create "),
            "{request}"
        );
        assert_eq!(
            json(request),
            serde_json::json!({ "templatePlaceId": TEMPLATE_PLACE_ID, "isPublish": false })
        );
        assert_eq!(
            created,
            CreatedExperience {
                universe_id: 11,
                root_place_id: 22
            }
        );
    }

    #[test]
    fn a_group_create_puts_the_group_in_the_query() {
        let (root, served) = serve(vec![(200, "", r#"{"universeId":11,"rootPlaceId":22}"#)]);
        create_at(&root, &cookie(), Some(5)).unwrap();
        let request = &served.join().unwrap()[0];
        assert!(
            request.starts_with("POST /universes/v1/universes/create?groupId=5 "),
            "{request}"
        );
    }

    #[test]
    fn naming_patches_the_universe_then_its_start_place() {
        let (root, served) = serve(vec![(200, "", "{}"), (200, "", "{}")]);
        let created = CreatedExperience {
            universe_id: 11,
            root_place_id: 22,
        };
        describe_at(&root, &cookie(), created, &details()).unwrap();
        let requests = served.join().unwrap();
        assert!(requests[0].starts_with("PATCH /v2/universes/11/configuration "));
        assert!(requests[1].starts_with("PATCH /v2/places/22 "));
        let expected = serde_json::json!({ "name": "My game", "description": "Hi" });
        assert_eq!(json(&requests[0]), expected);
        assert_eq!(json(&requests[1]), expected);
    }

    #[test]
    fn a_refused_v2_name_goes_through_v1() {
        let (root, served) = serve(vec![(403, "", "{}"), (200, "", "{}"), (200, "", "{}")]);
        let created = CreatedExperience {
            universe_id: 11,
            root_place_id: 22,
        };
        describe_at(&root, &cookie(), created, &details()).unwrap();
        let requests = served.join().unwrap();
        assert!(requests[1].starts_with("PATCH /v1/universes/11/configuration "));
        assert_eq!(json(&requests[1]), serde_json::json!({ "name": "My game" }));
        assert!(requests[2].starts_with("PATCH /v2/places/22 "));
    }

    #[test]
    fn a_refused_create_carries_roblox_s_message() {
        let (root, served) = serve(vec![(
            403,
            "",
            r#"{"errors":[{"code":0,"message":"You have reached the limit"}]}"#,
        )]);
        let err = create_at(&root, &cookie(), None).unwrap_err();
        served.join().unwrap();
        assert!(err.to_string().contains("reached the limit"), "{err}");
    }

    fn client(root: &str) -> Client {
        Client::with_session(SessionCookie::mock()).with_apis_root(root)
    }

    #[test]
    fn publishing_new_creates_names_then_uploads_after_a_csrf_retry() {
        let (root, served) = serve(vec![
            (403, "x-csrf-token: t\r\n", "{}"),
            (200, "", r#"{"universeId":11,"rootPlaceId":22}"#),
            (200, "", "{}"),
            (200, "", "{}"),
            // The upload asks for its token with an empty request first.
            (403, "x-csrf-token: u\r\n", "{}"),
            (
                200,
                "",
                r#"{"path":"operations/o","done":true,"response":{"revisionId":"3","isPublished":true}}"#,
            ),
        ]);
        let details = NewExperience {
            group: Some(5),
            devices: vec!["Computer".into(), "Phone".into()],
            ..details()
        };
        let cookie = cookie();
        let done = publish_new_at(
            &root,
            &root,
            &cookie,
            &client(&root),
            &details,
            b"<roblox!bin",
            PublishMode::Published,
        )
        .unwrap();
        let requests = served.join().unwrap();
        assert!(requests[0].starts_with("POST /universes/v1/universes/create?groupId=5 "));
        assert!(requests[1].starts_with("POST /universes/v1/universes/create?groupId=5 "));
        assert!(requests[1].contains("x-csrf-token: t"), "{}", requests[1]);
        assert!(requests[2].starts_with("PATCH /v2/universes/11/configuration "));
        assert_eq!(
            json(&requests[2])["playableDevices"],
            serde_json::json!(["Computer", "Phone"])
        );
        assert!(requests[3].starts_with("PATCH /v2/places/22 "));
        assert!(requests[4].contains("content-length: 0"));
        assert!(requests[5].starts_with("PATCH /assets/user-auth/v1/assets/22 "));
        assert!(requests[5].contains("<roblox!bin"));
        assert_eq!(
            done.created,
            CreatedExperience {
                universe_id: 11,
                root_place_id: 22
            }
        );
        assert!(done.naming.is_none());
        assert_eq!(done.upload.unwrap(), 3);
    }

    #[test]
    fn a_refused_create_makes_and_uploads_nothing() {
        let (root, served) = serve(vec![(
            429,
            "",
            r#"{"errors":[{"code":0,"message":"Too many requests"}]}"#,
        )]);
        let err = publish_new_at(
            &root,
            &root,
            &cookie(),
            &client(&root),
            &details(),
            b"<roblox!bin",
            PublishMode::Saved,
        )
        .unwrap_err();
        assert_eq!(served.join().unwrap().len(), 1);
        assert!(
            matches!(err, CloudError::Refused { status: 429, .. }),
            "{err}"
        );
    }

    #[test]
    fn later_failures_still_hand_back_the_experience() {
        let (root, served) = serve(vec![
            (200, "", r#"{"universeId":11,"rootPlaceId":22}"#),
            (
                400,
                "",
                r#"{"errors":[{"code":1,"message":"Name moderated"}]}"#,
            ),
            (
                403,
                "",
                r#"{"errors":[{"code":0,"message":"You do not have permission"}]}"#,
            ),
        ]);
        let done = publish_new_at(
            &root,
            &root,
            &cookie(),
            &client(&root),
            &details(),
            b"<roblox!bin",
            PublishMode::Saved,
        )
        .unwrap();
        served.join().unwrap();
        assert_eq!(done.created.root_place_id, 22);
        assert!(done.naming.unwrap().to_string().contains("moderated"));
        assert!(done.upload.is_err());
    }
}
