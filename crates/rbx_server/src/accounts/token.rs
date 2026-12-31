//! ID tokens (OpenID Connect): believed only when signed by the company, for
//! this game, just now and for the login that asked.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ring::signature::{RsaPublicKeyComponents, RSA_PKCS1_2048_8192_SHA256};
use serde_json::Value;

use crate::random;

/// Clocks don't quite agree.
const LEEWAY: i64 = 60;
const MOST_BYTES: usize = 16 << 10;
/// The longest `sub`, as OpenID Connect has it.
const MOST_SUBJECT: usize = 255;

/// One of the keys a company publishes.
#[derive(Clone)]
pub struct Key {
    id: String,
    n: Vec<u8>,
    e: Vec<u8>,
}

/// The RSA signing keys in a key set (`jwks_uri`'s answer).
pub fn keys(set: &[u8]) -> Option<Vec<Key>> {
    let set: Value = serde_json::from_slice(set).ok()?;
    let number = |value: &Value| URL_SAFE_NO_PAD.decode(value.as_str()?).ok();
    let key = |key: &Value| {
        let signs = key["kty"] == "RSA" && key["use"].as_str().is_none_or(|for_| for_ == "sig");
        signs.then_some(())?;
        Some(Key {
            id: key["kid"].as_str()?.to_owned(),
            n: number(&key["n"])?,
            e: number(&key["e"])?,
        })
    };
    let keys: Vec<Key> = set["keys"].as_array()?.iter().filter_map(key).collect();
    (!keys.is_empty()).then_some(keys)
}

/// What a token has to say.
pub struct Expected<'a> {
    pub issuers: &'a [&'a str],
    pub audience: &'a str,
    pub nonce: &'a str,
    /// Seconds since 1970.
    pub now: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Wrong {
    /// Signed with a key that isn't in the set: it may be a new one.
    UnknownKey,
    Because(&'static str),
}

/// Who `token` is about (`sub`).
pub fn check(token: &str, keys: &[Key], expected: &Expected) -> Result<String, Wrong> {
    let wrong = |why| Err(Wrong::Because(why));
    if token.len() > MOST_BYTES {
        return wrong("it is too long");
    }
    let Some((signed, signature)) = token.rsplit_once('.') else {
        return wrong("it isn't a token");
    };
    let Some((header, claims)) = signed.split_once('.') else {
        return wrong("it isn't a token");
    };
    let decoded = |part: &str| URL_SAFE_NO_PAD.decode(part).ok();
    let read = |part: &str| serde_json::from_slice::<Value>(&decoded(part)?).ok();
    let (Some(header), Some(signature)) = (read(header), decoded(signature)) else {
        return wrong("it isn't a token");
    };
    // The only one these companies sign with. The token doesn't get to pick:
    // "none" is an algorithm too.
    if header["alg"] != "RS256" {
        return wrong("it isn't signed the way it should be");
    }
    let Some(key) = keys.iter().find(|key| header["kid"] == key.id.as_str()) else {
        return Err(Wrong::UnknownKey);
    };
    let public = RsaPublicKeyComponents {
        n: &key.n,
        e: &key.e,
    };
    let verified = public.verify(&RSA_PKCS1_2048_8192_SHA256, signed.as_bytes(), &signature);
    if verified.is_err() {
        return wrong("its signature is wrong");
    }
    let Some(claims) = read(claims) else {
        return wrong("it isn't a token");
    };
    if !(claims["iss"].as_str()).is_some_and(|issuer| expected.issuers.contains(&issuer)) {
        return wrong("somebody else made it");
    }
    if !for_us(&claims, expected.audience) {
        return wrong("it is for another app");
    }
    if (claims["exp"].as_i64()).is_none_or(|until| until.saturating_add(LEEWAY) <= expected.now) {
        return wrong("it is too old");
    }
    if (claims["iat"].as_i64()).is_some_and(|made| made > expected.now + LEEWAY) {
        return wrong("it is from the future: look at this machine's clock");
    }
    if !(claims["nonce"].as_str()).is_some_and(|nonce| random::same(nonce, expected.nonce)) {
        return wrong("it is for another login");
    }
    subject(&claims["sub"]).ok_or(Wrong::Because("it doesn't say who it is about"))
}

fn for_us(claims: &Value, us: &str) -> bool {
    match &claims["aud"] {
        Value::String(audience) => audience == us,
        // With others in it, it has to say it was made for us.
        Value::Array(all) => {
            all.iter().any(|one| one == us) && (all.len() == 1 || claims["azp"] == us)
        }
        _ => false,
    }
}

/// A company's id for a player, if it looks like one.
pub fn subject(value: &Value) -> Option<String> {
    let id = value.as_str()?;
    let fits = (1..=MOST_SUBJECT).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_graphic());
    fits.then(|| id.to_owned())
}
