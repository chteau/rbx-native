//! An experience's passes and developer products, listed and edited as the
//! signed-in user on the routes creator-docs documents for the legacy
//! cookie (`reference/cloud/game-passes-http-service/v1.json`,
//! `developer-products-api/v1.json`): `GET …/creator` lists each with its
//! configuration, a multipart `PATCH` changes one. Creating either is not
//! here: Game Settings only edits what the experience already sells.

use serde::Deserialize;
use serde_json::Value;

use crate::error::CloudError;
use crate::heartbeats::SessionCookie;
use crate::web::{self, Method};

const APIS: &str = "https://apis.roblox.com";
/// The most a list page holds; the docs' default is 50.
const PAGE: &str = "100";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SaleKind {
    Pass,
    Product,
}

/// A pass or developer product as Game Settings edits it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaleItem {
    pub kind: SaleKind,
    pub id: u64,
    pub name: String,
    pub description: String,
    pub for_sale: bool,
    /// `None` while no price is set.
    pub price_robux: Option<u32>,
    /// A product made by a commerce integration, which Roblox won't let
    /// anyone edit.
    pub locked: bool,
}

/// The fields to change; `None` leaves one as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SaleUpdate {
    pub name: Option<String>,
    pub description: Option<String>,
    pub for_sale: Option<bool>,
    pub price_robux: Option<u32>,
}

impl SaleUpdate {
    pub fn is_empty(&self) -> bool {
        *self == SaleUpdate::default()
    }

    /// The form fields, named as both PATCH routes name them.
    fn fields(&self) -> Vec<(&'static str, String)> {
        let mut fields = Vec::new();
        if let Some(name) = &self.name {
            fields.push(("name", name.clone()));
        }
        if let Some(description) = &self.description {
            fields.push(("description", description.clone()));
        }
        if let Some(on) = self.for_sale {
            fields.push(("isForSale", on.to_string()));
        }
        if let Some(price) = self.price_robux {
            fields.push(("price", price.to_string()));
        }
        fields
    }
}

/// Every pass, then every developer product, each in Roblox's order.
pub fn sale_items(cookie: &SessionCookie, universe_id: u64) -> Result<Vec<SaleItem>, CloudError> {
    let mut items = list_at(APIS, cookie, universe_id, SaleKind::Pass)?;
    items.extend(list_at(APIS, cookie, universe_id, SaleKind::Product)?);
    Ok(items)
}

pub fn update_sale_item(
    cookie: &SessionCookie,
    universe_id: u64,
    kind: SaleKind,
    id: u64,
    update: &SaleUpdate,
) -> Result<(), CloudError> {
    update_at(APIS, cookie, universe_id, kind, id, update)
}

fn collection(root: &str, universe_id: u64, kind: SaleKind) -> String {
    match kind {
        SaleKind::Pass => format!("{root}/game-passes/v1/universes/{universe_id}/game-passes"),
        SaleKind::Product => {
            format!("{root}/developer-products/v2/universes/{universe_id}/developer-products")
        }
    }
}

fn list_at(
    root: &str,
    cookie: &SessionCookie,
    universe_id: u64,
    kind: SaleKind,
) -> Result<Vec<SaleItem>, CloudError> {
    let url = format!("{}/creator", collection(root, universe_id, kind));
    let mut items = Vec::new();
    let mut token = String::new();
    loop {
        let mut query = vec![("pageSize", PAGE)];
        if !token.is_empty() {
            query.push(("pageToken", token.as_str()));
        }
        let body: Value = serde_json::from_slice(&web::send(cookie, Method::Get, &url, &query)?)?;
        let (page, next) = parse_page(&body, kind);
        items.extend(page);
        match next {
            Some(next) if next != token => token = next,
            _ => return Ok(items),
        }
    }
}

fn update_at(
    root: &str,
    cookie: &SessionCookie,
    universe_id: u64,
    kind: SaleKind,
    id: u64,
    update: &SaleUpdate,
) -> Result<(), CloudError> {
    if update.is_empty() {
        return Ok(());
    }
    let url = format!("{}/{id}", collection(root, universe_id, kind));
    web::send(cookie, Method::Form(&update.fields()), &url, &[])?;
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Raw {
    #[serde(alias = "gamePassId", alias = "productId")]
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    is_for_sale: bool,
    #[serde(default)]
    price_information: Option<PriceRaw>,
    #[serde(default)]
    is_immutable: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PriceRaw {
    #[serde(default)]
    default_price_in_robux: Option<u32>,
}

/// One list page and the next page's token, `None` on the last.
fn parse_page(body: &Value, kind: SaleKind) -> (Vec<SaleItem>, Option<String>) {
    let field = match kind {
        SaleKind::Pass => "gamePasses",
        SaleKind::Product => "developerProducts",
    };
    let raws: Vec<Raw> = body
        .get(field)
        .and_then(|list| serde_json::from_value(list.clone()).ok())
        .unwrap_or_default();
    let items = raws
        .into_iter()
        .map(|raw| SaleItem {
            kind,
            id: raw.id,
            name: raw.name,
            description: raw.description.unwrap_or_default(),
            for_sale: raw.is_for_sale,
            price_robux: raw.price_information.and_then(|p| p.default_price_in_robux),
            locked: raw.is_immutable,
        })
        .collect();
    let next = body
        .get("nextPageToken")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
        .map(str::to_owned);
    (items, next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_passes_and_products() {
        let passes = json!({"gamePasses": [{"gamePassId": 5, "name": "VIP", "description": "Gold name", "isForSale": true,
            "iconAssetId": 9, "priceInformation": {"defaultPriceInRobux": 100, "enabledFeatures": []}}],
            "nextPageToken": ""});
        let (items, next) = parse_page(&passes, SaleKind::Pass);
        assert_eq!(next, None);
        assert_eq!(
            items,
            [SaleItem {
                kind: SaleKind::Pass,
                id: 5,
                name: "VIP".into(),
                description: "Gold name".into(),
                for_sale: true,
                price_robux: Some(100),
                locked: false,
            }]
        );
        let products = json!({"developerProducts": [{"productId": 6, "name": "Coins", "description": null,
            "isForSale": false, "priceInformation": {"defaultPriceInRobux": null, "enabledFeatures": []},
            "isImmutable": true}], "nextPageToken": "abc"});
        let (items, next) = parse_page(&products, SaleKind::Product);
        assert_eq!(next.as_deref(), Some("abc"));
        assert_eq!(items[0].price_robux, None);
        assert!(items[0].locked && !items[0].for_sale);
    }

    #[test]
    fn lists_every_page() {
        let (root, served) = web::serve::serve(vec![
            (
                200,
                "",
                r#"{"gamePasses":[{"gamePassId":1,"name":"A"}],"nextPageToken":"t2"}"#,
            ),
            (
                200,
                "",
                r#"{"gamePasses":[{"gamePassId":2,"name":"B"}],"nextPageToken":""}"#,
            ),
        ]);
        let items = list_at(&root, &SessionCookie::mock(), 7, SaleKind::Pass).unwrap();
        assert_eq!(items.iter().map(|i| i.id).collect::<Vec<_>>(), [1, 2]);
        let requests = served.join().unwrap();
        assert!(requests[0]
            .starts_with("GET /game-passes/v1/universes/7/game-passes/creator?pageSize=100 "));
        assert!(requests[1].contains("pageToken=t2"), "{}", requests[1]);
    }

    #[test]
    fn an_edit_patches_only_its_fields_as_a_form() {
        let (root, served) = web::serve::serve(vec![(200, "", "")]);
        let update = SaleUpdate {
            price_robux: Some(40),
            for_sale: Some(true),
            ..Default::default()
        };
        update_at(
            &root,
            &SessionCookie::mock(),
            7,
            SaleKind::Product,
            6,
            &update,
        )
        .unwrap();
        let request = served.join().unwrap().remove(0);
        assert!(
            request.starts_with("PATCH /developer-products/v2/universes/7/developer-products/6 "),
            "{request}"
        );
        assert!(request.contains("multipart/form-data; boundary="));
        assert!(request.contains("name=\"isForSale\"\r\n\r\ntrue\r\n"));
        assert!(request.contains("name=\"price\"\r\n\r\n40\r\n"));
        assert!(!request.contains("name=\"name\""));
    }
}
