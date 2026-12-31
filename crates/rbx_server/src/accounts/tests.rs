//! Logins with a made-up company: nothing here asks a real one anything.

use std::sync::LazyLock;

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use ring::rand::SystemRandom;
use ring::signature::{self, RsaKeyPair, RsaPublicKeyComponents, UnparsedPublicKey};

use super::browser::epoch;
use super::provider::{Secret, Trip};
use super::token::{check, keys, Expected, Wrong};
use super::web::Asked;
use super::*;
use crate::outside::{field, Answer, Call};

const CLIENT: &str = "our-client";
const NOW: i64 = 1_800_000_000;

/// Made for these tests, and used by nobody.
static KEY: LazyLock<RsaKeyPair> = LazyLock::new(|| {
    let text: String = include_str!("test_key.b64").split_whitespace().collect();
    RsaKeyPair::from_pkcs8(&STANDARD.decode(text).unwrap()).unwrap()
});

fn key_set(id: &str) -> Value {
    let key = RsaPublicKeyComponents::<Vec<u8>>::from(KEY.public());
    json!({ "keys": [{
        "kty": "RSA", "use": "sig", "alg": "RS256", "kid": id,
        "n": URL_SAFE_NO_PAD.encode(&key.n), "e": URL_SAFE_NO_PAD.encode(&key.e),
    }] })
}

fn signed(header: &Value, claims: &Value) -> String {
    let part = |value: &Value| URL_SAFE_NO_PAD.encode(value.to_string());
    let text = format!("{}.{}", part(header), part(claims));
    let mut signature = vec![0; KEY.public().modulus_len()];
    KEY.sign(
        &signature::RSA_PKCS1_SHA256,
        &SystemRandom::new(),
        text.as_bytes(),
        &mut signature,
    )
    .unwrap();
    format!("{text}.{}", URL_SAFE_NO_PAD.encode(signature))
}

/// What the company will say for one code.
struct Grant {
    challenge: String,
    claims: Value,
}

#[derive(Default)]
struct Company {
    grants: Mutex<HashMap<String, Grant>>,
    revoked: Mutex<Vec<String>>,
}

impl Outside for Arc<Company> {
    fn call(&self, call: Call) -> Result<Answer, String> {
        let body = call.body.unwrap_or_default();
        let sent = |name: &str| field(&body, name).unwrap_or_default();
        let (status, answer) = match call.url.as_str() {
            "https://oauth2.googleapis.com/token" => {
                assert_eq!(sent("client_secret"), "our-secret");
                let grant = self.grants.lock().unwrap().remove(&sent("code"));
                match grant {
                    Some(grant)
                        if crate::random::challenge(&sent("code_verifier")) == grant.challenge =>
                    {
                        let header = json!({ "alg": "RS256", "kid": "one" });
                        let id = signed(&header, &grant.claims);
                        (200, json!({ "access_token": "access", "id_token": id }))
                    }
                    _ => (400, json!({ "error": "invalid_grant" })),
                }
            }
            "https://www.googleapis.com/oauth2/v3/certs" => (200, key_set("one")),
            "https://oauth2.googleapis.com/revoke" => {
                self.revoked.lock().unwrap().push(sent("token"));
                (200, json!({}))
            }
            "https://discord.com/api/oauth2/token" => (200, json!({ "access_token": body })),
            "https://discord.com/api/oauth2/@me" => {
                let access = &call
                    .headers
                    .iter()
                    .find(|h| h.0 == "authorization")
                    .unwrap()
                    .1;
                let ours = access.contains("ours");
                let app = if ours { CLIENT } else { "another" };
                (
                    200,
                    json!({ "application": { "id": app }, "user": { "id": "77" } }),
                )
            }
            other => panic!("nobody should ask {other}"),
        };
        Ok(Answer {
            status,
            body: answer.to_string().into_bytes(),
        })
    }
}

struct Server {
    accounts: Accounts,
    company: Arc<Company>,
    dir: tempfile::TempDir,
}

/// A server where the players in `saved` have something saved.
fn server(saved: &'static [i64]) -> Server {
    let dir = tempfile::tempdir().unwrap();
    let company = Arc::new(Company::default());
    let plain = |login| Provider::new(login, CLIENT.into(), Secret::Plain("our-secret".into()));
    let book = Book::open(dir.path().join(book::FILE)).unwrap();
    let accounts = Accounts {
        title: "A <b>Game</b>".into(),
        contact: "me@example.com".into(),
        privacy: String::new(),
        address: "https://play.example.com".into(),
        providers: vec![plain(Login::Google), plain(Login::Discord)],
        outside: Box::new(Arc::clone(&company)),
        saved: Box::new(move |user| saved.contains(&user)),
        log: Arc::new(Log::open(&dir.path().join("logs")).unwrap()),
        inner: Mutex::new(Inner::new(book)),
    };
    Server {
        accounts,
        company,
        dir,
    }
}

fn get(path: &str, cookie: &str) -> Asked {
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    Asked {
        post: false,
        path: path.into(),
        query: query.into(),
        cookie: cookie.into(),
        body: String::new(),
        from: "127.0.0.1".parse().unwrap(),
    }
}

/// A browser on its way back from the company.
struct Browser {
    back: String,
    cookie: String,
}

impl Server {
    fn step(&self, room: u32) -> Value {
        let words = self.accounts.heard(room);
        let steps = words.iter().rev().find_map(|word| match word {
            Word::Say(value) if value["what"] == "Step" => Some(value.clone()),
            _ => None,
        });
        steps.unwrap_or_default()
    }

    /// Goes through `door` to the company, which says it's `subject`;
    /// `with` changes what it says.
    fn browse(&self, door: &str, subject: &str, with: impl FnOnce(&mut Value)) -> Browser {
        let reply = self.accounts.answer(&get(door, ""));
        assert_eq!(reply.status, 302, "{}", reply.body);
        let to = reply.to.unwrap();
        let (company, query) = to.split_once('?').unwrap();
        assert_eq!(company, "https://accounts.google.com/o/oauth2/v2/auth");
        let part = |name: &str| field(query, name).unwrap();
        assert_eq!(part("redirect_uri"), "https://play.example.com/back/google");
        assert_eq!(part("code_challenge_method"), "S256");
        let mut claims = json!({
            "iss": "https://accounts.google.com", "aud": CLIENT, "sub": subject,
            "exp": epoch() + 600, "iat": epoch(), "nonce": part("nonce"),
        });
        with(&mut claims);
        let code = crate::random::token();
        let grant = Grant {
            challenge: part("code_challenge"),
            claims,
        };
        self.company
            .grants
            .lock()
            .unwrap()
            .insert(code.clone(), grant);
        Browser {
            back: format!("/back/google?state={}&code={code}", part("state")),
            cookie: reply.cookie.unwrap(),
        }
    }

    /// The link the game opens for `user` in `room`.
    fn door(&self, user: i64, room: u32) -> String {
        self.accounts.ask(user, "Start", &json!("Google"));
        let step = self.step(room);
        let url = step["url"].as_str().unwrap().to_owned();
        url.strip_prefix("https://play.example.com")
            .unwrap()
            .to_owned()
    }

    /// The code `browser` is shown.
    fn code(&self, browser: &Browser) -> Option<String> {
        let page = self.accounts.answer(&get(&browser.back, &browser.cookie));
        let code = page.body.split("class=\"code\">").nth(1)?;
        Some(code[..6].to_owned())
    }

    /// All of a login, to the code typed in the game.
    fn log_in(&self, user: i64, room: u32, subject: &str) {
        let door = self.door(user, room);
        let browser = self.browse(&door, subject, |_| {});
        let code = self.code(&browser).unwrap();
        self.accounts.ask(user, "Code", &json!(code));
    }
}

#[test]
fn a_guest_logs_in_and_is_the_same_player_on_another_device() {
    let server = server(&[]);
    let accounts = &server.accounts;
    assert_eq!(accounts.who("phone", 1).unwrap(), 1);
    let first = accounts.came(1, "phone", 1, 1);
    assert_eq!(first["logins"], json!([]));
    server.log_in(1, 1, "ann");
    let said = accounts.heard(1);
    let Word::Say(status) = &said[1] else {
        panic!("{said:?}")
    };
    assert_eq!(status["logins"], json!(["Google"]), "{said:?}");

    // The laptop has nothing yet, so there is nothing to ask.
    accounts.came(2, "laptop", 2, 1);
    server.log_in(2, 1, "ann");
    assert!(accounts.heard(1).contains(&Word::Again(2)));
    assert_eq!(accounts.who("laptop", 2).unwrap(), 1);

    let kept = std::fs::read_to_string(server.dir.path().join(book::FILE)).unwrap();
    assert!(
        kept.contains("google:ann") && !kept.contains("access"),
        "{kept}"
    );
    let log = std::fs::read_to_string(server.dir.path().join("logs/server.log")).unwrap();
    assert!(
        !log.contains("our-secret") && !log.contains("access"),
        "{log}"
    );
}

#[test]
fn progress_on_both_sides_is_the_players_to_choose() {
    for keep in ["Account", "Device"] {
        let server = server(&[2]);
        let accounts = &server.accounts;
        accounts.came(1, "phone", 1, 1);
        server.log_in(1, 1, "ann");
        accounts.came(2, "laptop", 2, 2);
        server.log_in(2, 2, "ann");
        assert_eq!(server.step(2)["step"], "Choose");
        assert_eq!(accounts.who("laptop", 2).unwrap(), 2, "nothing yet");
        accounts.ask(2, "Keep", &json!(keep));
        let id = if keep == "Account" { 1 } else { 2 };
        assert_eq!(accounts.who("laptop", 2).unwrap(), id);
        assert_eq!(accounts.who("phone", 1).unwrap(), id);
        let moved = (accounts.heard(1), accounts.heard(2));
        let again = moved.0.contains(&Word::Again(1)) || moved.1.contains(&Word::Again(2));
        assert!(again, "{moved:?}");
        // Asked once: saying it again does nothing.
        accounts.ask(2, "Keep", &json!("Device"));
        assert_eq!(accounts.who("phone", 1).unwrap(), id);
    }
}

#[test]
fn a_link_works_once_and_in_the_browser_it_was_opened_in() {
    let server = server(&[]);
    let accounts = &server.accounts;
    accounts.came(1, "phone", 1, 1);
    let door = server.door(1, 1);
    let browser = server.browse(&door, "ann", |_| {});
    // Somebody who only got hold of the address, code and state with it.
    let stolen = accounts.answer(&get(&browser.back, "their-own"));
    assert_eq!(stolen.status, 400);
    assert!(
        server.code(&browser).is_none(),
        "used up, for the owner too"
    );

    let browser = server.browse(&door, "ann", |_| {});
    assert!(server.code(&browser).is_some());
    let replayed = accounts.answer(&get(&browser.back, &browser.cookie));
    assert_eq!(replayed.status, 400);
    assert_eq!(accounts.answer(&get(&door, "")).status, 400);
}

#[test]
fn a_code_stolen_on_its_way_is_worth_nothing_in_another_login() {
    let server = server(&[]);
    server.accounts.came(1, "phone", 1, 1);
    server.accounts.came(6, "thief", 6, 1);
    let ann = server.browse(&server.door(1, 1), "ann", |_| {});
    let thief = server.browse(&server.door(6, 1), "thief", |_| {});
    let state = thief.back.split("&code=").next().unwrap();
    let code = ann.back.split("&code=").nth(1).unwrap();
    let mixed = Browser {
        back: format!("{state}&code={code}"),
        cookie: thief.cookie,
    };
    assert!(server.code(&mixed).is_none());
    assert_eq!(
        server.accounts.lock().book.owner(Login::Google, "ann"),
        None
    );
}

#[test]
fn tokens_for_others_old_ones_and_mixed_up_ones_are_no_login() {
    let changes: [fn(&mut Value); 5] = [
        |claims| claims["aud"] = json!("another"),
        |claims| claims["exp"] = json!(epoch() - 600),
        |claims| claims["nonce"] = json!("another"),
        |claims| claims["iss"] = json!("https://evil.example"),
        |claims| claims["sub"] = json!(""),
    ];
    for change in changes {
        let server = server(&[]);
        server.accounts.came(1, "phone", 1, 1);
        let browser = server.browse(&server.door(1, 1), "ann", change);
        assert!(server.code(&browser).is_none());
    }
}

#[test]
fn a_provider_that_came_back_as_another_or_was_refused_changes_nothing() {
    let server = server(&[]);
    server.accounts.came(1, "phone", 1, 1);
    let door = server.door(1, 1);
    let browser = server.browse(&door, "ann", |_| {});
    let back = format!("{}&iss=https%3A%2F%2Fevil.example", browser.back);
    let mixed = Browser { back, ..browser };
    assert!(server.code(&mixed).is_none());
    let browser = server.browse(&door, "ann", |_| {});
    let state = browser.back.split("&code=").next().unwrap();
    let no = get(&format!("{state}&error=access_denied"), &browser.cookie);
    let page = server.accounts.answer(&no);
    assert!(page.status == 200 && page.body.contains("Not logged in"));
}

#[test]
fn deleting_in_the_game_ends_the_login_and_asks_the_scripts() {
    let server = server(&[]);
    let accounts = &server.accounts;
    accounts.came(1, "phone", 1, 1);
    accounts.ask(1, "Delete", &Value::Null);
    assert!(accounts.heard(1).is_empty(), "a guest has no account");
    server.log_in(1, 1, "ann");
    accounts.ask(1, "Delete", &Value::Null);
    assert!(accounts.heard(1).contains(&Word::Again(1)));
    accounts.went(1, 1);
    assert_ne!(accounts.who("phone", 1).unwrap(), 1);
    assert!(accounts.heard(1).is_empty(), "their last save comes first");
    accounts.lock().asked.clear();
    let delete = Word::Say(json!({ "what": "Delete", "user": 1 }));
    assert_eq!(accounts.heard(1), [delete]);
    assert!(accounts.heard(2).is_empty(), "one room is enough");
    accounts.deleted(1, true);
    accounts.lock().asked.clear();
    assert!(accounts.heard(1).is_empty());
}

#[test]
fn the_web_page_deletes_after_a_login_and_a_yes() {
    let server = server(&[]);
    let accounts = &server.accounts;
    accounts.came(1, "phone", 1, 1);
    server.log_in(1, 1, "ann");
    let page = accounts.answer(&get("/delete", "")).body;
    assert!(page.contains("A &lt;b&gt;Game") && page.contains("me@example.com"));

    let nobody = server.browse("/delete/google", "bob", |_| {});
    let page = accounts.answer(&get(&nobody.back, &nobody.cookie));
    assert!(page.body.contains("No account"));

    let browser = server.browse("/delete/google", "ann", |_| {});
    let page = accounts.answer(&get(&browser.back, &browser.cookie));
    let word = page.body.split("name=\"word\" value=\"").nth(1).unwrap();
    let word = word.split('"').next().unwrap();
    let mut yes = get("/delete/yes", "another");
    yes.post = true;
    yes.body = format!("word={word}");
    assert_eq!(accounts.answer(&yes).status, 400, "another site's form");
    assert!(accounts.lock().book.owner(Login::Google, "ann").is_some());

    let browser = server.browse("/delete/google", "ann", |_| {});
    let page = accounts.answer(&get(&browser.back, &browser.cookie));
    let word = page.body.split("name=\"word\" value=\"").nth(1).unwrap();
    yes.body = format!("word={}", word.split('"').next().unwrap());
    yes.cookie = page.cookie.unwrap();
    assert_eq!(accounts.answer(&yes).status, 200);
    assert!(accounts.lock().book.owner(Login::Google, "ann").is_none());
    assert_eq!(*server.company.revoked.lock().unwrap(), ["access"]);
}

#[test]
fn a_browser_asking_all_the_time_has_to_wait() {
    let server = server(&[]);
    let replies = (0..70).map(|_| server.accounts.answer(&get("/delete", "")).status);
    let refused = replies.filter(|status| *status == 429).count();
    assert_eq!(refused, 10);
    assert_eq!(server.accounts.answer(&get("/style.css", "")).status, 200);
}

#[test]
fn discords_word_counts_only_for_our_app() {
    let company = Arc::new(Company::default());
    let secret = Secret::Plain("our-secret".into());
    let discord = Provider::new(Login::Discord, CLIENT.into(), secret);
    let find = |code: &str| {
        let trip = Trip {
            state: "s",
            nonce: "n",
            verifier: "v",
            back: "https://play.example.com/back/discord",
        };
        discord.find(&company, code, &trip, NOW).map(|f| f.subject)
    };
    assert_eq!(find("ours"), Ok("77".to_owned()));
    assert!(find("theirs").unwrap_err().contains("another app"));
}

#[test]
fn apples_secret_is_signed_with_the_key_it_gave() {
    let algorithm = &signature::ECDSA_P256_SHA256_FIXED_SIGNING;
    let random = SystemRandom::new();
    let key = signature::EcdsaKeyPair::generate_pkcs8(algorithm, &random).unwrap();
    let pair = signature::EcdsaKeyPair::from_pkcs8(algorithm, key.as_ref(), &random).unwrap();
    let (begin, end) = ("-----BEGIN", "-----END");
    let pem = format!(
        "{begin} PRIVATE KEY-----\n{}\n{end} PRIVATE KEY-----\n",
        STANDARD.encode(key.as_ref())
    );
    struct Apple(signature::EcdsaKeyPair);
    impl Outside for Apple {
        fn call(&self, call: Call) -> Result<Answer, String> {
            let body = call.body.unwrap();
            let secret = field(&body, "client_secret").unwrap();
            let (text, sign) = secret.rsplit_once('.').unwrap();
            let public: &[u8] = signature::KeyPair::public_key(&self.0).as_ref();
            UnparsedPublicKey::new(&signature::ECDSA_P256_SHA256_FIXED, public)
                .verify(text.as_bytes(), &URL_SAFE_NO_PAD.decode(sign).unwrap())
                .unwrap();
            let claims = text.split('.').nth(1).unwrap();
            let claims = URL_SAFE_NO_PAD.decode(claims).unwrap();
            let claims: Value = serde_json::from_slice(&claims).unwrap();
            assert_eq!(claims["iss"], "TEAM");
            assert_eq!(claims["sub"], CLIENT);
            assert_eq!(claims["aud"], "https://appleid.apple.com");
            Err("that was all".to_owned())
        }
    }
    let secret = Secret::apple("TEAM", "KEY", pem.as_bytes()).unwrap();
    let apple = Provider::new(Login::Apple, CLIENT.into(), secret);
    let trip = Trip {
        state: "s",
        nonce: "n",
        verifier: "v",
        back: "https://play.example.com/back/apple",
    };
    let found = apple.find(&Apple(pair), "code", &trip, NOW);
    assert_eq!(found.err().as_deref(), Some("that was all"));
    assert!(Secret::apple("TEAM", "KEY", b"not a key").is_none());
}

#[test]
fn a_token_is_believed_only_when_all_of_it_is_right() {
    let set = keys(key_set("one").to_string().as_bytes()).unwrap();
    let expected = Expected {
        issuers: &["https://us.example"],
        audience: CLIENT,
        nonce: "nonce",
        now: NOW,
    };
    let claims = json!({
        "iss": "https://us.example", "aud": CLIENT, "sub": "ann",
        "exp": NOW + 10, "iat": NOW, "nonce": "nonce",
    });
    let header = json!({ "alg": "RS256", "kid": "one" });
    let good = signed(&header, &claims);
    assert_eq!(check(&good, &set, &expected), Ok("ann".to_owned()));

    let new = signed(&json!({ "alg": "RS256", "kid": "two" }), &claims);
    assert_eq!(check(&new, &set, &expected), Err(Wrong::UnknownKey));
    let (text, signature) = good.rsplit_once('.').unwrap();
    let mut other = claims.clone();
    other["sub"] = json!("bob");
    let swapped = signed(&header, &other);
    let swapped = format!("{}.{signature}", swapped.rsplit_once('.').unwrap().0);
    let none = signed(&json!({ "alg": "none", "kid": "one" }), &claims);
    let unsigned = format!("{text}.");
    for bad in [swapped.as_str(), &none, text, &unsigned, "", "a.b.c"] {
        assert!(check(bad, &set, &expected).is_err(), "{bad}");
    }
    let with = |name: &str, value: Value| {
        let mut claims = claims.clone();
        claims[name] = value;
        check(&signed(&header, &claims), &set, &expected)
    };
    assert!(with("aud", json!([CLIENT])).is_ok());
    assert!(with("aud", json!([CLIENT, "another"])).is_err());
    assert!(with("exp", json!(NOW - 3600)).is_err());
    assert!(with("exp", Value::Null).is_err());
    assert!(with("iat", json!(NOW + 3600)).is_err());
    assert!(with("nonce", Value::Null).is_err());
    assert!(with("sub", json!("a b")).is_err());
}
