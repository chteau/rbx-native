//! Logins on their way: from the press of a button in the game, through the
//! player's browser and the company's page, to the code typed back into the
//! game. Everything here works once, for a few minutes.
//!
//! The code is what ties the browser to the game. Without it, somebody could
//! send a friend the link of their own login and end up in the friend's
//! account; or lure them into an account that isn't theirs.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use rbx_player::together::Login;

use crate::random;
use crate::rate::Rate;

/// From the press of the button to the code.
const LASTS: Duration = Duration::from_secs(600);
/// Logins under way at once, whoever they are of.
const MOST: usize = 2_000;
/// Times one link may be opened: a page reloaded, a second browser.
const MOST_TRIPS: u8 = 5;
const MOST_TRIES: u8 = 5;

/// What a login is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// The player with this id, in the game.
    Play(i64),
    /// The web page where accounts are deleted.
    Delete,
}

struct Attempt {
    login: Login,
    purpose: Purpose,
    began: Instant,
    trips: u8,
    tries: u8,
    /// Who the company says it is, and the code that says it's the same
    /// person in the game.
    found: Option<(String, String)>,
}

struct Trip {
    door: String,
    login: Login,
    cookie: String,
    nonce: String,
    verifier: String,
    began: Instant,
}

/// What a browser leaves with.
pub struct Leaving {
    pub login: Login,
    pub state: String,
    pub cookie: String,
    pub nonce: String,
    pub verifier: String,
}

/// What one comes back to.
#[derive(Debug)]
pub struct Back {
    pub door: String,
    pub nonce: String,
    pub verifier: String,
    pub purpose: Purpose,
}

/// An account about to be deleted on the web page, once they say so.
struct Asked {
    cookie: String,
    login: Login,
    subject: String,
    access: String,
    began: Instant,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Typed {
    Right {
        login: Login,
        subject: String,
    },
    Wrong,
    /// Too many tries, or nothing to type a code for.
    Over,
}

/// Why there is no login.
#[derive(Debug, PartialEq, Eq)]
pub enum No {
    TooOften,
    /// Used, too old, or never there.
    Gone,
}

pub struct Desk {
    attempts: HashMap<String, Attempt>,
    trips: HashMap<String, Trip>,
    asked: HashMap<String, Asked>,
    often: Rate<i64>,
}

impl Default for Desk {
    fn default() -> Desk {
        Desk {
            attempts: HashMap::new(),
            trips: HashMap::new(),
            asked: HashMap::new(),
            often: Rate::new(6, LASTS),
        }
    }
}

impl Desk {
    fn sweep(&mut self, now: Instant) {
        let fresh = |began: Instant| now.saturating_duration_since(began) < LASTS;
        self.attempts.retain(|_, attempt| fresh(attempt.began));
        self.trips.retain(|_, trip| fresh(trip.began));
        self.asked.retain(|_, asked| fresh(asked.began));
    }

    /// Begins a login; the end of its link.
    pub fn start(&mut self, purpose: Purpose, login: Login, now: Instant) -> Result<String, No> {
        self.sweep(now);
        if let Purpose::Play(user) = purpose {
            if !self.often.allow(user, now) {
                return Err(No::TooOften);
            }
            self.stop(user);
        }
        if self.attempts.len() >= MOST {
            return Err(No::TooOften);
        }
        let door = random::token();
        self.attempts.insert(
            door.clone(),
            Attempt {
                login,
                purpose,
                began: now,
                trips: 0,
                tries: 0,
                found: None,
            },
        );
        Ok(door)
    }

    /// Ends the login `user` had under way.
    pub fn stop(&mut self, user: i64) {
        let theirs = Purpose::Play(user);
        self.attempts.retain(|_, attempt| attempt.purpose != theirs);
    }

    /// A browser opened the link.
    pub fn leave(&mut self, door: &str, now: Instant) -> Result<Leaving, No> {
        self.sweep(now);
        let attempt = self.attempts.get_mut(door).ok_or(No::Gone)?;
        if attempt.found.is_some() || attempt.trips >= MOST_TRIPS {
            return Err(No::Gone);
        }
        attempt.trips += 1;
        let leaving = Leaving {
            login: attempt.login,
            state: random::token(),
            cookie: random::token(),
            nonce: random::token(),
            verifier: random::token(),
        };
        self.trips.insert(
            leaving.state.clone(),
            Trip {
                door: door.to_owned(),
                login: leaving.login,
                cookie: leaving.cookie.clone(),
                nonce: leaving.nonce.clone(),
                verifier: leaving.verifier.clone(),
                began: now,
            },
        );
        Ok(leaving)
    }

    /// It's back from `login`. Whatever comes of it, `state` is used up: the
    /// same link again finds nothing.
    pub fn back(
        &mut self,
        login: Login,
        state: &str,
        cookie: &str,
        now: Instant,
    ) -> Result<Back, No> {
        self.sweep(now);
        let trip = self.trips.remove(state).ok_or(No::Gone)?;
        // Another browser than the one that left, or another company's page.
        if trip.login != login || !random::same(&trip.cookie, cookie) {
            return Err(No::Gone);
        }
        let attempt = self.attempts.get(&trip.door).ok_or(No::Gone)?;
        if attempt.found.is_some() {
            return Err(No::Gone);
        }
        Ok(Back {
            purpose: attempt.purpose.clone(),
            door: trip.door,
            nonce: trip.nonce,
            verifier: trip.verifier,
        })
    }

    /// The company said who it is: the code to type in the game, and in
    /// whose.
    pub fn found(
        &mut self,
        door: &str,
        subject: String,
        now: Instant,
    ) -> Result<(i64, String), No> {
        self.sweep(now);
        let attempt = self.attempts.get_mut(door).ok_or(No::Gone)?;
        let Purpose::Play(user) = attempt.purpose else {
            return Err(No::Gone);
        };
        if attempt.found.is_some() {
            return Err(No::Gone);
        }
        let code = random::digits();
        attempt.found = Some((subject, code.clone()));
        Ok((user, code))
    }

    /// `user` typed `code` in the game.
    pub fn typed(&mut self, user: i64, code: &str, now: Instant) -> Typed {
        self.sweep(now);
        let theirs = Purpose::Play(user);
        let mut attempts = self.attempts.iter_mut();
        let Some((door, attempt)) = attempts.find(|(_, a)| a.purpose == theirs) else {
            return Typed::Over;
        };
        let door = door.clone();
        attempt.tries += 1;
        let right = match &attempt.found {
            Some((subject, known)) if random::same(known, code) => Some(subject.clone()),
            _ => None,
        };
        let (login, over) = (attempt.login, attempt.tries >= MOST_TRIES);
        match right {
            Some(subject) => {
                self.attempts.remove(&door);
                Typed::Right { login, subject }
            }
            None if over => {
                self.attempts.remove(&door);
                Typed::Over
            }
            None => Typed::Wrong,
        }
    }

    /// The web page's login is done: a word that deletes the account, for
    /// the browser with `cookie`.
    pub fn ask(
        &mut self,
        door: &str,
        cookie: String,
        login: Login,
        subject: String,
        access: String,
        now: Instant,
    ) -> Result<String, No> {
        self.sweep(now);
        let attempt = self.attempts.remove(door).ok_or(No::Gone)?;
        if attempt.purpose != Purpose::Delete {
            return Err(No::Gone);
        }
        let word = random::token();
        self.asked.insert(
            word.clone(),
            Asked {
                cookie,
                login,
                subject,
                access,
                began: now,
            },
        );
        Ok(word)
    }

    /// They said yes: whose account goes, and the access to end with it.
    pub fn agreed(
        &mut self,
        word: &str,
        cookie: &str,
        now: Instant,
    ) -> Result<(Login, String, String), No> {
        self.sweep(now);
        let asked = self.asked.remove(word).ok_or(No::Gone)?;
        if !random::same(&asked.cookie, cookie) {
            return Err(No::Gone);
        }
        Ok((asked.login, asked.subject, asked.access))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn begun(desk: &mut Desk, user: i64, now: Instant) -> (String, Leaving) {
        let door = desk.start(Purpose::Play(user), Login::Google, now).unwrap();
        let leaving = desk.leave(&door, now).unwrap();
        (door, leaving)
    }

    #[test]
    fn a_login_goes_out_comes_back_once_and_needs_its_code() {
        let (mut desk, now) = (Desk::default(), Instant::now());
        let (door, out) = begun(&mut desk, 7, now);
        let back = desk.back(Login::Google, &out.state, &out.cookie, now);
        assert_eq!(back.unwrap().door, door);
        let again = desk.back(Login::Google, &out.state, &out.cookie, now);
        assert_eq!(again.unwrap_err(), No::Gone, "the same link twice");

        let (user, code) = desk.found(&door, "sub".into(), now).unwrap();
        assert_eq!(user, 7);
        assert!(desk.leave(&door, now).is_err(), "nobody else through it");
        assert!(desk.found(&door, "other".into(), now).is_err());
        assert_eq!(desk.typed(8, &code, now), Typed::Over, "not their login");
        assert_eq!(desk.typed(7, "", now), Typed::Wrong);
        let right = Typed::Right {
            login: Login::Google,
            subject: "sub".into(),
        };
        assert_eq!(desk.typed(7, &code, now), right);
        assert_eq!(desk.typed(7, &code, now), Typed::Over, "once");
    }

    #[test]
    fn another_browser_or_company_doesnt_get_in() {
        let (mut desk, now) = (Desk::default(), Instant::now());
        let (_, out) = begun(&mut desk, 7, now);
        assert!(desk.back(Login::Google, &out.state, "", now).is_err());
        // And the state is used up even so.
        assert!(desk
            .back(Login::Google, &out.state, &out.cookie, now)
            .is_err());
        let (_, out) = begun(&mut desk, 7, now);
        assert!(desk
            .back(Login::Discord, &out.state, &out.cookie, now)
            .is_err());
    }

    #[test]
    fn codes_cant_be_guessed_and_nothing_lasts() {
        let (mut desk, now) = (Desk::default(), Instant::now());
        let (door, _) = begun(&mut desk, 7, now);
        let (_, code) = desk.found(&door, "sub".into(), now).unwrap();
        for _ in 1..MOST_TRIES {
            assert_eq!(desk.typed(7, "x", now), Typed::Wrong);
        }
        assert_eq!(desk.typed(7, "x", now), Typed::Over);
        assert_eq!(desk.typed(7, &code, now), Typed::Over);

        let (door, out) = begun(&mut desk, 8, now);
        let late = now + LASTS;
        assert!(desk.leave(&door, late).is_err());
        assert!(desk
            .back(Login::Google, &out.state, &out.cookie, late)
            .is_err());
    }

    #[test]
    fn nobody_starts_logins_all_day() {
        let (mut desk, now) = (Desk::default(), Instant::now());
        for _ in 0..6 {
            assert!(desk.start(Purpose::Play(7), Login::Apple, now).is_ok());
        }
        assert_eq!(desk.attempts.len(), 1, "a new one ends the last");
        let more = desk.start(Purpose::Play(7), Login::Apple, now);
        assert_eq!(more, Err(No::TooOften));
        assert!(desk.start(Purpose::Play(8), Login::Apple, now).is_ok());
    }

    #[test]
    fn deleting_takes_the_browser_that_logged_in() {
        let (mut desk, now) = (Desk::default(), Instant::now());
        let door = desk.start(Purpose::Delete, Login::Google, now).unwrap();
        let ask = |desk: &mut Desk, door: &str| {
            let (subject, access) = ("sub".into(), "access".into());
            desk.ask(door, "cookie".into(), Login::Google, subject, access, now)
        };
        let word = ask(&mut desk, &door).unwrap();
        assert!(ask(&mut desk, &door).is_err());
        assert!(desk.agreed(&word, "other", now).is_err());
        assert!(desk.agreed(&word, "cookie", now).is_err(), "used up");
        // A login of the game's isn't one for the page.
        let (door, _) = begun(&mut desk, 7, now);
        assert!(ask(&mut desk, &door).is_err());
    }
}
