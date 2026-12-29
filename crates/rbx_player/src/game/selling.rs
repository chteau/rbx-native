//! The shop and the ads of a running game: what its scripts ask for goes to
//! the store and back, wherever the game's server is.

use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use rbx_dom::Variant;
use rbx_lua::server::{settle_stores, PurchasePrompt, ShopFront};
use rbx_sim::own::Selling as Ask;
use rbx_sim::{Guest, Session};
use serde_json::{json, Value};

use super::world::World;
use crate::ads::{Ads, Board};
use crate::native::{Line, Native};
use crate::shop::bridge::BridgeStore;
use crate::shop::counter::{Answer, Counter, Till};
use crate::shop::journal::Journal;
use crate::shop::products::{Item, Products, Side};
use crate::shop::store::{Purchase, Store};
use crate::shop::test_store::TestStore;
use crate::shop::wire::{ToApp, ToServer};
use crate::shop::Shop;
use crate::together::Mode;

/// Steps between two looks at how things stand, for our interface.
const TELL: u32 = 6;

/// What the game's file says of it, and what this phone has.
#[derive(Debug, Clone, Default)]
pub struct Setup {
    pub shop: Shop,
    pub ads: Ads,
    /// A game for children: no ads, whatever else it says.
    pub kids: bool,
    pub native: Option<Native>,
}

pub(super) struct Selling {
    counter: Option<Counter>,
    board: Option<Board>,
    front: Arc<ShopFront>,
    side: Side,
    since: Instant,
    steps: u32,
    /// How often something was asked for that isn't sold here.
    missing: u32,
    /// What the game's server said and the counter hasn't heard yet.
    answers: Vec<Answer>,
}

impl Selling {
    /// `folder` is where the game keeps what is the player's.
    pub fn new(setup: &Setup, title: &str, folder: Option<&Path>, mode: Mode) -> Selling {
        let front = Arc::new(ShopFront::default());
        let line = setup.native.map(Line::open);
        let store: Option<Box<dyn Store>> = match (&setup.native, &line) {
            _ if setup.shop.is_empty() => None,
            // Whoever opened a friend's game would be giving things away for
            // money somebody else got.
            _ if mode == Mode::Friends => None,
            (Some(native), Some(line)) if native.shop && !setup.shop.test => {
                Some(Box::new(BridgeStore::new(line.clone())))
            }
            _ if setup.shop.test || cfg!(debug_assertions) => {
                let file = folder.map(|folder| folder.join("test-store.json"));
                Some(Box::new(TestStore::open(file)))
            }
            _ => None,
        };
        // Nothing sold here at all: a script asking is told so at once.
        front.show(Default::default(), store.is_none());
        let side = store.as_ref().map_or(Side::Test, |store| store.side());
        let journal = || Journal::open(folder.map(|folder| folder.join("purchases.json")));
        let products = &setup.shop.products;
        let counter =
            store.map(|store| Counter::new(products.clone(), store, journal(), front.clone()));
        let board = line
            .as_ref()
            .and_then(|line| Board::open(&setup.ads, setup.kids, title, line, 0.));
        Selling {
            counter,
            board,
            front,
            side,
            since: Instant::now(),
            steps: 0,
            missing: 0,
            answers: Vec::new(),
        }
    }

    pub fn front(&self) -> Arc<ShopFront> {
        self.front.clone()
    }

    fn now(&self) -> f64 {
        self.since.elapsed().as_secs_f64()
    }

    /// The player is in another world.
    pub fn joined(&mut self) {
        self.answers.clear();
        // The next look tells our interface in it, too.
        self.steps = 0;
        self.missing = 0;
        if let Some(counter) = &mut self.counter {
            counter.joined();
        }
    }

    /// The app is in front again.
    pub fn back(&mut self) {
        if let Some(counter) = &mut self.counter {
            counter.back();
        }
    }

    pub fn asked(&mut self, ask: Ask) {
        let now = self.now();
        match (ask, &mut self.counter, &mut self.board) {
            (Ask::Restore, Some(counter), _) => counter.restore(),
            (Ask::Answer(answer), Some(counter), _) => counter.answer(&answer),
            (Ask::Show { kind, id }, _, Some(board)) => board.show(&kind, id, now),
            (Ask::Report, _, Some(board)) => board.report(),
            (Ask::Choices, _, Some(board)) => board.choices(),
            _ => {}
        }
    }

    /// One step of `world`'s shop. `user` is the player here; `there`, that
    /// they are in the game itself and not in the lobby before it. What a
    /// developer should know goes to `output`.
    pub fn step(&mut self, world: &mut World, user: i64, there: bool, output: &mut Vec<String>) {
        let now = self.now();
        let mut prompts = match world {
            World::Here(session) => session.take_prompts(),
            World::There(seat) => seat.guest_mut().sim_mut().take_prompts(),
        };
        if let World::There(seat) = world {
            self.hear(seat.guest_mut(), &mut prompts);
        }
        for prompt in prompts {
            let sold = match &mut self.counter {
                Some(counter) => counter.asked(prompt.clone()),
                None => {
                    refuse(world, &prompt);
                    false
                }
            };
            if !sold {
                self.missing += 1;
                let id = match prompt.subscription.as_str() {
                    "" => prompt.id.to_string(),
                    id => id.to_owned(),
                };
                output.push(format!(
                    "MarketplaceService: {} {id} is not available here",
                    prompt.kind
                ));
            }
        }
        if let Some(counter) = &mut self.counter {
            match world {
                _ if !there => counter.step(now, None),
                World::Here(session) => {
                    let mut till = Own {
                        session,
                        user,
                        given: Vec::new(),
                    };
                    counter.step(now, Some(&mut till));
                }
                World::There(seat) => {
                    let mut till = Theirs {
                        guest: seat.guest_mut(),
                        side: self.side,
                        answers: &mut self.answers,
                    };
                    counter.step(now, Some(&mut till));
                }
            }
        }
        if let Some(board) = &mut self.board {
            board.step(now);
        }
        if self.steps.is_multiple_of(TELL) {
            if let Some(sim) = world.sim_mut() {
                sim.set_selling(self.state(now));
            }
        }
        self.steps = self.steps.wrapping_add(1);
    }

    fn state(&self, now: f64) -> Value {
        if self.counter.is_none() && self.board.is_none() && self.missing == 0 {
            return Value::Null;
        }
        json!({
            "shop": self.counter.as_ref().map(Counter::state),
            "missing": self.missing,
            "ads": self.board.as_ref().map(|board| board.state(now)),
        })
    }

    /// What the server's shop said.
    fn hear(&mut self, guest: &mut Guest, prompts: &mut Vec<PurchasePrompt>) {
        let said = guest.take_shop();
        let (player, user) = (guest.player(), user_of(guest));
        for said in said.iter().filter_map(|said| ToApp::read(said)) {
            match said {
                ToApp::Prompt(item) => prompts.push(item.prompt(player)),
                ToApp::Given(id) => self.answers.push(Answer::Given(id)),
                ToApp::Refused { id, why, again } => {
                    self.answers.push(Answer::Refused { id, why, again });
                }
                ToApp::Owned(items) => {
                    for (item, on) in items {
                        guest.sim_mut().shop_owned(user, &item.key(), on);
                    }
                }
            }
        }
    }
}

fn user_of(guest: &Guest) -> i64 {
    let dom = guest.sim().dom();
    let player = dom.get(guest.player());
    match player.and_then(|player| player.properties().get("UserId")) {
        Some(Variant::Int64(user)) => *user,
        _ => 0,
    }
}

/// Answers `prompt` where nothing is sold.
fn refuse(world: &mut World, prompt: &PurchasePrompt) {
    match world {
        World::Here(session) => session.purchase_finished(prompt, false),
        World::There(seat) => Theirs::hang_up(seat.guest_mut(), prompt),
    }
}

/// The player's own game gives what they bought.
struct Own<'a> {
    session: &'a mut Session,
    user: i64,
    /// Passes and subscriptions are the player's the moment they are said to
    /// be.
    given: Vec<Answer>,
}

impl Till for Own<'_> {
    fn checks(&self) -> bool {
        false
    }

    fn give(&mut self, item: &Item, purchase: &Purchase, _: bool) {
        if let Item::Product(id) = item {
            return self.session.shop_receipt(self.user, *id, &purchase.id);
        }
        self.session.shop_owned(self.user, &item.key(), true);
        self.given.push(Answer::Given(purchase.id.clone()));
    }

    fn has(&mut self, products: &Products, all: &[(Item, Purchase)]) {
        for product in products.iter() {
            if !matches!(product.item, Item::Product(_)) {
                let on = all.iter().any(|(item, _)| *item == product.item);
                self.session.shop_owned(self.user, &product.item.key(), on);
            }
        }
        let ids = all.iter().map(|(_, had)| Answer::Given(had.id.clone()));
        self.given.extend(ids);
    }

    fn answers(&mut self) -> Vec<Answer> {
        let mut answers = std::mem::take(&mut self.given);
        let granted = self.session.take_granted().into_iter();
        answers.extend(granted.map(Answer::Given));
        answers
    }

    fn close(&mut self, prompt: &PurchasePrompt, bought: bool) {
        self.session.purchase_finished(prompt, bought);
    }

    fn settle(&mut self) -> io::Result<()> {
        settle_stores()
    }
}

/// The game's server does, once it has seen the store's proof.
struct Theirs<'a> {
    guest: &'a mut Guest,
    side: Side,
    answers: &'a mut Vec<Answer>,
}

impl Theirs<'_> {
    /// The player was asked and didn't buy, or couldn't.
    fn hang_up(guest: &mut Guest, prompt: &PurchasePrompt) {
        guest.sim_mut().purchase_finished(prompt, false);
        if let Some(item) = Item::of(prompt) {
            guest.tell_shop(ToServer::Closed(item).write());
        }
    }
}

impl Till for Theirs<'_> {
    fn checks(&self) -> bool {
        true
    }

    fn give(&mut self, _: &Item, purchase: &Purchase, asked: bool) {
        let proof = ToServer::Proof {
            side: self.side,
            product: purchase.product.clone(),
            id: purchase.id.clone(),
            proof: purchase.proof.clone(),
            asked,
        };
        self.guest.tell_shop(proof.write());
    }

    fn has(&mut self, _: &Products, all: &[(Item, Purchase)]) {
        let ids = all.iter().map(|(_, had)| had.id.clone()).collect();
        let side = self.side;
        self.guest.tell_shop(ToServer::Has { side, ids }.write());
        for (item, purchase) in all {
            self.give(item, purchase, false);
        }
    }

    fn answers(&mut self) -> Vec<Answer> {
        std::mem::take(self.answers)
    }

    fn close(&mut self, prompt: &PurchasePrompt, bought: bool) {
        match bought {
            // Its server heard first.
            true => self.guest.sim_mut().purchase_finished(prompt, true),
            false => Self::hang_up(self.guest, prompt),
        }
    }

    /// The server's disk is what counts, and it said so.
    fn settle(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
