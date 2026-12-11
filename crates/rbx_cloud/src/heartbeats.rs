//! "In Studio" presence through Roblox's user-heartbeats API, the call real
//! Studio makes every 60 s (`docs/research/play-sandbox/studio-re.md`).
//! Authenticated with the user's `.ROBLOSECURITY` session cookie, not an
//! Open Cloud key, with the usual web CSRF dance: a `403` carrying an
//! `x-csrf-token` header is retried once with that token.
//!
//! Verified live (2026-10-14): `{"studioLocationInfo":{}}` shows "Studio";
//! with an owned place's ids it shows "Studio - <experience name>"; a place
//! the user cannot edit answers `403 {"message":"Unauthorized."}`. Presence
//! outlives the last pulse by more than 4 minutes.

use std::sync::mpsc;
use std::time::Duration;

pub const PULSE_URL: &str = "https://apis.roblox.com/user-heartbeats-api/pulse";
/// Studio's own interval (`FIntUserHeartbeatsPulseIntervalSeconds`).
pub const PULSE_INTERVAL: Duration = Duration::from_secs(60);

/// The `.ROBLOSECURITY` value, and the CSRF token Roblox last handed this
/// session (shared by its clones, see [`crate::session`]). `Debug` never
/// prints either.
#[derive(Clone)]
pub struct SessionCookie {
    value: String,
    pub(crate) csrf: std::sync::Arc<std::sync::Mutex<String>>,
}

impl SessionCookie {
    /// Accepts the bare value or `.ROBLOSECURITY=<value>`; trims whitespace.
    pub fn new(raw: &str) -> Self {
        let raw = raw.trim();
        SessionCookie {
            value: raw
                .strip_prefix(".ROBLOSECURITY=")
                .unwrap_or(raw)
                .to_owned(),
            csrf: Default::default(),
        }
    }

    /// The raw value, for storing it in the keyring. Never log it.
    pub fn expose_secret(&self) -> &str {
        &self.value
    }

    pub(crate) fn value(&self) -> &str {
        &self.value
    }
}

impl std::fmt::Debug for SessionCookie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SessionCookie(..)")
    }
}

/// `GET users.roblox.com/v1/users/authenticated`: who a session belongs to.
pub const AUTHENTICATED_URL: &str = "https://users.roblox.com/v1/users/authenticated";

/// The user id behind `cookie` (a session restored from the keyring carries
/// none). `Unauthorized` when Roblox no longer accepts the cookie.
pub fn authenticated_user_id(cookie: &SessionCookie) -> Result<u64, PulseError> {
    let client = crate::Client::with_session(cookie.clone());
    let response = client
        .get_raw(AUTHENTICATED_URL, crate::client::Auth::Session, true)
        .map_err(|e| PulseError::Other(e.to_string()))?;
    parse_authenticated(response.status, &String::from_utf8_lossy(&response.body))
}

/// `{"id": N, ...}` on 200; 401/403 is a dead session.
fn parse_authenticated(status: u16, body: &str) -> Result<u64, PulseError> {
    match status {
        200 => serde_json::from_str::<serde_json::Value>(body)
            .ok()
            .and_then(|v| v.get("id").and_then(serde_json::Value::as_u64))
            .ok_or_else(|| PulseError::Other("users/authenticated: no id".into())),
        401 | 403 => Err(PulseError::Unauthorized),
        other => Err(PulseError::Other(format!(
            "users/authenticated: HTTP {other}"
        ))),
    }
}

/// Where the user is, as far as presence is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StudioLocation {
    /// The open place, when it is linked to Roblox; both or neither.
    pub place: Option<(u64, u64)>, // (place_id, universe_id)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PulseError {
    /// Cookie missing, expired or revoked (403 "Unauthorized." with no place).
    Unauthorized,
    /// The cookie is fine but the user cannot edit this place; the caller
    /// should retry without it.
    PlaceNotEditable,
    /// Anything else: transport error or unexpected status, with a short
    /// description that never contains the cookie.
    Other(String),
}

/// Response the transport hands back: status, `x-csrf-token` header, body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    pub csrf: Option<String>,
    pub body: String,
}

/// The JSON body for one pulse:
/// `{"clientSideTimestampEpochMs": now_ms, "sessionInfo": {"sessionId": session_id},
///   "locationInfo": {"studioLocationInfo": {}}}`, with `"placeId"` and
/// `"universeId"` (numbers) inside `studioLocationInfo` when `place` is set.
pub fn pulse_body(session_id: &str, location: StudioLocation, now_ms: u64) -> serde_json::Value {
    let mut studio = serde_json::Map::new();
    if let Some((place_id, universe_id)) = location.place {
        studio.insert("placeId".to_owned(), place_id.into());
        studio.insert("universeId".to_owned(), universe_id.into());
    }
    serde_json::json!({
        "clientSideTimestampEpochMs": now_ms,
        "sessionInfo": { "sessionId": session_id },
        "locationInfo": { "studioLocationInfo": studio },
    })
}

/// Sends `body` through `post(body, csrf_token)` with the CSRF retry, and
/// classifies the result: 2xx → Ok; 403 with a new csrf header → retry once
/// with it (and remember it in `csrf`); 401/403 → `Unauthorized` when
/// `has_place` is false, `PlaceNotEditable` when true; else `Other`.
pub fn send_pulse(
    body: &serde_json::Value,
    has_place: bool,
    csrf: &mut String,
    post: &mut dyn FnMut(&serde_json::Value, &str) -> Result<Reply, String>,
) -> Result<(), PulseError> {
    for attempt in 0..2 {
        let sent = csrf.clone();
        let reply = post(body, &sent).map_err(PulseError::Other)?;
        if (200..300).contains(&reply.status) {
            return Ok(());
        }
        if reply.status == 403 && attempt == 0 {
            if let Some(new) = reply.csrf.as_ref().filter(|t| **t != sent) {
                *csrf = new.clone();
                continue;
            }
        }
        return Err(match reply.status {
            401 | 403 if has_place => PulseError::PlaceNotEditable,
            401 | 403 => PulseError::Unauthorized,
            status => PulseError::Other(format!("unexpected status {status}")),
        });
    }
    Err(PulseError::Other("csrf retry exhausted".to_owned()))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn session_id() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("OS random number generator");
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

type Transport = dyn FnMut(&serde_json::Value, &str) -> Result<Reply, String> + Send;

/// One pulse with the place-fallback retry; `false` means the cookie was refused.
fn pulse(
    session: &str,
    location: StudioLocation,
    fallback: &mut bool,
    csrf: &mut String,
    post: &mut Transport,
    events: &mpsc::Sender<PulserEvent>,
) -> bool {
    loop {
        let place = if *fallback { None } else { location.place };
        let body = pulse_body(session, StudioLocation { place }, now_ms());
        match send_pulse(&body, place.is_some(), csrf, post) {
            Ok(()) => {
                let _ = events.send(PulserEvent::Pulsed);
                return true;
            }
            Err(PulseError::PlaceNotEditable) => *fallback = true,
            Err(PulseError::Unauthorized) => {
                let _ = events.send(PulserEvent::SignedOut);
                return false;
            }
            Err(PulseError::Other(_)) => return true,
        }
    }
}

/// Events the background pulser reports to the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PulserEvent {
    /// A pulse was accepted.
    Pulsed,
    /// The cookie was refused; the pulser has stopped.
    SignedOut,
}

enum PulserMessage {
    Location(StudioLocation),
    Stop,
}

/// Background thread pulsing every `PULSE_INTERVAL`, and right away when the
/// location changes. On `PlaceNotEditable` it falls back to no place for the
/// rest of that location. On `Unauthorized` it sends `SignedOut` and exits.
/// Dropping it stops the thread. A random UUIDv4-shaped session id is made
/// once per pulser.
pub struct Pulser {
    sender: mpsc::Sender<PulserMessage>,
}

impl Pulser {
    /// Starts the thread pulsing as `cookie` (signed and CSRF-retried by
    /// [`crate::session`]).
    pub fn start(
        cookie: SessionCookie,
        location: StudioLocation,
    ) -> (Self, mpsc::Receiver<PulserEvent>) {
        let client = crate::Client::with_session(cookie);
        let post = move |body: &serde_json::Value, _token: &str| -> Result<Reply, String> {
            let response = client
                .post_json_raw(PULSE_URL, crate::client::Auth::Session, body)
                .map_err(|e| e.to_string())?;
            Ok(Reply {
                status: response.status,
                csrf: None,
                body: String::from_utf8_lossy(&response.body).into_owned(),
            })
        };
        Self::start_with(location, PULSE_INTERVAL, Box::new(post))
    }

    /// Same, with an injected transport and interval (for tests).
    pub fn start_with(
        location: StudioLocation,
        interval: Duration,
        mut post: Box<Transport>,
    ) -> (Self, mpsc::Receiver<PulserEvent>) {
        let (sender, messages) = mpsc::channel();
        let (events_tx, events_rx) = mpsc::channel();
        std::thread::spawn(move || {
            let session = session_id();
            let mut location = location;
            let mut fallback = false;
            let mut csrf = String::new();
            if !pulse(
                &session,
                location,
                &mut fallback,
                &mut csrf,
                &mut *post,
                &events_tx,
            ) {
                return;
            }
            loop {
                match messages.recv_timeout(interval) {
                    Ok(PulserMessage::Location(l)) => {
                        location = l;
                        fallback = false;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Ok(PulserMessage::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
                if !pulse(
                    &session,
                    location,
                    &mut fallback,
                    &mut csrf,
                    &mut *post,
                    &events_tx,
                ) {
                    return;
                }
            }
        });
        (Pulser { sender }, events_rx)
    }

    pub fn set_location(&self, location: StudioLocation) {
        let _ = self.sender.send(PulserMessage::Location(location));
    }
}

impl Drop for Pulser {
    fn drop(&mut self) {
        let _ = self.sender.send(PulserMessage::Stop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authenticated_reads_the_id_or_reports_a_dead_session() {
        let ok = r#"{"id":925308243,"name":"x","displayName":"x"}"#;
        assert_eq!(parse_authenticated(200, ok), Ok(925_308_243));
        assert_eq!(parse_authenticated(401, ""), Err(PulseError::Unauthorized));
        assert!(matches!(
            parse_authenticated(200, "{}"),
            Err(PulseError::Other(_))
        ));
        assert!(matches!(
            parse_authenticated(500, ""),
            Err(PulseError::Other(_))
        ));
    }
}
