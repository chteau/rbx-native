//! What a store does for the [`super::counter`]. Everything is asked for and
//! answered later through [`Store::poll`]: a phone's store has its own
//! window, and its own mind about when to answer.

use rbx_lua::server::Goods;
use serde_json::Value;

use super::products::{Kind, Product, Products, Side};

/// Something the player paid for, or is about to have paid for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Purchase {
    /// What the store calls the product.
    pub product: String,
    /// This purchase and no other, the same every time the store tells of
    /// it. Scripts get it as `PurchaseId`.
    pub id: String,
    /// What a server can check: Google's purchase token, or Apple's signed
    /// transaction.
    pub proof: String,
    /// The money isn't there yet: cash at a shop's till, a parent who has to
    /// agree. Nothing may be given for it.
    pub waiting: bool,
    /// The store was told already that the player got it.
    pub finished: bool,
}

/// How a purchase the player was asked about ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Paid(Purchase),
    /// See [`Purchase::waiting`].
    Waiting,
    Cancelled,
    /// The store said no; why, for a log.
    Failed(String),
}

/// What a store has to say.
#[derive(Debug, Clone, PartialEq)]
pub enum News {
    /// What it sells, by its own names. What isn't in it can't be bought.
    Listed(Vec<(String, Goods)>),
    /// Everything the player has: what is paid for and not finished, passes,
    /// and subscriptions that still run. All of it, or this isn't said.
    Has(Vec<Purchase>),
    /// What became of [`Store::buy`].
    Closed(Outcome),
    /// A purchase that came through by itself: a slow payment, or one made
    /// outside the game.
    Paid(Purchase),
    /// The purchase with this id is finished, now or before.
    Finished(String),
    /// What was asked didn't work out: ask again later.
    Trouble(Asked, String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    List,
    Look,
    Finish,
}

pub trait Store {
    fn side(&self) -> Side;

    /// Asks for the names and prices of `products`.
    fn list(&mut self, products: &Products);

    /// Opens the store's own window for `product`.
    fn buy(&mut self, product: &Product);

    /// Tells the store that the player got `purchase`. Money for what is
    /// never finished goes back to the player: after three days at Google.
    fn finish(&mut self, purchase: &Purchase, kind: Kind);

    /// Asks what the player has.
    fn look(&mut self);

    /// The same because the player asked for it, which may take their
    /// password.
    fn restore(&mut self) {
        self.look();
    }

    fn poll(&mut self) -> Vec<News>;

    /// For a store without a window of its own: what our interface has to
    /// ask the player (`own/Shop.luau`).
    fn dialog(&self) -> Option<Value> {
        None
    }

    /// What the player chose in [`Store::dialog`].
    fn answer(&mut self, _: &str) {}
}
