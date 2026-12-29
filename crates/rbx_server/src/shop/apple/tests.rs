use ring::rand::SystemRandom;
use ring::signature::{
    EcdsaKeyPair, EcdsaSigningAlgorithm, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING,
    ECDSA_P256_SHA256_FIXED_SIGNING, ECDSA_P384_SHA384_ASN1_SIGNING,
};
use serde_json::json;

use super::*;

const NOW: u64 = 1_790_000_000;

/// DER, written.
fn der(tag: u8, parts: &[&[u8]]) -> Vec<u8> {
    let inside = parts.concat();
    let mut out = vec![tag];
    match inside.len() {
        n @ 0..=0x7f => out.push(n as u8),
        n => out.extend([0x82, (n >> 8) as u8, n as u8]),
    }
    out.extend(inside);
    out
}

fn oid(bytes: &[u8]) -> Vec<u8> {
    der(0x06, &[bytes])
}

const EC: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
const P256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
const P384: &[u8] = &[0x2b, 0x81, 0x04, 0x00, 0x22];
const WITH_SHA384: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x03];

struct Key {
    pkcs8: Vec<u8>,
    pair: EcdsaKeyPair,
    curve: &'static [u8],
}

impl Key {
    fn new(with: &'static EcdsaSigningAlgorithm, curve: &'static [u8]) -> Key {
        let random = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(with, &random).unwrap();
        let pair = EcdsaKeyPair::from_pkcs8(with, pkcs8.as_ref(), &random).unwrap();
        Key {
            pkcs8: pkcs8.as_ref().to_vec(),
            pair,
            curve,
        }
    }

    fn large() -> Key {
        Key::new(&ECDSA_P384_SHA384_ASN1_SIGNING, P384)
    }
}

/// A certificate for `key`, called `name`, made by `by`.
fn certificate(name: &[u8], key: &Key, by: (&[u8], &Key), marks: &[&[u8]], ca: bool) -> Vec<u8> {
    let algorithm = der(0x30, &[&oid(WITH_SHA384)]);
    let named = |name: &[u8]| der(0x30, &[&der(0x0c, &[name])]);
    let mut extensions: Vec<Vec<u8>> = marks
        .iter()
        .map(|mark| der(0x30, &[&oid(mark), &der(0x04, &[&[0x05, 0x00]])]))
        .collect();
    if ca {
        let yes = der(0x30, &[&[0x01, 0x01, 0xff]]);
        extensions.push(der(
            0x30,
            &[
                &oid(&[0x55, 0x1d, 0x13]),
                &[0x01, 0x01, 0xff],
                &der(0x04, &[&yes]),
            ],
        ));
    }
    let extensions: Vec<&[u8]> = extensions.iter().map(Vec::as_slice).collect();
    let point = [&[0][..], key.pair.public_key().as_ref()].concat();
    let body = der(
        0x30,
        &[
            &der(0xa0, &[&[0x02, 0x01, 0x02]]),
            &[0x02, 0x01, 0x07],
            &algorithm,
            &named(by.0),
            &der(
                0x30,
                &[
                    &der(0x17, &[b"200101000000Z"]),
                    &der(0x18, &[b"20500101000000Z"]),
                ],
            ),
            &named(name),
            &der(
                0x30,
                &[
                    &der(0x30, &[&oid(EC), &oid(key.curve)]),
                    &der(0x03, &[&point]),
                ],
            ),
            &der(0xa3, &[&der(0x30, &extensions)]),
        ],
    );
    let signature = by.1.pair.sign(&SystemRandom::new(), &body).unwrap();
    let signature = [&[0][..], signature.as_ref()].concat();
    der(0x30, &[&body, &algorithm, &der(0x03, &[&signature])])
}

/// An Apple of one's own.
struct Store {
    chain: [Vec<u8>; 3],
    key: Key,
}

impl Store {
    fn new(marks: &[&[u8]], middle_signs: bool) -> Store {
        let (root, middle) = (Key::large(), Key::large());
        let key = Key::new(&ECDSA_P256_SHA256_ASN1_SIGNING, P256);
        Store {
            chain: [
                certificate(b"leaf", &key, (b"middle", &middle), marks, false),
                certificate(
                    b"middle",
                    &middle,
                    (b"root", &root),
                    &[MAKES_THEM],
                    middle_signs,
                ),
                certificate(b"root", &root, (b"root", &root), &[], true),
            ],
            key,
        }
    }

    fn signs(&self, said: &Value) -> String {
        let part = |value: &Value| URL_SAFE_NO_PAD.encode(value.to_string());
        let chain: Vec<String> = self.chain.iter().map(|c| STANDARD.encode(c)).collect();
        let message = format!(
            "{}.{}",
            part(&json!({ "alg": "ES256", "x5c": chain })),
            part(said)
        );
        let random = SystemRandom::new();
        let with = &ECDSA_P256_SHA256_FIXED_SIGNING;
        let pair = EcdsaKeyPair::from_pkcs8(with, &self.key.pkcs8, &random).unwrap();
        let signature = pair.sign(&random, message.as_bytes()).unwrap();
        format!("{message}.{}", URL_SAFE_NO_PAD.encode(signature))
    }

    fn apple(&self, sandbox: bool) -> Apple {
        Apple {
            root: Sha256::digest(&self.chain[2]).into(),
            app: "com.example.game".into(),
            sandbox,
        }
    }
}

fn coins() -> Value {
    json!({
        "transactionId": "2000000123456789",
        "originalTransactionId": "2000000123456789",
        "bundleId": "com.example.game",
        "productId": "coins.100",
        "type": "Consumable",
        "environment": "Production",
        "signedDate": NOW * 1000,
        "purchaseDate": NOW * 1000,
        "quantity": 1,
    })
}

fn with(name: &str, value: Value) -> Value {
    let mut said = coins();
    said[name] = value;
    said
}

#[test]
fn what_the_store_signed_is_good_for_what_it_says() {
    let store = Store::new(&[SIGNS_RECEIPTS], true);
    let look = |apple: &Apple, said: &Value, kind: Kind| {
        apple.check(&store.signs(said), "coins.100", kind, NOW)
    };
    let apple = store.apple(false);
    let proven = look(&apple, &coins(), Kind::Consumable).unwrap();
    assert_eq!(proven.id, "2000000123456789");
    assert_eq!((proven.until, proven.used), (None, false));

    for (name, value) in [
        ("bundleId", json!("com.example.other")),
        ("productId", json!("coins.1")),
        ("type", json!("Non-Consumable")),
        ("environment", json!("Sandbox")),
        ("environment", json!("Xcode")),
        ("revocationDate", json!(NOW * 1000)),
        ("transactionId", json!("")),
    ] {
        let why = look(&apple, &with(name, value), Kind::Consumable).unwrap_err();
        assert!(!why.again, "{name}");
    }
    let test = with("environment", json!("Sandbox"));
    assert!(look(&store.apple(true), &test, Kind::Consumable).is_ok());
}

#[test]
fn a_subscription_lasts_until_its_end() {
    let store = Store::new(&[SIGNS_RECEIPTS], true);
    let mut club = with("type", json!("Auto-Renewable Subscription"));
    club["expiresDate"] = json!((NOW + 60) * 1000);
    let said = store.signs(&club);
    let at = |now| {
        let apple = store.apple(false);
        apple.check(&said, "coins.100", Kind::Subscription, now)
    };
    assert_eq!(at(NOW).unwrap().until, Some(NOW + 60));
    assert!(at(NOW + 60).is_err());
}

#[test]
fn nobody_but_apple_can_sign() {
    let store = Store::new(&[SIGNS_RECEIPTS], true);
    let good = store.signs(&coins());
    let refused = |apple: &Apple, proof: &str| {
        let seen = apple.check(proof, "coins.100", Kind::Consumable, NOW);
        seen.is_err()
    };
    let apple = store.apple(false);
    assert!(!refused(&apple, &good));

    // The real Apple's certificate isn't in this one.
    assert!(refused(&Apple::new("com.example.game".into(), true), &good));
    // Said by one, signed for another.
    let parts: Vec<&str> = good.split('.').collect();
    let other = store.signs(&with("productId", json!("coins.1")));
    let other: Vec<&str> = other.split('.').collect();
    let mixed = format!("{}.{}.{}", parts[0], parts[1], other[2]);
    assert!(refused(&apple, &mixed));
    // No signature at all, or no certificates.
    let none = URL_SAFE_NO_PAD.encode("{\"alg\":\"none\"}");
    assert!(refused(&apple, &format!("{none}.{}.", parts[1])));
    assert!(refused(&apple, "made up"));
    assert!(refused(&apple, ""));

    // A leaf that may sign something else, and a middle that may sign
    // nothing: Apple makes many certificates.
    for store in [Store::new(&[], true), Store::new(&[SIGNS_RECEIPTS], false)] {
        assert!(refused(&store.apple(false), &store.signs(&coins())));
    }
    // A leaf of one's own under Apple's others.
    let mut forged = Store::new(&[SIGNS_RECEIPTS], true);
    forged.chain[1] = store.chain[1].clone();
    forged.chain[2] = store.chain[2].clone();
    assert!(refused(&apple, &forged.signs(&coins())));
}

#[test]
fn nonsense_is_no_certificate() {
    let store = Store::new(&[SIGNS_RECEIPTS], true);
    let leaf = &store.chain[0];
    assert!(Certificate::read(leaf).is_some());
    for end in 0..leaf.len() {
        assert!(Certificate::read(&leaf[..end]).is_none());
    }
}
