//! `[accounts]` in `server.toml`: where players' browsers find this server,
//! and what each company knows it by.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use rbx_player::together::{Login, Together};
use serde::Deserialize;

use super::provider::{Provider, Secret};
use super::tls;

/// Text that isn't shown where a config is printed.
#[derive(Clone, Default, Deserialize)]
#[serde(transparent)]
pub struct Hidden(pub String);

impl std::fmt::Debug for Hidden {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("(hidden)")
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Settings {
    pub address: String,
    pub listen: String,
    pub certificate: Option<PathBuf>,
    pub key: Option<PathBuf>,
    pub proxy: bool,
    pub contact: String,
    pub privacy: String,
    pub google: Client,
    pub apple: Apple,
    pub discord: Client,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Client {
    pub client_id: String,
    pub client_secret: Hidden,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Apple {
    pub services_id: String,
    pub team_id: String,
    pub key_id: String,
    pub key_file: PathBuf,
}

/// The host in `address`, when it is one players' browsers and the
/// companies take: `https://` and a name. This machine will do for trying.
fn host_of(address: &str) -> Option<(&str, bool)> {
    let (rest, plain) = match address.strip_prefix("https://") {
        Some(rest) => (rest, false),
        None => (address.strip_prefix("http://")?, true),
    };
    let (host, port) = match rest.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (rest, None),
    };
    let name = host
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.');
    let fits = !host.is_empty() && name && port.is_none_or(|port| port.parse::<u16>().is_ok());
    let here = host == "localhost";
    (fits && (!plain || here)).then_some((host, here))
}

impl Settings {
    fn filled(&self, login: Login) -> bool {
        match login {
            Login::Google => !self.google.client_id.is_empty(),
            Login::Apple => !self.apple.services_id.is_empty(),
            Login::Discord => !self.discord.client_id.is_empty(),
        }
    }

    /// The logins that are set up.
    pub fn logins(&self) -> Vec<Login> {
        let all = Login::ALL.into_iter();
        all.filter(|login| self.filled(*login)).collect()
    }

    fn table(login: Login) -> String {
        format!("[accounts.{}]", login.name().to_lowercase())
    }

    /// What's wrong with it, for a server in `folder` whose players' copies
    /// know `together`.
    pub fn check(&self, folder: &Path, together: &Together) -> Vec<String> {
        let mut wrong = Vec::new();
        let on = self.logins();
        for login in &together.logins {
            // Apple's went along by itself, for iPhones: see `notes`.
            if !on.contains(login) && *login != Login::Apple {
                wrong.push(format!(
                    "the game offers to log in with {0}, but {1} isn't filled in",
                    login.name(),
                    Settings::table(*login)
                ));
            }
        }
        if on.is_empty() {
            return wrong;
        }
        let host = host_of(&self.address);
        match host {
            None => wrong.push(
                "address in [accounts] has to be https:// and this server's name, like \
                 https://play.example.com, with nothing behind it"
                    .to_owned(),
            ),
            Some((host, _)) if host.bytes().all(|b| b.is_ascii_digit() || b == b'.') => wrong.push(
                format!("address in [accounts] is {host}: Google and Apple only take a name"),
            ),
            Some((_, true)) if on.contains(&Login::Apple) => {
                wrong.push("Apple's login doesn't work on localhost: it needs a real name".into());
            }
            Some(_) => {}
        }
        if self.listen.parse::<SocketAddr>().is_err() {
            wrong.push(format!(
                "listen in [accounts] is \"{}\": it takes an address and a port, like 0.0.0.0:443",
                self.listen
            ));
        }
        match (&self.certificate, &self.key) {
            (Some(certificate), Some(key)) => {
                if let Err(why) = tls::Files::new(folder.join(certificate), folder.join(key)).read()
                {
                    wrong.push(why);
                }
            }
            (None, None) => {
                let here = host.is_some_and(|(_, here)| here);
                if !self.proxy && !here {
                    wrong.push(
                        "[accounts] has no certificate and no key: fill both in, or set \
                         proxy = true if a web server in front of this one has them"
                            .to_owned(),
                    );
                }
            }
            _ => wrong.push("[accounts] needs both certificate and key, or neither".to_owned()),
        }
        if !self.privacy.is_empty() && rbx_sim::own::safe_link(&self.privacy).is_none() {
            wrong.push("privacy in [accounts] has to be an https:// address".to_owned());
        }
        for login in on {
            if let Err(why) = self.provider(login, folder) {
                wrong.push(why);
            }
        }
        wrong
    }

    /// What isn't wrong but should be known.
    pub fn notes(&self, together: &Together) -> Vec<String> {
        let mut notes = Vec::new();
        let on = self.logins();
        if on.is_empty() {
            return notes;
        }
        if !on.contains(&Login::Apple) {
            notes.push(
                "Apple's login isn't set up, so iPhones offer no login at all: the App Store \
                 (guideline 4.8) wants it beside Google's and Discord's"
                    .to_owned(),
            );
        }
        for login in &on {
            if !together.logins.contains(login) {
                notes.push(format!(
                    "{0}'s login is set up, but the players' copies don't show it: export the \
                     game again with --login {1}",
                    login.name(),
                    login.name().to_lowercase()
                ));
            }
        }
        if self.contact.is_empty() {
            notes.push(
                "contact in [accounts] is empty: Google Play wants the page to delete an \
                 account to say who runs the game"
                    .to_owned(),
            );
        }
        let open = self.listen.parse::<SocketAddr>();
        if self.proxy && open.is_ok_and(|at| !at.ip().is_loopback()) {
            notes.push(format!(
                "[accounts] trusts what a web server in front says about who asks, and listens \
                 on {}: make sure only that web server gets there",
                self.listen
            ));
        }
        let host = match host_of(&self.address) {
            Some(_) => &self.address,
            None => return notes,
        };
        for login in on {
            notes.push(format!(
                "{}: the return address to register is {host}/back/{}",
                login.name(),
                login.name().to_lowercase()
            ));
        }
        notes
    }

    /// `login` as this server talks to it, or what is missing.
    pub fn provider(&self, login: Login, folder: &Path) -> Result<Provider, String> {
        let table = Settings::table(login);
        let missing = |what: &str| format!("{what} in {table} is empty");
        let client = |client: &Client| match client.client_secret.0.is_empty() {
            true => Err(missing("client_secret")),
            false => Ok(Provider::new(
                login,
                client.client_id.clone(),
                Secret::Plain(client.client_secret.0.clone()),
            )),
        };
        match login {
            Login::Google => client(&self.google),
            Login::Discord => client(&self.discord),
            Login::Apple => {
                let apple = &self.apple;
                for (name, value) in [("team_id", &apple.team_id), ("key_id", &apple.key_id)] {
                    if value.is_empty() {
                        return Err(missing(name));
                    }
                }
                let path = folder.join(&apple.key_file);
                let pem = std::fs::read(&path)
                    .map_err(|why| format!("key_file in {table}, {}: {why}", path.display()))?;
                let secret =
                    Secret::apple(&apple.team_id, &apple.key_id, &pem).ok_or_else(|| {
                        format!(
                            "key_file in {table}, {}: this isn't the .p8 key Apple gives",
                            path.display()
                        )
                    })?;
                Ok(Provider::new(login, apple.services_id.clone(), secret))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_names_a_browser_and_the_companies_take() {
        assert_eq!(
            host_of("https://play.example.com"),
            Some(("play.example.com", false))
        );
        assert!(host_of("https://play.example.com:8443").is_some());
        assert_eq!(host_of("http://localhost:8080"), Some(("localhost", true)));
        for wrong in [
            "",
            "play.example.com",
            "http://play.example.com",
            "https://play.example.com/",
            "https://play.example.com/game",
            "https://a@b.example",
            "https://play.example.com:99999",
            "https://",
        ] {
            assert_eq!(host_of(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn what_is_missing_is_said_all_at_once_and_never_a_secret() {
        let together = Together {
            logins: vec![Login::Google, Login::Apple],
            ..Together::default()
        };
        let none = Settings::default();
        let folder = Path::new(".");
        let wrong = none.check(folder, &together);
        assert_eq!(wrong.len(), 1, "{wrong:?}");
        assert!(wrong[0].contains("[accounts.google]"));
        assert!(none.check(folder, &Together::default()).is_empty());

        let mut half = Settings::default();
        half.google.client_id = "id".into();
        let wrong = half.check(folder, &together).join("\n");
        for part in ["address", "listen", "certificate", "client_secret"] {
            assert!(wrong.contains(part), "{part}: {wrong}");
        }

        half.google.client_secret = Hidden("hunter2".into());
        half.address = "https://play.example.com".into();
        half.listen = "127.0.0.1:8080".into();
        half.proxy = true;
        assert_eq!(half.check(folder, &together), Vec::<String>::new());
        assert!(!format!("{half:?}").contains("hunter2"));
        let notes = half.notes(&together).join("\n");
        assert!(notes.contains("4.8"), "{notes}");
        assert!(notes.contains("https://play.example.com/back/google"));
    }
}
