//! What a game sells, and what each thing is called at Apple and at Google.
//! The developer writes it in a TOML file; the app carries it in its bundle.

use rbx_dom::Ref;
use rbx_lua::server::PurchasePrompt;
use serde::Deserialize;
use serde_json::{json, Value};

/// More than either store lets one app have in a list at once.
const MOST: usize = 1000;
const LONGEST: usize = 200;

/// What a product is to the game's scripts.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Item {
    /// A developer product: `ProcessReceipt` gives it.
    Product(i64),
    GamePass(i64),
    /// `EXP-...`.
    Subscription(String),
}

impl Item {
    /// What `prompt` is for, if it is something an app can sell.
    pub fn of(prompt: &PurchasePrompt) -> Option<Item> {
        match prompt.kind.as_str() {
            "Product" => Some(Item::Product(prompt.id)),
            "GamePass" => Some(Item::GamePass(prompt.id)),
            "Subscription" => Some(Item::Subscription(prompt.subscription.clone())),
            _ => None,
        }
    }

    /// The prompt a script would have made for it, for `player`.
    pub fn prompt(&self, player: Ref) -> PurchasePrompt {
        let (kind, id, subscription) = match self {
            Item::Product(id) => ("Product", *id, String::new()),
            Item::GamePass(id) => ("GamePass", *id, String::new()),
            Item::Subscription(id) => ("Subscription", 0, id.clone()),
        };
        PurchasePrompt {
            kind: kind.to_owned(),
            player,
            id,
            subscription,
        }
    }

    /// Its name in the shop's window and in what a player owns (see
    /// [`rbx_lua::server::ShopFront`]).
    pub fn key(&self) -> String {
        match self {
            Item::Product(id) => format!("product:{id}"),
            Item::GamePass(id) => format!("pass:{id}"),
            Item::Subscription(id) => format!("subscription:{id}"),
        }
    }

    pub fn parse(key: &str) -> Option<Item> {
        let (kind, id) = key.split_once(':')?;
        Some(match kind {
            "product" => Item::Product(id.parse().ok()?),
            "pass" => Item::GamePass(id.parse().ok()?),
            "subscription" => Item::Subscription(id.to_owned()),
            _ => return None,
        })
    }
}

/// How often it can be bought, which is how the stores tell products apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Used up, and bought again.
    Consumable,
    /// Bought once and kept.
    Permanent,
    Subscription,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Consumable => "consumable",
            Kind::Permanent => "permanent",
            Kind::Subscription => "subscription",
        }
    }

    pub fn parse(name: &str) -> Option<Kind> {
        [Kind::Consumable, Kind::Permanent, Kind::Subscription]
            .into_iter()
            .find(|kind| kind.name() == name)
    }
}

/// Whose store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Apple,
    Google,
    /// The made-up one.
    Test,
}

impl Side {
    pub fn name(self) -> &'static str {
        match self {
            Side::Apple => "apple",
            Side::Google => "google",
            Side::Test => "test",
        }
    }

    pub fn parse(name: &str) -> Option<Side> {
        [Side::Apple, Side::Google, Side::Test]
            .into_iter()
            .find(|side| side.name() == name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Product {
    pub item: Item,
    pub kind: Kind,
    /// Its product id in App Store Connect.
    pub apple: Option<String>,
    /// Its product id in Play Console.
    pub google: Option<String>,
    /// Which of a Google subscription's base plans is sold; its first one
    /// without.
    pub plan: Option<String>,
    /// What it is called where no store says: on a server, and at the
    /// made-up store.
    pub name: String,
    /// What the made-up store says it costs.
    pub price: String,
}

impl Product {
    /// What it is called at `side`, or `None` when it isn't sold there.
    pub fn at(&self, side: Side) -> Option<String> {
        match side {
            Side::Apple => self.apple.clone(),
            Side::Google => self.google.clone(),
            Side::Test => Some(self.item.key()),
        }
    }
}

/// Everything a game sells.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Products(Vec<Product>);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default, rename = "product")]
    products: Vec<Row>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    product: Option<i64>,
    game_pass: Option<i64>,
    subscription: Option<String>,
    kind: Option<String>,
    apple: Option<String>,
    google: Option<String>,
    google_plan: Option<String>,
    name: Option<String>,
    price: Option<String>,
}

impl Row {
    fn read(self) -> Result<Product, String> {
        let item = match (self.product, self.game_pass, self.subscription) {
            (Some(id), None, None) => Item::Product(id),
            (None, Some(id), None) => Item::GamePass(id),
            (None, None, Some(id)) => Item::Subscription(id),
            _ => {
                return Err(
                    "says what it is with one of product, game_pass or subscription, and its \
                     Roblox id"
                        .into(),
                )
            }
        };
        let usual = match item {
            Item::Product(_) => Kind::Consumable,
            Item::GamePass(_) => Kind::Permanent,
            Item::Subscription(_) => Kind::Subscription,
        };
        let kind = match self.kind.as_deref() {
            None => usual,
            Some(name) => Kind::parse(name)
                .ok_or("has a kind that is not consumable, permanent or subscription")?,
        };
        // A developer product may be one a player keeps; what a pass or a
        // subscription is isn't up to anybody.
        let fits = kind == usual || (usual, kind) == (Kind::Consumable, Kind::Permanent);
        if !fits {
            return Err(format!("can't be {}", kind.name()));
        }
        if self.google_plan.is_some() && kind != Kind::Subscription {
            return Err("has a google_plan, which only subscriptions have".into());
        }
        let product = Product {
            name: self.name.unwrap_or_else(|| item.key()),
            item,
            kind,
            apple: self.apple,
            google: self.google,
            plan: self.google_plan,
            price: self.price.unwrap_or_default(),
        };
        product.check()?;
        Ok(product)
    }
}

impl Product {
    fn check(&self) -> Result<(), String> {
        let right = match &self.item {
            Item::Product(id) | Item::GamePass(id) => *id > 0,
            Item::Subscription(id) => store_id(id),
        };
        if !right {
            return Err("has a Roblox id that can't be right".into());
        }
        for (whose, id) in [
            ("apple", &self.apple),
            ("google", &self.google),
            ("google_plan", &self.plan),
        ] {
            if id.as_deref().is_some_and(|id| !store_id(id)) {
                return Err(format!(
                    "has a {whose} id that can't be right: letters, digits, dots, dashes and \
                     underscores"
                ));
            }
        }
        let long = |text: &str| text.len() > LONGEST || text.chars().any(char::is_control);
        if long(&self.name) || long(&self.price) {
            return Err("has a name or a price that is too long".into());
        }
        Ok(())
    }
}

/// Either store's ids and Roblox's fit in this. They end up in addresses, so
/// nothing else gets through.
fn store_id(id: &str) -> bool {
    let fits = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    !id.is_empty() && id.len() <= LONGEST && id.chars().all(fits)
}

impl Products {
    /// Reads a developer's `products.toml`.
    pub fn read(text: &str) -> Result<Products, String> {
        let file: File = toml::from_str(text).map_err(|error| error.to_string())?;
        let mut products = Vec::new();
        for (at, row) in file.products.into_iter().enumerate() {
            let product = row
                .read()
                .map_err(|why| format!("product number {} {why}", at + 1))?;
            products.push(product);
        }
        let products = Products(products);
        products.check()?;
        Ok(products)
    }

    /// Two products under one name would be given for each other.
    fn check(&self) -> Result<(), String> {
        if self.0.len() > MOST {
            return Err(format!("there are more than {MOST} products"));
        }
        let mut seen = std::collections::HashSet::new();
        for product in &self.0 {
            let key = product.item.key();
            if !seen.insert(key.clone()) {
                return Err(format!("{key} is in it twice"));
            }
            for side in [Side::Apple, Side::Google] {
                let Some(id) = product.at(side) else { continue };
                if !seen.insert(format!("{}/{id}", side.name())) {
                    return Err(format!("{id} is in it twice for {}", side.name()));
                }
            }
        }
        Ok(())
    }

    pub fn to_json(&self) -> Value {
        let product = |product: &Product| {
            json!({
                "item": product.item.key(),
                "kind": product.kind.name(),
                "apple": product.apple,
                "google": product.google,
                "plan": product.plan,
                "name": product.name,
                "price": product.price,
            })
        };
        self.0.iter().map(product).collect()
    }

    /// What `value` has of it. A bundle may be anybody's: what doesn't hold
    /// up is left out.
    pub fn from_json(value: &Value) -> Products {
        let product = |value: &Value| {
            let text = |name: &str| value[name].as_str().map(str::to_owned);
            let product = Product {
                item: Item::parse(value["item"].as_str()?)?,
                kind: Kind::parse(value["kind"].as_str()?)?,
                apple: text("apple"),
                google: text("google"),
                plan: text("plan"),
                name: text("name").unwrap_or_default(),
                price: text("price").unwrap_or_default(),
            };
            product.check().ok().map(|()| product)
        };
        let rows = value.as_array().map(Vec::as_slice).unwrap_or_default();
        let products = Products(rows.iter().take(MOST).filter_map(product).collect());
        match products.check() {
            Ok(()) => products,
            Err(_) => Products::default(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Product> {
        self.0.iter()
    }

    pub fn find(&self, item: &Item) -> Option<&Product> {
        self.0.iter().find(|product| product.item == *item)
    }

    /// The one called `id` at `side`.
    pub fn called(&self, side: Side, id: &str) -> Option<&Product> {
        let mut all = self.0.iter();
        all.find(|product| product.at(side).as_deref() == Some(id))
    }

    /// Whether anything in it can be bought at `side`.
    pub fn sold_at(&self, side: Side) -> bool {
        self.0.iter().any(|product| product.at(side).is_some())
    }
}
