//! `server.toml`: what whoever runs the server decides.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rbx_multiplayer::Relay;
use rbx_player::together::{Together, MOST_SEATS};
use serde::Deserialize;

use crate::{accounts, ai};

pub const FILE: &str = "server.toml";
const MOST_ROOMS: u16 = 64;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Config {
    pub name: String,
    pub port: u16,
    pub players: Option<u16>,
    pub rooms: u16,
    pub saves: PathBuf,
    pub logs: PathBuf,
    pub addresses: Vec<String>,
    pub local_network: bool,
    pub per_address: u16,
    pub relay: bool,
    pub relays: Vec<String>,
    pub banned: Vec<i64>,
    pub chat: Chat,
    pub accounts: accounts::settings::Settings,
    pub ai: ai::settings::Settings,
    pub shop: Shop,
    pub secrets: BTreeMap<String, Secret>,
}

/// What it takes to look at purchases from the phones' stores.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Shop {
    /// The service account's JSON key, a file in the server's folder.
    pub google_account: Option<PathBuf>,
    /// What the stores call the app, when it isn't what it was exported as.
    pub app_id: Option<String>,
    /// Takes purchases testers and the stores' reviewers make.
    pub sandbox: bool,
    /// Takes purchases from the made-up store, which nobody pays for.
    pub test_store: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Chat {
    pub words: Vec<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
pub enum Secret {
    Anywhere(String),
    For { value: String, domain: String },
}

impl Secret {
    pub fn value(&self) -> &str {
        match self {
            Secret::Anywhere(value) | Secret::For { value, .. } => value,
        }
    }

    /// The only website it may go to, if it was said.
    pub fn domain(&self) -> Option<&str> {
        match self {
            Secret::Anywhere(_) => None,
            Secret::For { domain, .. } => Some(domain),
        }
    }
}

// Never its value, wherever a config is printed.
impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}

impl Default for Config {
    fn default() -> Config {
        Config {
            name: String::new(),
            port: 7777,
            players: None,
            rooms: 4,
            saves: "saves".into(),
            logs: "logs".into(),
            addresses: Vec::new(),
            local_network: true,
            per_address: 8,
            relay: false,
            relays: Vec::new(),
            banned: Vec::new(),
            chat: Chat::default(),
            accounts: Default::default(),
            ai: Default::default(),
            shop: Shop::default(),
            secrets: BTreeMap::new(),
        }
    }
}

/// The file a new server starts with.
pub fn written(title: &str) -> String {
    let name = toml::Value::String(title.to_owned());
    format!(
        r#"# How this server runs. Change something, then start the server again.
# A line that starts with # is only a note.

# The name players see in their list.
name = {name}

# The port players come in by. Open it (UDP) in your firewall and router.
port = 7777

# How many players fit in one room. Without this line it's the number the
# game was exported with.
# players = 12

# How many rooms may run at once. A new one opens when the others are full,
# and closes a minute after its last player left. Each one is a whole copy of
# the game: count on a processor core and some memory for each.
rooms = 4

# Where the game's DataStores are kept. Back this folder up.
saves = "saves"
logs = "logs"

# The addresses players know this server by, for the invite it prints.
# addresses = ["play.example.com:7777"]

# Shows the server to players on the same network.
local_network = true

# Players from one internet address at once (a family, a classroom).
per_address = 8

# A relay helps players who can't reach this server straight away. If the
# port above is open you don't need one. It has to be a relay you run:
# docs/multiplayer.md says how. Without relays here, the ones the game was
# exported with are used.
relay = false
# relays = ["https://relay.example.com"]

# Players who can't come in, by the number the log shows next to their name.
banned = []

# Players always have ready-made phrases to say. Writing their own text is
# off until something looks at it first: a filter in the game's scripts
# (rbxnative.Chat:SetFilter), or the words you list here, which are covered
# with ###. A list alone misses a lot, so look in on your players.
[chat]
# words = ["badword", "worse word"]

# Players may log in to keep their progress on every device; nobody has to.
# docs/accounts-and-ai.md says what to set up at each company, step by step.
# A login is on once its lines are filled in, and when the game was exported
# with it.
[accounts]
# Where players' browsers find this server: a name of yours, with https.
# address = "https://play.example.com"
# Where the page itself listens. This is only for a web server in front of it
# (Caddy, nginx) that does the https. Without one, listen on 0.0.0.0:443 and
# fill in the two lines after it.
# listen = "127.0.0.1:8480"
# certificate = "certificate.pem"
# key = "key.pem"
# Only with a web server in front, which says whom a request is from.
# proxy = true
# Shown to players who want their account deleted, or to know what you keep.
# contact = "you@example.com"
# privacy = "https://example.com/privacy"

[accounts.google]
# client_id = "1234-abc.apps.googleusercontent.com"
# client_secret = "write it here"

[accounts.apple]
# services_id = "com.you.game.login"
# team_id = "ABCDE12345"
# key_id = "ABCDE12345"
# key_file = "AuthKey.p8"

[accounts.discord]
# client_id = "123456789012345678"
# client_secret = "write it here"

# Lets the game's scripts have text written (TextGenerator). You pay for it,
# so the limits here are yours to choose. A player is asked before anything
# they wrote goes to the company.
[ai]
# "anthropic", or "openai" for OpenAI and everybody whose API is like theirs.
# provider = "anthropic"
# Who the words go to, as players are told.
# company = "Anthropic"
# model = "claude-opus-5-6"
# The name of the line in [secrets] with the key.
# secret = "ai_key"
# Another address with the same API, up to the part before /chat/completions
# or /messages.
# url = "https://api.example.com/v1"
# Requests for one player, and for all of them in a day.
# per_minute = 6
# per_day = 100
# day_total = 2000
# Characters a player's words may have, tokens of an answer, seconds to wait.
# longest_prompt = 4000
# longest_answer = 500
# seconds = 45
# How much it thinks first, where the model has that: "low", "medium", "high".
# effort = "low"
# Whether Temperature, TopP and Seed are sent on. Not every model takes them.
# sampling = false
# For a game that sells something in its Android and iOS apps:
# docs/shop-and-ads.md says how. The server looks at every purchase itself
# before anybody gets anything. For the App Store it needs nothing more, for
# Google Play the key file of a service account, put in this folder.
[shop]
# google_account = "google-service-account.json"

# Takes test purchases too, which cost nothing. Turn it on while you try the
# game out and while Apple looks at it: their testers pay with test money.
sandbox = false

# Takes what the made-up store of a test build sells. Anybody with such a
# build gets everything for free.
test_store = false

# What your server scripts get from HttpService:GetSecret("name"). Players
# never see these. With a domain, a secret only goes to that website.
[secrets]
# api_key = "write it here"
# ai_key = {{ value = "write it here", domain = "api.example.com" }}
# shop_key = {{ value = "write it here", domain = "api.example.com" }}
"#
    )
}

impl Config {
    /// Reads `text`, with an error that never repeats the file: it may have
    /// secrets in it.
    pub fn parse(text: &str) -> Result<Config, String> {
        toml::from_str(text).map_err(|error| {
            let line = error.span().and_then(|span| text.get(..span.start));
            let line = line.map_or(1, |before| before.matches('\n').count() + 1);
            // Unknown names are listed in the message, values can be too.
            let why = match error.message() {
                why if why.starts_with("unknown field") => why.to_owned(),
                why if why.starts_with("duplicate") => why.to_owned(),
                _ => "this isn't written the way it should be".to_owned(),
            };
            format!("{FILE}, line {line}: {why}")
        })
    }

    /// The one in `folder`, made there the first time.
    pub fn read(folder: &Path, title: &str) -> Result<Config, String> {
        let path = folder.join(FILE);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let text = written(title);
                std::fs::write(&path, &text)
                    .map_err(|why| format!("{} can't be written: {why}", path.display()))?;
                text
            }
            Err(why) => return Err(format!("{} can't be read: {why}", path.display())),
        };
        Config::parse(&text)
    }

    /// What's wrong with it, all at once; files it names are in `folder`.
    pub fn check(&self, folder: &Path, together: &Together) -> Vec<String> {
        let mut wrong = Vec::new();
        if let Some(seats) = self.players.filter(|n| !(1..=MOST_SEATS).contains(n)) {
            wrong.push(format!(
                "players is {seats}: it goes from 1 to {MOST_SEATS}"
            ));
        }
        if !(1..=MOST_ROOMS).contains(&self.rooms) {
            wrong.push(format!(
                "rooms is {}: it goes from 1 to {MOST_ROOMS}",
                self.rooms
            ));
        }
        if self.per_address == 0 {
            wrong.push("per_address is 0: nobody could come in".to_owned());
        }
        for address in &self.addresses {
            let port = address
                .rsplit_once(':')
                .map(|(_, port)| port.parse::<u16>());
            if !matches!(port, Some(Ok(_))) {
                wrong.push(format!(
                    "{address} in addresses needs its port, like play.example.com:7777"
                ));
            }
        }
        for relay in self.relays.iter().filter(|r| !r.starts_with("https://")) {
            wrong.push(format!("{relay} in relays has to start with https://"));
        }
        if self.relay && self.relays.is_empty() && together.relays.is_empty() {
            wrong.push("relay is on, but there is no address in relays".to_owned());
        }
        wrong.extend(self.accounts.check(folder, together));
        wrong.extend(self.ai.check(&self.secrets));
        wrong
    }

    pub fn seats(&self, together: &Together) -> usize {
        usize::from(self.players.unwrap_or(together.seats).max(1))
    }

    pub fn relay(&self, together: &Together) -> Relay {
        match (self.relay, self.relays.is_empty()) {
            (false, _) => Relay::None,
            (true, true) => Relay::Own(together.relays.clone()),
            (true, false) => Relay::Own(self.relays.clone()),
        }
    }

    /// As `HttpService:GetSecret` takes them: value and domain.
    pub fn secrets(&self) -> std::collections::HashMap<String, (String, String)> {
        let pair = |secret: &Secret| {
            let domain = secret.domain().unwrap_or("*");
            (secret.value().to_owned(), domain.to_owned())
        };
        let all = self.secrets.iter();
        all.map(|(name, secret)| (name.clone(), pair(secret)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_it_writes_is_one_it_reads_with_nothing_wrong() {
        let config = Config::parse(&written("The \"Best\" Game")).unwrap();
        assert_eq!(config.name, "The \"Best\" Game");
        assert_eq!((config.port, config.rooms), (7777, 4));
        assert_eq!(
            config.check(Path::new("."), &Together::default()),
            Vec::<String>::new()
        );
        // The examples in it are right too.
        let on = |line: &str| match line.strip_prefix("# ") {
            Some(rest) if rest.contains(" = ") && !rest.contains(". ") => rest.to_owned(),
            _ => line.to_owned(),
        };
        let text: Vec<String> = written("Game").lines().map(on).collect();
        let config = Config::parse(&text.join("\n")).unwrap();
        assert_eq!(config.players, Some(12));
        assert_eq!(config.relays.len(), 1);
        assert_eq!(config.chat.words.len(), 2);
        assert!(config.shop.google_account.is_some());
        assert!(!config.shop.sandbox && !config.shop.test_store);
        let secrets = config.secrets();
        assert_eq!(secrets["api_key"].1, "*");
        assert_eq!(config.accounts.logins().len(), 3);
        assert!(config.ai.on() && config.ai.day_total == 2_000);
        assert_eq!(secrets["shop_key"].1, "api.example.com");
    }

    #[test]
    fn mistakes_are_found_without_giving_secrets_away() {
        let typo = Config::parse("name = \"a\"\nprot = 1\n").unwrap_err();
        assert!(typo.contains("line 2") && typo.contains("prot"), "{typo}");
        for text in [
            "[secrets]\nkey = { value = \"hunter2\" }\n",
            "[secrets]\nkey = \"hunter2\n",
            "[secrets]\nkey = hunter2\n",
        ] {
            let why = Config::parse(text).unwrap_err();
            assert!(!why.contains("hunter2"), "{why}");
        }
        let config = Config::parse(
            "players = 0\nrooms = 900\nrelay = true\naddresses = [\"example.com\"]\n",
        );
        assert_eq!(
            config
                .unwrap()
                .check(Path::new("."), &Together::default())
                .len(),
            4
        );
    }
}
