//! Which games there are to join: the servers the game came with, and who
//! is hosting on this network. Only looked for while somebody wants to know.

use std::time::{Duration, Instant};

use rbx_multiplayer::{lan, look, Listing, Looking, Reason, Ticket};
use serde_json::{json, Value};

use crate::together::{Mode, Together};

/// How long one ask is good for.
const LOOK: Duration = Duration::from_secs(6);
/// Between two questions to the same server.
const AGAIN: Duration = Duration::from_secs(8);

#[derive(Default)]
struct Server {
    asking: Option<Looking>,
    asked: Option<Instant>,
    answer: Option<Result<(Listing, Duration), Reason>>,
}

#[derive(Default)]
pub(super) struct Look {
    until: Option<Instant>,
    search: Option<lan::Search>,
    /// As in [`Together::servers`].
    servers: Vec<Server>,
}

impl Look {
    pub fn on(&mut self) {
        self.until = Some(Instant::now() + LOOK);
    }

    pub fn is_on(&self) -> bool {
        self.until.is_some()
    }

    /// Takes in the answers and asks again where it is time to; `free` while
    /// the player is nowhere yet.
    pub fn turn(&mut self, together: &Together, free: bool) {
        let now = Instant::now();
        self.until = self.until.filter(|until| *until > now);
        self.servers
            .resize_with(together.servers.len(), Server::default);
        for (server, known) in self.servers.iter_mut().zip(&together.servers) {
            if let Some(answer) = server.asking.as_ref().and_then(Looking::poll) {
                server.answer = Some(answer);
                server.asking = None;
            }
            let due = server.asked.is_none_or(|asked| now - asked > AGAIN);
            if free && self.until.is_some() && server.asking.is_none() && due {
                server.asked = Some(now);
                server.asking = Some(look(
                    together.relay(),
                    known.ticket.clone(),
                    together.game(),
                ));
            }
        }
        if !free || self.until.is_none() {
            self.search = None;
        } else if self.search.is_none() {
            self.search = lan::Search::start(&together.game()).ok();
        }
    }

    pub fn nearby(&self, together: &Together) -> Vec<Value> {
        let found = self.search.as_ref().map(lan::Search::found);
        (found.unwrap_or_default().iter())
            .map(|found| {
                json!({
                    "name": title(together.mode, &found.listing.name),
                    "players": found.listing.players,
                    "seats": found.listing.seats,
                    "code": found.ticket.to_string(),
                })
            })
            .collect()
    }

    pub fn servers(&self, together: &Together) -> Vec<Value> {
        (together.servers.iter().enumerate())
            .map(|(at, server)| {
                let answer = self.servers.get(at).and_then(|s| s.answer.as_ref());
                let mut one = json!({
                    "name": server.name,
                    "code": server.ticket.to_string(),
                });
                match answer {
                    Some(Ok((listing, trip))) => {
                        one["players"] = listing.players.into();
                        one["seats"] = listing.seats.into();
                        one["ping"] = (trip.as_millis() as u64).into();
                    }
                    Some(Err(_)) => one["gone"] = true.into(),
                    None => {}
                }
                one
            })
            .collect()
    }

    /// What the list calls the game `ticket` goes to, if it is on it.
    pub fn name_of(&self, together: &Together, ticket: &Ticket) -> Option<String> {
        let host = ticket.host();
        let known = together.servers.iter().find(|s| s.ticket.host() == host);
        if let Some(server) = known {
            return Some(server.name.clone());
        }
        let found = self.search.as_ref()?.found();
        let found = found.into_iter().find(|f| f.ticket.host() == host)?;
        Some(title(together.mode, &found.listing.name))
    }
}

/// A friend's game is called by who hosts it.
fn title(mode: Mode, name: &str) -> String {
    match mode {
        Mode::Friends => format!("{name}\u{2019}s game"),
        _ => name.to_owned(),
    }
}
