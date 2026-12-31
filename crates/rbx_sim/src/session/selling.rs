//! The shop of a game exported as an app, where its server is: what was
//! paid for reaches the scripts here, and guests bring their receipts.

use rbx_dom::Ref;

use super::{GuestId, Session};

impl Session {
    /// A developer product was paid for: see
    /// [`rbx_lua::server::ServerVm::shop_receipt`].
    pub fn shop_receipt(&mut self, user: i64, product: i64, id: &str) {
        self.server.shop_receipt(user, product, id);
    }

    /// The receipts the game's `ProcessReceipt` granted since the last call.
    pub fn take_granted(&mut self) -> Vec<String> {
        self.server.take_granted()
    }

    /// `user` has `item` (`pass:<id>` or `subscription:<id>`) or not any
    /// more, for the server's scripts and the player's own.
    pub fn shop_owned(&mut self, user: i64, item: &str, on: bool) {
        self.server.shop_owned(user, item, on);
        for client in &mut self.clients {
            client.sim.shop_owned(user, item, on);
        }
    }

    /// What guests said about their purchases, in order. It comes from their
    /// machines: believe none of it.
    pub fn take_shop(&mut self) -> Vec<(GuestId, String)> {
        self.guests.take_shop()
    }

    /// Tells guest `id`'s app something about its purchases.
    pub fn tell_shop(&mut self, id: GuestId, text: String) {
        self.guests.tell_shop(id, text);
    }

    /// The `Player` of guest `id`.
    pub fn guest_player(&self, id: GuestId) -> Option<Ref> {
        let mut guests = self.guests();
        guests.find(|(guest, ..)| *guest == id).map(|(_, r, _)| r)
    }
}
