use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::Arc;

use super::*;

const NOW: u64 = 1_790_000_000;
const TOKEN: &str = "abc.DEF-1_2";

/// A Google of one's own, on this machine: answers what `says` gives for a
/// request's first line and body, and remembers those.
struct Play {
    google: Google,
    heard: Arc<Mutex<Vec<String>>>,
}

/// A service account's file, with a key made for these tests only.
fn account() -> tempfile::NamedTempFile {
    let key = STANDARD.encode(include_bytes!("made-up-key.der"));
    let pem = format!(
        "-----BEGIN {0}-----\n{key}\n-----END {0}-----\n",
        "PRIVATE KEY"
    );
    let mut file = tempfile::NamedTempFile::new().unwrap();
    let account = json!({ "client_email": "shop@example.com", "private_key": pem });
    file.write_all(account.to_string().as_bytes()).unwrap();
    file
}

impl Play {
    fn new(sandbox: bool, says: impl Fn(&str) -> (u16, Value) + Send + 'static) -> Play {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let heard = Arc::new(Mutex::new(Vec::new()));
        let tell = Arc::clone(&heard);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let mut length = 0;
                let mut pass = String::new();
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    let line = line.trim().to_ascii_lowercase();
                    if line.is_empty() {
                        break;
                    }
                    if let Some(n) = line.strip_prefix("content-length:") {
                        length = n.trim().parse().unwrap();
                    }
                    if let Some(with) = line.strip_prefix("authorization:") {
                        pass = with.trim().to_owned();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let first = first.trim_end().trim_end_matches(" HTTP/1.1").to_owned();
                let (status, answer) = match first.as_str() {
                    "POST /token" => {
                        let form = String::from_utf8(body).unwrap();
                        assert!(form.contains("jwt-bearer"), "{form}");
                        (200, json!({ "access_token": "pass", "expires_in": 3599 }))
                    }
                    _ => {
                        assert_eq!(pass, "bearer pass");
                        says(&first)
                    }
                };
                tell.lock().unwrap().push(first);
                let answer = answer.to_string();
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\n\
                     content-length: {}\r\nconnection: close\r\n\r\n{answer}",
                    answer.len()
                );
            }
        });
        let mut google = Google::new(account().path(), "com.example.game".into(), sandbox).unwrap();
        google.tokens = format!("{address}/token");
        google.play = address;
        Play { google, heard }
    }
}

/// As in Google's documentation of `purchases.productsv2`.
fn coins(state: &str) -> Value {
    json!({
        "kind": "androidpublisher#productPurchaseV2",
        "orderId": "GPA.1",
        "productLineItem": [{
            "productId": "coins.100",
            "productOfferDetails": {
                "quantity": 1,
                "consumptionState": "CONSUMPTION_STATE_YET_TO_BE_CONSUMED",
            },
        }],
        "purchaseStateContext": { "purchaseState": state },
        "acknowledgementState": "ACKNOWLEDGEMENT_STATE_PENDING",
    })
}

#[test]
fn a_token_is_worth_what_google_says() {
    let says = |said: Value| {
        let play = Play::new(false, move |_| (200, said.clone()));
        let product = "coins.100";
        play.google.check(TOKEN, product, Kind::Consumable, NOW)
    };
    let proven = says(coins("PURCHASED")).unwrap();
    assert_eq!(proven.id, google_id(TOKEN));
    assert!(!proven.used);
    assert!(says(coins("PENDING")).unwrap_err().again);
    assert!(!says(coins("CANCELLED")).unwrap_err().again);

    let mut used = coins("PURCHASED");
    used["productLineItem"][0]["productOfferDetails"]["consumptionState"] =
        json!("CONSUMPTION_STATE_CONSUMED");
    assert!(says(used).unwrap().used);
    let mut other = coins("PURCHASED");
    other["productLineItem"][0]["productId"] = json!("coins.1");
    assert!(!says(other).unwrap_err().again);

    let mut test = coins("PURCHASED");
    test["testPurchaseContext"] = json!({ "fopType": "TEST" });
    assert_eq!(says(test.clone()).unwrap_err().why, super::super::NO_TESTS);
    let play = Play::new(true, move |_| (200, test.clone()));
    let seen = play.google.check(TOKEN, "coins.100", Kind::Consumable, NOW);
    assert!(seen.is_ok());
}

#[test]
fn a_subscription_is_theirs_while_it_is_paid() {
    let says = |state: &str, until: &str| {
        let said = json!({
            "subscriptionState": state,
            "lineItems": [{ "productId": "club", "expiryTime": until }],
        });
        let play = Play::new(false, move |_| (200, said.clone()));
        play.google.check(TOKEN, "club", Kind::Subscription, NOW)
    };
    let later = "2026-10-15T01:23:45.678Z";
    let active = says("SUBSCRIPTION_STATE_ACTIVE", later).unwrap();
    assert_eq!(active.until, Some(1_792_027_425));
    assert!(says("SUBSCRIPTION_STATE_CANCELED", later).is_ok());
    assert!(!says("SUBSCRIPTION_STATE_ON_HOLD", later).unwrap_err().again);
    assert!(says("SUBSCRIPTION_STATE_PENDING", later).unwrap_err().again);
    let over = says("SUBSCRIPTION_STATE_ACTIVE", "2026-01-01T00:00:00Z");
    assert!(!over.unwrap_err().again);
}

#[test]
fn google_is_asked_where_its_documentation_says() {
    let play = Play::new(false, |_| (200, coins("PURCHASED")));
    let google = &play.google;
    google
        .check(TOKEN, "coins.100", Kind::Consumable, NOW)
        .unwrap();
    google
        .tell(TOKEN, "coins.100", Kind::Consumable, NOW)
        .unwrap();
    google.tell(TOKEN, "door", Kind::Permanent, NOW).unwrap();
    google.tell(TOKEN, "club", Kind::Subscription, NOW).unwrap();
    // The pass ran out.
    google
        .check(TOKEN, "coins.100", Kind::Consumable, NOW + 3590)
        .unwrap();
    let app = "/androidpublisher/v3/applications/com.example.game/purchases";
    let heard = play.heard.lock().unwrap();
    assert_eq!(
        *heard,
        [
            "POST /token".to_owned(),
            format!("GET {app}/productsv2/tokens/{TOKEN}"),
            format!("POST {app}/products/coins.100/tokens/{TOKEN}:consume"),
            format!("POST {app}/products/door/tokens/{TOKEN}:acknowledge"),
            format!("POST {app}/subscriptions/club/tokens/{TOKEN}:acknowledge"),
            "POST /token".to_owned(),
            format!("GET {app}/productsv2/tokens/{TOKEN}"),
        ]
    );
}

#[test]
fn no_answer_is_no_no() {
    for (status, again) in [(404, false), (410, false), (403, true), (500, true)] {
        let play = Play::new(false, move |_| (status, json!({})));
        let seen = play.google.check(TOKEN, "coins.100", Kind::Consumable, NOW);
        assert_eq!(seen.unwrap_err().again, again, "{status}");
    }
    // Nothing that isn't a token ever gets into an address.
    let play = Play::new(false, |_| panic!("it asked"));
    for token in ["", "a/b", "a?b", "a:consume", "a b"] {
        let seen = play.google.check(token, "coins.100", Kind::Consumable, NOW);
        assert!(!seen.unwrap_err().again, "{token}");
    }
}
