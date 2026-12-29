//! What an app and its game's server say to each other about purchases, in a
//! game played on a server: there the server gives what was bought, and only
//! after it checked the store's proof itself. Small JSON texts over the
//! game's own connection.
//!
//! What the app says is worth nothing by itself: anybody can write one of
//! these. What the server says is believed, as everything it sends is.

use serde_json::{json, Value};

use super::products::{Item, Side};

/// Purchases in one [`ToServer::Has`].
const MOST: usize = 1000;
/// Longer than an id or a proof ever is.
const LONGEST_ID: usize = 1024;
const LONGEST_PROOF: usize = 48 << 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToServer {
    /// Something was paid for, and this shows it.
    Proof {
        side: Side,
        /// What the store calls the product.
        product: String,
        /// See [`super::store::Purchase::id`].
        id: String,
        proof: String,
        /// The player was just asked to buy it, by a script.
        asked: bool,
    },
    /// The passes and subscriptions the store says the player has, all of
    /// them: others they had, they have no more.
    Has { side: Side, ids: Vec<String> },
    /// The player was asked and didn't buy.
    Closed(Item),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToApp {
    /// A script of the server's wants the player asked.
    Prompt(Item),
    /// The purchase with this id is the player's and saved: the store can
    /// be told.
    Given(String),
    /// It isn't, and why. `again`: it may be, a little later.
    Refused {
        id: String,
        why: String,
        again: bool,
    },
    /// Whether the player has these passes and subscriptions.
    Owned(Vec<(Item, bool)>),
}

fn text(value: &Value, most: usize) -> Option<String> {
    let text = value.as_str()?;
    (text.len() <= most).then(|| text.to_owned())
}

impl ToServer {
    pub fn write(&self) -> String {
        match self {
            ToServer::Proof {
                side,
                product,
                id,
                proof,
                asked,
            } => json!({
                "say": "proof", "side": side.name(), "product": product, "id": id,
                "proof": proof, "asked": asked,
            }),
            ToServer::Has { side, ids } => {
                json!({ "say": "has", "side": side.name(), "ids": ids })
            }
            ToServer::Closed(item) => json!({ "say": "closed", "item": item.key() }),
        }
        .to_string()
    }

    pub fn read(said: &str) -> Option<ToServer> {
        let value: Value = serde_json::from_str(said).ok()?;
        Some(match value["say"].as_str()? {
            "proof" => ToServer::Proof {
                side: Side::parse(value["side"].as_str()?)?,
                product: text(&value["product"], LONGEST_ID)?,
                id: text(&value["id"], LONGEST_ID)?,
                proof: text(&value["proof"], LONGEST_PROOF)?,
                asked: value["asked"].as_bool()?,
            },
            "has" => ToServer::Has {
                side: Side::parse(value["side"].as_str()?)?,
                ids: (value["ids"].as_array()?.iter().take(MOST))
                    .filter_map(|id| text(id, LONGEST_ID))
                    .collect(),
            },
            "closed" => ToServer::Closed(Item::parse(&text(&value["item"], LONGEST_ID)?)?),
            _ => return None,
        })
    }
}

impl ToApp {
    pub fn write(&self) -> String {
        match self {
            ToApp::Prompt(item) => json!({ "say": "prompt", "item": item.key() }),
            ToApp::Given(id) => json!({ "say": "given", "id": id }),
            ToApp::Refused { id, why, again } => {
                json!({ "say": "refused", "id": id, "why": why, "again": again })
            }
            ToApp::Owned(items) => {
                let items = items.iter();
                let items = items.map(|(item, on)| json!([item.key(), on]));
                json!({ "say": "owned", "items": items.collect::<Vec<_>>() })
            }
        }
        .to_string()
    }

    pub fn read(said: &str) -> Option<ToApp> {
        let value: Value = serde_json::from_str(said).ok()?;
        Some(match value["say"].as_str()? {
            "prompt" => ToApp::Prompt(Item::parse(value["item"].as_str()?)?),
            "given" => ToApp::Given(text(&value["id"], LONGEST_ID)?),
            "refused" => ToApp::Refused {
                id: text(&value["id"], LONGEST_ID)?,
                why: text(&value["why"], LONGEST_ID)?,
                again: value["again"].as_bool()?,
            },
            "owned" => {
                let item = |row: &Value| Some((Item::parse(row[0].as_str()?)?, row[1].as_bool()?));
                let rows = value["items"].as_array()?;
                ToApp::Owned(rows.iter().take(MOST).filter_map(item).collect())
            }
            _ => return None,
        })
    }
}
