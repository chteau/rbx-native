//! What a room has to do with accounts and the AI: a player who comes and
//! goes, what their copies ask, and what the scripts hear of it. Without
//! either set up, nothing.

use std::sync::Arc;

use rbx_lua::server::TextModel;
use serde_json::Value;

use crate::accounts::{Accounts, Word};
use crate::ai::{Ai, ForRoom};

#[derive(Default)]
pub struct People {
    pub accounts: Option<Arc<Accounts>>,
    pub ai: Option<Arc<Ai>>,
}

#[derive(Default)]
pub struct Heard {
    /// For the scripts: `own/Doorman.luau` knows each by its `what`.
    pub said: Vec<Value>,
    /// Players who are somebody else from now on, and have to come in again.
    pub again: Vec<i64>,
}

impl People {
    /// Which player the device with `key` is; `native` is the one the key
    /// makes.
    pub fn who(&self, key: &str, native: i64) -> Result<i64, String> {
        match &self.accounts {
            Some(accounts) => accounts.who(key, native),
            None => Ok(native),
        }
    }

    /// Who writes text for `room`'s scripts.
    pub fn writer(&self, room: u32) -> Option<Arc<dyn TextModel>> {
        let ai = Arc::clone(self.ai.as_ref()?);
        Some(Arc::new(ForRoom { ai, room }))
    }

    /// `user` is about to be in `room`; gives what its scripts hear first.
    pub fn came(&self, user: i64, key: &str, native: i64, room: u32) -> Vec<Value> {
        let mut said = Vec::new();
        if let Some(accounts) = &self.accounts {
            said.push(accounts.came(user, key, native, room));
        }
        if let Some(ai) = &self.ai {
            said.push(ai.came(user));
        }
        said
    }

    pub fn went(&self, user: i64, room: u32) {
        if let Some(accounts) = &self.accounts {
            accounts.went(user, room);
        }
    }

    /// What `room`'s `rbxnative` asks: only a player's own words in `value`
    /// are the player's, the number is who the server knows them as.
    pub fn asked(&self, room: u32, name: &str, value: &Value) {
        let Some(user) = value["user"].as_f64().map(|user| user as i64) else {
            return;
        };
        match (name, &self.accounts, &self.ai) {
            ("Account", Some(accounts), _) => {
                let what = value["what"].as_str().unwrap_or_default();
                accounts.ask(user, what, &value["value"]);
            }
            ("Deleted", Some(accounts), ai) => {
                accounts.deleted(user, value["done"] == true);
                if let Some(ai) = ai {
                    ai.forget(user);
                }
            }
            ("Agree", _, Some(ai)) => {
                if let Some(yes) = value["yes"].as_bool() {
                    ai.agree(room, user, yes);
                }
            }
            _ => {}
        }
    }

    pub fn heard(&self, room: u32) -> Heard {
        let mut heard = Heard::default();
        if let Some(accounts) = &self.accounts {
            for word in accounts.heard(room) {
                match word {
                    Word::Say(value) => heard.said.push(value),
                    Word::Again(user) => heard.again.push(user),
                }
            }
        }
        if let Some(ai) = &self.ai {
            heard.said.extend(ai.heard(room));
        }
        heard
    }
}
