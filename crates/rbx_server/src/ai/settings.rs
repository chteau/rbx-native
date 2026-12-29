//! `[ai]` in `server.toml`: who writes text for the game's scripts, and how
//! much of it.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::config::Secret;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `/chat/completions`, as OpenAI has it and many others copy it.
    OpenAi,
    /// Anthropic's Messages API.
    Anthropic,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Settings {
    pub provider: String,
    pub company: String,
    pub model: String,
    pub secret: String,
    pub url: String,
    pub per_minute: u32,
    pub per_day: u32,
    pub day_total: u32,
    pub longest_prompt: usize,
    pub longest_answer: u32,
    pub seconds: u64,
    pub effort: String,
    pub sampling: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            provider: String::new(),
            company: String::new(),
            model: String::new(),
            secret: String::new(),
            url: String::new(),
            per_minute: 6,
            per_day: 100,
            day_total: 2_000,
            longest_prompt: 4_000,
            longest_answer: 500,
            seconds: 45,
            effort: String::new(),
            sampling: false,
        }
    }
}

/// The host a key would be sent to, for an address it may be sent to at all:
/// nobody reads along, or it stays on this machine.
fn host_of(url: &str) -> Option<&str> {
    let (rest, plain) = match url.strip_prefix("https://") {
        Some(rest) => (rest, false),
        None => (url.strip_prefix("http://")?, true),
    };
    let host = rest.split(['/', ':', '?', '#']).next()?;
    let fits = !host.is_empty() && url.bytes().all(|b| b.is_ascii_graphic()) && !url.contains('@');
    (fits && (!plain || matches!(host, "localhost" | "127.0.0.1"))).then_some(host)
}

impl Settings {
    pub fn on(&self) -> bool {
        !self.provider.is_empty()
    }

    pub fn kind(&self) -> Option<Kind> {
        match self.provider.as_str() {
            "openai" => Some(Kind::OpenAi),
            "anthropic" => Some(Kind::Anthropic),
            _ => None,
        }
    }

    /// Where requests go, without the end each kind has.
    pub fn base(&self) -> &str {
        match (self.url.as_str(), self.kind()) {
            ("", Some(Kind::Anthropic)) => "https://api.anthropic.com/v1",
            ("", _) => "https://api.openai.com/v1",
            (url, _) => url.trim_end_matches('/'),
        }
    }

    /// The key, if there is one: a model on this machine needs none.
    pub fn key(&self, secrets: &BTreeMap<String, Secret>) -> Option<String> {
        secrets
            .get(&self.secret)
            .map(|secret| secret.value().to_owned())
    }

    pub fn check(&self, secrets: &BTreeMap<String, Secret>) -> Vec<String> {
        let mut wrong = Vec::new();
        if !self.on() {
            return wrong;
        }
        if self.kind().is_none() {
            wrong.push("provider in [ai] is either \"openai\" or \"anthropic\"".to_owned());
        }
        if self.model.is_empty() {
            wrong.push("model in [ai] is empty".to_owned());
        }
        if self.company.is_empty() {
            wrong.push(
                "company in [ai] is empty: players are asked whether their words may go there"
                    .to_owned(),
            );
        }
        let host = host_of(self.base());
        if host.is_none() {
            wrong.push("url in [ai] has to start with https://".to_owned());
        }
        match (self.secret.as_str(), secrets.get(&self.secret)) {
            ("", _) if self.url.is_empty() => {
                wrong.push("secret in [ai] is empty: it names the line in [secrets]".to_owned());
            }
            ("", _) => {}
            (name, None) => wrong.push(format!(
                "[ai] wants the secret {name}: it isn't in [secrets]"
            )),
            (name, Some(secret)) => {
                if secret.domain().is_some_and(|only| Some(only) != host) {
                    wrong.push(format!(
                        "the secret {name} isn't for the website [ai] sends it to"
                    ));
                }
            }
        }
        for (name, value) in [
            ("per_minute", u64::from(self.per_minute)),
            ("per_day", u64::from(self.per_day)),
            ("day_total", u64::from(self.day_total)),
            ("longest_prompt", self.longest_prompt as u64),
            ("longest_answer", u64::from(self.longest_answer)),
        ] {
            if value == 0 {
                wrong.push(format!(
                    "{name} in [ai] is 0: no text would ever be written"
                ));
            }
        }
        if !(1..=600).contains(&self.seconds) {
            wrong.push("seconds in [ai] goes from 1 to 600".to_owned());
        }
        wrong
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_goes_nowhere_it_could_be_read_or_isnt_for() {
        assert_eq!(
            host_of("https://api.example.com/v1"),
            Some("api.example.com")
        );
        assert_eq!(host_of("http://localhost:11434/v1"), Some("localhost"));
        assert_eq!(host_of("http://api.example.com/v1"), None);
        assert_eq!(host_of("https://api.example.com@evil.example"), None);

        let mut secrets = BTreeMap::new();
        let mut settings = Settings {
            provider: "anthropic".into(),
            company: "Anthropic".into(),
            model: "a-model".into(),
            secret: "key".into(),
            ..Settings::default()
        };
        assert!(settings.check(&secrets)[0].contains("isn't in [secrets]"));
        let only = |domain: &str| Secret::For {
            value: "hunter2".into(),
            domain: domain.into(),
        };
        secrets.insert("key".into(), only("api.example.com"));
        let wrong = settings.check(&secrets);
        assert!(
            wrong.len() == 1 && !wrong[0].contains("hunter2"),
            "{wrong:?}"
        );
        secrets.insert("key".into(), only("api.anthropic.com"));
        assert!(settings.check(&secrets).is_empty());
        settings.provider = "other".into();
        settings.model.clear();
        settings.per_day = 0;
        assert_eq!(settings.check(&secrets).len(), 4);
        assert!(Settings::default().check(&secrets).is_empty(), "off");
    }
}
