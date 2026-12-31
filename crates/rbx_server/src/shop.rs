//! Purchases in a game played on this server. The player pays their phone's
//! store; their app brings the store's proof, and the server gives what was
//! bought only after it looked at that proof itself. Nothing an app says is
//! believed without one.
//!
//! [`Shop`] is the server's: who has what ([`ledger`]), and a few threads
//! that ask the stores, so no room ever waits. [`till::Till`] is one room's.

mod apple;
mod certificate;
mod google;
mod ledger;
pub mod till;

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rbx_lua::server::{settle_stores, Goods, ShopFront};
use rbx_player::shop::products::{Item, Kind, Product, Products, Side};
use rbx_player::shop::Shop as Sold;

use crate::config;
use crate::log::Log;
use apple::Apple;
use google::Google;
use ledger::{Held, Ledger};

const NO_TESTS: &str =
    "it is a test purchase. With sandbox = true under [shop] in server.toml the server takes them";

/// Threads that look at proofs.
const CLERKS: usize = 4;
/// Between two tries to tell Google about what it hasn't heard of.
const TELL_AGAIN: Duration = Duration::from_secs(600);
/// A receipt a room gave up on, because its player left, is another room's
/// to give after this long: its script may still be busy with it.
const LET_GO: Duration = Duration::from_secs(60);

/// What a store's proof comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proven {
    /// The purchase's own id: the app may have said another.
    pub id: String,
    /// A subscription's end, in Unix seconds.
    pub until: Option<u64>,
    /// Used up: somebody was given it already.
    pub used: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub why: String,
    /// It may be right a little later.
    pub again: bool,
}

impl Refusal {
    fn wrong(why: &str) -> Refusal {
        Refusal {
            why: why.to_owned(),
            again: false,
        }
    }

    fn later(why: &str) -> Refusal {
        Refusal {
            why: why.to_owned(),
            again: true,
        }
    }
}

/// A proof to look at, for `user`.
#[derive(Debug, Clone)]
pub struct Shown {
    pub user: i64,
    pub side: Side,
    pub product: Product,
    /// What the store calls it.
    pub called: String,
    /// See [`till::key`].
    pub id: String,
    /// What the app calls the purchase.
    pub said: String,
    pub proof: String,
}

/// What came of it, for the room that asked.
#[derive(Debug)]
pub enum Done {
    /// The proof is right: the receipt can go to the game's scripts.
    Right(Shown),
    /// The player has it and the disk says so.
    Kept(Shown),
    Refused(Shown, Refusal),
}

enum Job {
    /// Look at a proof; a pass or a subscription is held right away.
    Look(Shown, Sender<Done>),
    /// The game's scripts gave it: have everything on the disk.
    Keep(Shown, Sender<Done>),
    /// Tell Google the player has it.
    Tell(String),
    /// Ask Google whether it still is what it was.
    Again(String),
}

/// What the clerks work with.
struct Desk {
    products: Products,
    apple: Apple,
    google: Option<Google>,
    test: bool,
    ledger: Mutex<Ledger>,
    log: Arc<Log>,
    /// Being asked about again.
    asking: Mutex<HashSet<String>>,
}

pub struct Shop {
    desk: Arc<Desk>,
    front: Arc<ShopFront>,
    jobs: Sender<Job>,
    /// Receipts in the hands of a room's scripts, and since when that room
    /// has let go of them.
    giving: Mutex<HashMap<String, (u32, Option<Instant>)>>,
    told: Mutex<Instant>,
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What is wrong with what the shop needs, before the server starts.
pub fn check(config: &config::Shop, folder: &Path, saves: &Path) -> Vec<String> {
    let account = config.google_account.as_deref();
    let google = account.map(|file| Google::new(&folder.join(file), String::new(), false));
    let ledger = open_ledger(saves);
    (google.and_then(Result::err).into_iter())
        .chain(ledger.err())
        .collect()
}

fn open_ledger(saves: &Path) -> Result<Ledger, String> {
    let file = saves.join("purchases.json");
    Ledger::open(&file).map_err(|why| {
        format!(
            "{} can't be read ({why}). Put a backup in its place: without it, purchases could \
             be given twice",
            file.display()
        )
    })
}

pub fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

impl Shop {
    /// The shop of a game that sells `sold`, or `None` when it sells
    /// nothing. `app` is what the stores know the app by.
    pub fn open(
        sold: &Sold,
        app: &str,
        config: &config::Shop,
        folder: &Path,
        saves: &Path,
        log: &Arc<Log>,
    ) -> Result<Option<Shop>, String> {
        if sold.products.is_empty() {
            return Ok(None);
        }
        let products = sold.products.clone();
        let app = config.app_id.as_deref().unwrap_or(app);
        let google = match &config.google_account {
            Some(file) => Some(Google::new(
                &folder.join(file),
                app.to_owned(),
                config.sandbox,
            )?),
            None => None,
        };
        if google.is_none() && products.sold_at(Side::Google) {
            log.say(
                "server",
                "nothing can be bought on Android: google_account is missing in server.toml, \
                 docs/shop-and-ads.md says how to get one",
            );
        }
        if config.test_store {
            log.say(
                "server",
                "test_store is on: anybody gets everything for free",
            );
        }
        let ledger = open_ledger(saves)?;
        let front = Arc::new(ShopFront::default());
        let goods = products.iter().map(|product| {
            let goods = Goods {
                name: product.name.clone(),
                price: product.price.clone(),
                ..Goods::default()
            };
            (product.item.key(), goods)
        });
        front.show(goods.collect(), true);
        let desk = Arc::new(Desk {
            products,
            apple: Apple::new(app.to_owned(), config.sandbox),
            google,
            test: config.test_store,
            ledger: Mutex::new(ledger),
            log: Arc::clone(log),
            asking: Mutex::default(),
        });
        let (jobs, given) = mpsc::channel();
        let given = Arc::new(Mutex::new(given));
        for _ in 0..CLERKS {
            let (desk, given) = (Arc::clone(&desk), Arc::clone(&given));
            std::thread::Builder::new()
                .name("shop".to_owned())
                .spawn(move || desk.work(&given))
                .map_err(|why| why.to_string())?;
        }
        let shop = Shop {
            desk,
            front,
            jobs,
            giving: Mutex::default(),
            told: Mutex::new(Instant::now()),
        };
        shop.tell_all();
        Ok(Some(shop))
    }

    pub fn front(&self) -> Arc<ShopFront> {
        Arc::clone(&self.front)
    }

    fn give_job(&self, job: Job) {
        // The clerks are there as long as this is.
        let _ = self.jobs.send(job);
    }

    fn tell_all(&self) {
        let untold = lock(&self.desk.ledger).untold();
        for id in untold {
            self.give_job(Job::Tell(id));
        }
    }

    /// Now and then, from the server's own thread.
    pub fn tend(&self) {
        let mut told = lock(&self.told);
        if told.elapsed() >= TELL_AGAIN {
            *told = Instant::now();
            self.tell_all();
        }
    }

    /// `room` wants to give the receipt `id`. `false` while another one is
    /// at it.
    fn take(&self, id: &str, room: u32) -> bool {
        let mut giving = lock(&self.giving);
        let free = giving.get(id).is_none_or(|(by, since)| {
            *by == room || since.is_some_and(|since| since.elapsed() >= LET_GO)
        });
        if free {
            giving.insert(id.to_owned(), (room, None));
        }
        free
    }

    fn let_go(&self, id: &str) {
        if let Some((_, since)) = lock(&self.giving).get_mut(id) {
            since.get_or_insert_with(Instant::now);
        }
    }

    fn given(&self, id: &str) {
        lock(&self.giving).remove(id);
    }

    /// Asks Google again about what `user` has, where that's due.
    fn refresh(&self, user: i64) {
        let stale = lock(&self.desk.ledger).stale(user, now());
        for id in stale {
            let new = lock(&self.desk.asking).insert(id.clone());
            if new {
                self.give_job(Job::Again(id));
            }
        }
    }
}

impl Desk {
    fn work(&self, jobs: &Mutex<Receiver<Job>>) {
        loop {
            // One waits for the next job, the others for that one to go.
            let job = lock(jobs).recv();
            let Ok(job) = job else { return };
            match job {
                Job::Look(shown, back) => {
                    let done = match self.look(&shown) {
                        Ok(true) => Done::Kept(shown),
                        Ok(false) => Done::Right(shown),
                        Err(refusal) => Done::Refused(shown, refusal),
                    };
                    let tell = matches!(&done, Done::Kept(_)).then(|| id_of(&done));
                    let _ = back.send(done);
                    if let Some(id) = tell {
                        self.tell(&id);
                    }
                }
                Job::Keep(shown, back) => {
                    let id = shown.id.clone();
                    let done = match self.keep(&shown) {
                        Ok(()) => Done::Kept(shown),
                        Err(why) => {
                            let why = format!("the server can't write it down: {why}");
                            self.log.say("shop", &why);
                            Done::Refused(shown, Refusal::later(&why))
                        }
                    };
                    let kept = matches!(done, Done::Kept(_));
                    let _ = back.send(done);
                    if kept {
                        self.tell(&id);
                    }
                }
                Job::Tell(id) => self.tell(&id),
                Job::Again(id) => {
                    self.again(&id);
                    lock(&self.asking).remove(&id);
                }
            }
        }
    }

    fn check(&self, shown: &Shown) -> Result<Proven, Refusal> {
        let (proof, called, kind) = (&shown.proof, &shown.called, shown.product.kind);
        match (shown.side, &self.google) {
            (Side::Apple, _) => self.apple.check(proof, called, kind, now()),
            (Side::Google, Some(google)) => google.check(proof, called, kind, now()),
            (Side::Google, None) => Err(Refusal::later("this server can't ask Google")),
            (Side::Test, _) if self.test => Ok(Proven {
                id: shown.id.clone(),
                until: None,
                used: false,
            }),
            (Side::Test, _) => Err(Refusal::wrong("this server takes no made-up purchases")),
        }
    }

    /// Whether the player has what the proof is for already, or `false` when
    /// the game's scripts have to give it.
    fn look(&self, shown: &Shown) -> Result<bool, Refusal> {
        let receipt = matches!(shown.product.item, Item::Product(_));
        let before = lock(&self.ledger).find(&shown.id).cloned();
        if let Some(held) = &before {
            let theirs = held.user == shown.user && held.item == shown.product.item.key();
            // Only this player could know it, as long as it takes a proof
            // to be told so for the first time.
            if receipt && theirs {
                return Ok(true);
            }
            if receipt {
                return Err(Refusal::wrong("another player was given it"));
            }
            let fresh = now() < held.checked + ledger::FRESH
                && held.until.is_none_or(|until| now() < until);
            if theirs && fresh && held.proof == shown.proof && !held.proof.is_empty() {
                return Ok(true);
            }
        }
        let proven = self.check(shown)?;
        if proven.id != shown.id {
            return Err(Refusal::wrong("it isn't the purchase it says it is"));
        }
        if receipt {
            return match proven.used {
                true => Err(Refusal::wrong("it was used up before")),
                false => Ok(false),
            };
        }
        let mut held = held(shown);
        held.until = proven.until;
        held.told |= before.is_some_and(|before| before.told);
        let kept = lock(&self.ledger).hold(&shown.id, held);
        kept.map_err(|why| {
            let why = format!("the server can't write it down: {why}");
            self.log.say("shop", &why);
            Refusal::later(&why)
        })?;
        Ok(true)
    }

    /// The game gave it. Its own save comes first: that has the mark that
    /// keeps the receipt from being given again.
    fn keep(&self, shown: &Shown) -> std::io::Result<()> {
        settle_stores()?;
        lock(&self.ledger).hold(&shown.id, held(shown))
    }

    fn tell(&self, id: &str) {
        let held = lock(&self.ledger).find(id).cloned();
        let Some(held) = held.filter(|held| !held.told) else {
            return;
        };
        let (Some(google), Some(kind)) = (&self.google, self.kind(&held)) else {
            return;
        };
        match google.tell(&held.proof, &held.product, kind, now()) {
            // One it doesn't know any more it can't hear about either.
            Ok(()) | Err(Refusal { again: false, .. }) => {
                if let Err(why) = lock(&self.ledger).told(id) {
                    self.log.say("shop", &format!("purchases.json: {why}"));
                }
            }
            Err(why) => {
                let line = format!("couldn't tell Google about a purchase: {}", why.why);
                self.log.say("shop", &line);
            }
        }
    }

    fn again(&self, id: &str) {
        let held = lock(&self.ledger).find(id).cloned();
        let (Some(mut held), Some(google)) = (held, &self.google) else {
            return;
        };
        let Some(kind) = self.kind(&held) else { return };
        let written = match google.check(&held.proof, &held.product, kind, now()) {
            Ok(proven) => {
                held.until = proven.until;
                held.checked = now();
                lock(&self.ledger).hold(id, held)
            }
            Err(Refusal { again: false, .. }) => lock(&self.ledger).lose(id),
            // Theirs until Google says otherwise.
            Err(_) => Ok(()),
        };
        if let Err(why) = written {
            self.log.say("shop", &format!("purchases.json: {why}"));
        }
    }

    fn kind(&self, held: &Held) -> Option<Kind> {
        let product = self.products.find(&Item::parse(&held.item)?)?;
        Some(product.kind)
    }
}

fn held(shown: &Shown) -> Held {
    let item = &shown.product.item;
    let mut held = Held::new(shown.user, item, shown.side, &shown.called, &shown.proof);
    held.checked = now();
    held
}

fn id_of(done: &Done) -> String {
    let (Done::Right(shown) | Done::Kept(shown) | Done::Refused(shown, _)) = done;
    shown.id.clone()
}

/// Days since 1970 of a date.
fn days(year: i64, month: i64, day: i64) -> i64 {
    // Years that start in March have the leap day at their end.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// `2026-10-15T01:23:45.678Z` in Unix seconds, as Google writes times.
fn stamp(text: &str) -> Option<u64> {
    let (date, time) = text.strip_suffix('Z')?.split_once('T')?;
    let time = time.split_once('.').map_or(time, |(whole, _)| whole);
    let three = |text: &str, by: char| -> Option<[i64; 3]> {
        let parts: Vec<i64> = text.split(by).map_while(|n| n.parse().ok()).collect();
        parts.try_into().ok()
    };
    let [year, month, day] = three(date, '-')?;
    let [hour, minute, second] = three(time, ':')?;
    let days = (1..=12).contains(&month).then(|| days(year, month, day))?;
    u64::try_from(days * 86_400 + hour * 3600 + minute * 60 + second).ok()
}

#[cfg(test)]
mod tests;
