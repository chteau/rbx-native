//! The shop in one room: what its scripts want sold, what its players' apps
//! show for it, and who has which pass.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rbx_lua::server::PurchasePrompt;
use rbx_player::shop::products::{Item, Side};
use rbx_player::shop::wire::{ToApp, ToServer};
use rbx_sim::{GuestId, Session};

use super::{lock, now, Done, Job, Refusal, Shop, Shown};

/// Between two looks at what everybody has.
const LOOK: Duration = Duration::from_secs(5);
/// After an app listed what the store says its player has, what isn't in the
/// list goes. By then the proofs of what is new in it were looked at, so a
/// subscription that was paid again is never gone for a moment.
const SETTLE: Duration = Duration::from_secs(20);
/// Proofs one player may show in [`WINDOW`]: far more than anybody buys, and
/// few enough that Google isn't asked for nothing all day.
const MOST: usize = 60;
const WINDOW: Duration = Duration::from_secs(60);

/// What a purchase is called here. The stores' own ids are nobody else's;
/// the made-up store counts from one on every phone.
pub fn key(side: Side, user: i64, id: &str) -> String {
    match side {
        Side::Test => format!("test-{user}-{id}"),
        Side::Apple | Side::Google => id.to_owned(),
    }
}

struct Customer {
    guest: GuestId,
    /// The passes and subscriptions the scripts and the app were told of.
    told: BTreeMap<String, bool>,
    shown: VecDeque<Instant>,
    /// What the store lists, and since when.
    lists: HashMap<Side, (Instant, HashSet<String>)>,
}

/// A receipt the game's scripts have now.
struct Giving {
    shown: Shown,
    asked: bool,
    /// When its player left. The script may give it all the same.
    left: Option<Instant>,
}

pub struct Till {
    shop: Option<Arc<Shop>>,
    room: u32,
    back: Sender<Done>,
    done: Receiver<Done>,
    customers: HashMap<i64, Customer>,
    /// Purchases somebody was just asked about, and who.
    asked: HashMap<String, i64>,
    giving: HashMap<String, Giving>,
    /// Kept for a player whose receipt another room still has.
    waiting: Vec<(Instant, Shown)>,
    version: u64,
    looked: Instant,
}

impl Till {
    pub fn new(shop: Option<Arc<Shop>>, room: u32) -> Till {
        let (back, done) = mpsc::channel();
        Till {
            shop,
            room,
            back,
            done,
            customers: HashMap::new(),
            asked: HashMap::new(),
            giving: HashMap::new(),
            waiting: Vec::new(),
            version: 0,
            looked: Instant::now(),
        }
    }

    /// One step of the shop, with who is in the room. Gives what is worth a
    /// line in the log.
    pub fn step(&mut self, session: &mut Session, players: &[(GuestId, i64)]) -> Vec<String> {
        let prompts = session.take_prompts();
        let said = session.take_shop();
        let Some(shop) = self.shop.clone() else {
            // Nothing can be bought here, and a script waits for the answer.
            for prompt in prompts {
                session.purchase_finished(&prompt, false);
            }
            return Vec::new();
        };
        let mut lines = Vec::new();
        self.who_is_here(&shop, players);
        for prompt in prompts {
            self.prompt(&shop, session, &prompt);
        }
        for (guest, said) in said {
            let Some(&(_, user)) = players.iter().find(|(id, _)| *id == guest) else {
                continue;
            };
            if let Some(said) = ToServer::read(&said) {
                self.hear(&shop, session, guest, user, said);
            }
        }
        for id in session.take_granted() {
            // The disk first: only then is anybody told.
            if let Some(giving) = self.giving.get(&id) {
                shop.give_job(Job::Keep(giving.shown.clone(), self.back.clone()));
            }
        }
        while let Ok(done) = self.done.try_recv() {
            self.done(&shop, session, done, &mut lines);
        }
        self.look(&shop, session);
        lines
    }

    /// The room closes: what it was giving is another's to give.
    pub fn close(&mut self) {
        if let Some(shop) = &self.shop {
            for id in self.giving.keys() {
                shop.let_go(id);
            }
        }
    }

    fn who_is_here(&mut self, shop: &Shop, players: &[(GuestId, i64)]) {
        let here: HashMap<i64, GuestId> = players.iter().map(|(id, user)| (*user, *id)).collect();
        // Somebody back from another window is a new guest: their app knows
        // nothing yet.
        self.customers
            .retain(|user, customer| here.get(user) == Some(&customer.guest));
        self.asked.retain(|_, user| here.contains_key(user));
        self.giving.retain(|id, giving| {
            if here.contains_key(&giving.shown.user) {
                giving.left = None;
                return true;
            }
            shop.let_go(id);
            let left = giving.left.get_or_insert_with(Instant::now);
            left.elapsed() < super::LET_GO
        });
        self.waiting
            .retain(|(_, shown)| here.contains_key(&shown.user));
        for (user, guest) in here {
            self.customers.entry(user).or_insert_with(|| {
                shop.refresh(user);
                // They are looked at in this very step.
                self.version = 0;
                Customer {
                    guest,
                    told: BTreeMap::new(),
                    shown: VecDeque::new(),
                    lists: HashMap::new(),
                }
            });
        }
    }

    /// A script of the server's wants a player asked: their app does it, if
    /// the thing is sold at all.
    fn prompt(&mut self, shop: &Shop, session: &mut Session, prompt: &PurchasePrompt) {
        let item = Item::of(prompt).filter(|item| shop.desk.products.find(item).is_some());
        let mut guests = session.guests();
        let guest = guests.find(|(_, player, _)| *player == prompt.player);
        let guest = guest.map(|(id, ..)| id);
        drop(guests);
        match (item, guest) {
            (Some(item), Some(guest)) => session.tell_shop(guest, ToApp::Prompt(item).write()),
            _ => session.purchase_finished(prompt, false),
        }
    }

    fn hear(
        &mut self,
        shop: &Shop,
        session: &mut Session,
        guest: GuestId,
        user: i64,
        said: ToServer,
    ) {
        match said {
            ToServer::Closed(item) => {
                if let Some(player) = session.guest_player(guest) {
                    session.purchase_finished(&item.prompt(player), false);
                }
            }
            ToServer::Has { side, ids } => {
                let ids = ids.iter().map(|id| key(side, user, id)).collect();
                if let Some(customer) = self.customers.get_mut(&user) {
                    customer.lists.insert(side, (Instant::now(), ids));
                }
            }
            ToServer::Proof {
                side,
                product,
                id,
                proof,
                asked,
            } => {
                let refuse = |session: &mut Session, why: Refusal| {
                    let (why, again) = (why.why, why.again);
                    let id = id.clone();
                    session.tell_shop(guest, ToApp::Refused { id, why, again }.write());
                };
                if !self.may_show(user) {
                    return refuse(session, Refusal::later("that is a lot at once"));
                }
                // What it is comes from the game's own list, never the app.
                let Some(found) = shop.desk.products.called(side, &product) else {
                    return refuse(session, Refusal::wrong("this game doesn't sell it"));
                };
                let shown = Shown {
                    user,
                    side,
                    product: found.clone(),
                    called: product,
                    id: key(side, user, &id),
                    said: id,
                    proof,
                };
                if asked {
                    self.asked.insert(shown.id.clone(), user);
                }
                if !self.giving.contains_key(&shown.id) {
                    shop.give_job(Job::Look(shown, self.back.clone()));
                }
            }
        }
    }

    fn may_show(&mut self, user: i64) -> bool {
        let Some(customer) = self.customers.get_mut(&user) else {
            return false;
        };
        let shown = &mut customer.shown;
        while shown.front().is_some_and(|at| at.elapsed() >= WINDOW) {
            shown.pop_front();
        }
        if shown.len() >= MOST {
            return false;
        }
        shown.push_back(Instant::now());
        true
    }

    fn done(&mut self, shop: &Shop, session: &mut Session, done: Done, lines: &mut Vec<String>) {
        match done {
            Done::Right(shown) => self.give(shop, session, shown),
            Done::Kept(shown) => {
                let asked = self.asked.remove(&shown.id).is_some();
                let was = self.giving.remove(&shown.id);
                shop.given(&shown.id);
                // One that was there before is no news.
                if was.is_some() || asked {
                    lines.push(format!(
                        "player {} bought {} ({})",
                        shown.user,
                        shown.product.item.key(),
                        shown.id
                    ));
                }
                let Some(customer) = self.customers.get(&shown.user) else {
                    return;
                };
                let guest = customer.guest;
                // Its script finds the pass there when it hears.
                self.version = 0;
                self.look(shop, session);
                if asked || was.is_some_and(|giving| giving.asked) {
                    if let Some(player) = session.guest_player(guest) {
                        let prompt = shown.product.item.prompt(player);
                        session.purchase_finished(&prompt, true);
                    }
                }
                session.tell_shop(guest, ToApp::Given(shown.said).write());
            }
            Done::Refused(shown, refusal) => {
                let asked = self.asked.contains_key(&shown.id);
                lines.push(format!(
                    "didn't give player {} {}: {}",
                    shown.user,
                    shown.product.item.key(),
                    refusal.why
                ));
                // It was given and couldn't be written down: once more, the
                // mark in the game's save sees to it that it is only once.
                if let Some(giving) = self.giving.get(&shown.id) {
                    let shown = giving.shown.clone();
                    self.waiting.push((Instant::now(), shown));
                    return;
                }
                let Some(customer) = self.customers.get(&shown.user) else {
                    return;
                };
                let guest = customer.guest;
                if asked && !refusal.again {
                    self.asked.remove(&shown.id);
                    if let Some(player) = session.guest_player(guest) {
                        let prompt = shown.product.item.prompt(player);
                        session.purchase_finished(&prompt, false);
                    }
                }
                let refused = ToApp::Refused {
                    id: shown.said,
                    why: refusal.why,
                    again: refusal.again,
                };
                session.tell_shop(guest, refused.write());
            }
        }
    }

    /// Hands a receipt to the game's scripts.
    fn give(&mut self, shop: &Shop, session: &mut Session, shown: Shown) {
        let Item::Product(product) = shown.product.item else {
            return;
        };
        if !self.customers.contains_key(&shown.user) || self.giving.contains_key(&shown.id) {
            return;
        }
        if !shop.take(&shown.id, self.room) {
            return self.waiting.push((Instant::now(), shown));
        }
        session.shop_receipt(shown.user, product, &shown.id);
        let giving = Giving {
            asked: self.asked.remove(&shown.id).is_some(),
            left: None,
            shown,
        };
        self.giving.insert(giving.shown.id.clone(), giving);
    }

    /// Tells everybody here what they have, where that changed.
    fn look(&mut self, shop: &Shop, session: &mut Session) {
        let due = self.looked.elapsed() >= LOOK;
        if due {
            self.looked = Instant::now();
            self.tidy(shop, session);
        }
        let ledger = lock(&shop.desk.ledger);
        if !due && ledger.version == self.version {
            return;
        }
        self.version = ledger.version;
        for (&user, customer) in &mut self.customers {
            let mut news = Vec::new();
            for (item, on) in ledger.owned(user, &shop.desk.products, now()) {
                let before = customer.told.insert(item.key(), on);
                if before != Some(on) {
                    session.shop_owned(user, &item.key(), on);
                    news.push((item, on));
                }
            }
            if !news.is_empty() {
                session.tell_shop(customer.guest, ToApp::Owned(news).write());
            }
        }
    }

    /// What is only looked at every few seconds.
    fn tidy(&mut self, shop: &Shop, session: &mut Session) {
        for (&user, customer) in &mut self.customers {
            shop.refresh(user);
            customer.lists.retain(|side, (since, ids)| {
                if since.elapsed() < SETTLE {
                    return true;
                }
                // Tried again when the app lists them next.
                let _ = lock(&shop.desk.ledger).only(user, *side, ids);
                false
            });
        }
        for (since, shown) in std::mem::take(&mut self.waiting) {
            if since.elapsed() < LOOK {
                self.waiting.push((since, shown));
            } else if self.giving.contains_key(&shown.id) {
                shop.give_job(Job::Keep(shown, self.back.clone()));
            } else {
                self.give(shop, session, shown);
            }
        }
    }
}
