//! Purchases from the App Store. StoreKit gives the app each of them signed
//! by Apple, and that is all it takes: nothing is asked of Apple, and there
//! is no key of the developer's to keep.
//!
//! <https://developer.apple.com/documentation/appstoreserverapi/jwstransaction>
//! and Apple's own app-store-server-library say what is checked here.

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use rbx_player::shop::products::Kind;
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::certificate::Certificate;
use super::{Proven, Refusal};

/// The SHA-256 of "Apple Root CA - G3", the one certificate every App Store
/// signature goes back to (<https://www.apple.com/certificateauthority/>).
const ROOT: [u8; 32] = [
    0x63, 0x34, 0x3a, 0xbf, 0xb8, 0x9a, 0x6a, 0x03, 0xeb, 0xb5, 0x7e, 0x9b, 0x3f, 0x5f, 0xa7, 0xbe,
    0x7c, 0x4f, 0x5c, 0x75, 0x6f, 0x30, 0x17, 0xb3, 0xa8, 0xc4, 0x88, 0xc3, 0x65, 0x3e, 0x91, 0x79,
];

/// 1.2.840.113635.100.6.11.1, in a certificate that signs receipts.
const SIGNS_RECEIPTS: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x63, 0x64, 0x06, 0x0b, 0x01];
/// 1.2.840.113635.100.6.2.1, in the one that made it.
const MAKES_THEM: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x63, 0x64, 0x06, 0x02, 0x01];

pub struct Apple {
    root: [u8; 32],
    /// The app's bundle id: anybody can buy something in an app of theirs.
    app: String,
    sandbox: bool,
}

impl Apple {
    pub fn new(app: String, sandbox: bool) -> Apple {
        Apple {
            root: ROOT,
            app,
            sandbox,
        }
    }

    /// Looks at `proof`, a transaction the app says is for `product`.
    pub fn check(
        &self,
        proof: &str,
        product: &str,
        kind: Kind,
        now: u64,
    ) -> Result<Proven, Refusal> {
        let said = self
            .read(proof)
            .ok_or_else(|| Refusal::wrong("it isn't signed by the App Store"))?;
        let text = |name: &str| said[name].as_str().unwrap_or_default();
        let seconds = |name: &str| said[name].as_u64().map(|ms| ms / 1000);
        if text("bundleId") != self.app {
            return Err(Refusal::wrong(&format!(
                "it is for the app {}, not {}",
                text("bundleId"),
                self.app
            )));
        }
        match text("environment") {
            "Production" => {}
            "Sandbox" if self.sandbox => {}
            "Sandbox" => return Err(Refusal::wrong(super::NO_TESTS)),
            _ => return Err(Refusal::wrong("it isn't from the App Store itself")),
        }
        if text("productId") != product {
            return Err(Refusal::wrong("it is for something else"));
        }
        let right = match kind {
            Kind::Consumable => text("type") == "Consumable",
            Kind::Permanent => text("type") == "Non-Consumable",
            Kind::Subscription => {
                matches!(
                    text("type"),
                    "Auto-Renewable Subscription" | "Non-Renewing Subscription"
                )
            }
        };
        if !right {
            return Err(Refusal::wrong(&format!(
                "App Store Connect says it is a {}, the products file {}",
                text("type"),
                kind.name()
            )));
        }
        if seconds("revocationDate").is_some() {
            return Err(Refusal::wrong("Apple gave the money back"));
        }
        let until = seconds("expiresDate");
        if until.is_some_and(|until| until <= now) {
            return Err(Refusal::wrong("the subscription is over"));
        }
        let id = text("transactionId");
        if id.is_empty() {
            return Err(Refusal::wrong("it has no number"));
        }
        Ok(Proven {
            id: id.to_owned(),
            until,
            used: false,
        })
    }

    /// What a signed transaction says, if Apple signed it.
    fn read(&self, jws: &str) -> Option<Value> {
        let (message, signature) = jws.rsplit_once('.')?;
        let (header, payload) = message.split_once('.')?;
        let header: Value = json(header)?;
        if header["alg"] != "ES256" {
            return None;
        }
        let chain = header["x5c"].as_array()?;
        let chain: Option<Vec<Vec<u8>>> = chain
            .iter()
            .map(|one| STANDARD.decode(one.as_str()?).ok())
            .collect();
        let chain = chain?;
        let [leaf, middle, root] = chain.as_slice() else {
            return None;
        };
        if <[u8; 32]>::from(Sha256::digest(root)) != self.root {
            return None;
        }
        let (leaf, middle, root) = (
            Certificate::read(leaf)?,
            Certificate::read(middle)?,
            Certificate::read(root)?,
        );
        let signature = URL_SAFE_NO_PAD.decode(signature).ok()?;
        let payload_said: Value = json(payload)?;
        // When it was signed is what counts: Apple's certificates are
        // renewed, what was bought under one stays bought.
        let when = i64::try_from(payload_said["signedDate"].as_u64()? / 1000).ok()?;
        let right = middle.is_signed_by(&root)
            && leaf.is_signed_by(&middle)
            && middle.signs_others()
            && middle.has(MAKES_THEM)
            && leaf.has(SIGNS_RECEIPTS)
            && [&leaf, &middle, &root].iter().all(|c| c.holds_at(when))
            && leaf.signed(message.as_bytes(), &signature);
        right.then_some(payload_said)
    }
}

fn json(part: &str) -> Option<Value> {
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(part).ok()?).ok()
}

#[cfg(test)]
pub(super) mod tests;
