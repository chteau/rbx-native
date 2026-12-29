//! The companies players log in with, as their own documentation has them.
//! All three take an authorization code; what is asked for is the least
//! there is, and all that is kept of the answer is the player's id.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rbx_player::together::Login;
use ring::rand::SystemRandom;
use ring::signature::{EcdsaKeyPair, ECDSA_P256_SHA256_FIXED_SIGNING};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::PrivatePkcs8KeyDer;
use serde_json::{json, Value};

use super::token::{self, Expected, Key, Wrong};
use crate::outside::{form, Call, Outside};
use crate::random;

/// A company's published keys are asked for again after this long, so one
/// it takes back isn't believed for longer.
const KEYS_FOR: Duration = Duration::from_secs(3600);
/// And at most this often, however many tokens name a key nobody knows.
const KEYS_AGAIN: Duration = Duration::from_secs(60);
/// None of their answers is near as long.
const MOST_ANSWER: u64 = 256 << 10;

struct Endpoints {
    authorize: &'static str,
    token: &'static str,
    revoke: &'static str,
    /// Where the keys its ID tokens are signed with are. Discord documents
    /// no ID tokens: `who` answers there instead.
    keys: Option<&'static str>,
    who: &'static str,
    issuers: &'static [&'static str],
}

fn endpoints(login: Login) -> Endpoints {
    match login {
        Login::Google => Endpoints {
            authorize: "https://accounts.google.com/o/oauth2/v2/auth",
            token: "https://oauth2.googleapis.com/token",
            revoke: "https://oauth2.googleapis.com/revoke",
            keys: Some("https://www.googleapis.com/oauth2/v3/certs"),
            who: "",
            issuers: &["https://accounts.google.com", "accounts.google.com"],
        },
        Login::Apple => Endpoints {
            authorize: "https://appleid.apple.com/auth/authorize",
            token: "https://appleid.apple.com/auth/token",
            revoke: "https://appleid.apple.com/auth/revoke",
            keys: Some("https://appleid.apple.com/auth/keys"),
            who: "",
            issuers: &["https://appleid.apple.com"],
        },
        Login::Discord => Endpoints {
            authorize: "https://discord.com/oauth2/authorize",
            token: "https://discord.com/api/oauth2/token",
            revoke: "https://discord.com/api/oauth2/token/revoke",
            keys: None,
            who: "https://discord.com/api/oauth2/@me",
            issuers: &["https://discord.com"],
        },
    }
}

/// How a company knows it's this server asking.
pub enum Secret {
    Plain(String),
    /// Apple's is signed anew each time, with the key it gave.
    Apple {
        team: String,
        key_id: String,
        key: Box<EcdsaKeyPair>,
    },
}

impl Secret {
    /// From the `.p8` file's text.
    pub fn apple(team: &str, key_id: &str, pem: &[u8]) -> Option<Secret> {
        let key = PrivatePkcs8KeyDer::from_pem_slice(pem).ok()?;
        let key = EcdsaKeyPair::from_pkcs8(
            &ECDSA_P256_SHA256_FIXED_SIGNING,
            key.secret_pkcs8_der(),
            &SystemRandom::new(),
        );
        Some(Secret::Apple {
            team: team.to_owned(),
            key_id: key_id.to_owned(),
            key: Box::new(key.ok()?),
        })
    }

    fn text(&self, client: &str, now: i64) -> Result<String, String> {
        let (team, key_id, key) = match self {
            Secret::Plain(text) => return Ok(text.clone()),
            Secret::Apple { team, key_id, key } => (team, key_id, key),
        };
        let part = |value: &Value| URL_SAFE_NO_PAD.encode(value.to_string());
        let header = part(&json!({ "alg": "ES256", "kid": key_id }));
        let claims = part(&json!({
            "iss": team,
            "iat": now,
            "exp": now + 300,
            "aud": "https://appleid.apple.com",
            "sub": client,
        }));
        let signed = format!("{header}.{claims}");
        let signature = key
            .sign(&SystemRandom::new(), signed.as_bytes())
            .map_err(|_| "Apple's key doesn't sign".to_owned())?;
        Ok(format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signature)))
    }
}

#[derive(Default)]
struct Known {
    keys: Vec<Key>,
    asked: Option<Instant>,
}

pub struct Provider {
    pub login: Login,
    client: String,
    secret: Secret,
    at: Endpoints,
    known: Mutex<Known>,
}

/// What the browser takes along to the company, all of it made for this one
/// time.
pub struct Trip<'a> {
    pub state: &'a str,
    pub nonce: &'a str,
    pub verifier: &'a str,
    pub back: &'a str,
}

/// Who came back, and what can end the game's access again. That is never
/// written down.
pub struct Found {
    pub subject: String,
    pub access: String,
}

impl Provider {
    pub fn new(login: Login, client: String, secret: Secret) -> Provider {
        Provider {
            login,
            client,
            secret,
            at: endpoints(login),
            known: Mutex::default(),
        }
    }

    /// Where the player's browser goes.
    pub fn door(&self, trip: &Trip) -> String {
        let challenge = random::challenge(trip.verifier);
        let mut asked = vec![
            ("client_id", self.client.as_str()),
            ("redirect_uri", trip.back),
            ("response_type", "code"),
            ("state", trip.state),
        ];
        match self.login {
            Login::Google => asked.extend([
                ("scope", "openid"),
                ("nonce", trip.nonce),
                ("code_challenge", challenge.as_str()),
                ("code_challenge_method", "S256"),
                // On a shared computer, not whoever was there last.
                ("prompt", "select_account"),
            ]),
            // No name and no email. Apple doesn't document PKCE: the code
            // is held by the state, the nonce and our own signed secret.
            Login::Apple => asked.extend([("response_mode", "query"), ("nonce", trip.nonce)]),
            Login::Discord => asked.extend([
                ("scope", "identify"),
                ("code_challenge", challenge.as_str()),
                ("code_challenge_method", "S256"),
            ]),
        }
        format!("{}?{}", self.at.authorize, form(&asked))
    }

    /// Whether `issuer`, as the browser brought it back, is this company.
    pub fn is(&self, issuer: &str) -> bool {
        self.at.issuers.contains(&issuer)
    }

    /// Turns the code the browser brought back into who it is. Errors are
    /// for the log, without anything secret in them.
    pub fn find(
        &self,
        outside: &dyn Outside,
        code: &str,
        trip: &Trip,
        now: i64,
    ) -> Result<Found, String> {
        let secret = self.secret.text(&self.client, now)?;
        let mut sent = vec![
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", trip.back),
            ("client_id", self.client.as_str()),
            ("client_secret", secret.as_str()),
        ];
        if self.login != Login::Apple {
            sent.push(("code_verifier", trip.verifier));
        }
        let tokens = self.json(outside, self.at.token, Some(form(&sent)), None)?;
        let access = tokens["access_token"].as_str().unwrap_or_default();
        let subject = match self.at.keys {
            Some(keys) => {
                let id = tokens["id_token"]
                    .as_str()
                    .ok_or("the answer has no ID token")?;
                self.believe(outside, keys, id, trip.nonce, now)?
            }
            None => self.ask_who(outside, access)?,
        };
        Ok(Found {
            subject,
            access: access.to_owned(),
        })
    }

    fn believe(
        &self,
        outside: &dyn Outside,
        keys: &str,
        id: &str,
        nonce: &str,
        now: i64,
    ) -> Result<String, String> {
        let expected = Expected {
            issuers: self.at.issuers,
            audience: &self.client,
            nonce,
            now,
        };
        let mut found = token::check(id, &self.keys(outside, keys, KEYS_FOR)?, &expected);
        if found == Err(Wrong::UnknownKey) {
            found = token::check(id, &self.keys(outside, keys, KEYS_AGAIN)?, &expected);
        }
        found.map_err(|why| match why {
            Wrong::UnknownKey => "the ID token is signed with a key nobody published".to_owned(),
            Wrong::Because(why) => format!("the ID token isn't good: {why}"),
        })
    }

    /// The company's keys, asked for again when they are older than `age`.
    fn keys(&self, outside: &dyn Outside, url: &str, age: Duration) -> Result<Vec<Key>, String> {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if known.asked.is_none_or(|asked| asked.elapsed() >= age) {
            let set = self.json(outside, url, None, None)?;
            known.keys = token::keys(set.to_string().as_bytes())
                .ok_or("its published keys can't be read")?;
            known.asked = Some(Instant::now());
        }
        Ok(known.keys.clone())
    }

    /// Discord's way: whose access this is, and that it was given to us and
    /// not to somebody else's app.
    fn ask_who(&self, outside: &dyn Outside, access: &str) -> Result<String, String> {
        let said = self.json(outside, self.at.who, None, Some(access))?;
        if said["application"]["id"] != self.client.as_str() {
            return Err("the login is for another app".to_owned());
        }
        token::subject(&said["user"]["id"]).ok_or_else(|| "it doesn't say who it is".to_owned())
    }

    /// Ends the access the player just gave. Told apart from failing only
    /// in the log: the account here goes either way.
    pub fn revoke(&self, outside: &dyn Outside, access: &str, now: i64) -> Result<(), String> {
        let secret = self.secret.text(&self.client, now)?;
        let mut sent = vec![("token", access)];
        if self.login != Login::Google {
            sent.extend([
                ("token_type_hint", "access_token"),
                ("client_id", self.client.as_str()),
                ("client_secret", secret.as_str()),
            ]);
        }
        let status = self
            .send(outside, self.at.revoke, Some(form(&sent)), None)?
            .0;
        match status {
            200..=299 => Ok(()),
            status => Err(format!("it answered {status}")),
        }
    }

    fn json(
        &self,
        outside: &dyn Outside,
        url: &str,
        sent: Option<String>,
        access: Option<&str>,
    ) -> Result<Value, String> {
        let (status, body) = self.send(outside, url, sent, access)?;
        let value = serde_json::from_slice::<Value>(&body).unwrap_or_default();
        if !(200..=299).contains(&status) {
            // The error's name is from a short list (`invalid_client`);
            // anything longer could repeat what was sent.
            let name = value["error"].as_str().unwrap_or_default();
            let plain =
                name.len() <= 40 && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
            let name = if plain { name } else { "" };
            return Err(format!("it answered {status} {name}").trim_end().to_owned());
        }
        Ok(value)
    }

    fn send(
        &self,
        outside: &dyn Outside,
        url: &str,
        sent: Option<String>,
        access: Option<&str>,
    ) -> Result<(u16, Vec<u8>), String> {
        let mut headers = vec![("accept", "application/json".to_owned())];
        if sent.is_some() {
            headers.push((
                "content-type",
                "application/x-www-form-urlencoded".to_owned(),
            ));
        }
        if let Some(access) = access {
            headers.push(("authorization", format!("Bearer {access}")));
        }
        let answer = outside.call(Call {
            url: url.to_owned(),
            headers,
            body: sent,
            most: MOST_ANSWER,
        })?;
        Ok((answer.status, answer.body))
    }
}
