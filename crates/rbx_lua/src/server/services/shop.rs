//! MarketplaceService in a game exported as an app: what it sells is what
//! the phone's own store sells, and the money is the store's business. The
//! app says here what there is and what was paid for; scripts keep calling
//! MarketplaceService as they always did (`marketplace.luau`).

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Mutex, PoisonError};

use mlua::{Function, Lua, Result, Table, Value};

use super::{module, Runtime};

/// One thing for sale, in the store's own words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Goods {
    pub name: String,
    pub description: String,
    /// As the store writes it, with its currency: `0,99 €`. Empty where the
    /// store hasn't said, as on a server.
    pub price: String,
    /// The currency's three letters.
    pub currency: String,
    pub amount: f64,
}

/// What a game sells, shared between its scripts and whoever talks to the
/// store. [`super::Services::shop`] has it in a game that has a shop of its
/// own; one on it is asked for nothing on Roblox.
#[derive(Debug, Default)]
pub struct ShopFront(Mutex<Window>);

#[derive(Debug, Default)]
struct Window {
    /// The store answered, or there is none to wait for.
    ready: bool,
    goods: HashMap<String, Goods>,
}

impl ShopFront {
    /// Puts `goods` in the window, by what they are to a script:
    /// `product:<id>`, `pass:<id>` or `subscription:<id>`. Not `ready`,
    /// scripts asking for one wait a little.
    pub fn show(&self, goods: HashMap<String, Goods>, ready: bool) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Window { ready, goods };
    }

    pub fn find(&self, item: &str) -> Option<Goods> {
        let window = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        window.goods.get(item).cloned()
    }

    fn ready(&self) -> bool {
        let window = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        window.ready
    }
}

const MODULE: &str = "MarketplaceService";

/// Hands a paid developer product to the game's `ProcessReceipt`, again and
/// again until it says `PurchaseGranted`: `take_granted` has `id` then. One
/// it was already granted for only says so.
pub(crate) fn receipt(
    lua: &Lua,
    runtime: &Rc<Runtime>,
    user: i64,
    product: i64,
    id: &str,
) -> Result<()> {
    module(lua, runtime, MODULE)?
        .get::<Function>("receipt")?
        .call((user, product, id))
}

/// `user` has `item` (as [`ShopFront::show`] names them), or not any more.
pub(crate) fn set_owned(
    lua: &Lua,
    runtime: &Rc<Runtime>,
    user: i64,
    item: &str,
    on: bool,
) -> Result<()> {
    module(lua, runtime, MODULE)?
        .get::<Function>("setOwned")?
        .call((user, item, on))
}

/// What `marketplace.luau` calls: whether there is a shop, what is in it,
/// and that a receipt was granted.
pub(super) fn add(lua: &Lua, runtime: &Rc<Runtime>, host: &Table) -> Result<()> {
    let r = runtime.clone();
    host.set(
        "sells",
        lua.create_function(move |_, ()| Ok(r.config.borrow().shop.is_some()))?,
    )?;
    let r = runtime.clone();
    // Nothing while the store hasn't answered, `false` for what it hasn't
    // got.
    host.set(
        "goods",
        lua.create_function(move |lua, item: String| {
            let shop = r.config.borrow().shop.clone();
            let Some(shop) = shop else {
                return Ok(Value::Boolean(false));
            };
            let Some(goods) = shop.find(&item) else {
                return Ok(match shop.ready() {
                    true => Value::Boolean(false),
                    false => Value::Nil,
                });
            };
            let table = lua.create_table()?;
            table.set("name", goods.name)?;
            table.set("description", goods.description)?;
            table.set("price", goods.price)?;
            table.set("currency", goods.currency)?;
            table.set("amount", goods.amount)?;
            Ok(Value::Table(table))
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "granted",
        lua.create_function(move |_, id: String| {
            r.granted.borrow_mut().push(id);
            Ok(())
        })?,
    )
}
