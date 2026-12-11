//! Whose assets the editor's user may open as an `EditableMesh` or
//! `EditableImage`. Roblox lets `CreateEditableMeshAsync` and
//! `CreateEditableImageAsync` load an asset owned by the experience's
//! owner, by the signed-in Studio user, or by a group where one of them may
//! edit the group's assets (EditableMesh's "Permissions" doc).

use crate::client::Client;
use crate::error::CloudError;
use crate::universes::Owner;

/// The creators whose assets may be opened as editables.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssetOwners {
    pub users: Vec<u64>,
    pub groups: Vec<u64>,
}

impl AssetOwners {
    fn add(&mut self, owner: Owner) {
        let (list, id) = match owner {
            Owner::User(id) => (&mut self.users, id),
            Owner::Group(id) => (&mut self.groups, id),
        };
        if !list.contains(&id) {
            list.push(id);
        }
    }
}

impl Client {
    /// The signed-in user and the groups they can manage, plus the owner of
    /// `universe` (0 for a place that isn't published). Signed out: only the
    /// experience's owner.
    pub fn asset_owners(&self, universe: u64) -> Result<AssetOwners, CloudError> {
        let mut owners = AssetOwners::default();
        if self.is_signed_in() {
            owners.add(Owner::User(self.whoami()?.id));
            for group in self.manageable_groups()? {
                owners.add(Owner::Group(group.id));
            }
        }
        if universe != 0 {
            // The signed-in listing covers what this account may edit;
            // anyone else's owner comes from the public games listing.
            let owner = match self.universe(universe) {
                Ok(found) => found.owner,
                Err(_) => self.experience_creator(universe)?,
            };
            owners.add(owner);
        }
        Ok(owners)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::heartbeats::SessionCookie;

    fn client(root: &str) -> Client {
        Client::with_session(SessionCookie::mock()).with_web_root(root)
    }

    #[test]
    fn the_user_their_groups_and_the_experience_owner() {
        let (root, served) = crate::web::serve::serve(vec![
            (200, "", r#"{"id":925308243,"name":"a","displayName":"a"}"#),
            (200, "", r#"{"data":[{"id":7,"name":"Studio Team"}]}"#),
            (
                200,
                "",
                r#"{"data":[{"id":42,"name":"G","description":"","rootPlaceId":5,"privacyType":"Public","creatorType":"Group","creatorTargetId":9}]}"#,
            ),
        ]);
        let owners = client(&root).asset_owners(42).unwrap();
        assert_eq!(owners.users, [925308243]);
        assert_eq!(owners.groups, [7, 9]);
        let paths: Vec<String> = served
            .join()
            .unwrap()
            .iter()
            .map(|r| r.split_whitespace().nth(1).unwrap_or("").to_owned())
            .collect();
        assert_eq!(
            paths,
            [
                "/users/v1/users/authenticated",
                "/develop/v1/user/groups/canmanage",
                "/develop/v1/universes/multiget?ids=42"
            ]
        );
    }

    #[test]
    fn signed_out_and_unpublished_is_empty_without_a_request() {
        let owners = Client::anonymous().asset_owners(0).unwrap();
        assert_eq!(owners, AssetOwners::default());
    }

    #[test]
    fn a_refused_session_is_an_error_not_an_empty_list() {
        let (root, _served) = crate::web::serve::serve(vec![(
            401,
            "",
            r#"{"errors":[{"code":0,"message":"Authorization has been denied"}]}"#,
        )]);
        assert!(client(&root).asset_owners(0).is_err());
    }
}
