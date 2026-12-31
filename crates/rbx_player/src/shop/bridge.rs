//! The phone's real store, over the [`crate::native`] line.
//!
//! ```text
//! asked:   {do: "list", products: [{id, kind, plan}]}
//!          {do: "buy", id, kind, plan}
//!          {do: "finish", id, proof, kind}
//!          {do: "look"}    {do: "restore"}
//! told:    {to: "shop", say: "listed", goods: [{id, name, description,
//!                                               price, currency, amount}]}
//!          {say: "has", purchases: [P]}
//!          {say: "closed", how: "paid" | "waiting" | "cancelled" | "failed",
//!           purchase: P, why}
//!          {say: "paid", purchase: P}
//!          {say: "finished", id}
//!          {say: "trouble", asked: "list" | "look" | "finish", why}
//! P:       {product, id, proof, waiting, finished}
//! ```
//!
//! Google has no short number for a purchase that is there from the start,
//! only its token: then `id` is empty, and made here from the token.

use rbx_lua::server::Goods;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::products::{Kind, Product, Products, Side};
use super::store::{Asked, News, Outcome, Purchase, Store};
use crate::native::Shared;

pub struct BridgeStore {
    line: Shared,
    side: Side,
}

impl BridgeStore {
    pub fn new(line: Shared) -> BridgeStore {
        let side = line.borrow().native.side;
        BridgeStore { line, side }
    }

    fn ask(&self, what: Value) {
        self.line.borrow().ask(&what);
    }
}

/// The name a Google purchase goes by: the same for the same token, on the
/// phone and on a server, and no use to anybody who sees it in a log.
pub fn google_id(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    let hex: String = digest[..16].iter().map(|b| format!("{b:02x}")).collect();
    format!("google-{hex}")
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn purchase(value: &Value) -> Option<Purchase> {
    let proof = text(&value["proof"]);
    let id = match value["id"].as_str() {
        Some(id) if !id.is_empty() => id.to_owned(),
        _ if !proof.is_empty() => google_id(&proof),
        _ => return None,
    };
    Some(Purchase {
        product: value["product"].as_str()?.to_owned(),
        id,
        proof,
        waiting: value["waiting"].as_bool().unwrap_or(false),
        finished: value["finished"].as_bool().unwrap_or(false),
    })
}

fn news(value: &Value) -> Option<News> {
    Some(match value["say"].as_str()? {
        "listed" => {
            let goods = |row: &Value| {
                let goods = Goods {
                    name: text(&row["name"]),
                    description: text(&row["description"]),
                    price: text(&row["price"]),
                    currency: text(&row["currency"]),
                    amount: row["amount"].as_f64().unwrap_or(0.),
                };
                Some((row["id"].as_str()?.to_owned(), goods))
            };
            News::Listed(
                value["goods"]
                    .as_array()?
                    .iter()
                    .filter_map(goods)
                    .collect(),
            )
        }
        "has" => {
            let rows = value["purchases"].as_array()?;
            News::Has(rows.iter().filter_map(purchase).collect())
        }
        "closed" => News::Closed(match value["how"].as_str()? {
            "paid" => match purchase(&value["purchase"]) {
                Some(paid) if paid.waiting => Outcome::Waiting,
                Some(paid) => Outcome::Paid(paid),
                None => Outcome::Failed("the store's answer can't be read".into()),
            },
            "waiting" => Outcome::Waiting,
            "cancelled" => Outcome::Cancelled,
            _ => Outcome::Failed(text(&value["why"])),
        }),
        "paid" => News::Paid(purchase(&value["purchase"])?),
        "finished" => News::Finished(value["id"].as_str()?.to_owned()),
        "trouble" => {
            let asked = match value["asked"].as_str()? {
                "list" => Asked::List,
                "look" => Asked::Look,
                "finish" => Asked::Finish,
                _ => return None,
            };
            News::Trouble(asked, text(&value["why"]))
        }
        _ => return None,
    })
}

impl Store for BridgeStore {
    fn side(&self) -> Side {
        self.side
    }

    fn list(&mut self, products: &Products) {
        let products = products.iter().filter_map(|product| {
            let id = product.at(self.side)?;
            Some(json!({ "id": id, "kind": product.kind.name(), "plan": product.plan }))
        });
        let products: Vec<Value> = products.collect();
        self.ask(json!({ "do": "list", "products": products }));
    }

    fn buy(&mut self, product: &Product) {
        self.ask(json!({
            "do": "buy",
            "id": product.at(self.side),
            "kind": product.kind.name(),
            "plan": product.plan,
        }));
    }

    fn finish(&mut self, purchase: &Purchase, kind: Kind) {
        self.ask(json!({
            "do": "finish",
            "id": purchase.id,
            "proof": purchase.proof,
            "kind": kind.name(),
        }));
    }

    fn look(&mut self) {
        self.ask(json!({ "do": "look" }));
    }

    fn restore(&mut self) {
        self.ask(json!({ "do": "restore" }));
    }

    fn poll(&mut self) -> Vec<News> {
        let said = self.line.borrow_mut().shop();
        said.iter().filter_map(news).collect()
    }
}
