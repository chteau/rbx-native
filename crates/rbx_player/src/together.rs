//! How a game is played with others, as chosen when it was exported: alone,
//! with friends in one player's own game, or on servers the developer runs.
//! The scripts are the same in all three.

use rbx_multiplayer::{GameId, Relay, Ticket};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Solo,
    /// A player opens their own game to others.
    Friends,
    /// Everybody goes to a server; the players' copy has none of its code.
    Server,
}

impl Mode {
    pub fn parse(name: &str) -> Option<Mode> {
        Some(match name.to_ascii_lowercase().as_str() {
            "solo" => Mode::Solo,
            "friends" => Mode::Friends,
            "server" => Mode::Server,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Mode::Solo => "Solo",
            Mode::Friends => "Friends",
            Mode::Server => "Server",
        }
    }
}

/// Whom a player can log in with, in a game played on a server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Login {
    Google,
    Apple,
    Discord,
}

impl Login {
    pub const ALL: [Login; 3] = [Login::Google, Login::Apple, Login::Discord];

    pub fn name(self) -> &'static str {
        match self {
            Login::Google => "Google",
            Login::Apple => "Apple",
            Login::Discord => "Discord",
        }
    }

    pub fn parse(name: &str) -> Option<Login> {
        let mut all = Login::ALL.into_iter();
        all.find(|login| login.name().eq_ignore_ascii_case(name))
    }
}

/// A server players find in the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    pub name: String,
    /// See [`Ticket`].
    pub ticket: Ticket,
}

/// What every copy of the game knows of its multiplayer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Together {
    pub mode: Mode,
    /// Players at once.
    pub seats: u16,
    /// The app's id, and the checksum of the place it was exported from:
    /// two copies play together when both are the same.
    pub id: String,
    pub build: [u8; 32],
    pub servers: Vec<Server>,
    /// The developer's own relays.
    pub relays: Vec<String>,
    /// The logins this copy offers, as far as its server has them too.
    pub logins: Vec<Login>,
}

/// The most players a game may be exported for.
pub const MOST_SEATS: u16 = 200;
const SEATS: u16 = 8;
const MOST_LISTED: usize = 32;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Option<[u8; 32]> {
    let mut out = [0; 32];
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    for (at, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[at * 2..at * 2 + 2], 16).ok()?;
    }
    Some(out)
}

impl Together {
    pub fn game(&self) -> GameId {
        GameId {
            id: self.id.clone(),
            checksum: self.build,
        }
    }

    pub fn relay(&self) -> Relay {
        match self.relays.is_empty() {
            true => Relay::None,
            false => Relay::Own(self.relays.clone()),
        }
    }

    /// The logins as [`rbx_sim::own::Own`] has them.
    pub fn login_names(&self) -> Vec<String> {
        let all = self.logins.iter();
        all.map(|login| login.name().to_owned()).collect()
    }

    pub(crate) fn to_json(&self) -> Value {
        if self.mode == Mode::Solo {
            return Value::Null;
        }
        let servers = self.servers.iter();
        json!({
            "mode": self.mode.name(),
            "seats": self.seats,
            "id": self.id,
            "build": hex(&self.build),
            "servers": servers
                .map(|server| json!([server.name, server.ticket.to_string()]))
                .collect::<Vec<_>>(),
            "relays": self.relays,
            "logins": self.login_names(),
        })
    }

    /// What `value` says, as far as it makes sense: anything off, and the
    /// game is one for a single player.
    pub(crate) fn from_json(value: &Value) -> Together {
        let read = || {
            let list = |name: &str| value[name].as_array().cloned().unwrap_or_default();
            let server = |entry: &Value| {
                Some(Server {
                    name: crate::bundle::clean_title(entry[0].as_str()?),
                    ticket: entry[1].as_str()?.parse().ok()?,
                })
            };
            let relay = |url: &Value| {
                let url = url.as_str().filter(|url| url.starts_with("https://"));
                url.map(str::to_owned)
            };
            let mode = Mode::parse(value["mode"].as_str()?)?;
            Some(Together {
                mode,
                seats: value["seats"]
                    .as_u64()
                    .map_or(SEATS, |seats| seats.clamp(1, MOST_SEATS.into()) as u16),
                id: value["id"].as_str()?.chars().take(200).collect(),
                build: unhex(value["build"].as_str()?)?,
                servers: list("servers")
                    .iter()
                    .filter_map(server)
                    .take(MOST_LISTED)
                    .collect(),
                relays: (list("relays").iter())
                    .filter_map(relay)
                    .take(MOST_LISTED)
                    .collect(),
                logins: (list("logins").iter())
                    .filter_map(|name| Login::parse(name.as_str()?))
                    .take(Login::ALL.len())
                    .collect(),
            })
        };
        read()
            .filter(|together| together.mode != Mode::Solo)
            .unwrap_or_default()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::LazyLock;

    use rbx_multiplayer::Identity;

    use super::*;

    pub(crate) fn sample() -> Together {
        // One key for the whole run: samples are compared.
        static KEY: LazyLock<String> = LazyLock::new(|| Identity::fleeting().key());
        let ticket = format!("{}@play.example.com:7777", *KEY);
        Together {
            mode: Mode::Server,
            seats: 20,
            id: "com.example.game".into(),
            build: [0xA7; 32],
            servers: vec![Server {
                name: "Europe".into(),
                ticket: ticket.parse().unwrap(),
            }],
            relays: vec!["https://relay.example.com".into()],
            logins: vec![Login::Google, Login::Apple],
        }
    }

    #[test]
    fn it_reads_back_and_nonsense_is_a_game_for_one() {
        let together = sample();
        assert_eq!(Together::from_json(&together.to_json()), together);
        assert_eq!(together.game().checksum, [0xA7; 32]);
        assert_eq!(Together::default().to_json(), Value::Null);
        for wrong in [json!(null), json!({ "mode": "Server" }), json!([1])] {
            assert_eq!(Together::from_json(&wrong), Together::default());
        }
        let mut odd = together.to_json();
        odd["seats"] = json!(9_000_000);
        odd["servers"] = json!([["x", "not a ticket"], 4]);
        odd["relays"] = json!(["http://plain.example.com"]);
        odd["logins"] = json!(["Friendster", 7]);
        let odd = Together::from_json(&odd);
        assert_eq!(odd.seats, MOST_SEATS);
        assert!(odd.servers.is_empty() && odd.relays.is_empty() && odd.logins.is_empty());
    }
}
