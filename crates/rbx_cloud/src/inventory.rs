//! `GET inventory.roblox.com/v2/users/{id}/inventory`: one page of a user's
//! inventory, as the signed-in user (who sees their own private assets).
//! Types go in and come out under Open Cloud's names (`MODEL`,
//! `MESH_PART`, ...), which the callers already speak.
//!
//! A group has no inventory: what it uploaded comes from the item
//! configuration API, one type at a time.

use serde::Deserialize;

use crate::client::{Auth, Client};
use crate::error::{self, CloudError};

/// Open Cloud's type names and the inventory API's.
const TYPES: [(&str, &str); 9] = [
    ("MODEL", "Model"),
    ("PACKAGE", "Package"),
    ("AUDIO", "Audio"),
    ("MESH_PART", "MeshPart"),
    ("MESH", "Mesh"),
    ("DECAL", "Decal"),
    ("IMAGE", "Image"),
    ("VIDEO", "Video"),
    ("ANIMATION", "Animation"),
];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageRaw {
    #[serde(default)]
    data: Vec<ItemRaw>,
    #[serde(default)]
    next_page_cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ItemRaw {
    asset_id: u64,
    #[serde(default)]
    name: String,
    asset_type: String,
    #[serde(default)]
    created: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryAsset {
    pub asset_id: u64,
    pub name: String,
    /// Open Cloud's name, such as MODEL or MESH_PART.
    pub asset_type: String,
    pub added: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryPage {
    pub assets: Vec<InventoryAsset>,
    pub next_page_token: Option<String>,
}

impl Client {
    /// One page of `user_id`'s inventory assets of the given Open Cloud
    /// types (every type above when `asset_types` is empty), newest first.
    pub fn inventory_assets(
        &self,
        user_id: u64,
        asset_types: &[&str],
        page_size: u32,
        page_token: Option<&str>,
    ) -> Result<InventoryPage, CloudError> {
        let url = self.web_url("inventory", &format!("/v2/users/{user_id}/inventory"));
        let types = web_types(asset_types);
        // The inventory API takes 10, 25, 50 or 100.
        let limit = [10, 25, 50, 100]
            .into_iter()
            .find(|&n| n >= page_size)
            .unwrap_or(100)
            .to_string();
        let response = self.get_with(&url, Auth::Session, true, |req| {
            let req = req
                .query("assetTypes", &types)
                .query("limit", &limit)
                .query("sortOrder", "Desc");
            match page_token {
                Some(t) => req.query("cursor", t),
                None => req,
            }
        })?;
        if !(200..300).contains(&response.status) {
            return Err(error::error_for_status(
                &url,
                response.status,
                &response.headers,
            ));
        }
        parse_assets(&response.body)
    }
}

impl Client {
    /// Whether the signed-in user has asset `id` in their inventory.
    pub fn owns_asset(&self, id: u64) -> Result<bool, CloudError> {
        let user = self.whoami()?.id;
        let url = self.web_url(
            "inventory",
            &format!("/v1/users/{user}/items/Asset/{id}/is-owned"),
        );
        let response = self.get_raw(&url, Auth::Session, true)?;
        if !(200..300).contains(&response.status) {
            return Err(error::error_for_status(
                &url,
                response.status,
                &response.headers,
            ));
        }
        Ok(serde_json::from_slice(&response.body)?)
    }
}

/// Something a group uploaded.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupUpload {
    pub asset_id: u64,
    #[serde(default)]
    pub name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UploadsRaw {
    #[serde(default)]
    data: Vec<GroupUpload>,
    #[serde(default)]
    next_page_cursor: Option<String>,
}

impl Client {
    /// One page of `group_id`'s uploads of one Open Cloud type, a hundred at
    /// most, and the cursor of the next
    /// (`GET itemconfiguration.roblox.com/v1/creations/get-assets`). The
    /// signed-in user needs the group's permission to see them.
    pub fn group_uploads(
        &self,
        group_id: u64,
        asset_type: &str,
        cursor: Option<&str>,
    ) -> Result<(Vec<GroupUpload>, Option<String>), CloudError> {
        let url = self.web_url("itemconfiguration", "/v1/creations/get-assets");
        let kind = web_types(&[asset_type]);
        let group = group_id.to_string();
        let response = self.get_with(&url, Auth::Session, true, |req| {
            let req = req
                .query("assetType", &kind)
                .query("isArchived", "false")
                .query("groupId", &group)
                .query("limit", "100");
            match cursor {
                Some(cursor) => req.query("cursor", cursor),
                None => req,
            }
        })?;
        if !(200..300).contains(&response.status) {
            return Err(error::error_for_status(
                &url,
                response.status,
                &response.headers,
            ));
        }
        let raw: UploadsRaw = serde_json::from_slice(&response.body)?;
        Ok((raw.data, raw.next_page_cursor.filter(|c| !c.is_empty())))
    }
}

/// `asset_types` as the inventory API's comma-separated names; unknown
/// names are dropped.
fn web_types(asset_types: &[&str]) -> String {
    let wanted = |cloud: &str| asset_types.is_empty() || asset_types.contains(&cloud);
    TYPES
        .iter()
        .filter(|(cloud, _)| wanted(cloud))
        .map(|(_, web)| *web)
        .collect::<Vec<_>>()
        .join(",")
}

fn parse_assets(body: &[u8]) -> Result<InventoryPage, CloudError> {
    let page: PageRaw = serde_json::from_slice(body)?;
    let assets = page
        .data
        .into_iter()
        .filter_map(|item| {
            let cloud = TYPES.iter().find(|(_, web)| *web == item.asset_type)?.0;
            Some(InventoryAsset {
                asset_id: item.asset_id,
                name: item.name,
                asset_type: cloud.to_owned(),
                added: item.created,
            })
        })
        .collect();
    Ok(InventoryPage {
        assets,
        next_page_token: page.next_page_cursor.filter(|t| !t.is_empty()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::heartbeats::SessionCookie;

    #[test]
    fn types_translate_both_ways() {
        assert_eq!(web_types(&["MODEL", "MESH_PART", "NOPE"]), "Model,MeshPart");
        assert_eq!(web_types(&[]).split(',').count(), TYPES.len());
    }

    #[test]
    fn a_real_page_parses() {
        // users/925308243, 2026-12-11, trimmed.
        let body = br#"{"previousPageCursor":null,"nextPageCursor":"abc=","data":[{"assetId":118960701462913,"name":"Letters","assetType":"Model","created":"2026-12-04T19:14:26.983Z"},{"assetId":5,"name":"Shirt","assetType":"Shirt","created":"2026-01-01T00:00:00Z"}]}"#;
        let page = parse_assets(body).unwrap();
        assert_eq!(
            page.assets,
            vec![InventoryAsset {
                asset_id: 118960701462913,
                name: "Letters".into(),
                asset_type: "MODEL".into(),
                added: "2026-12-04T19:14:26.983Z".into()
            }]
        );
        assert_eq!(page.next_page_token.as_deref(), Some("abc="));
    }

    #[test]
    fn the_request_names_types_limit_and_cursor() {
        let (root, served) = crate::web::serve::serve(vec![(200, "", r#"{"data":[]}"#)]);
        let client = Client::with_session(SessionCookie::mock()).with_web_root(&root);
        client
            .inventory_assets(7, &["DECAL"], 30, Some("next"))
            .unwrap();
        let request = served.join().unwrap().remove(0);
        let line = request.lines().next().unwrap();
        assert_eq!(
            line,
            "GET /inventory/v2/users/7/inventory?assetTypes=Decal&limit=50&sortOrder=Desc&cursor=next HTTP/1.1"
        );
    }

    #[test]
    fn a_groups_uploads_are_asked_for_by_type_and_page() {
        let (root, served) = crate::web::serve::serve(vec![(
            200,
            "",
            r#"{"previousPageCursor":null,"nextPageCursor":"n2","data":[{"assetId":8,"name":"Boom"}]}"#,
        )]);
        let client = Client::with_session(SessionCookie::mock()).with_web_root(&root);
        let (page, next) = client.group_uploads(9, "AUDIO", Some("n1")).unwrap();
        assert_eq!((page[0].asset_id, page[0].name.as_str()), (8, "Boom"));
        assert_eq!(next.as_deref(), Some("n2"));
        let request = served.join().unwrap().remove(0);
        assert!(
            request.starts_with(
                "GET /itemconfiguration/v1/creations/get-assets?assetType=Audio&isArchived=false&groupId=9&limit=100&cursor=n1 "
            ),
            "{request}"
        );
    }

    #[test]
    fn ownership_is_asked_about_the_signed_in_user() {
        let (root, served) = crate::web::serve::serve(vec![
            (200, "", r#"{"id":7,"name":"a","displayName":"a"}"#),
            (200, "", "true"),
        ]);
        let client = Client::with_session(SessionCookie::mock()).with_web_root(&root);
        assert!(client.owns_asset(42).unwrap());
        let request = served.join().unwrap().remove(1);
        assert!(
            request.starts_with("GET /inventory/v1/users/7/items/Asset/42/is-owned "),
            "{request}"
        );
    }
}
