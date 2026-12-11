//! The experiences the signed-in user can open: their own (develop's
//! `user/universes`, what Studio's Open from Roblox lists) and those of the
//! groups they can manage, one group at a time.

use serde::{Deserialize, Serialize};

use crate::client::{Auth, Client};
use crate::error::{self, CloudError};
use crate::universes::{Owner, Visibility};

const MANAGEABLE_GROUPS_PATH: &str = "/v1/user/groups/canmanage";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Experience {
    pub universe_id: u64,
    pub root_place_id: u64,
    pub name: String,
    pub visibility: Visibility,
    /// Personal or group-owned, what the Home screen groups by.
    pub owner: Owner,
}

/// A group the signed-in user can manage, for naming group headings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub id: u64,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Experiences {
    /// Sorted by universe id.
    pub experiences: Vec<Experience>,
    /// Their games are not in `experiences`: see
    /// [`Client::group_experiences`].
    pub groups: Vec<Group>,
}

#[derive(Deserialize)]
struct GroupsRaw {
    data: Vec<Group>,
}

impl Client {
    /// The signed-in user's own experiences, private ones included, and the
    /// groups they can manage (whose games [`Client::group_experiences`]
    /// fetches one group at a time).
    pub fn list_experiences(&self) -> Result<Experiences, CloudError> {
        let session = self.require_session()?;
        let mut experiences: Vec<Experience> = crate::new_experience::own_experiences(&session)?
            .into_iter()
            .map(|own| own.experience)
            .collect();
        for experience in &experiences {
            crate::places::remember_universe_of_place(
                experience.root_place_id,
                experience.universe_id,
            );
        }
        experiences.sort_unstable_by_key(|e| e.universe_id);
        Ok(Experiences {
            experiences,
            groups: self.manageable_groups()?,
        })
    }

    /// One group's experiences, private ones included.
    pub fn group_experiences(&self, group_id: u64) -> Result<Vec<Experience>, CloudError> {
        let session = self.require_session()?;
        Ok(crate::new_experience::group_universes(&session, group_id)?
            .into_iter()
            .map(|own| own.experience)
            .collect())
    }

    /// `GET develop.roblox.com/v1/user/groups/canmanage`.
    pub fn manageable_groups(&self) -> Result<Vec<Group>, CloudError> {
        let url = self.web_url("develop", MANAGEABLE_GROUPS_PATH);
        let response = self.get_raw(&url, Auth::Session, true)?;
        if !(200..300).contains(&response.status) {
            return Err(error::error_for_status(
                &url,
                response.status,
                &response.headers,
            ));
        }
        let raw: GroupsRaw = serde_json::from_slice(&response.body)?;
        Ok(raw.data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_documented_groups_payload() {
        let raw: GroupsRaw =
            serde_json::from_str(r#"{"data":[{"id":7,"name":"Studio Team"}]}"#).unwrap();
        assert_eq!(
            raw.data,
            vec![Group {
                id: 7,
                name: "Studio Team".into()
            }]
        );
    }
}
