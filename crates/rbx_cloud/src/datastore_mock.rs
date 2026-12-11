//! A local stand-in for the signed-in data store, ordered data store and
//! memory store routes Studio uses (`gamepersistence`, `ums-service/studio`,
//! plus the develop call that finds a universe's place), so the browser UI
//! can be exercised without a sign-in or a real universe. It serves a
//! deterministic fake universe on a loopback port; point a client's apis and
//! web roots at it with a [`crate::heartbeats::SessionCookie::mock`] session.

mod fixture;
mod http;
mod other;
mod standard;
#[cfg(test)]
mod tests;

use std::net::TcpListener;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use serde_json::{json, Value};

use fixture::State;
use http::decode;

pub const MOCK_UNIVERSE_ID: u64 = 4_200_000_001;
/// The fake universe's root place, which every data store call must name.
pub const MOCK_PLACE_ID: u64 = 4_200_000_002;

#[derive(Debug, Clone, Default)]
pub struct MockOptions {
    /// Studio access to API services is off: every data store and memory
    /// store route answers Roblox's 403.
    pub api_access_off: bool,
    /// Every n-th request is answered with 429 instead of being served.
    pub throttle_every: Option<u32>,
}

/// One reply: status, extra headers and body, JSON unless `raw`.
pub(super) struct Reply {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
    raw: bool,
}

impl Reply {
    fn with(mut self, name: &'static str, value: impl Into<String>) -> Reply {
        self.headers.push((name, value.into()));
        self
    }

    fn with_status(mut self, status: u16) -> Reply {
        self.status = status;
        self
    }
}

fn ok(value: Value) -> Reply {
    Reply {
        status: 200,
        headers: Vec::new(),
        body: value.to_string().into_bytes(),
        raw: false,
    }
}

/// A 200 whose body is the value itself, as data store reads answer.
fn raw(value: &Value) -> Reply {
    Reply {
        raw: true,
        ..ok(value.clone())
    }
}

/// How a missing ordered entry or memory store item answers.
fn empty() -> Reply {
    Reply {
        status: 204,
        headers: Vec::new(),
        body: Vec::new(),
        raw: true,
    }
}

fn fail(status: u16, code: i64, message: &str) -> Reply {
    Reply {
        status,
        ..ok(json!({"errors": [{"code": code, "message": message}]}))
    }
}

pub(super) struct Request {
    query: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    method: String,
    body: Vec<u8>,
}

impl Request {
    fn q(&self, name: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
}

struct Shared {
    state: Mutex<State>,
    options: MockOptions,
    requests: AtomicU64,
}

/// Starts the mock on a free loopback port and returns its base URL.
pub fn start(options: MockOptions) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback port is available");
    let addr = listener
        .local_addr()
        .expect("a bound socket has an address");
    let shared = Arc::new(Shared {
        state: Mutex::new(State::new()),
        options,
        requests: AtomicU64::new(0),
    });
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let shared = Arc::clone(&shared);
            thread::spawn(move || http::serve(stream, &shared));
        }
    });
    format!("http://{addr}")
}

fn respond(shared: &Shared, target: &str, request: &Request) -> Reply {
    let n = shared.requests.fetch_add(1, Ordering::SeqCst) + 1;
    if shared
        .options
        .throttle_every
        .is_some_and(|every| every > 0 && n.is_multiple_of(u64::from(every)))
    {
        return fail(429, 0, "Too many requests.").with("retry-after", "1");
    }
    let path = target.split('?').next().unwrap_or(target);
    let segments: Vec<String> = path
        .split('/')
        .filter(|s| !s.is_empty())
        .map(decode)
        .collect();
    let segments: Vec<&str> = segments.iter().map(String::as_str).collect();
    if let ["develop", "v1", "universes", universe] = segments.as_slice() {
        return match universe.parse::<u64>() {
            Ok(MOCK_UNIVERSE_ID) => {
                ok(json!({"id": MOCK_UNIVERSE_ID, "rootPlaceId": MOCK_PLACE_ID}))
            }
            _ => fail(404, 1, "The universe does not exist."),
        };
    }
    let place = MOCK_PLACE_ID.to_string();
    if shared.options.api_access_off || request.header("roblox-place-id") != Some(place.as_str()) {
        return fail(403, 0, "Not allowed");
    }
    let mut state = shared.state.lock().unwrap_or_else(PoisonError::into_inner);
    match segments.as_slice() {
        ["gamepersistence", "v2", "persistence", _, "datastores", rest @ ..] => {
            standard::handle(&mut state, request, rest)
        }
        ["gamepersistence", "v1", "persistence", "sorted", rest @ ..] => {
            other::ordered(&mut state, request, rest)
        }
        ["ums-service", "studio", rest @ ..] => other::memory(&mut state, request, rest),
        _ => None,
    }
    .unwrap_or_else(|| fail(404, 0, "Not found."))
}
