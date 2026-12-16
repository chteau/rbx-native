//! Snapshots of a running session, for the editor's MCP `snapshot` and
//! `restore` tools: an assistant saves the game, tries something, and puts
//! it back to try something else.
//!
//! A snapshot keeps the server's DataModel, each client's, the DataStores
//! and the MemoryStores, all cheap copies (a DOM clone shares every
//! instance until one is written). What it can't keep is the scripts'
//! running state: Luau threads, their locals and upvalues, connections and
//! pending waits have no copy. So a restore puts the data back and re-runs
//! nothing:
//!
//! - every DataModel is laid back over the live one as logged edits (the
//!   same tracked writes as an edit made in the editor during a run), so
//!   instances keep their ids, an instance destroyed since comes back as
//!   the same object, physics and replication take the writes like any
//!   other, and scripts see them as changes (`Changed`, `ChildAdded`);
//! - what was in flight on the simulated link is dropped: it was sent
//!   after the snapshot (or before it, and is then lost);
//! - the game clock keeps going forward, since threads waiting on it were
//!   not turned back with it. MemoryStore items get the time to live they
//!   had at the snapshot instead.
//!
//! Script state that lives only in Luau (a module's table of player
//! coins, a loop's counter) stays as it is now; a game that keeps its
//! state in instances or stores restores whole.

use rbx_dom::{Ref, WeakDom};
use rbx_lua::server::{Stores, StoresRestored};

use super::Session;

/// A session's state at one frame, for [`Session::restore`].
pub struct Snapshot {
    time: f64,
    server: WeakDom,
    /// Each player's client DataModel, by its `Player`.
    clients: Vec<(Ref, WeakDom)>,
    stores: Stores,
}

impl Snapshot {
    /// Game time when it was taken, in seconds.
    pub fn time(&self) -> f64 {
        self.time
    }

    /// How many players were in the game.
    pub fn players(&self) -> usize {
        self.clients.len()
    }
}

/// What [`Session::restore`] did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Restored {
    /// Game time at the snapshot and now (the clock isn't turned back).
    pub taken: f64,
    pub now: f64,
    /// Edits it took to put each DataModel back.
    pub server_edits: usize,
    pub client_edits: usize,
    pub stores: StoresRestored,
}

fn copy(dom: &WeakDom) -> WeakDom {
    let mut copy = dom.clone();
    copy.take_changes();
    copy
}

/// Lays `kept` over `dom` as logged edits; how many it took.
fn lay(dom: &mut WeakDom, kept: &WeakDom) -> usize {
    let now = copy(dom);
    let before = dom.changes().len();
    rbx_dom::merge::apply(dom, &now, kept);
    dom.changes().len() - before
}

impl Session {
    /// Saves the session as it stands between two frames. `name` keys the
    /// MemoryStore copy the server's VM keeps: give each live snapshot its
    /// own, and [`Session::forget_snapshot`] it when it goes.
    pub fn snapshot(&mut self, name: &str) -> Result<Snapshot, String> {
        let stores = self.server.vm().snapshot_stores(name)?;
        Ok(Snapshot {
            time: self.time(),
            server: copy(&self.server.dom()),
            clients: self
                .clients
                .iter()
                .map(|client| (client.player, copy(&client.sim.dom())))
                .collect(),
            stores,
        })
    }

    /// Puts the session back to `snapshot` (taken as `name`), see the
    /// module doc for what that covers. Refused while players are joining
    /// or when the players aren't the ones it was taken with: a client
    /// can't be made or dropped from here.
    pub fn restore(&mut self, name: &str, snapshot: &Snapshot) -> Result<Restored, String> {
        if self.joining() || self.clients.iter().any(|client| !client.loaded) {
            return Err("players are still joining; restore once they're in".to_owned());
        }
        let players: Vec<Ref> = self.clients.iter().map(|client| client.player).collect();
        let kept: Vec<Ref> = snapshot.clients.iter().map(|(player, _)| *player).collect();
        if players != kept {
            return Err(format!(
                "the players changed since the snapshot ({} then, {} now): a restore \
                 needs the same players in the game",
                kept.len(),
                players.len()
            ));
        }
        let server_edits = lay(&mut self.server.dom_mut(), &snapshot.server);
        let mut client_edits = 0;
        for (client, (_, dom)) in self.clients.iter_mut().zip(&snapshot.clients) {
            client_edits += lay(&mut client.sim.dom_mut(), dom);
            client.down.drop_in_flight();
            client.up.drop_in_flight();
            client.carry_down.clear();
            client.carry_up.clear();
        }
        let now = self.time();
        let stores =
            self.server
                .vm()
                .restore_stores(name, &snapshot.stores, now - snapshot.time)?;
        Ok(Restored {
            taken: snapshot.time,
            now,
            server_edits,
            client_edits,
            stores,
        })
    }

    /// Drops the MemoryStore copy the server's VM keeps for `name`.
    pub fn forget_snapshot(&mut self, name: &str) -> Result<(), String> {
        self.server.vm().forget_stores(name)
    }
}
