use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::io;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use rbx_dom::Ref;
use rbx_lua::server::{PurchasePrompt, ShopFront};

use super::counter::{Answer, Counter, Till};
use super::journal::{Journal, Stage};
use super::products::{Item, Kind, Product, Products, Side};
use super::store::{News, Outcome, Purchase, Store};
use super::test_store::TestStore;
use super::wire::{ToApp, ToServer};
use super::Shop;

const LIST: &str = r#"
[[product]]
product = 11
apple = "com.you.game.coins"
google = "coins_100"
name = "100 coins"
price = "0,99 €"

[[product]]
game_pass = 22
google = "speed"

[[product]]
subscription = "EXP-123456"
apple = "vip.month"
google = "vip"
google_plan = "monthly"

[[product]]
product = 33
kind = "permanent"
google = "castle"
"#;

fn list() -> Products {
    Products::read(LIST).unwrap()
}

#[test]
fn a_list_says_what_each_thing_is_at_each_store() {
    let list = list();
    let coins = list.find(&Item::Product(11)).unwrap();
    assert_eq!(coins.kind, Kind::Consumable);
    assert_eq!(coins.at(Side::Google).as_deref(), Some("coins_100"));
    let pass = list.called(Side::Google, "speed").unwrap();
    assert_eq!(
        (&pass.item, pass.kind),
        (&Item::GamePass(22), Kind::Permanent)
    );
    assert_eq!(pass.at(Side::Apple), None);
    let vip = list.called(Side::Apple, "vip.month").unwrap();
    assert_eq!(vip.plan.as_deref(), Some("monthly"));
    assert_eq!(list.find(&Item::Product(33)).unwrap().kind, Kind::Permanent);

    let shop = Shop {
        products: list,
        test: true,
    };
    assert_eq!(Shop::from_json(&shop.to_json()), shop);
    assert_eq!(Shop::from_json(&serde_json::Value::Null), Shop::default());
}

#[test]
fn a_list_with_a_mistake_says_which() {
    for (text, says) in [
        ("[[product]]\napple = \"a\"\n", "number 1"),
        ("[[product]]\nproduct = 1\ngame_pass = 2\n", "number 1"),
        (
            "[[product]]\ngame_pass = 1\nkind = \"consumable\"\n",
            "consumable",
        ),
        ("[[product]]\nproduct = 1\ngoogle = \"a/b\"\n", "google"),
        (
            "[[product]]\nproduct = 1\n[[product]]\nproduct = 1\n",
            "twice",
        ),
        (
            "[[product]]\nproduct = 1\ngoogle = \"a\"\n[[product]]\nproduct = 2\ngoogle = \"a\"\n",
            "twice",
        ),
        ("[[product]]\nproduct = 1\nprise = \"1\"\n", "prise"),
    ] {
        let why = Products::read(text).unwrap_err();
        assert!(why.contains(says), "{text}: {why}");
    }
}

#[test]
fn what_app_and_server_say_comes_across() {
    let said = [
        ToServer::Proof {
            side: Side::Google,
            product: "coins_100".into(),
            id: "google-1".into(),
            proof: "token".into(),
            asked: true,
        },
        ToServer::Has {
            side: Side::Apple,
            ids: vec!["1".into(), "2".into()],
        },
        ToServer::Closed(Item::Subscription("EXP-1".into())),
    ];
    for one in said {
        assert_eq!(ToServer::read(&one.write()), Some(one));
    }
    let said = [
        ToApp::Prompt(Item::GamePass(2)),
        ToApp::Given("a".into()),
        ToApp::Refused {
            id: "a".into(),
            why: "no".into(),
            again: true,
        },
        ToApp::Owned(vec![(Item::GamePass(2), true), (Item::Product(1), false)]),
    ];
    for one in said {
        assert_eq!(ToApp::read(&one.write()), Some(one));
    }
    assert_eq!(ToServer::read("{\"say\":\"proof\"}"), None);
    let long = "x".repeat(60 << 10);
    let long = format!("{{\"say\":\"proof\",\"side\":\"google\",\"product\":\"a\",\"id\":\"a\",\"proof\":\"{long}\",\"asked\":false}}");
    assert_eq!(ToServer::read(&long), None);
}

#[test]
fn a_journal_is_there_after_a_restart_and_forgets_only_what_is_done() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("game/purchases.json");
    let paid = |id: &str| Purchase {
        product: "coins".into(),
        id: id.into(),
        proof: "secret-token".into(),
        ..Purchase::default()
    };
    let mut journal = Journal::open(Some(file.clone()));
    let item = Item::Product(11);
    assert!(journal.bought(&paid("a"), &item, Kind::Consumable).unwrap());
    assert!(!journal.bought(&paid("a"), &item, Kind::Consumable).unwrap());
    journal.advance("a", Stage::Given).unwrap();
    journal.advance("a", Stage::Bought).unwrap();

    let mut journal = Journal::open(Some(file.clone()));
    assert_eq!(journal.stage("a"), Some(Stage::Given));
    assert_eq!(journal.find("a").unwrap().purchase, paid("a"));
    journal.advance("a", Stage::Finished).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("secret-token"), "{text}");
    assert!(journal.bought(&paid("b"), &item, Kind::Consumable).unwrap());

    let journal = Journal::open(Some(file.clone()));
    assert_eq!(journal.at(Stage::Bought).count(), 1);

    std::fs::write(&file, "{ nope").unwrap();
    assert_eq!(Journal::open(Some(file.clone())).stage("a"), None);
    assert!(file.with_extension("damaged").exists());
}

/// Ends the run, as a phone does, once it has counted down.
#[derive(Clone, Default)]
struct Fuse(Rc<Cell<Option<u32>>>);

impl Fuse {
    fn burn(&self) {
        match self.0.get() {
            Some(0) => resume_unwind(Box::new("the app is gone")),
            Some(left) => self.0.set(Some(left - 1)),
            None => {}
        }
    }
}

/// The made-up store, with a fuse before and after everything it does.
struct Shaky(TestStore, Fuse);

impl Store for Shaky {
    fn side(&self) -> Side {
        Side::Test
    }

    fn list(&mut self, products: &Products) {
        self.0.list(products);
    }

    fn buy(&mut self, product: &Product) {
        self.0.buy(product);
        // The player says yes at once.
        self.0.answer("buy");
        self.1.burn();
    }

    fn finish(&mut self, purchase: &Purchase, kind: Kind) {
        self.1.burn();
        self.0.finish(purchase, kind);
        self.1.burn();
    }

    fn look(&mut self) {
        self.0.look();
    }

    fn poll(&mut self) -> Vec<News> {
        self.1.burn();
        self.0.poll()
    }
}

/// A game that keeps coins, passes and which receipts it took in one save.
#[derive(Clone, Default)]
struct Save(Rc<RefCell<Saved>>);

#[derive(Clone, Default)]
struct Saved {
    coins: u32,
    marks: BTreeSet<String>,
    passes: BTreeSet<String>,
}

struct Game {
    save: Save,
    fuse: Fuse,
    given: Vec<Answer>,
    closed: Vec<(String, bool)>,
    checks: bool,
}

impl Game {
    fn of(save: &Save, fuse: &Fuse) -> Game {
        Game {
            save: save.clone(),
            fuse: fuse.clone(),
            given: Vec::new(),
            closed: Vec::new(),
            checks: false,
        }
    }
}

impl Till for Game {
    fn checks(&self) -> bool {
        self.checks
    }

    fn give(&mut self, item: &Item, purchase: &Purchase, _: bool) {
        self.fuse.burn();
        {
            let mut save = self.save.0.borrow_mut();
            match item {
                Item::Product(_) if save.marks.insert(purchase.id.clone()) => save.coins += 100,
                Item::Product(_) => {}
                _ => {
                    save.passes.insert(item.key());
                }
            }
        }
        self.given.push(Answer::Given(purchase.id.clone()));
        self.fuse.burn();
    }

    fn has(&mut self, _: &Products, all: &[(Item, Purchase)]) {
        let passes = all.iter().map(|(item, _)| item.key()).collect();
        self.save.0.borrow_mut().passes = passes;
        let ids = all.iter().map(|(_, had)| Answer::Given(had.id.clone()));
        self.given.extend(ids);
    }

    fn answers(&mut self) -> Vec<Answer> {
        self.fuse.burn();
        std::mem::take(&mut self.given)
    }

    fn close(&mut self, prompt: &PurchasePrompt, bought: bool) {
        self.closed.push((prompt.kind.clone(), bought));
    }

    fn settle(&mut self) -> io::Result<()> {
        self.fuse.burn();
        Ok(())
    }
}

fn counter(folder: &Path, fuse: &Fuse) -> Counter {
    let store = TestStore::open(Some(folder.join("store.json")));
    Counter::new(
        list(),
        Box::new(Shaky(store, fuse.clone())),
        Journal::open(Some(folder.join("purchases.json"))),
        Arc::new(ShopFront::default()),
    )
}

fn prompt(item: Item) -> PurchasePrompt {
    item.prompt(Ref::new(7))
}

#[test]
fn wherever_the_app_is_killed_a_purchase_is_given_once_and_finished() {
    let mut whole = false;
    for left in 0..60 {
        let dir = tempfile::tempdir().unwrap();
        let save = Save::default();
        let fuse = Fuse::default();
        fuse.0.set(Some(left));
        let run = catch_unwind(AssertUnwindSafe(|| {
            let mut counter = counter(dir.path(), &fuse);
            let mut game = Game::of(&save, &fuse);
            counter.step(0., Some(&mut game));
            counter.asked(prompt(Item::Product(11)));
            for second in 1..6 {
                counter.step(f64::from(second), Some(&mut game));
            }
        }));
        whole |= run.is_ok();

        // The app starts again, twice, and nothing ends it.
        fuse.0.set(None);
        let sold = std::fs::read_to_string(dir.path().join("store.json")).unwrap_or_default();
        let paid = sold.contains("test-1");
        for _ in 0..2 {
            let mut counter = counter(dir.path(), &fuse);
            let mut game = Game::of(&save, &fuse);
            for second in 0..5 {
                counter.step(f64::from(second), Some(&mut game));
            }
        }
        let coins = save.0.borrow().coins;
        assert_eq!(coins, if paid { 100 } else { 0 }, "killed after {left}");
        let sold = std::fs::read_to_string(dir.path().join("store.json")).unwrap_or_default();
        assert!(
            !sold.contains("\"finished\":false"),
            "killed after {left}: {sold}"
        );
        let journal = Journal::open(Some(dir.path().join("purchases.json")));
        assert_eq!(journal.at(Stage::Bought).count(), 0);
        assert_eq!(journal.at(Stage::Given).count(), 0);
    }
    assert!(whole, "the fuse was too short to ever get through");
}

#[test]
fn a_pass_comes_with_the_store_and_goes_with_a_refund() {
    let dir = tempfile::tempdir().unwrap();
    let (save, fuse) = (Save::default(), Fuse::default());
    let mut counter = counter(dir.path(), &fuse);
    let mut game = Game::of(&save, &fuse);
    counter.step(0., Some(&mut game));
    assert!(counter.asked(prompt(Item::GamePass(22))));
    counter.step(1., Some(&mut game));
    assert_eq!(game.closed, [("GamePass".to_owned(), true)]);
    assert!(save.0.borrow().passes.contains("pass:22"));

    // Asked again, the store isn't opened for what they have.
    counter.back();
    counter.step(2., Some(&mut game));
    assert!(counter.asked(prompt(Item::GamePass(22))));
    counter.step(3., Some(&mut game));
    assert_eq!(game.closed[1..], [("GamePass".to_owned(), false)]);
    assert_eq!(counter.state()["notice"]["text"], "You have this already");

    std::fs::remove_file(dir.path().join("store.json")).unwrap();
    let mut after = super::tests::counter(dir.path(), &fuse);
    after.step(0., Some(&mut game));
    assert!(save.0.borrow().passes.is_empty());
}

#[test]
fn what_is_not_sold_here_is_answered_no() {
    let dir = tempfile::tempdir().unwrap();
    let (save, fuse) = (Save::default(), Fuse::default());
    let mut counter = counter(dir.path(), &fuse);
    let mut game = Game::of(&save, &fuse);
    assert!(!counter.asked(prompt(Item::Product(999))));
    let asset = PurchasePrompt {
        kind: "Asset".into(),
        ..prompt(Item::Product(11))
    };
    assert!(!counter.asked(asset));
    counter.step(0., Some(&mut game));
    let answers = [("Product".to_owned(), false), ("Asset".to_owned(), false)];
    assert_eq!(game.closed, answers);
}

#[test]
fn a_checked_purchase_counts_once_the_server_said_so() {
    struct Slow(Vec<Answer>, Vec<bool>);
    impl Till for Slow {
        fn checks(&self) -> bool {
            true
        }
        fn give(&mut self, _: &Item, _: &Purchase, asked: bool) {
            assert!(asked);
        }
        fn has(&mut self, _: &Products, _: &[(Item, Purchase)]) {}
        fn answers(&mut self) -> Vec<Answer> {
            std::mem::take(&mut self.0)
        }
        fn close(&mut self, _: &PurchasePrompt, bought: bool) {
            self.1.push(bought);
        }
        fn settle(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let mut counter = counter(dir.path(), &Fuse::default());
    let mut server = Slow(Vec::new(), Vec::new());
    counter.asked(prompt(Item::Product(11)));
    counter.step(0., Some(&mut server));
    assert!(server.1.is_empty());
    let sold = || std::fs::read_to_string(dir.path().join("store.json")).unwrap();
    assert!(sold().contains("\"finished\":false"));
    server.0.push(Answer::Given("test-1".into()));
    counter.step(1., Some(&mut server));
    assert_eq!(server.1, [true]);
    assert!(sold().contains("\"finished\":true"));
}

#[test]
fn a_slow_payment_gives_nothing_before_it_arrives() {
    let mut store = TestStore::open(None);
    let list = list();
    store.buy(list.find(&Item::Product(11)).unwrap());
    assert!(store.dialog().is_some());
    store.answer("wait");
    assert_eq!(store.poll(), [News::Closed(Outcome::Waiting)]);
    store.look();
    let News::Has(has) = store.poll().remove(0) else {
        panic!("it says what the player has");
    };
    assert!(has.len() == 1 && !has[0].waiting);
}
