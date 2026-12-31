//! What an app with a shop of its own tells its game's scripts.

use rbx_dom::Change;

use super::{services, ServerVm};

impl ServerVm {
    /// A developer product was paid for: `ProcessReceipt` gets it, with `id`
    /// as its `PurchaseId`, until it is granted ([`Self::take_granted`]).
    pub fn shop_receipt(&mut self, user: i64, product: i64, id: &str) -> Vec<Change> {
        let runtime = self.services.clone();
        self.guarded(|lua| services::shop::receipt(lua, &runtime, user, product, id))
    }

    /// `user` has `item` (`pass:<id>` or `subscription:<id>`), or no longer.
    pub fn shop_owned(&mut self, user: i64, item: &str, on: bool) -> Vec<Change> {
        let runtime = self.services.clone();
        self.guarded(|lua| services::shop::set_owned(lua, &runtime, user, item, on))
    }

    /// The receipts granted since the last call.
    pub fn take_granted(&self) -> Vec<String> {
        self.services.take_granted()
    }
}
