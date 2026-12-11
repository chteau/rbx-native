//! Telling a dead sign-in from a working one.
//!
//! A Roblox sign-in counts as expired when the authenticated-user endpoint
//! refuses it (401 or 403), or when any signed request answers 401
//! ([`crate::session::after`] reports it here). Being offline is not
//! expiry: it must never sign the user out.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::heartbeats::{authenticated_user_id, PulseError, SessionCookie};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Valid,
    Expired,
    Unknown,
}

static SESSION_REFUSED: AtomicBool = AtomicBool::new(false);

/// The session's health from [`authenticated_user_id`]'s answer. Anything
/// but a refusal is `Unknown`.
pub fn session_health(answer: &Result<u64, PulseError>) -> Health {
    match answer {
        Ok(_) => Health::Valid,
        Err(PulseError::Unauthorized) => Health::Expired,
        Err(_) => Health::Unknown,
    }
}

/// One `users/authenticated` request with the cookie.
pub fn check_session(cookie: &SessionCookie) -> Health {
    session_health(&authenticated_user_id(cookie))
}

/// A key-only route's answer says the Open Cloud key itself is dead.
pub(crate) fn key_refused(status: u16, body: &[u8]) -> bool {
    if status != 401 && status != 403 {
        return false;
    }
    let text = String::from_utf8_lossy(body).to_lowercase();
    text.contains("invalid api key") || text.contains("expired")
}

/// A key the legacy routes use was refused. Nothing asks for a key any
/// more, so this only explains itself on stderr, once per process.
pub(crate) fn report_key_refused() {
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Ordering::SeqCst) {
        eprintln!(
            "rbx-native: Roblox refused the Open Cloud key in use (RBX_API_KEY or a stored one)"
        );
    }
}

pub fn report_session_refused() {
    SESSION_REFUSED.store(true, Ordering::SeqCst);
}

/// Reads and clears the "a signed request was refused" flag.
pub fn take_session_refused() -> bool {
    SESSION_REFUSED.swap(false, Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_statuses() {
        assert_eq!(session_health(&Ok(1)), Health::Valid);
        assert_eq!(
            session_health(&Err(PulseError::Unauthorized)),
            Health::Expired
        );
        assert_eq!(
            session_health(&Err(PulseError::Other("HTTP 500".into()))),
            Health::Unknown
        );
    }

    #[test]
    fn key_refusal_wording() {
        let live = br#"{"errors":[{"message":"Invalid API Key"}]}"#;
        assert!(key_refused(401, live));
        assert!(key_refused(403, b"API key has expired"));
        assert!(!key_refused(403, b"Insufficient scope"));
        assert!(!key_refused(401, b"not authorized"));
        assert!(!key_refused(200, live));
    }

    #[test]
    fn a_refused_signed_request_brings_sign_in_back_once() {
        let (root, _served) = crate::web::serve::serve(vec![(401, "", "{}")]);
        take_session_refused();
        let mock = crate::Client::with_session(SessionCookie::mock());
        let response = mock
            .get_raw(&format!("{root}/x"), crate::client::Auth::Session, true)
            .unwrap();
        assert_eq!(response.status, 401);
        // The mock session is a test double: its refusals sign nobody out.
        assert!(!take_session_refused());
        report_session_refused();
        assert!(take_session_refused());
        assert!(!take_session_refused());
    }
}
