//! What a shop outside tells the scripts, and what the shop and the ads tell
//! our interface.

use super::Simulation;

impl Simulation {
    /// See [`rbx_lua::server::ServerVm::shop_receipt`].
    pub fn shop_receipt(&mut self, user: i64, product: i64, id: &str) {
        let changes = self.vm.shop_receipt(user, product, id);
        self.apply(changes);
        self.collect_output();
    }

    /// See [`rbx_lua::server::ServerVm::shop_owned`].
    pub fn shop_owned(&mut self, user: i64, item: &str, on: bool) {
        let changes = self.vm.shop_owned(user, item, on);
        self.apply(changes);
        self.collect_output();
    }

    pub fn take_granted(&self) -> Vec<String> {
        self.vm.take_granted()
    }

    /// Where the shop and the ads stand, for our interface: what
    /// `own/Shop.luau` reads.
    pub fn set_selling(&mut self, selling: serde_json::Value) {
        if let Some(own) = &mut self.own {
            own.selling = selling;
        }
    }
}
