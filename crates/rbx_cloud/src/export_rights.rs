//! Whose assets a game exported to an app may carry.
//!
//! An experience belongs to somebody: its user, or the person who owns its
//! group. An export takes that person's uploads, the group's, and those of
//! the other groups that person owns. Nobody else's go in, however public
//! they are, and Roblox's own never do.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

use serde::Deserialize;

use crate::client::{Auth, Client};
use crate::error::{self, CloudError};
use crate::universes::Owner;

/// How many assets are asked about at once, the most Roblox takes.
const BATCH: usize = 50;
/// Roblox's own account, and its two groups.
const ROBLOX_USER: u64 = 1;
const ROBLOX_GROUPS: [u64; 2] = [7, 1_200_769];

/// Who made an asset, and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    pub name: String,
    /// Roblox's word for the kind: `Audio`, `Mesh`, `Animation`...
    pub kind: String,
    pub by: Owner,
}

/// Whose uploads one experience's exports may carry.
#[derive(Debug)]
pub struct ExportRights {
    owner: Owner,
    /// `None` for a group nobody owns.
    person: Option<u64>,
    /// Each group's owner, once asked.
    groups: Mutex<HashMap<u64, Option<u64>>>,
}

impl ExportRights {
    /// The person the experience belongs to in the end.
    pub fn person(&self) -> Option<u64> {
        self.person
    }

    pub fn owner(&self) -> Owner {
        self.owner
    }

    /// Whether something `by` made may be in the app.
    pub fn cover(&self, client: &Client, by: Owner) -> Result<bool, CloudError> {
        if is_roblox(by) {
            return Ok(false);
        }
        if by == self.owner {
            return Ok(true);
        }
        match (by, self.person) {
            (Owner::User(user), Some(person)) => Ok(user == person),
            (Owner::Group(group), Some(person)) => {
                let known = |groups: &HashMap<u64, Option<u64>>| groups.get(&group).copied();
                let lock = || self.groups.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(owner) = known(&lock()) {
                    return Ok(owner == Some(person));
                }
                let owner = client.group_owner(group)?;
                lock().insert(group, owner);
                Ok(owner == Some(person))
            }
            (_, None) => Ok(false),
        }
    }
}

/// Whether `by` is Roblox itself.
pub fn is_roblox(by: Owner) -> bool {
    match by {
        Owner::User(id) => id == ROBLOX_USER,
        Owner::Group(id) => ROBLOX_GROUPS.contains(&id),
    }
}

impl Client {
    /// The rights of an export of `universe`'s place by the signed-in user:
    /// the experience has to be theirs, or their group's to manage. A place
    /// that was never published (0) is the user's own.
    pub fn export_rights(&self, universe: u64) -> Result<ExportRights, CloudError> {
        let me = self.whoami()?.id;
        let owner = match universe {
            0 => Owner::User(me),
            id => match self.universe(id) {
                Ok(found) => found.owner,
                Err(_) => self.experience_creator(id)?,
            },
        };
        let mut groups = HashMap::new();
        let person =
            match owner {
                Owner::User(id) if id == me => Some(me),
                Owner::Group(id) if self.manageable_groups()?.iter().any(|g| g.id == id) => {
                    let person = self.group_owner(id)?;
                    groups.insert(id, person);
                    person
                }
                _ => return Err(CloudError::UnexpectedShape(
                    "this game belongs to somebody else, so none of its uploads can go in an app"
                        .to_owned(),
                )),
            };
        Ok(ExportRights {
            owner,
            person,
            groups: Mutex::new(groups),
        })
    }

    /// Who made each of `ids`. One Roblox doesn't answer for (deleted, or
    /// private to somebody else) is missing.
    pub fn assets_made(&self, ids: &[u64]) -> Result<BTreeMap<u64, Made>, CloudError> {
        let mut made = BTreeMap::new();
        for batch in ids.chunks(BATCH) {
            let list: Vec<String> = batch.iter().map(u64::to_string).collect();
            let url = self.web_url("develop", "/v1/assets");
            let list = list.join(",");
            let response = self.get_with(&url, Auth::Session, true, |req| {
                req.query("assetIds", &list)
            })?;
            if !(200..300).contains(&response.status) {
                return Err(error::error_for_status(
                    &url,
                    response.status,
                    &response.headers,
                ));
            }
            let raw: AssetsRaw = serde_json::from_slice(&response.body)?;
            for asset in raw.data {
                let by = match asset.creator.kind.as_str() {
                    "User" => Owner::User(asset.creator.target_id),
                    "Group" => Owner::Group(asset.creator.target_id),
                    _ => continue,
                };
                made.insert(
                    asset.id,
                    Made {
                        name: asset.name,
                        kind: asset.kind,
                        by,
                    },
                );
            }
        }
        Ok(made)
    }
}

#[derive(Deserialize)]
struct AssetsRaw {
    data: Vec<AssetRaw>,
}

#[derive(Deserialize)]
struct AssetRaw {
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default, rename = "type")]
    kind: String,
    creator: CreatorRaw,
}

#[derive(Deserialize)]
struct CreatorRaw {
    #[serde(rename = "type")]
    kind: String,
    #[serde(rename = "targetId")]
    target_id: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::heartbeats::SessionCookie;

    type Answer = (u16, &'static str, &'static str);
    const ME: Answer = (200, "", r#"{"id":5,"name":"a","displayName":"a"}"#);
    const GROUP_GAME: Answer = (
        200,
        "",
        r#"{"data":[{"id":42,"name":"G","description":"","rootPlaceId":5,"privacyType":"Public","creatorType":"Group","creatorTargetId":9}]}"#,
    );
    const MANAGED: Answer = (200, "", r#"{"data":[{"id":9,"name":"Team"}]}"#);

    fn rights(owner: Owner, person: Option<u64>) -> ExportRights {
        ExportRights {
            owner,
            person,
            groups: Mutex::default(),
        }
    }

    fn client(root: &str) -> Client {
        Client::with_session(SessionCookie::mock()).with_web_root(root)
    }

    #[test]
    fn a_groups_game_takes_the_groups_assets_and_its_owners() {
        let rights = rights(Owner::Group(9), Some(77));
        let client = Client::anonymous();
        assert!(rights.cover(&client, Owner::Group(9)).unwrap());
        assert!(rights.cover(&client, Owner::User(77)).unwrap());
        // Another member's upload isn't the group's.
        assert!(!rights.cover(&client, Owner::User(5)).unwrap());
    }

    #[test]
    fn roblox_never_is_the_owner() {
        let client = Client::anonymous();
        for by in [Owner::User(1), Owner::Group(7), Owner::Group(1_200_769)] {
            assert!(!rights(by, Some(1)).cover(&client, by).unwrap());
        }
    }

    #[test]
    fn a_group_nobody_owns_only_has_its_own_assets() {
        let rights = rights(Owner::Group(9), None);
        let client = Client::anonymous();
        assert!(rights.cover(&client, Owner::Group(9)).unwrap());
        assert!(!rights.cover(&client, Owner::User(5)).unwrap());
        assert!(!rights.cover(&client, Owner::Group(10)).unwrap());
    }

    #[test]
    fn a_game_of_somebody_else_has_no_rights() {
        let (root, _served) = crate::web::serve::serve(vec![
            ME,
            GROUP_GAME,
            (200, "", r#"{"data":[{"id":8,"name":"Other"}]}"#),
        ]);
        assert!(client(&root).export_rights(42).is_err());
    }

    #[test]
    fn a_manager_exports_what_the_groups_owner_has() {
        let (root, served) = crate::web::serve::serve(vec![
            ME,
            GROUP_GAME,
            MANAGED,
            (200, "", r#"{"id":9,"name":"Team","owner":{"userId":77}}"#),
            (200, "", r#"{"id":10,"name":"Two","owner":{"userId":77}}"#),
            (200, "", r#"{"id":11,"name":"Not","owner":{"userId":78}}"#),
        ]);
        let client = client(&root);
        let rights = client.export_rights(42).unwrap();
        assert_eq!(
            (rights.owner(), rights.person()),
            (Owner::Group(9), Some(77))
        );
        for (group, covered) in [(10, true), (11, false), (10, true), (11, false)] {
            assert_eq!(rights.cover(&client, Owner::Group(group)).unwrap(), covered);
        }
        // Each group is asked about once.
        assert_eq!(served.join().unwrap().len(), 6);
    }

    #[test]
    fn makers_come_in_one_question() {
        let (root, served) = crate::web::serve::serve(vec![(
            200,
            "",
            r#"{"data":[{"id":3,"name":"Boom","type":"Audio","creator":{"type":"Group","typeId":2,"targetId":9}},{"id":4,"name":"X","type":"Mesh","creator":{"type":"User","typeId":1,"targetId":5}}]}"#,
        )]);
        let made = client(&root).assets_made(&[3, 4, 6]).unwrap();
        assert_eq!(made[&3].by, Owner::Group(9));
        assert_eq!(
            (made[&3].name.as_str(), made[&3].kind.as_str()),
            ("Boom", "Audio")
        );
        assert_eq!(made[&4].by, Owner::User(5));
        assert!(!made.contains_key(&6));
        assert!(served.join().unwrap()[0].starts_with("GET /develop/v1/assets?assetIds=3%2C4%2C6 "));
    }

    /// Read only, with the machine's own sign-in: `EXPORT_RIGHTS_IDS=1,2`.
    #[test]
    #[ignore = "asks Roblox"]
    fn live_makers() {
        let ids: Vec<u64> = std::env::var("EXPORT_RIGHTS_IDS")
            .unwrap()
            .split(',')
            .map(|id| id.parse().unwrap())
            .collect();
        let made = Client::signed_in().assets_made(&ids).unwrap();
        for id in ids {
            println!("{id}: {:?}", made.get(&id));
        }
    }
}
