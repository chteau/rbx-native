//! Between the store and the game. The counter asks for the money, writes
//! down what was paid, has the game give it, and tells the store once that
//! is saved: always in this order, and from wherever the last run stopped.

use std::collections::{HashMap, HashSet};
use std::io;
use std::sync::Arc;

use rbx_lua::server::{Goods, PurchasePrompt, ShopFront};
use serde_json::{json, Value};

use super::journal::{Journal, Stage};
use super::products::{Item, Kind, Products, Side};
use super::store::{Asked, News, Outcome, Purchase, Store};

/// Seconds before something the store had no answer to is asked again.
const AGAIN: f64 = 60.;
/// Seconds between two looks at what the player has: a subscription may end,
/// and a slow payment arrive.
const LOOK: f64 = 15. * 60.;

/// The game, as the counter has to do with it: the player's own, or the
/// server they are on.
pub trait Till {
    /// Whether a purchase only counts once this said so: it is checked
    /// somewhere else.
    fn checks(&self) -> bool;

    /// Has the game give `purchase`. [`Till::answers`] has its id when that
    /// is done.
    fn give(&mut self, item: &Item, purchase: &Purchase, asked: bool);

    /// The passes and subscriptions the player has, all of them: others they
    /// had, they have no more. Each comes back in [`Till::answers`].
    fn has(&mut self, products: &Products, all: &[(Item, Purchase)]);

    fn answers(&mut self) -> Vec<Answer>;

    /// Tells the script that asked how it ended.
    fn close(&mut self, prompt: &PurchasePrompt, bought: bool);

    /// Waits for the disk to have what the game saved.
    fn settle(&mut self) -> io::Result<()>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// The purchase with this id is the player's, for good.
    Given(String),
    Refused {
        id: String,
        why: String,
        again: bool,
    },
}

pub struct Counter {
    products: Products,
    store: Box<dyn Store>,
    journal: Journal,
    front: Arc<ShopFront>,
    listed: bool,
    list_at: f64,
    look_at: f64,
    /// The dialog that is open.
    open: Option<(PurchasePrompt, Item)>,
    /// Prompts to tell their scripts about, once there is a game to tell.
    closed: Vec<(PurchasePrompt, bool)>,
    /// Prompts whose purchase is being checked, by its id.
    checked: HashMap<String, PurchasePrompt>,
    /// Passes and subscriptions, as the store last said.
    kept: Option<Vec<(Item, Purchase)>>,
    /// The game in the till was told of them, or when to tell it again.
    kept_told: bool,
    kept_again: Option<f64>,
    /// Passes and subscriptions paid for just now, until they are given.
    fresh: Vec<(Item, Purchase)>,
    /// Receipts it was handed, and the ones to hand it again later.
    handed: HashSet<String>,
    later: HashMap<String, f64>,
    /// What the store has to be told is given, and when to say so (again).
    finishing: HashMap<String, (Purchase, Kind, f64)>,
    restoring: bool,
    /// Something to tell the player, and how many there were.
    notice: Option<String>,
    notices: u32,
}

impl Counter {
    pub fn new(
        products: Products,
        store: Box<dyn Store>,
        journal: Journal,
        front: Arc<ShopFront>,
    ) -> Counter {
        let mut counter = Counter {
            products,
            store,
            journal,
            front,
            listed: false,
            list_at: 0.,
            look_at: 0.,
            open: None,
            closed: Vec::new(),
            checked: HashMap::new(),
            kept: None,
            kept_told: false,
            kept_again: None,
            fresh: Vec::new(),
            handed: HashSet::new(),
            later: HashMap::new(),
            finishing: HashMap::new(),
            restoring: false,
            notice: None,
            notices: 0,
        };
        // Given before the last run ended, and nobody told the store.
        for entry in counter.journal.at(Stage::Given) {
            let finish = (entry.purchase.clone(), entry.kind, 0.);
            let id = entry.purchase.id.clone();
            counter.finishing.insert(id, finish);
        }
        counter
    }

    /// The player is in another game world now: it knows nothing yet.
    pub fn joined(&mut self) {
        self.handed.clear();
        self.later.clear();
        (self.kept_told, self.kept_again) = (false, None);
        // Whoever asked is gone with the world before.
        self.closed.clear();
        self.checked.clear();
        self.open = None;
        // Our interface is a new one too, and would say it over.
        self.notice = None;
    }

    /// The app is in front again: something may have been paid meanwhile.
    pub fn back(&mut self) {
        self.look_at = 0.;
    }

    /// A script wants the player asked. `false` when that can't be: it isn't
    /// sold here.
    pub fn asked(&mut self, prompt: PurchasePrompt) -> bool {
        let item = Item::of(&prompt);
        let side = self.store.side();
        let product = item.as_ref().and_then(|item| self.products.find(item));
        let Some(product) = product.filter(|product| {
            product.at(side).is_some()
                && (!self.listed || self.front.find(&product.item.key()).is_some())
        }) else {
            self.closed.push((prompt, false));
            return false;
        };
        // One window at a time, as on Roblox.
        if self.open.is_some() {
            self.closed.push((prompt, false));
            return true;
        }
        let item = product.item.clone();
        let has = |kept: &Vec<(Item, Purchase)>| kept.iter().any(|(kept, _)| *kept == item);
        if self.kept.as_ref().is_some_and(has) {
            self.say("You have this already");
            self.closed.push((prompt, false));
            return true;
        }
        self.store.buy(product);
        self.open = Some((prompt, item));
        true
    }

    /// The player wants what they bought before.
    pub fn restore(&mut self) {
        self.restoring = true;
        self.store.restore();
    }

    /// See [`Store::answer`].
    pub fn answer(&mut self, answer: &str) {
        self.store.answer(answer);
    }

    fn say(&mut self, text: &str) {
        self.notices += 1;
        self.notice = Some(text.to_owned());
    }

    /// What our interface shows of it.
    pub fn state(&self) -> Value {
        json!({
            "test": self.store.side() == Side::Test,
            "dialog": self.store.dialog(),
            "notice": self.notice.as_ref().map(|text| json!({
                "id": self.notices, "text": text,
            })),
        })
    }

    /// Goes on with everything there is to go on with. `now` is a clock in
    /// seconds that never goes back; `till` is there while the player is in
    /// a game that can give things.
    pub fn step(&mut self, now: f64, till: Option<&mut dyn Till>) {
        if !self.listed && now >= self.list_at {
            self.list_at = now + AGAIN;
            self.store.list(&self.products);
        }
        if now >= self.look_at {
            self.look_at = now + LOOK;
            self.store.look();
        }
        let checks = till.as_ref().is_some_and(|till| till.checks());
        for news in self.store.poll() {
            self.heard(news, now, checks);
        }
        if let Some(till) = till {
            self.serve(now, till);
        }
        self.finish(now);
    }

    fn heard(&mut self, news: News, now: f64, checks: bool) {
        match news {
            News::Listed(goods) => {
                let side = self.store.side();
                let named = |(id, goods): (String, Goods)| {
                    let product = self.products.called(side, &id)?;
                    Some((product.item.key(), goods))
                };
                self.front
                    .show(goods.into_iter().filter_map(named).collect(), true);
                self.listed = true;
            }
            News::Has(all) => self.has(all, now),
            News::Paid(purchase) => {
                self.paid(purchase, now);
            }
            News::Closed(outcome) => self.closed(outcome, now, checks),
            News::Finished(id) => {
                self.finishing.remove(&id);
                // Not written, it is only finished once more.
                let _ = self.journal.advance(&id, Stage::Finished);
            }
            News::Trouble(Asked::List, _) => {}
            News::Trouble(Asked::Look, _) => {
                self.look_at = self.look_at.min(now + AGAIN);
                if std::mem::take(&mut self.restoring) {
                    self.say("The store can\u{2019}t be reached. Try again later");
                }
            }
            // `finishing` still has it.
            News::Trouble(Asked::Finish, _) => {}
        }
    }

    fn has(&mut self, all: Vec<Purchase>, now: f64) {
        let mut kept = Vec::new();
        let mut count = 0;
        for purchase in all {
            if purchase.waiting {
                continue;
            }
            let side = self.store.side();
            let Some(product) = self.products.called(side, &purchase.product) else {
                continue;
            };
            count += 1;
            match product.item {
                Item::Product(_) => {
                    self.paid(purchase, now);
                }
                _ => kept.push((product.item.clone(), purchase)),
            }
        }
        // Said again only when it is news: a server checks each of them.
        let news = self.kept.as_ref() != Some(&kept);
        if news || self.restoring {
            self.kept = Some(kept);
            self.kept_told = false;
        }
        if std::mem::take(&mut self.restoring) {
            self.say(match count {
                0 => "There was nothing to restore",
                _ => "Your purchases are back",
            });
        }
    }

    /// Money came in for `purchase`. `false` when that couldn't be written
    /// down: then nothing happened yet, and the store will tell of it again.
    fn paid(&mut self, purchase: Purchase, now: f64) -> bool {
        let side = self.store.side();
        let Some(product) = self.products.called(side, &purchase.product) else {
            return false;
        };
        let (item, kind) = (product.item.clone(), product.kind);
        if !matches!(item, Item::Product(_)) {
            if let Some(kept) = &mut self.kept {
                kept.retain(|(_, had)| had.id != purchase.id);
                kept.push((item.clone(), purchase.clone()));
            }
            self.fresh.push((item, purchase));
            return true;
        }
        match self.journal.stage(&purchase.id) {
            Some(Stage::Bought) => true,
            // The store doesn't know, whatever was written.
            Some(Stage::Given | Stage::Finished) => {
                if !purchase.finished {
                    let id = purchase.id.clone();
                    self.finishing.entry(id).or_insert((purchase, kind, now));
                }
                true
            }
            None => {
                let written = self.journal.bought(&purchase, &item, kind);
                if written.is_err() {
                    self.look_at = self.look_at.min(now + AGAIN);
                    self.say(
                        "Your purchase couldn\u{2019}t be saved here yet. It isn\u{2019}t lost",
                    );
                }
                written.is_ok()
            }
        }
    }

    fn closed(&mut self, outcome: Outcome, now: f64, checks: bool) {
        let open = self.open.take();
        let bought = match outcome {
            Outcome::Paid(purchase) => {
                let id = purchase.id.clone();
                let written = self.paid(purchase, now);
                if let (true, true, Some((prompt, _))) = (written, checks, &open) {
                    // Its script hears once the server has looked at it.
                    self.checked.insert(id, prompt.clone());
                    return;
                }
                written
            }
            Outcome::Waiting => {
                self.say("Your payment is on its way. You get it as soon as it went through");
                false
            }
            Outcome::Cancelled => false,
            Outcome::Failed(why) => {
                eprintln!("the store said no: {why}");
                self.say("The purchase didn\u{2019}t work. You didn\u{2019}t pay anything");
                // It may be theirs already.
                self.look_at = self.look_at.min(now);
                false
            }
        };
        if let Some((prompt, _)) = open {
            self.closed.push((prompt, bought));
        }
    }

    /// Everything the game in the till has to hear, and what it answers.
    fn serve(&mut self, now: f64, till: &mut dyn Till) {
        for (prompt, bought) in self.closed.drain(..) {
            till.close(&prompt, bought);
        }
        let due = |id: &String| self.later.get(id).is_none_or(|at| now >= *at);
        let bought = self.journal.at(Stage::Bought);
        let bought = bought.map(|entry| (&entry.item, &entry.purchase));
        let fresh = self.fresh.iter().map(|(item, purchase)| (item, purchase));
        let give: Vec<(Item, Purchase)> = (bought.chain(fresh))
            .filter(|(_, purchase)| !self.handed.contains(&purchase.id) && due(&purchase.id))
            .map(|(item, purchase)| (item.clone(), purchase.clone()))
            .collect();
        for (item, purchase) in give {
            let asked = self.checked.contains_key(&purchase.id);
            till.give(&item, &purchase, asked);
            self.later.remove(&purchase.id);
            self.handed.insert(purchase.id);
        }
        if self.kept_again.is_some_and(|at| now >= at) {
            (self.kept_told, self.kept_again) = (false, None);
        }
        if let (Some(kept), false) = (&self.kept, self.kept_told) {
            till.has(&self.products, kept);
            self.kept_told = true;
        }
        let answers = till.answers();
        if answers.iter().any(|a| matches!(a, Answer::Given(_))) {
            if let Err(why) = till.settle() {
                // Still `Bought`: given again after a while, which the mark
                // in the game's save, if it got there, makes nothing of.
                eprintln!("the game's save can't be written: {why}");
                for answer in &answers {
                    if let Answer::Given(id) = answer {
                        self.handed.remove(id);
                        self.later.insert(id.clone(), now + AGAIN);
                    }
                }
                return;
            }
        }
        for answer in answers {
            self.answered(answer, now, till);
        }
    }

    fn answered(&mut self, answer: Answer, now: f64, till: &mut dyn Till) {
        match answer {
            Answer::Given(id) => {
                if let Some(prompt) = self.checked.remove(&id) {
                    till.close(&prompt, true);
                }
                let mut kept = self.fresh.iter().chain(self.kept.iter().flatten());
                let kept = kept.find(|(_, purchase)| purchase.id == id);
                let (purchase, kind) = match (self.journal.find(&id), kept) {
                    (Some(entry), _) => (entry.purchase.clone(), entry.kind),
                    (None, Some((item, purchase))) => {
                        let product = self.products.find(item);
                        let kind = product.map_or(Kind::Permanent, |product| product.kind);
                        (purchase.clone(), kind)
                    }
                    (None, None) => return,
                };
                self.fresh.retain(|(_, fresh)| fresh.id != id);
                let done = purchase.finished;
                let stage = if done { Stage::Finished } else { Stage::Given };
                if let Err(why) = self.journal.advance(&id, stage) {
                    eprintln!("the purchases can't be written: {why}");
                }
                if !done {
                    self.finishing.entry(id).or_insert((purchase, kind, now));
                }
            }
            Answer::Refused { id, why, again } => {
                eprintln!("a purchase wasn't given: {why}");
                if again {
                    let mut kept = self.kept.iter().flatten();
                    if kept.any(|(_, purchase)| purchase.id == id) {
                        self.kept_again = Some(now + AGAIN);
                    }
                    self.handed.remove(&id);
                    self.later.insert(id, now + AGAIN);
                    return;
                }
                if let Some(prompt) = self.checked.remove(&id) {
                    till.close(&prompt, false);
                }
                self.say("The game\u{2019}s server didn\u{2019}t accept a purchase. Restore purchases tries again");
            }
        }
    }

    fn finish(&mut self, now: f64) {
        for (purchase, kind, at) in self.finishing.values_mut() {
            if now >= *at {
                *at = now + AGAIN;
                self.store.finish(purchase, *kind);
            }
        }
    }
}
