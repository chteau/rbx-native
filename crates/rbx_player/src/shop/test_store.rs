//! A made-up store: the dialogs and the slow payments of a real one, and no
//! money anywhere. For trying a game's shop out on a computer. Our interface
//! draws its window, and says the whole time that nothing is paid.

use std::path::PathBuf;

use rbx_lua::server::Goods;
use serde_json::{json, Value};

use super::journal::write_whole;
use super::products::{Kind, Product, Products, Side};
use super::store::{News, Outcome, Purchase, Store};

const PRICE: &str = "$0.99";

#[derive(Debug, Default)]
pub struct TestStore {
    /// Where it keeps what was bought, as a store's own computers would.
    file: Option<PathBuf>,
    sold: Vec<Sold>,
    next: u64,
    /// The product its window is open for.
    asking: Option<Product>,
    news: Vec<News>,
}

#[derive(Debug, Clone)]
struct Sold {
    purchase: Purchase,
    kind: Kind,
}

impl TestStore {
    pub fn open(file: Option<PathBuf>) -> TestStore {
        let text = file
            .as_deref()
            .and_then(|f| std::fs::read_to_string(f).ok());
        let read: Value = text
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let sold = |value: &Value| {
            Some(Sold {
                purchase: Purchase {
                    product: value["product"].as_str()?.to_owned(),
                    id: value["id"].as_str()?.to_owned(),
                    proof: "test".into(),
                    waiting: value["waiting"].as_bool()?,
                    finished: value["finished"].as_bool()?,
                },
                kind: Kind::parse(value["kind"].as_str()?)?,
            })
        };
        let rows = read["sold"].as_array();
        TestStore {
            file,
            sold: rows.into_iter().flatten().filter_map(sold).collect(),
            next: read["next"].as_u64().unwrap_or(1),
            asking: None,
            news: Vec::new(),
        }
    }

    fn write(&self) {
        let Some(file) = &self.file else {
            return;
        };
        let sold = self.sold.iter().map(|Sold { purchase, kind }| {
            json!({
                "product": purchase.product,
                "id": purchase.id,
                "waiting": purchase.waiting,
                "finished": purchase.finished,
                "kind": kind.name(),
            })
        });
        let kept = json!({ "next": self.next, "sold": sold.collect::<Vec<_>>() });
        let _ = write_whole(file, kept.to_string().as_bytes());
    }

    fn sell(&mut self, product: &Product, waiting: bool) -> Purchase {
        let id = format!("test-{}", self.next);
        self.next += 1;
        let purchase = Purchase {
            product: product.at(Side::Test).unwrap_or_default(),
            id,
            proof: "test".into(),
            waiting,
            finished: false,
        };
        self.sold.push(Sold {
            purchase: purchase.clone(),
            kind: product.kind,
        });
        self.write();
        purchase
    }
}

impl Store for TestStore {
    fn side(&self) -> Side {
        Side::Test
    }

    fn list(&mut self, products: &Products) {
        let goods = products.iter().filter_map(|product| {
            let goods = Goods {
                name: product.name.clone(),
                description: String::new(),
                price: match product.price.as_str() {
                    "" => PRICE.to_owned(),
                    price => price.to_owned(),
                },
                currency: "USD".into(),
                amount: 0.99,
            };
            Some((product.at(Side::Test)?, goods))
        });
        self.news.push(News::Listed(goods.collect()));
    }

    fn buy(&mut self, product: &Product) {
        let id = product.at(Side::Test).unwrap_or_default();
        let has = |sold: &Sold| {
            let used_up = sold.kind == Kind::Consumable && sold.purchase.finished;
            sold.purchase.product == id && !used_up
        };
        if self.sold.iter().any(has) {
            let why = "the player has it already".to_owned();
            self.news.push(News::Closed(Outcome::Failed(why)));
            return self.look();
        }
        self.asking = Some(product.clone());
    }

    fn finish(&mut self, purchase: &Purchase, _: Kind) {
        let mut sold = self.sold.iter_mut();
        if let Some(sold) = sold.find(|sold| sold.purchase.id == purchase.id) {
            sold.purchase.finished = true;
        }
        self.write();
        self.news.push(News::Finished(purchase.id.clone()));
    }

    /// Money that was on its way has arrived by the next time anybody looks.
    fn look(&mut self) {
        for sold in &mut self.sold {
            sold.purchase.waiting = false;
        }
        self.write();
        let has = self.sold.iter();
        let has = has.filter(|sold| sold.kind != Kind::Consumable || !sold.purchase.finished);
        let has = has.map(|sold| sold.purchase.clone()).collect();
        self.news.push(News::Has(has));
    }

    fn poll(&mut self) -> Vec<News> {
        std::mem::take(&mut self.news)
    }

    fn dialog(&self) -> Option<Value> {
        let product = self.asking.as_ref()?;
        let price = match product.price.as_str() {
            "" => PRICE,
            price => price,
        };
        Some(json!({ "name": product.name, "price": price, "kind": product.kind.name() }))
    }

    fn answer(&mut self, answer: &str) {
        let Some(product) = self.asking.take() else {
            return;
        };
        let outcome = match answer {
            "buy" => Outcome::Paid(self.sell(&product, false)),
            "wait" => {
                self.sell(&product, true);
                Outcome::Waiting
            }
            "fail" => Outcome::Failed("the test store was told to say no".into()),
            _ => Outcome::Cancelled,
        };
        self.news.push(News::Closed(outcome));
    }
}
