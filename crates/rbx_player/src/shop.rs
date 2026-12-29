//! Selling things in a game exported as an app, through the phone's own
//! store. Scripts keep calling MarketplaceService; the pieces here are what
//! is behind it:
//!
//! - [`products`] says which Roblox id is which product at Apple and Google;
//! - [`store`] is what a store has to do, whoever's it is: the phone's
//!   ([`bridge`]) or the made-up one for trying things out ([`test_store`]);
//! - [`counter`] stands between the store and the game: it asks for money,
//!   writes down what was paid ([`journal`]) and has the game give it;
//! - [`wire`] is what an app and its game's server say to each other when the
//!   giving is the server's.
//!
//! Nothing in here knows a real store's API, or needs one to be tested.

pub mod bridge;
pub mod counter;
pub mod journal;
pub mod products;
pub mod store;
pub mod test_store;
pub mod wire;

#[cfg(test)]
mod tests;

use serde_json::{json, Value};

use products::Products;

/// What the game's file says of its shop.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shop {
    pub products: Products,
    /// Sells through the made-up store instead of a real one, and says so on
    /// screen the whole time.
    pub test: bool,
}

impl Shop {
    pub fn is_empty(&self) -> bool {
        self.products.is_empty()
    }

    pub fn to_json(&self) -> Value {
        json!({ "products": self.products.to_json(), "test": self.test })
    }

    /// What `value` has of it; what can't be read isn't sold.
    pub fn from_json(value: &Value) -> Shop {
        Shop {
            products: Products::from_json(&value["products"]),
            test: value["test"].as_bool().unwrap_or(false),
        }
    }
}
