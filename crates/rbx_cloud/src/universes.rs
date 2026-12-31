//! `GET develop.roblox.com/v1/universes/multiget?ids={id}` as the signed-in
//! user: display name, visibility, owner and root place for one universe.

use serde::{Deserialize, Serialize};

use crate::client::{Auth, Client};
use crate::error::{self, CloudError};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Visibility {
    Public,
    Private,
    /// Any value Roblox returns that isn't one of the above; kept verbatim
    /// rather than treated as an error so a new visibility tier doesn't break
    /// every caller of `universe()`.
    Other(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Owner {
    User(u64),
    Group(u64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Universe {
    pub display_name: String,
    pub description: String,
    pub visibility: Visibility,
    pub owner: Owner,
    pub root_place_id: u64,
}

#[derive(Deserialize)]
struct Multiget {
    data: Vec<UniverseRaw>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UniverseRaw {
    name: String,
    #[serde(default)]
    description: Option<String>,
    privacy_type: String,
    creator_type: String,
    creator_target_id: u64,
    root_place_id: u64,
}

impl Client {
    pub fn universe(&self, universe_id: u64) -> Result<Universe, CloudError> {
        let id = universe_id.to_string();
        let url = self.web_url("develop", "/v1/universes/multiget");
        let response = self.get_with(&url, Auth::Session, true, |req| req.query("ids", &id))?;
        if !(200..300).contains(&response.status) {
            return Err(error::error_for_status(
                &url,
                response.status,
                &response.headers,
            ));
        }
        let raw: Multiget = serde_json::from_slice(&response.body)?;
        let raw = raw.data.into_iter().next().ok_or(CloudError::Http {
            status: 404,
            url: format!("{url}?ids={universe_id}"),
        })?;
        parse_universe(raw)
    }
}

fn parse_universe(raw: UniverseRaw) -> Result<Universe, CloudError> {
    let owner = match raw.creator_type.as_str() {
        "User" => Owner::User(raw.creator_target_id),
        "Group" => Owner::Group(raw.creator_target_id),
        other => {
            return Err(CloudError::UnexpectedShape(format!(
                "universe creator type {other:?}"
            )))
        }
    };
    Ok(Universe {
        display_name: raw.name,
        description: raw.description.unwrap_or_default(),
        visibility: parse_visibility(&raw.privacy_type),
        owner,
        root_place_id: raw.root_place_id,
    })
}

/// develop.roblox.com's `privacyType`.
pub(crate) fn parse_visibility(raw: &str) -> Visibility {
    match raw {
        "Public" => Visibility::Public,
        "Private" => Visibility::Private,
        other => Visibility::Other(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Seen live on the Play sandbox, 2026-12-11.
    const SAMPLE: &str = r#"{"data":[{"id":10776694308,"name":"RbxNative Sandbox","description":"Play sandbox.","isArchived":false,"rootPlaceId":91999266447328,"isActive":false,"privacyType":"Private","creatorType":"User","creatorTargetId":925308243,"creatorName":"Cheeteau","created":"2026-11-14T19:10:09.777Z","updated":"2026-11-16T16:43:30.443Z","audiences":[1]}]}"#;

    #[test]
    fn parses_the_real_multiget_payload() {
        let raw: Multiget = serde_json::from_str(SAMPLE).unwrap();
        let universe = parse_universe(raw.data.into_iter().next().unwrap()).unwrap();
        assert_eq!(universe.display_name, "RbxNative Sandbox");
        assert_eq!(universe.description, "Play sandbox.");
        assert_eq!(universe.visibility, Visibility::Private);
        assert_eq!(universe.owner, Owner::User(925308243));
        assert_eq!(universe.root_place_id, 91999266447328);
    }

    #[test]
    fn a_group_universe_without_description_parses() {
        let raw: UniverseRaw = serde_json::from_str(
            r#"{"name":"G","description":null,"privacyType":"Public","creatorType":"Group","creatorTargetId":42,"rootPlaceId":2}"#,
        )
        .unwrap();
        let universe = parse_universe(raw).unwrap();
        assert_eq!(universe.owner, Owner::Group(42));
        assert_eq!(universe.visibility, Visibility::Public);
        assert_eq!(universe.description, "");
    }

    #[test]
    fn an_unknown_creator_type_is_an_unexpected_shape() {
        let raw: UniverseRaw = serde_json::from_str(
            r#"{"name":"X","privacyType":"Public","creatorType":"Alien","creatorTargetId":1,"rootPlaceId":2}"#,
        )
        .unwrap();
        assert!(matches!(
            parse_universe(raw),
            Err(CloudError::UnexpectedShape(_))
        ));
    }

    #[test]
    fn unknown_visibility_is_kept_verbatim_not_an_error() {
        assert_eq!(
            parse_visibility("SOMETHING_NEW"),
            Visibility::Other("SOMETHING_NEW".to_string())
        );
    }
}
