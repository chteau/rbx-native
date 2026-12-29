//! Players who log in, so they are the same player on every device. Nobody
//! has to: everyone starts as a guest, known by their device's key.
//!
//! The game asks (`ask`), the player's browser goes through the company's
//! page (`page`, `web`), and the code it is given is typed back into the
//! game. The game never sees a token, and none is kept.

mod book;
mod browser;
mod desk;
mod page;
mod provider;
pub mod settings;
#[cfg(test)]
mod tests;
mod tls;
mod token;
mod web;

use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use rbx_player::together::Login;
use serde_json::{json, Value};

use crate::log::Log;
use crate::outside::{Internet, Outside};
use crate::rate::Rate;
use book::Book;
use desk::{Desk, Purpose, Typed};
use provider::Provider;
use settings::Settings;
use web::{Door, Pages};

pub use web::Open;

/// How long the companies have to answer.
const TIMEOUT: Duration = Duration::from_secs(15);
/// A room told to delete a player's saves has this long to say it's done,
/// before another one is asked.
const DELETING: Duration = Duration::from_secs(300);
/// Time for a game's scripts to save a player who just left, so what they
/// write isn't there after it was deleted.
const SETTLE: Duration = Duration::from_secs(20);
/// Somebody here for less than this, and in no DataStore, has nothing to
/// lose.
const NEW: Duration = Duration::from_secs(120);

/// What a room is told.
#[derive(Clone, Debug, PartialEq)]
pub enum Word {
    /// For the server's scripts (`own/Doorman.luau`).
    Say(Value),
    /// This player is somebody else from now on: they have to come in again.
    Again(i64),
}

/// A player who is here.
struct Here {
    key: String,
    native: i64,
    room: u32,
    since: Instant,
    /// A login somebody else has already: the question which progress to
    /// keep is out.
    choosing: Option<i64>,
}

struct Inner {
    book: Book,
    desk: Desk,
    here: HashMap<i64, Here>,
    words: Vec<(u32, Word)>,
    /// Saves a room was asked to delete, and when to ask again.
    asked: HashMap<i64, Instant>,
    pages: Rate<IpAddr>,
    logins: Rate<IpAddr>,
}

pub struct Accounts {
    title: String,
    contact: String,
    privacy: String,
    address: String,
    providers: Vec<Provider>,
    outside: Box<dyn Outside>,
    /// Whether a DataStore says something of a player.
    saved: Box<dyn Fn(i64) -> bool + Send + Sync>,
    log: Arc<Log>,
    inner: Mutex<Inner>,
}

impl Accounts {
    /// Whether accounts can be read, for a server that is only checked.
    pub fn check(saves: &Path) -> Result<(), String> {
        Book::open(saves.join(book::FILE)).map(|_| ())
    }

    /// `None` when no login is set up and none ever was: players who linked
    /// one stay who they are when it is taken out.
    pub fn open(
        settings: &Settings,
        title: &str,
        folder: &Path,
        saves: &Path,
        log: Arc<Log>,
    ) -> Result<Option<Arc<Accounts>>, String> {
        let logins = settings.logins().into_iter();
        let providers = logins.map(|login| settings.provider(login, folder));
        let providers = providers.collect::<Result<Vec<_>, _>>()?;
        let file = saves.join(book::FILE);
        if providers.is_empty() && !file.exists() {
            return Ok(None);
        }
        Ok(Some(Arc::new(Accounts {
            title: title.to_owned(),
            contact: settings.contact.clone(),
            privacy: settings.privacy.clone(),
            address: settings.address.clone(),
            providers,
            outside: Box::new(Internet::new(TIMEOUT)),
            saved: Box::new(rbx_lua::server::stores_mention),
            log,
            inner: Mutex::new(Inner::new(Book::open(file)?)),
        })))
    }

    /// Opens the page browsers come to.
    pub fn serve(self: &Arc<Self>, settings: &Settings, folder: &Path) -> Result<Open, String> {
        let listen = settings.listen.parse::<SocketAddr>();
        let listen = listen.map_err(|_| "listen in [accounts] isn't an address".to_owned())?;
        let certificate = match (&settings.certificate, &settings.key) {
            (Some(certificate), Some(key)) => {
                let files = tls::Files::new(folder.join(certificate), folder.join(key));
                Some(tls::Current::open(files)?)
            }
            _ => None,
        };
        let door = Door {
            listen,
            certificate,
            proxy: settings.proxy,
            secure: settings.address.starts_with("https://"),
        };
        let pages: Arc<dyn Pages> = Arc::<Accounts>::clone(self);
        web::open(door, pages)
            .map_err(|why| format!("the accounts page can't be opened on {listen}: {why}"))
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn say(&self, text: &str) {
        self.log.say("accounts", text);
    }

    pub fn logins(&self) -> Vec<Login> {
        self.providers
            .iter()
            .map(|provider| provider.login)
            .collect()
    }

    fn provider(&self, login: Login) -> Option<&Provider> {
        self.providers
            .iter()
            .find(|provider| provider.login == login)
    }

    fn back(&self, login: Login) -> String {
        format!("{}/back/{}", self.address, login.name().to_lowercase())
    }

    /// Which player the device with `key` is.
    pub fn who(&self, key: &str, native: i64) -> Result<i64, String> {
        let who = self.lock().book.who(key, native);
        who.map_err(|why| self.failed(&why))
    }

    fn failed(&self, why: &io::Error) -> String {
        let text = format!("the accounts can't be written: {why}");
        self.say(&text);
        text
    }

    /// `user` is about to be in `room`. Gives what its scripts hear first.
    pub fn came(&self, user: i64, key: &str, native: i64, room: u32) -> Value {
        let mut inner = self.lock();
        inner.here.insert(
            user,
            Here {
                key: key.to_owned(),
                native,
                room,
                since: Instant::now(),
                choosing: None,
            },
        );
        self.status(&inner, user)
    }

    pub fn went(&self, user: i64, room: u32) {
        let mut inner = self.lock();
        // They may be in the next room already.
        if inner.here.get(&user).is_some_and(|here| here.room == room) {
            inner.here.remove(&user);
            inner.desk.stop(user);
        }
    }

    fn status(&self, inner: &Inner, user: i64) -> Value {
        let logins = inner.book.logins(user);
        let logins: Vec<&str> = logins.iter().map(|login| login.name()).collect();
        json!({
            "what": "Status",
            "user": user,
            "logins": logins,
            "privacy": self.privacy,
        })
    }

    /// What there is to tell `room` since the last time.
    pub fn heard(&self, room: u32) -> Vec<Word> {
        let mut inner = self.lock();
        let now = Instant::now();
        let due = inner.book.deleting().find(|id| {
            let later = inner.asked.get(id).is_some_and(|at| *at > now);
            !later && !inner.here.contains_key(id)
        });
        if let Some(id) = due {
            inner.asked.insert(id, now + DELETING);
            let word = Word::Say(json!({ "what": "Delete", "user": id }));
            inner.words.push((room, word));
        }
        let words = std::mem::take(&mut inner.words).into_iter();
        let (mine, others): (Vec<_>, Vec<_>) = words.partition(|(to, _)| *to == room);
        inner.words = others;
        mine.into_iter().map(|(_, word)| word).collect()
    }

    /// `room`'s scripts deleted what the game had of `user`, or have nothing
    /// that does.
    pub fn deleted(&self, user: i64, done: bool) {
        let mut inner = self.lock();
        if done {
            inner.asked.remove(&user);
            if let Err(why) = inner.book.deleted(user) {
                self.failed(&why);
            }
            return;
        }
        // Kept, for when the game has a script for it: the next start asks
        // again.
        inner.asked.insert(user, Instant::now() + 200 * DELETING);
        self.say(&format!(
            "player {user} deleted their account, but no script deletes their saves. Connect to \
             rbxnative.Account.Deleting: docs/accounts-and-ai.md says how"
        ));
    }

    /// What `user` wants, as their game sent it: nothing in it is to be
    /// trusted but who it is from.
    pub fn ask(&self, user: i64, what: &str, value: &Value) {
        let text = value.as_str().unwrap_or_default();
        let mut inner = self.lock();
        let inner = &mut *inner;
        if !inner.here.contains_key(&user) {
            return;
        }
        match what {
            "Start" => self.start(inner, user, text),
            "Code" => self.typed(inner, user, text),
            "Keep" => self.keep(inner, user, text == "Account"),
            "Cancel" => {
                inner.desk.stop(user);
                if let Some(here) = inner.here.get_mut(&user) {
                    here.choosing = None;
                }
                inner.step(user, json!({ "step": "Idle" }));
            }
            "LogOut" => self.log_out(inner, user),
            "Delete" => {
                if !inner.book.logins(user).is_empty() {
                    self.delete(inner, user);
                }
            }
            _ => {}
        }
    }

    fn start(&self, inner: &mut Inner, user: i64, name: &str) {
        let Some(login) = Login::parse(name).filter(|login| self.provider(*login).is_some()) else {
            return;
        };
        let step = match inner.desk.start(Purpose::Play(user), login, Instant::now()) {
            Ok(door) => json!({
                "step": "Browser",
                "login": login.name(),
                "url": format!("{}/login/{door}", self.address),
            }),
            Err(_) => json!({ "step": "Idle", "why": "TooOften" }),
        };
        inner.step(user, step);
    }

    fn typed(&self, inner: &mut Inner, user: i64, code: &str) {
        match inner.desk.typed(user, code, Instant::now()) {
            Typed::Wrong => inner.step(user, json!({ "step": "Browser", "why": "WrongCode" })),
            Typed::Over => inner.step(user, json!({ "step": "Idle", "why": "Over" })),
            Typed::Right { login, subject } => self.right(inner, user, login, &subject),
        }
    }

    /// `user` proved to be who `login` knows as `subject`.
    fn right(&self, inner: &mut Inner, user: i64, login: Login, subject: &str) {
        let Some(here) = inner.here.get_mut(&user) else {
            return;
        };
        let key = here.key.clone();
        let has = inner.book.logins(user);
        match inner.book.owner(login, subject) {
            Some(account) if account == user => self.done(inner, user),
            None if has.contains(&login) => {
                inner.step(user, json!({ "step": "Idle", "why": "HasAnother" }));
            }
            None => match inner.book.link(&key, user, login, subject) {
                Ok(()) => {
                    self.say(&format!(
                        "player {user} linked their {} login",
                        login.name()
                    ));
                    self.done(inner, user);
                }
                Err(why) => self.sorry(inner, user, &why),
            },
            Some(account) => {
                // With a login of their own nothing is lost: it leads back.
                // Without, only if there is something.
                let nothing = here.since.elapsed() < NEW && !(self.saved)(user);
                if !has.is_empty() || nothing {
                    return self.enter(inner, user, account);
                }
                here.choosing = Some(account);
                inner.step(user, json!({ "step": "Choose", "login": login.name() }));
            }
        }
    }

    fn keep(&self, inner: &mut Inner, user: i64, account_s: bool) {
        let Some(here) = inner.here.get_mut(&user) else {
            return;
        };
        let Some(account) = here.choosing.take() else {
            return;
        };
        if account_s {
            return self.enter(inner, user, account);
        }
        let key = here.key.clone();
        match inner.book.replace(&key, user, account) {
            Ok(()) => {
                self.say(&format!("player {account}'s account is player {user} now"));
                // On another device: they are somebody else there too.
                inner.again(account);
                self.done(inner, user);
            }
            Err(why) => self.sorry(inner, user, &why),
        }
    }

    fn enter(&self, inner: &mut Inner, user: i64, account: i64) {
        let Some(here) = inner.here.get(&user) else {
            return;
        };
        let key = here.key.clone();
        match inner.book.enter(&key, user, account) {
            Ok(()) => {
                self.say(&format!("player {user} logged in: player {account}"));
                inner.again(user);
            }
            Err(why) => self.sorry(inner, user, &why),
        }
    }

    fn log_out(&self, inner: &mut Inner, user: i64) {
        let Some(here) = inner.here.get(&user) else {
            return;
        };
        if inner.book.logins(user).is_empty() {
            return;
        }
        let (key, native) = (here.key.clone(), here.native);
        match inner.book.leave(&key, native) {
            Ok(_) => inner.again(user),
            Err(why) => self.sorry(inner, user, &why),
        }
    }

    fn delete(&self, inner: &mut Inner, user: i64) {
        match inner.book.delete(user) {
            Ok(()) => {
                self.say(&format!("player {user} deleted their account"));
                let settled = Instant::now() + SETTLE;
                let gone: Vec<i64> = inner.book.deleting().collect();
                for id in gone {
                    inner.asked.entry(id).or_insert(settled);
                }
                inner.again(user);
            }
            Err(why) => self.sorry(inner, user, &why),
        }
    }

    /// `user` stays who they are, with one login more.
    fn done(&self, inner: &mut Inner, user: i64) {
        let status = self.status(inner, user);
        inner.tell(user, status);
        inner.step(user, json!({ "step": "Idle", "why": "Done" }));
    }

    fn sorry(&self, inner: &mut Inner, user: i64, why: &io::Error) {
        self.failed(why);
        inner.step(user, json!({ "step": "Idle", "why": "Failed" }));
    }
}

impl Inner {
    fn new(book: Book) -> Inner {
        const MINUTE: Duration = Duration::from_secs(60);
        Inner {
            book,
            desk: Desk::default(),
            here: HashMap::new(),
            words: Vec::new(),
            asked: HashMap::new(),
            pages: Rate::new(60, MINUTE),
            logins: Rate::new(20, 10 * MINUTE),
        }
    }

    fn tell(&mut self, user: i64, what: Value) {
        if let Some(here) = self.here.get(&user) {
            self.words.push((here.room, Word::Say(what)));
        }
    }

    /// Where `user`'s login stands.
    fn step(&mut self, user: i64, mut step: Value) {
        step["what"] = "Step".into();
        step["user"] = user.into();
        self.tell(user, step);
    }

    fn again(&mut self, user: i64) {
        if let Some(here) = self.here.get(&user) {
            self.words.push((here.room, Word::Again(user)));
        }
    }
}
