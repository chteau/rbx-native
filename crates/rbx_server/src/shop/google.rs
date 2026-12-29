//! Purchases from Google Play. What the app has is only a token: Google says
//! what it stands for, to whoever has the developer's service account.
//!
//! <https://developers.google.com/android-publisher/api-ref/rest/v3/purchases.productsv2>,
//! <https://developers.google.com/android-publisher/api-ref/rest/v3/purchases.subscriptionsv2>
//! and <https://developers.google.com/identity/protocols/oauth2/service-account>.

use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use rbx_player::shop::bridge::google_id;
use rbx_player::shop::products::Kind;
use ring::rand::SystemRandom;
use ring::signature::{RsaKeyPair, RSA_PKCS1_SHA256};
use serde_json::{json, Value};
use ureq::Agent;

use super::{Proven, Refusal};

const PLAY: &str = "https://androidpublisher.googleapis.com";
const TOKENS: &str = "https://oauth2.googleapis.com/token";
const MAY: &str = "https://www.googleapis.com/auth/androidpublisher";
/// Google lets a pass last an hour at most.
const PASS: u64 = 3600;
const PATIENCE: Duration = Duration::from_secs(20);
/// Longer than any answer that is one.
const LONGEST: u64 = 1 << 20;

pub struct Google {
    mail: String,
    key: RsaKeyPair,
    /// The app's package name.
    app: String,
    sandbox: bool,
    web: Agent,
    play: String,
    tokens: String,
    /// The pass in use, and until when.
    pass: Mutex<Option<(String, u64)>>,
}

// Never the key, wherever it is printed.
impl std::fmt::Debug for Google {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Google(..)")
    }
}

impl Google {
    /// `account` is the JSON file Google Cloud made for the service account.
    /// What is wrong with it is said without repeating any of it.
    pub fn new(account: &Path, app: String, sandbox: bool) -> Result<Google, String> {
        let name = account.display();
        let text = std::fs::read_to_string(account)
            .map_err(|why| format!("{name} can't be read: {why}"))?;
        let isnt = || format!("{name} isn't a service account's JSON key");
        let file: Value = serde_json::from_str(&text).map_err(|_| isnt())?;
        let mail = file["client_email"].as_str().ok_or_else(isnt)?;
        let key = file["private_key"].as_str().and_then(private_key);
        let web: Agent = rbx_net::config()
            .timeout_global(Some(PATIENCE))
            .http_status_as_error(false)
            .build()
            .into();
        Ok(Google {
            mail: mail.to_owned(),
            key: key.ok_or_else(isnt)?,
            app,
            sandbox,
            web,
            play: PLAY.to_owned(),
            tokens: TOKENS.to_owned(),
            pass: Mutex::new(None),
        })
    }

    /// Asks what `token` was paid for: it has to be `product`.
    pub fn check(
        &self,
        token: &str,
        product: &str,
        kind: Kind,
        now: u64,
    ) -> Result<Proven, Refusal> {
        let what = match kind {
            Kind::Subscription => "subscriptionsv2",
            Kind::Consumable | Kind::Permanent => "productsv2",
        };
        let said = self.ask(&format!("{what}/tokens/{}", clean(token)?), None, now)?;
        match kind {
            Kind::Subscription => self.subscription(&said, product, now),
            Kind::Consumable | Kind::Permanent => self.product(&said, product),
        }
        .map(|(until, used)| Proven {
            id: google_id(token),
            until,
            used,
        })
    }

    /// Until when it is the player's, and whether it was used up already.
    fn product(&self, said: &Value, product: &str) -> Result<(Option<u64>, bool), Refusal> {
        if !said["testPurchaseContext"].is_null() && !self.sandbox {
            return Err(Refusal::wrong(super::NO_TESTS));
        }
        let line = line_of(said, "productLineItem", product)?;
        match said["purchaseStateContext"]["purchaseState"].as_str() {
            Some("PURCHASED") => {}
            Some("PENDING") => return Err(Refusal::later("it isn't paid yet")),
            Some("CANCELLED") => return Err(Refusal::wrong("Google gave the money back")),
            _ => return Err(Refusal::later("Google's answer makes no sense")),
        }
        let consumed = &line["productOfferDetails"]["consumptionState"];
        Ok((None, consumed == "CONSUMPTION_STATE_CONSUMED"))
    }

    fn subscription(
        &self,
        said: &Value,
        product: &str,
        now: u64,
    ) -> Result<(Option<u64>, bool), Refusal> {
        if !said["testPurchase"].is_null() && !self.sandbox {
            return Err(Refusal::wrong(super::NO_TESTS));
        }
        let line = line_of(said, "lineItems", product)?;
        let until = line["expiryTime"].as_str().and_then(super::stamp);
        match said["subscriptionState"].as_str() {
            Some(
                "SUBSCRIPTION_STATE_ACTIVE"
                | "SUBSCRIPTION_STATE_IN_GRACE_PERIOD"
                // Not renewed, but paid until its end.
                | "SUBSCRIPTION_STATE_CANCELED",
            ) => {}
            Some("SUBSCRIPTION_STATE_PENDING") => {
                return Err(Refusal::later("it isn't paid yet"))
            }
            Some(_) => return Err(Refusal::wrong("the subscription is over or on hold")),
            None => return Err(Refusal::later("Google's answer makes no sense")),
        }
        let until = until.ok_or_else(|| Refusal::later("Google's answer has no end date"))?;
        if until <= now {
            return Err(Refusal::wrong("the subscription is over"));
        }
        Ok((Some(until), false))
    }

    /// Tells Google the player has what they paid for. Three days without
    /// that, and it gives the money back.
    pub fn tell(&self, token: &str, product: &str, kind: Kind, now: u64) -> Result<(), Refusal> {
        let token = clean(token)?;
        let (path, body) = match kind {
            Kind::Consumable => (format!("products/{product}/tokens/{token}:consume"), None),
            Kind::Permanent => (
                format!("products/{product}/tokens/{token}:acknowledge"),
                Some(json!({})),
            ),
            Kind::Subscription => (
                format!("subscriptions/{product}/tokens/{token}:acknowledge"),
                Some(json!({})),
            ),
        };
        self.ask(&path, Some(body), now).map(drop)
    }

    /// A GET without `send`, a POST of what is in it with.
    fn ask(&self, path: &str, send: Option<Option<Value>>, now: u64) -> Result<Value, Refusal> {
        let pass = format!("Bearer {}", self.pass(now)?);
        let url = format!(
            "{}/androidpublisher/v3/applications/{}/purchases/{path}",
            self.play, self.app
        );
        let answer = match send {
            None => self.web.get(&url).header("Authorization", &pass).call(),
            Some(body) => {
                let request = self.web.post(&url).header("Authorization", &pass);
                match body {
                    None => request.send_empty(),
                    Some(body) => request
                        .content_type("application/json")
                        .send(body.to_string()),
                }
            }
        };
        let mut answer = answer.map_err(|why| Refusal::later(&format!("Google: {why}")))?;
        let status = answer.status().as_u16();
        if status == 401 {
            *self.pass.lock().unwrap_or_else(PoisonError::into_inner) = None;
        }
        match status {
            200..=299 => {}
            400 | 404 | 410 => {
                return Err(Refusal::wrong("Google doesn't know of it, or not any more"));
            }
            401 | 403 => {
                return Err(Refusal::later(
                    "Google doesn't let this service account look at purchases: give it access \
                     in Play Console, Users and permissions",
                ));
            }
            _ => return Err(Refusal::later(&format!("Google answered {status}"))),
        }
        let text = answer
            .body_mut()
            .with_config()
            .limit(LONGEST)
            .read_to_string()
            .map_err(|why| Refusal::later(&format!("Google: {why}")))?;
        // What it was told, it answers with nothing.
        Ok(serde_json::from_str(&text).unwrap_or_default())
    }

    /// A pass for the purchases of the developer's apps, asked for again
    /// before it runs out.
    fn pass(&self, now: u64) -> Result<String, Refusal> {
        let mut kept = self.pass.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((pass, _)) = kept.as_ref().filter(|(_, until)| now + 60 < *until) {
            return Ok(pass.clone());
        }
        let claim = self.claim(now)?;
        let form = [
            ("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"),
            ("assertion", claim.as_str()),
        ];
        let mut answer = self
            .web
            .post(&self.tokens)
            .send_form(form)
            .map_err(|why| Refusal::later(&format!("Google: {why}")))?;
        let status = answer.status().as_u16();
        let said = answer.body_mut().read_to_string().unwrap_or_default();
        let said: Value = serde_json::from_str(&said).unwrap_or_default();
        let Some(pass) = said["access_token"].as_str() else {
            return Err(Refusal::later(&format!(
                "Google doesn't take the service account's key ({status})"
            )));
        };
        let lasts = said["expires_in"].as_u64().unwrap_or(PASS);
        *kept = Some((pass.to_owned(), now + lasts.min(PASS)));
        Ok(pass.to_owned())
    }

    /// Who is asking, signed with the service account's key.
    fn claim(&self, now: u64) -> Result<String, Refusal> {
        let header = json!({ "alg": "RS256", "typ": "JWT" });
        let claims = json!({
            "iss": self.mail, "scope": MAY, "aud": TOKENS, "iat": now, "exp": now + PASS,
        });
        let part = |value: Value| URL_SAFE_NO_PAD.encode(value.to_string());
        let message = format!("{}.{}", part(header), part(claims));
        let mut signature = vec![0; self.key.public().modulus_len()];
        self.key
            .sign(
                &RSA_PKCS1_SHA256,
                &SystemRandom::new(),
                message.as_bytes(),
                &mut signature,
            )
            .map_err(|_| Refusal::later("the service account's key can't sign"))?;
        Ok(format!("{message}.{}", URL_SAFE_NO_PAD.encode(signature)))
    }
}

/// `token` if it can go in an address.
fn clean(token: &str) -> Result<&str, Refusal> {
    let fits = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    match !token.is_empty() && token.chars().all(fits) {
        true => Ok(token),
        false => Err(Refusal::wrong("it isn't a purchase's token")),
    }
}

fn line_of<'a>(said: &'a Value, lines: &str, product: &str) -> Result<&'a Value, Refusal> {
    let mut lines = said[lines].as_array().into_iter().flatten();
    lines
        .find(|line| line["productId"] == product)
        .ok_or_else(|| Refusal::wrong("it is for something else"))
}

/// The key in a `-----BEGIN PRIVATE KEY-----`.
fn private_key(pem: &str) -> Option<RsaKeyPair> {
    let (_, rest) = pem.split_once("-----BEGIN PRIVATE KEY-----")?;
    let (body, _) = rest.split_once("-----END PRIVATE KEY-----")?;
    let body: String = body.split_whitespace().collect();
    RsaKeyPair::from_pkcs8(&STANDARD.decode(body).ok()?).ok()
}

#[cfg(test)]
pub(super) mod tests;
