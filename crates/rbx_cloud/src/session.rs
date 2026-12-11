//! The signed-in Roblox session (the Quick Log In cookie, see
//! [`crate::quick_login`]) and the one place it is put on a request:
//! [`sign`]. Every signed call in this crate goes through it, so the rules
//! live here once:
//!
//! - the cookie only goes to `https://roblox.com` or a `*.roblox.com` host
//!   on the default port ([`may_carry`]), never to a CDN, a redirect target
//!   or anything a place, plugin or script names;
//! - a signed request never follows a redirect, so a `Location` can't take
//!   the cookie anywhere else;
//! - one CSRF token is kept per session and refreshed from the `403` +
//!   `x-csrf-token` answer Roblox gives a stale one ([`after`]);
//! - a `401` marks the session refused ([`crate::expiry`]), which brings
//!   the editor's sign-in back.
//!
//! The session itself lives in the OS keyring ([`crate::keyring`]); this
//! module only holds the copy the process installed.

use std::sync::RwLock;

use crate::error::CloudError;
use crate::heartbeats::SessionCookie;

/// The value of [`SessionCookie::mock`]: a session that only ever goes to a
/// loopback server, for tests and the editor's mock services.
const MOCK: &str = "rbx-native-mock-session";

/// The session this process installed; nothing until it does.
static CURRENT: RwLock<Option<SessionCookie>> = RwLock::new(None);

impl SessionCookie {
    /// A stand-in session for loopback mocks; [`may_carry`] sends it nowhere
    /// else.
    pub fn mock() -> Self {
        SessionCookie::new(MOCK)
    }

    pub(crate) fn is_mock(&self) -> bool {
        self.value() == MOCK
    }
}

/// Makes `session` the one [`current`] hands out from now on; `None` signs
/// the process out.
pub fn install(session: Option<SessionCookie>) {
    *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = session;
}

/// Installs the session `rbxstudio` stored, for the `rbxcloud` CLI and the
/// examples. Nothing reads the keyring on its own: a test, a plugin host or
/// a Local Run that never asks stays signed out, whatever the machine holds.
pub fn install_stored() -> bool {
    let stored = crate::keyring::stored_session();
    let found = stored.is_some();
    install(stored);
    found
}

/// The installed session.
pub fn current() -> Option<SessionCookie> {
    CURRENT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether `session` may be sent to `url`: a real session only to
/// `https://roblox.com` or a subdomain of it, on the default port; the
/// mock session only to a loopback host.
pub fn may_carry(session: &SessionCookie, url: &str) -> bool {
    let Ok(uri) = url.parse::<ureq::http::Uri>() else {
        return false;
    };
    let host = uri.host().unwrap_or_default();
    if session.is_mock() {
        return matches!(host, "127.0.0.1" | "localhost" | "[::1]");
    }
    let roblox = host == "roblox.com" || host.ends_with(".roblox.com");
    let port = uri.port_u16().is_none_or(|port| port == 443);
    uri.scheme_str() == Some("https") && roblox && port
}

/// `request` to `url` signed with `session`: the cookie, the CSRF token
/// when one is known, and no redirects. Refuses a host [`may_carry`] does
/// not allow.
pub(crate) fn sign<B>(
    session: &SessionCookie,
    url: &str,
    request: ureq::RequestBuilder<B>,
) -> Result<ureq::RequestBuilder<B>, CloudError> {
    if !may_carry(session, url) {
        return Err(CloudError::NotRoblox(host_of(url)));
    }
    let mut request = request.header("Cookie", format!(".ROBLOSECURITY={}", session.value()));
    let token = session
        .csrf
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    if !token.is_empty() {
        request = request.header("x-csrf-token", token);
    }
    Ok(request.config().max_redirects(0).build())
}

/// What a signed answer says about the session. A `401` reports it refused;
/// a `403` carrying a CSRF token other than the one sent stores it and
/// answers `true`: send the request once more.
pub(crate) fn after(session: &SessionCookie, status: u16, headers: &ureq::http::HeaderMap) -> bool {
    if status == 401 && !session.is_mock() {
        crate::expiry::report_session_refused();
    }
    if status != 403 {
        return false;
    }
    let Some(fresh) = headers.get("x-csrf-token").and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let mut token = session.csrf.lock().unwrap_or_else(|e| e.into_inner());
    if *token == fresh {
        return false;
    }
    *token = fresh.to_owned();
    true
}

/// Whether a CSRF token is already known for `session`, so a write whose
/// body can only be sent once needs no priming request first.
pub(crate) fn has_csrf(session: &SessionCookie) -> bool {
    !session
        .csrf
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_empty()
}

/// The host of `url` for an error message: never the path or query.
fn host_of(url: &str) -> String {
    url.parse::<ureq::http::Uri>()
        .ok()
        .and_then(|uri| uri.host().map(str::to_owned))
        .unwrap_or_else(|| "an unparseable URL".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_real_session_only_goes_to_roblox_over_https() {
        let real = SessionCookie::new("secret");
        for ok in [
            "https://roblox.com/x",
            "https://apis.roblox.com/assets/user-auth/v1/assets/1",
            "https://develop.roblox.com:443/v1/x?y=1",
        ] {
            assert!(may_carry(&real, ok), "{ok}");
        }
        for bad in [
            "http://apis.roblox.com/x",
            "https://roblox.com.evil.example/x",
            "https://evilroblox.com/x",
            "https://tr.rbxcdn.com/x",
            "https://apis.roblox.com:8443/x",
            "https://127.0.0.1/x",
            "file:///etc/passwd",
            "not a url",
        ] {
            assert!(!may_carry(&real, bad), "{bad}");
        }
    }

    #[test]
    fn the_mock_session_only_goes_to_loopback() {
        let mock = SessionCookie::mock();
        assert!(may_carry(&mock, "http://127.0.0.1:4000/x"));
        assert!(may_carry(&mock, "http://localhost:4000/x"));
        assert!(!may_carry(&mock, "https://apis.roblox.com/x"));
        assert!(!may_carry(
            &SessionCookie::new("real"),
            "http://127.0.0.1:4000/x"
        ));
    }

    #[test]
    fn signing_for_another_host_names_only_the_host() {
        let agent = ureq::Agent::new_with_defaults();
        let url = "https://example.com/path?token=abc";
        let err = sign(&SessionCookie::new("s"), url, agent.get(url)).unwrap_err();
        let text = err.to_string();
        assert!(text.contains("example.com"), "{text}");
        assert!(!text.contains("token") && !text.contains("path"), "{text}");
    }
}
