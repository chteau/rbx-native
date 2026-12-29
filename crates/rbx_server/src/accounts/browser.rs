//! What a player's browser gets: on its way to a company, back from it with
//! a code for the game, and the page to delete an account.

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use rbx_player::together::Login;
use serde_json::json;

use super::desk::{No, Purpose};
use super::provider::Trip;
use super::web::{Asked, Pages, Reply};
use super::{page, Accounts};
use crate::outside::field;

pub(super) fn epoch() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs() as i64)
}

/// The pages. Every link in them is either this server's own or one of the
/// companies', never one that came with the request.
impl Pages for Accounts {
    fn answer(&self, asked: &Asked) -> Reply {
        if asked.path == "/style.css" {
            return Reply {
                kind: "text/css; charset=utf-8",
                ..Reply::page(200, page::STYLE.to_owned())
            };
        }
        let now = Instant::now();
        if !self.lock().pages.allow(asked.from, now) {
            return busy();
        }
        let parts: Vec<&str> = asked.path.split('/').skip(1).collect();
        match (asked.post, parts.as_slice()) {
            (false, ["login", door]) => self.leave(door, asked, now),
            (false, ["back", name]) => match Login::parse(name) {
                Some(login) => self.came_back(login, asked, now),
                None => nothing(),
            },
            (false, ["delete"]) => {
                let logins = self.logins();
                Reply::page(200, page::delete(&self.title, &self.contact, &logins))
            }
            (false, ["delete", name]) => {
                let login = Login::parse(name).filter(|login| self.provider(*login).is_some());
                let Some(login) = login else {
                    return nothing();
                };
                let mut inner = self.lock();
                // Before it takes one of the places there are for everybody.
                if !inner.logins.allow(asked.from, now) {
                    return busy();
                }
                let door = inner.desk.start(Purpose::Delete, login, now);
                drop(inner);
                match door {
                    Ok(door) => self.leave(&door, asked, now),
                    Err(_) => busy(),
                }
            }
            (true, ["delete", "yes"]) => self.agreed(asked, now),
            _ => nothing(),
        }
    }
}

fn nothing() -> Reply {
    Reply::page(404, page::says("Nothing here", "This page doesn't exist."))
}

fn busy() -> Reply {
    let text = "Wait a few minutes, then try again.";
    Reply::page(429, page::says("That was a lot at once", text))
}

fn gone() -> Reply {
    let text = "It was used already, or it's too old. Go back to the game and press \"Log in\" \
                again.";
    Reply::page(400, page::says("This link is over", text))
}

impl Accounts {
    /// Sends the browser to the company.
    fn leave(&self, door: &str, asked: &Asked, now: Instant) -> Reply {
        let mut inner = self.lock();
        if !inner.logins.allow(asked.from, now) {
            return busy();
        }
        let Ok(leaving) = inner.desk.leave(door, now) else {
            return gone();
        };
        drop(inner);
        let Some(provider) = self.provider(leaving.login) else {
            return nothing();
        };
        let to = provider.door(&Trip {
            state: &leaving.state,
            nonce: &leaving.nonce,
            verifier: &leaving.verifier,
            back: &self.back(leaving.login),
        });
        Reply {
            status: 302,
            to: Some(to),
            cookie: Some(leaving.cookie),
            ..Reply::default()
        }
    }

    /// The company sent the browser back.
    fn came_back(&self, login: Login, asked: &Asked, now: Instant) -> Reply {
        let Some(provider) = self.provider(login) else {
            return nothing();
        };
        let part = |name: &str| field(&asked.query, name);
        let state = part("state").unwrap_or_default();
        let back = self.lock().desk.back(login, &state, &asked.cookie, now);
        let Ok(back) = back else {
            return gone();
        };
        if part("iss").is_some_and(|issuer| !provider.is(&issuer)) {
            self.say(&format!(
                "a login came back from somebody who isn't {}",
                login.name()
            ));
            return gone();
        }
        let Some(code) = part("code") else {
            let text = "Nothing changed. You can close this page and go back to the game.";
            return Reply::page(200, page::says("Not logged in", text));
        };
        let trip = Trip {
            state: &state,
            nonce: &back.nonce,
            verifier: &back.verifier,
            back: &self.back(login),
        };
        // Without the lock: it takes as long as the company does.
        let found = match provider.find(&*self.outside, &code, &trip, epoch()) {
            Ok(found) => found,
            Err(why) => {
                self.say(&format!("a login with {} failed: {why}", login.name()));
                let text = "Go back to the game and try once more. Nothing changed.";
                return Reply::page(400, page::says("That didn't work", text));
            }
        };
        let now = Instant::now();
        let mut inner = self.lock();
        if back.purpose == Purpose::Delete {
            if inner.book.owner(login, &found.subject).is_none() {
                let text = format!(
                    "There is no account with this {} login. There is nothing to delete.",
                    login.name()
                );
                return Reply::page(200, page::says("No account", &text));
            }
            let cookie = crate::random::token();
            let asked = inner.desk.ask(
                &back.door,
                cookie.clone(),
                login,
                found.subject,
                found.access,
                now,
            );
            return match asked {
                Ok(word) => Reply {
                    cookie: Some(cookie),
                    ..Reply::page(200, page::sure(&self.title, login, &word))
                },
                Err(_) => gone(),
            };
        }
        match inner.desk.found(&back.door, found.subject, now) {
            Ok((user, code)) => {
                inner.step(user, json!({ "step": "Code", "login": login.name() }));
                Reply::page(200, page::code(&self.title, &code))
            }
            Err(No::Gone | No::TooOften) => gone(),
        }
    }

    /// "Delete it" was pressed on the web page.
    fn agreed(&self, asked: &Asked, now: Instant) -> Reply {
        let word = field(&asked.body, "word").unwrap_or_default();
        let mut inner = self.lock();
        let Ok((login, subject, access)) = inner.desk.agreed(&word, &asked.cookie, now) else {
            return gone();
        };
        let Some(account) = inner.book.owner(login, &subject) else {
            return gone();
        };
        self.delete(&mut inner, account);
        if inner.book.owner(login, &subject).is_some() {
            let text = "The server couldn't write it down. Try again later.";
            return Reply::page(500, page::says("That didn't work", text));
        }
        drop(inner);
        if let Some(provider) = self.provider(login) {
            if let Err(why) = provider.revoke(&*self.outside, &access, epoch()) {
                self.say(&format!("{} didn't end the access: {why}", login.name()));
            }
        }
        let text = "Your login isn't linked any more, and what the game saved for you is being \
                    deleted. You can close this page.";
        Reply::page(200, page::says("Your account is deleted", text))
    }
}
