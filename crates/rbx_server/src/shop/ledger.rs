//! Who has what: every purchase this server gave, in a file beside the
//! DataStores. A receipt in it is never given again, and a pass or a
//! subscription is one player's at a time, whoever's app showed the store's
//! proof last: a new phone brings a new player, and "Restore purchases" is
//! how theirs come along.

use std::collections::{BTreeMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use rbx_player::shop::journal::write_whole;
use rbx_player::shop::products::{Item, Products, Side};
use serde::{Deserialize, Serialize};

/// A subscription is over this much later than the store said: it takes the
/// store a moment to say it was paid again.
const GRACE: u64 = 600;
/// How long a store's word on a pass or a subscription is taken for.
pub const FRESH: u64 = 86_400;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
    pub user: i64,
    /// [`Item::key`].
    pub item: String,
    side: String,
    /// What the store calls it.
    pub product: String,
    /// To ask Google about it again. Empty once there is nothing to ask.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub proof: String,
    /// A subscription's end, in Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
    /// When the store last confirmed it.
    pub checked: u64,
    /// The store knows the player got it.
    pub told: bool,
}

impl Held {
    pub fn new(user: i64, item: &Item, side: Side, product: &str, proof: &str) -> Held {
        Held {
            user,
            item: item.key(),
            side: side.name().to_owned(),
            product: product.to_owned(),
            proof: match side {
                Side::Google => proof.to_owned(),
                // Apple's proof is checked once and says it all.
                Side::Apple | Side::Test => String::new(),
            },
            until: None,
            checked: 0,
            told: side != Side::Google,
        }
    }

    pub fn is_at(&self, side: Side) -> bool {
        self.side == side.name()
    }

    /// A developer product: given once, and nothing to look after since.
    fn is_receipt(&self) -> bool {
        matches!(Item::parse(&self.item), Some(Item::Product(_)))
    }

    /// Time to ask Google whether it still is what it was.
    fn is_stale(&self, now: u64) -> bool {
        self.is_at(Side::Google)
            && !self.is_receipt()
            && (now >= self.checked + FRESH || self.until.is_some_and(|until| now >= until))
    }
}

#[derive(Debug, Default)]
pub struct Ledger {
    file: PathBuf,
    held: BTreeMap<String, Held>,
    /// Goes up whenever somebody has more or less than before.
    pub version: u64,
}

impl Ledger {
    /// A file that can't be read is no reason to start with nothing: what it
    /// says was given would be given again.
    pub fn open(file: &Path) -> Result<Ledger, String> {
        let held = match std::fs::read(file) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|why| why.to_string())?,
            Err(why) if why.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
            Err(why) => return Err(why.to_string()),
        };
        Ok(Ledger {
            file: file.to_owned(),
            held,
            version: 1,
        })
    }

    pub fn find(&self, id: &str) -> Option<&Held> {
        self.held.get(id)
    }

    /// Writes down that `held.user` has the purchase `id`, on the disk when
    /// this returns.
    pub fn hold(&mut self, id: &str, held: Held) -> io::Result<()> {
        self.change(|all| {
            all.insert(id.to_owned(), held);
        })
    }

    /// The store said the player hasn't got it any more.
    pub fn lose(&mut self, id: &str) -> io::Result<()> {
        self.change(|all| {
            all.remove(id);
        })
    }

    pub fn told(&mut self, id: &str) -> io::Result<()> {
        self.change(|all| {
            if let Some(held) = all.get_mut(id) {
                held.told = true;
                if held.is_receipt() {
                    held.proof.clear();
                }
            }
        })
    }

    /// `ids` are all the passes and subscriptions `user` has at `side`:
    /// others they had are gone.
    pub fn only(&mut self, user: i64, side: Side, ids: &HashSet<String>) -> io::Result<()> {
        let gone = |id: &String, held: &Held| {
            held.user == user && held.is_at(side) && !held.is_receipt() && !ids.contains(id)
        };
        if !self.held.iter().any(|(id, held)| gone(id, held)) {
            return Ok(());
        }
        self.change(|all| all.retain(|id, held| !gone(id, held)))
    }

    /// As it was, when it can't be written: then the store isn't told either
    /// and everything is tried again.
    fn change(&mut self, with: impl FnOnce(&mut BTreeMap<String, Held>)) -> io::Result<()> {
        let mut next = self.held.clone();
        with(&mut next);
        if next == self.held {
            return Ok(());
        }
        write_whole(&self.file, &serde_json::to_vec(&next)?)?;
        self.held = next;
        self.version += 1;
        Ok(())
    }

    /// Whether `user` has each of the passes and subscriptions there are.
    pub fn owned(&self, user: i64, products: &Products, now: u64) -> Vec<(Item, bool)> {
        let lasts = |held: &Held| held.until.is_none_or(|until| now < until + GRACE);
        let theirs = self.held.values();
        let theirs: HashSet<&str> = theirs
            .filter(|held| held.user == user && lasts(held))
            .map(|held| held.item.as_str())
            .collect();
        products
            .iter()
            .filter(|product| !matches!(product.item, Item::Product(_)))
            .map(|product| {
                let on = theirs.contains(product.item.key().as_str());
                (product.item.clone(), on)
            })
            .collect()
    }

    /// Purchases of `user` to ask Google about again.
    pub fn stale(&self, user: i64, now: u64) -> Vec<String> {
        let theirs = self.held.iter();
        let theirs = theirs.filter(|(_, held)| held.user == user && held.is_stale(now));
        theirs.map(|(id, _)| id.clone()).collect()
    }

    /// Purchases Google still has to hear about.
    pub fn untold(&self) -> Vec<String> {
        let all = self.held.iter().filter(|(_, held)| !held.told);
        all.map(|(id, _)| id.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "
        [[product]]
        product = 1
        google = \"coins\"
        [[product]]
        game_pass = 2
        google = \"pass\"
        [[product]]
        subscription = \"EXP-3\"
        google = \"club\"
    ";

    fn held(user: i64, item: Item) -> Held {
        Held::new(user, &item, Side::Google, "x", "token")
    }

    #[test]
    fn it_is_one_players_at_a_time_and_survives_a_restart() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("purchases.json");
        let products = Products::read(LIST).unwrap();
        let has = |ledger: &Ledger, user, now| -> Vec<bool> {
            let owned = ledger.owned(user, &products, now);
            owned.into_iter().map(|(_, on)| on).collect()
        };
        let mut ledger = Ledger::open(&file).unwrap();
        ledger.hold("a", held(7, Item::GamePass(2))).unwrap();
        let mut club = held(7, Item::Subscription("EXP-3".into()));
        club.until = Some(1000);
        ledger.hold("b", club).unwrap();
        assert_eq!(has(&ledger, 7, 900), [true, true]);
        assert_eq!(has(&ledger, 7, 1000 + GRACE), [true, false]);

        // A new phone, a new player.
        ledger.hold("a", held(8, Item::GamePass(2))).unwrap();
        let ledger = Ledger::open(&file).unwrap();
        assert_eq!(has(&ledger, 7, 900), [false, true]);
        assert_eq!(has(&ledger, 8, 900), [true, false]);
        assert_eq!(ledger.untold(), ["a", "b"]);

        std::fs::write(&file, "{\"a\":").unwrap();
        assert!(Ledger::open(&file).is_err());
    }

    #[test]
    fn what_the_store_no_longer_lists_is_gone_but_receipts_stay() {
        let folder = tempfile::tempdir().unwrap();
        let mut ledger = Ledger::open(&folder.path().join("purchases.json")).unwrap();
        ledger.hold("coins", held(7, Item::Product(1))).unwrap();
        ledger.hold("pass", held(7, Item::GamePass(2))).unwrap();
        ledger.hold("other", held(8, Item::GamePass(2))).unwrap();
        assert_eq!(ledger.stale(7, FRESH), ["pass"]);
        ledger.told("coins").unwrap();
        let version = ledger.version;
        ledger.only(7, Side::Apple, &HashSet::new()).unwrap();
        assert_eq!(ledger.version, version);
        ledger.only(7, Side::Google, &HashSet::new()).unwrap();
        assert!(ledger.find("pass").is_none());
        assert!(ledger.find("coins").is_some_and(|held| held.told));
        assert!(ledger.find("other").is_some());
    }
}
