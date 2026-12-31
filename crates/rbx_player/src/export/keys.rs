//! Keys and passwords left in a place. Whoever has the app can read all that
//! is in it, so an export stops until they are gone. What is found is named
//! by where it is and by a mark made of it, and never shown.

use std::collections::BTreeSet;
use std::fmt;

use rbx_dom::{Ref, Variant, WeakDom};
use sha2::{Digest, Sha256};

/// One key, or something that looks like one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leak {
    /// `ServerScriptService.Shop`.
    pub place: String,
    /// The property or attribute it is in; a script's text has a line.
    pub part: String,
    pub line: Option<usize>,
    /// Whose key it looks like.
    pub kind: &'static str,
    /// Tells this very text from any other without giving it away, to say
    /// it is no key.
    pub mark: String,
}

impl Leak {
    /// Whose key it looks like, without an article: a name in any language.
    pub fn name(&self) -> &'static str {
        self.kind
            .split_once(' ')
            .map_or(self.kind, |(_, name)| name)
    }
}

impl fmt::Display for Leak {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "{}, line {line}", self.place)?,
            None => write!(f, "{}, {}", self.place, self.part)?,
        }
        write!(f, ": {} [{}]", self.kind, self.mark)
    }
}

/// How a company's keys look: their start, how long the rest is at least,
/// and what else than letters and digits is in it.
struct Shape {
    kind: &'static str,
    start: &'static str,
    rest: usize,
    also: &'static [u8],
}

const fn shape(kind: &'static str, start: &'static str, rest: usize, also: &'static [u8]) -> Shape {
    Shape {
        kind,
        start,
        rest,
        also,
    }
}

/// The longer start first where one begins like another.
const SHAPES: &[Shape] = &[
    shape("an Anthropic key", "sk-ant-", 24, b"-_"),
    shape("an OpenRouter key", "sk-or-", 24, b"-_"),
    shape("an OpenAI key", "sk-proj-", 24, b"-_"),
    shape("an OpenAI key", "sk-svcacct-", 24, b"-_"),
    shape("an OpenAI key", "sk-admin-", 24, b"-_"),
    shape("an OpenAI key", "sk-", 32, b""),
    shape("a Stripe key", "sk_live_", 16, b""),
    shape("a Stripe key", "rk_live_", 16, b""),
    shape("a Stripe test key", "sk_test_", 16, b""),
    shape("a Stripe webhook secret", "whsec_", 24, b"+/="),
    shape("a Google key", "AIza", 35, b"-_"),
    shape("a Google client secret", "GOCSPX-", 24, b"-_"),
    shape("an AWS key", "AKIA", 16, b""),
    shape("an AWS key", "ASIA", 16, b""),
    shape("a GitHub token", "github_pat_", 40, b"_"),
    shape("a GitHub token", "ghp_", 30, b""),
    shape("a GitHub token", "gho_", 30, b""),
    shape("a GitHub token", "ghu_", 30, b""),
    shape("a GitHub token", "ghs_", 30, b""),
    shape("a GitHub token", "ghr_", 30, b""),
    shape("a GitLab token", "glpat-", 20, b"-_."),
    shape("a Slack token", "xoxb-", 20, b"-"),
    shape("a Slack token", "xoxp-", 20, b"-"),
    shape("a Slack token", "xoxa-", 20, b"-"),
    shape("a Slack token", "xapp-", 20, b"-"),
    shape(
        "a Slack webhook",
        "https://hooks.slack.com/services/",
        24,
        b"/",
    ),
    shape(
        "a Discord webhook",
        "https://discord.com/api/webhooks/",
        40,
        b"/-_",
    ),
    shape(
        "a Discord webhook",
        "https://discordapp.com/api/webhooks/",
        40,
        b"/-_",
    ),
    shape("a Hugging Face token", "hf_", 30, b""),
    shape("a Groq key", "gsk_", 40, b""),
    shape("an xAI key", "xai-", 40, b""),
    shape("a Perplexity key", "pplx-", 40, b""),
    shape("a Replicate token", "r8_", 32, b""),
    shape("a SendGrid key", "SG.", 40, b"-_."),
    shape("an npm token", "npm_", 30, b""),
    shape("a token", "Bearer ", 24, b"-_.=+/~"),
    shape(
        "a Roblox login",
        "_|WARNING:-DO-NOT-SHARE-THIS.",
        100,
        b"-_.|: ,",
    ),
];

fn word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
}

/// `text`'s first bytes, as far as they are letters, digits or `also`.
fn run<'a>(text: &'a str, also: &[u8]) -> &'a str {
    let fits = |byte: &u8| word(*byte) || also.contains(byte);
    let end = text.bytes().take_while(|byte| fits(byte)).count();
    &text[..end]
}

/// Whether it is random enough to be a key, rather than `xxxxxxxx` or a
/// name somebody gave something.
fn random(text: &str) -> bool {
    let letters: BTreeSet<u8> = text.bytes().filter(|b| word(*b)).collect();
    let digit = letters.iter().any(u8::is_ascii_digit);
    let letter = letters.iter().any(u8::is_ascii_alphabetic);
    letters.len() >= 9 && digit && letter
}

/// Where in `text` something starts that nothing of the same word is before.
fn starts<'a>(text: &'a str, start: &'a str) -> impl Iterator<Item = usize> + 'a {
    let all = text.match_indices(start).map(|(at, _)| at);
    all.filter(move |at| {
        !text[..*at]
            .bytes()
            .next_back()
            .is_some_and(|b| word(b) || b == b'_')
    })
}

/// Three parts with dots between, each as long as `least` says at least.
fn three(text: &str, least: [usize; 3]) -> Option<&str> {
    let whole = run(text, b"-_.");
    let mut parts = whole.split('.');
    let mut end = 0;
    for least in least {
        let part = parts.next().filter(|part| part.len() >= least)?;
        end += part.len() + 1;
    }
    Some(&whole[..end - 1])
}

/// Every key in `text`: where it starts, what it is, and the key.
fn find<'a>(text: &'a str) -> Vec<(usize, &'static str, &'a str)> {
    let mut found: Vec<(usize, &'static str, &'a str)> = Vec::new();
    let mut add = |at: usize, kind, key: &'a str| {
        // Also one with another inside: `Bearer` and the token after it.
        let shares =
            |(from, _, there): &(usize, _, &str)| *from < at + key.len() && at < from + there.len();
        if !found.iter().any(shares) {
            found.push((at, kind, key));
        }
    };
    for (at, _) in text.match_indices("-----BEGIN ") {
        let line = text[at..].lines().next().unwrap_or_default();
        // The header alone, as a script that reads such files has it, is
        // no key.
        let header = "PRIVATE KEY-----";
        let after = line
            .find(header)
            .map(|end| &text[at + end + header.len()..]);
        // A line may end as `\n` written out.
        let inside = after.map(|after| after.trim_start_matches(['\\', 'n', 'r', '\n', ' ', '\r']));
        if inside.is_some_and(|inside| run(inside, b"+/=:-, ").len() >= 24) {
            add(
                at,
                "a private key",
                text[at..].get(..200).unwrap_or(&text[at..]),
            );
        }
    }
    for at in starts(text, "eyJ") {
        // A signed token: its first two parts are JSON in base64.
        if let Some(token) = three(&text[at..], [16, 16, 20]) {
            if token
                .split('.')
                .nth(1)
                .is_some_and(|part| part.starts_with("eyJ"))
            {
                add(at, "a signed token", token);
            }
        }
    }
    for shape in SHAPES {
        for at in starts(text, shape.start) {
            let rest = run(&text[at + shape.start.len()..], shape.also);
            if rest.len() >= shape.rest && random(rest) {
                add(
                    at,
                    shape.kind,
                    &text[at..at + shape.start.len() + rest.len()],
                );
            }
        }
    }
    // A Discord bot's token has no start of its own, only a shape: the bot's
    // number in base64, a time and a signature.
    for at in ["M", "N", "O"]
        .into_iter()
        .flat_map(|start| starts(text, start))
    {
        let Some(token) = three(&text[at..], [23, 6, 27]) else {
            continue;
        };
        let lengths: Vec<usize> = token.split('.').map(str::len).collect();
        if lengths[0] <= 28 && lengths[1] == 6 && lengths[2] <= 45 && random(token) {
            add(at, "a Discord bot's token", token);
        }
    }
    found.sort_by_key(|(at, ..)| *at);
    found
}

fn mark(key: &str) -> String {
    let sum = Sha256::digest(key.as_bytes());
    sum[..5].iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Every key in `dom` but the ones whose mark is in `fine`.
pub(super) fn scan(dom: &WeakDom, fine: &[String]) -> Vec<Leak> {
    let mut leaks = Vec::new();
    let mut look = |place: &str, part: &str, text: &str| {
        for (from, kind, key) in find(text) {
            let mark = mark(key);
            if fine.contains(&mark) {
                continue;
            }
            leaks.push(Leak {
                place: place.to_owned(),
                part: part.to_owned(),
                line: (part == "Source").then(|| text[..from].matches('\n').count() + 1),
                kind,
                mark,
            });
        }
    };
    // Each with what its parents are called.
    let roots = dom.root_refs().iter().rev();
    let mut left: Vec<(Ref, String)> = roots.map(|at| (*at, String::new())).collect();
    while let Some((at, above)) = left.pop() {
        let Some(instance) = dom.get(at) else {
            continue;
        };
        // One line, whatever a name has in it. A key pasted as a name is as
        // readable as any, so it isn't said either.
        let leaky = !find(instance.name()).is_empty();
        let name = match leaky {
            true => instance.class().to_owned(),
            false => instance.name().replace(char::is_control, " "),
        };
        let place = match above.is_empty() {
            true => name,
            false => format!("{above}.{name}"),
        };
        look(&place, "Name", instance.name());
        for (name, value) in instance.properties().iter() {
            if let Variant::String(text) = value {
                look(&place, name, text);
            }
        }
        for (name, value) in instance.attributes() {
            if let Variant::String(text) = value {
                look(&place, &name, &text);
            }
        }
        let children = instance.children().iter().rev();
        left.extend(children.map(|child| (*child, place.clone())));
    }
    leaks
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made up here, so that no file of ours has anything a scanner of
    /// somebody else's would stop at.
    fn made(start: &str, length: usize) -> String {
        let letters = b"aB3dE6gH9jK2mN5pQ8sT1vW4yZ7";
        let rest = (0..length).map(|at| letters[at * 7 % letters.len()] as char);
        start.chars().chain(rest).collect()
    }

    fn kinds(text: &str) -> Vec<&'static str> {
        find(text).into_iter().map(|(_, kind, _)| kind).collect()
    }

    #[test]
    fn keys_are_known_by_their_shape() {
        for shape in SHAPES.iter().filter(|shape| shape.rest < 100) {
            let key = made(shape.start, shape.rest + 4);
            let text = format!("local key = \"{key}\"\nprint(key)");
            assert_eq!(kinds(&text), [shape.kind], "{}", shape.start);
            assert_eq!(find(&text)[0].2, key);
        }
        let token = format!("{}.{}.{}", made("eyJ", 20), made("eyJ", 30), made("", 43));
        assert_eq!(kinds(&token), ["a signed token"]);
        let bearer = format!("Authorization = 'Bearer {token}'");
        assert_eq!(kinds(&bearer).len(), 1, "one key, told once");
        let bot = format!("{}.{}.{}", made("M", 23), made("", 6), made("", 38));
        assert_eq!(kinds(&bot), ["a Discord bot's token"]);
        let body = made("MII", 60);
        for line in ["\n", "\\n"] {
            let pem = format!("[[-----BEGIN {}PRIVATE KEY-----{line}{body}", "RSA ");
            assert_eq!(kinds(&pem), ["a private key"]);
        }
    }

    #[test]
    fn ordinary_text_is_left_alone() {
        for text in [
            "local key = \"sk-your-key-here\"",
            "sk-xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            "task-1234567890abcdefghijklmnopqrstuvwxyz1234",
            "disk-1234567890abcdefghijklmnopqrstuvwxyz1234",
            "AKIAIOS",
            "if string.find(text, \"-----BEGIN PRIVATE KEY-----\") then",
            "https://discord.com/api/webhooks/",
            "https://discord.com/invite/abcdefgh12345678",
            "headers.Authorization = \"Bearer \" .. key:AddPrefix(\"\")",
            "HttpService:GetSecret(\"api_key\")",
            "rbxassetid://123456789012345678",
            "Module.Functions.CalculateTheDamageOfThisWeaponForThatPlayer",
            "8f14e45f-ceea-467f-a6b9-1c2d3e4f5a6b",
        ] {
            assert_eq!(kinds(text), [""; 0], "{text}");
        }
    }

    #[test]
    fn a_leak_names_its_place_and_never_the_key() {
        let mut dom = WeakDom::new();
        let service = dom.new_instance("ServerScriptService", "ServerScriptService", None);
        let script = dom.new_instance("Script", "Shop", Some(service));
        let key = made("sk-ant-", 40);
        let source = format!("-- buys things\nlocal key = '{key}'\n");
        let set = |dom: &mut WeakDom, of, name: &str, text: &str| {
            dom.set_property(of, name, Variant::String(text.into()))
                .unwrap();
        };
        set(&mut dom, script, "Source", &source);
        let value = dom.new_instance("StringValue", "Webhook", Some(script));
        let hook = made("https://discord.com/api/webhooks/", 80);
        set(&mut dom, value, "Value", &hook);

        let leaks = scan(&dom, &[]);
        let said: Vec<String> = leaks.iter().map(Leak::to_string).collect();
        assert_eq!(leaks.len(), 2, "{said:?}");
        assert!(said[0].starts_with("ServerScriptService.Shop, line 2: an Anthropic key ["));
        assert!(said[1].starts_with("ServerScriptService.Shop.Webhook, Value: a Discord webhook"));
        assert!(said
            .iter()
            .all(|said| !said.contains(&key[10..20]) && !said.contains(&hook)));

        let fine = scan(&dom, &[leaks[0].mark.clone()]);
        assert_eq!(fine, leaks[1..]);
    }
}
