//! Low-level HTTP plumbing shared by every endpoint module. Endpoint modules
//! (`universes`, `games`, `assets`, `publish`, ...) each add `impl Client`
//! blocks in their own file rather than growing this one.

use std::time::Duration;

use crate::api_key::ApiKey;
use crate::error::CloudError;
use crate::heartbeats::SessionCookie;
use crate::retry;

/// Exactly this, no parameters: see [`Client::send_json`].
const JSON: &str = "application/json";

/// Blocking client for Roblox's APIs. Cheap to clone: the underlying
/// `ureq::Agent` pools connections behind an `Arc`.
#[derive(Clone)]
pub struct Client {
    agent: ureq::Agent,
    /// A session fixed at construction; otherwise the installed one
    /// ([`crate::session::current`]) is read per request, so a sign-out
    /// reaches clients made before it.
    session: Option<SessionCookie>,
    follows_sign_in: bool,
    /// The routes no session route was found for yet (data stores, memory
    /// stores, messaging, publishing a place) still take an Open Cloud key
    /// when one is around: `RBX_API_KEY` or one stored before sign-in
    /// replaced keys. Nothing asks for one any more.
    api_key: Option<ApiKey>,
    /// Asset-delivery roots (anonymous, signed) overriding the real ones.
    pub(crate) asset_roots: Option<(String, String)>,
    apis_root: String,
    /// Stands in for every `https://<name>.roblox.com` host but `apis`
    /// (each becomes `<root>/<name>`): a local mock.
    web_root: Option<String>,
}

/// How a request is authenticated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Auth {
    Anonymous,
    /// As the signed-in user, through [`crate::session`].
    Session,
    /// With the Open Cloud key, for the routes listed on [`Client`].
    Key,
}

/// Verbs `send_json` supports; GETs go through `get_with`, which retries them.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Method {
    Post,
    Patch,
    Delete,
}

/// A response reduced to what every endpoint needs to make its own success/
/// error decision: the crate disables ureq's built-in "4xx/5xx is an error"
/// behavior so callers can distinguish e.g. a 401 (signed out) from a
/// 404 (give up) from a 429 (surface retry-after).
#[derive(Debug)]
pub(crate) struct RawResponse {
    pub status: u16,
    pub headers: ureq::http::HeaderMap,
    pub body: Vec<u8>,
}

type GetBuilder = ureq::RequestBuilder<ureq::typestate::WithoutBody>;
type BodyBuilder = ureq::RequestBuilder<ureq::typestate::WithBody>;

impl Client {
    fn with(
        session: Option<SessionCookie>,
        follows_sign_in: bool,
        api_key: Option<ApiKey>,
    ) -> Self {
        let config = rbx_net::config()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(30)))
            .build();
        Client {
            agent: config.into(),
            session,
            follows_sign_in,
            api_key,
            asset_roots: None,
            apis_root: "https://apis.roblox.com".to_string(),
            web_root: None,
        }
    }

    /// The client nearly everything uses: signed in as whoever is signed in
    /// at the time of each request, anonymous while nobody is.
    pub fn signed_in() -> Self {
        Self::with(None, true, ApiKey::from_env_or_config())
    }

    /// A client that never sends a session or a key.
    pub fn anonymous() -> Self {
        Self::with(None, false, None)
    }

    /// A client signed in as `session` whatever is installed: a sign-in
    /// being checked, or [`SessionCookie::mock`] against a mock server.
    pub fn with_session(session: SessionCookie) -> Self {
        Self::with(Some(session), false, None)
    }

    /// Adds an Open Cloud key for the key-only routes (see [`Client`]).
    pub fn with_api_key(mut self, key: ApiKey) -> Self {
        self.api_key = Some(key);
        self
    }

    /// Points the `apis.roblox.com` calls at another server (a local mock).
    pub fn with_apis_root(mut self, root: impl Into<String>) -> Self {
        self.apis_root = root.into();
        self
    }

    /// Points asset delivery (anonymous and signed roots, each the URL an asset id is appended to) at another server: a local mock.
    pub fn with_asset_delivery_roots(
        mut self,
        anonymous: impl Into<String>,
        signed: impl Into<String>,
    ) -> Self {
        self.asset_roots = Some((anonymous.into(), signed.into()));
        self
    }

    /// Points the calls to Roblox's other web hosts (develop, users,
    /// inventory, ...) at another server: `https://develop.roblox.com/x`
    /// becomes `<root>/develop/x`.
    pub fn with_web_root(mut self, root: impl Into<String>) -> Self {
        self.web_root = Some(root.into());
        self
    }

    pub(crate) fn apis_url(&self, path: &str) -> String {
        format!("{}{}", self.apis_root, path)
    }

    /// `path` on `https://<host>.roblox.com`, or on the mock of
    /// [`Client::with_web_root`].
    pub(crate) fn web_url(&self, host: &str, path: &str) -> String {
        match &self.web_root {
            Some(root) => format!("{root}/{host}{path}"),
            None => format!("https://{host}.roblox.com{path}"),
        }
    }

    /// The session requests go out with now, if any.
    pub fn session(&self) -> Option<SessionCookie> {
        self.session
            .clone()
            .or_else(|| self.follows_sign_in.then(crate::session::current).flatten())
    }

    pub fn is_signed_in(&self) -> bool {
        self.session().is_some()
    }

    pub(crate) fn require_session(&self) -> Result<SessionCookie, CloudError> {
        self.session().ok_or(CloudError::NotSignedIn)
    }

    pub(crate) fn require_api_key(&self) -> Result<&ApiKey, CloudError> {
        self.api_key.as_ref().ok_or(CloudError::NoApiKey)
    }

    pub fn has_api_key(&self) -> bool {
        self.api_key.is_some()
    }

    /// `request` with `auth` applied. A session request is signed by
    /// [`crate::session::sign`], so it never follows a redirect.
    fn authed<B>(
        &self,
        auth: Auth,
        url: &str,
        request: ureq::RequestBuilder<B>,
    ) -> Result<(ureq::RequestBuilder<B>, Option<SessionCookie>), CloudError> {
        Ok(match auth {
            Auth::Anonymous => (request, None),
            Auth::Key => (
                request.header("x-api-key", self.require_api_key()?.as_str()),
                None,
            ),
            Auth::Session => {
                let session = self.require_session()?;
                (crate::session::sign(&session, url, request)?, Some(session))
            }
        })
    }

    /// Sends a request with a body built by `build`, once more when the
    /// session's CSRF token was stale. Not otherwise retried: a write may
    /// have been applied.
    pub(crate) fn write(
        &self,
        auth: Auth,
        url: &str,
        build: impl Fn(&ureq::Agent) -> BodyBuilder,
        send: impl Fn(BodyBuilder) -> Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<RawResponse, CloudError> {
        let mut retried = false;
        loop {
            let (request, session) = self.authed(auth, url, build(&self.agent))?;
            let response = run(send(request))?;
            let again = session
                .as_ref()
                .is_some_and(|s| crate::session::after(s, response.status, &response.headers));
            if again && !retried {
                retried = true;
                continue;
            }
            return Ok(watch_key(auth, response));
        }
    }

    /// A keyed write. Only a 429 is re-sent: a throttled write was not
    /// applied, whereas any other failure may have been.
    ///
    /// The body goes out as bare `application/json`: ureq's `send_json` adds
    /// `; charset=utf-8`, which the memory store queue endpoint refuses with
    /// "Content type must be JSON for this request." (HTTP 400).
    pub(crate) fn send_json(
        &self,
        method: Method,
        url: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<RawResponse, CloudError> {
        let what = url.split('?').next().unwrap_or(url);
        let bytes = body.map(serde_json::to_vec).transpose()?;
        retry::rate_limited(what, || {
            let key = self.require_api_key()?.as_str();
            let result = match (method, &bytes) {
                (Method::Delete, _) => self.agent.delete(url).header("x-api-key", key).call(),
                (Method::Post, Some(b)) => self
                    .agent
                    .post(url)
                    .header("x-api-key", key)
                    .content_type(JSON)
                    .send(&b[..]),
                (Method::Post, None) => self.agent.post(url).header("x-api-key", key).send_empty(),
                (Method::Patch, Some(b)) => self
                    .agent
                    .patch(url)
                    .header("x-api-key", key)
                    .content_type(JSON)
                    .send(&b[..]),
                (Method::Patch, None) => {
                    self.agent.patch(url).header("x-api-key", key).send_empty()
                }
            };
            run(result)
        })
    }

    pub(crate) fn get_raw(
        &self,
        url: &str,
        auth: Auth,
        follow_redirects: bool,
    ) -> Result<RawResponse, CloudError> {
        self.get_with(url, auth, follow_redirects, |req| req)
    }

    /// Like [`get_raw`](Self::get_raw), but lets the caller add query
    /// parameters through ureq's own builder so values (e.g. an opaque
    /// pagination cursor) are percent-encoded correctly.
    ///
    /// A GET is safe to repeat, so a rate limit or a dropped connection is
    /// retried here rather than surfaced, see [`retry`]. `configure` is
    /// therefore `Fn`: it builds a fresh request per attempt. A signed GET
    /// never follows a redirect, whatever `follow_redirects` says.
    pub(crate) fn get_with(
        &self,
        url: &str,
        auth: Auth,
        follow_redirects: bool,
        configure: impl Fn(GetBuilder) -> GetBuilder,
    ) -> Result<RawResponse, CloudError> {
        // The query string is dropped: the retry line `what` may end up in
        // goes to stderr.
        let what = url.split('?').next().unwrap_or(url);
        let result = retry::idempotent(what, || {
            let mut req = self.agent.get(url);
            if !follow_redirects {
                req = req.config().max_redirects(0).build();
            }
            let (req, session) = self.authed(auth, url, configure(req))?;
            let response = run(req.call())?;
            if let Some(session) = &session {
                crate::session::after(session, response.status, &response.headers);
            }
            Ok(response)
        });
        result.map(|response| watch_key(auth, response))
    }

    /// A POST with a JSON body.
    pub(crate) fn post_json_raw<T: serde::Serialize>(
        &self,
        url: &str,
        auth: Auth,
        body: &T,
    ) -> Result<RawResponse, CloudError> {
        let bytes = serde_json::to_vec(body)?;
        self.write(
            auth,
            url,
            |agent| agent.post(url).content_type(JSON),
            |req| req.send(&bytes[..]),
        )
    }

    /// A PATCH with a JSON body. Not retried: an update is not idempotent
    /// once it clears a value.
    pub(crate) fn patch_json_raw<T: serde::Serialize>(
        &self,
        url: &str,
        auth: Auth,
        body: &T,
    ) -> Result<RawResponse, CloudError> {
        let bytes = serde_json::to_vec(body)?;
        self.write(
            auth,
            url,
            |agent| agent.patch(url).content_type(JSON),
            |req| req.send(&bytes[..]),
        )
    }

    pub(crate) fn post_bytes_raw(
        &self,
        url: &str,
        auth: Auth,
        content_type: &str,
        bytes: &[u8],
    ) -> Result<RawResponse, CloudError> {
        self.write(
            auth,
            url,
            |agent| agent.post(url).content_type(content_type),
            |req| req.send(bytes),
        )
    }

    /// An upload of `length` bytes read from `body` as it goes out, so a
    /// body of gigabytes is never held whole. `patch` sends it as a PATCH.
    /// The body can only be read once, so a signed upload with no CSRF
    /// token known yet first sends an empty request for one: Roblox checks
    /// the token before it reads anything.
    pub(crate) fn upload_stream_raw(
        &self,
        url: &str,
        auth: Auth,
        patch: bool,
        content_type: &str,
        length: u64,
        mut body: impl std::io::Read,
    ) -> Result<RawResponse, CloudError> {
        let start = |agent: &ureq::Agent| {
            if patch {
                agent.patch(url)
            } else {
                agent.post(url)
            }
        };
        // The body can only be sent once, so a missing CSRF token is fetched
        // first with an empty request Roblox refuses with one.
        if auth == Auth::Session && !crate::session::has_csrf(&self.require_session()?) {
            let (req, session) = self.authed(auth, url, start(&self.agent))?;
            let primer = run(req.send_empty())?;
            if let Some(session) = &session {
                crate::session::after(session, primer.status, &primer.headers);
            }
        }
        let (req, session) = self.authed(auth, url, start(&self.agent))?;
        // A place upload can be up to 100 MB, so the agent's 30-second
        // whole-call budget would fail any large place on a slow line.
        // Connecting and Roblox's answer keep their own limits; sending the
        // body gets as long as it takes.
        let req = req
            .content_type(content_type)
            // Announced up front, so the body goes out length-delimited
            // rather than chunked.
            .header("content-length", length)
            .config()
            .timeout_global(None)
            .timeout_connect(Some(Duration::from_secs(30)))
            .timeout_recv_response(Some(Duration::from_secs(300)))
            .timeout_recv_body(Some(Duration::from_secs(30)))
            .build();
        let response = run(req.send(ureq::SendBody::from_reader(&mut body)))?;
        if let Some(session) = &session {
            crate::session::after(session, response.status, &response.headers);
        }
        Ok(watch_key(auth, response))
    }
}

/// Raises the process-wide "key refused" flag when a keyed call's answer says
/// the key itself is dead.
fn watch_key(auth: Auth, response: RawResponse) -> RawResponse {
    if auth == Auth::Key && crate::expiry::key_refused(response.status, &response.body) {
        crate::expiry::report_key_refused();
    }
    response
}

fn run(
    result: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<RawResponse, CloudError> {
    let mut response = result?;
    let status = response.status().as_u16();
    let headers = response.headers().clone();
    let body = response
        .body_mut()
        .read_to_vec()
        .map_err(|err| CloudError::Transport(err.to_string()))?;
    Ok(RawResponse {
        status,
        headers,
        body,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_anonymous_client_has_no_session_and_no_key() {
        let client = Client::anonymous();
        assert!(!client.is_signed_in());
        assert!(matches!(
            client.require_session(),
            Err(CloudError::NotSignedIn)
        ));
        assert!(matches!(
            client.require_api_key(),
            Err(CloudError::NoApiKey)
        ));
    }

    #[test]
    fn a_fixed_session_is_used_whatever_is_installed() {
        let client = Client::with_session(SessionCookie::new("fixed"));
        assert_eq!(client.require_session().unwrap().expose_secret(), "fixed");
    }

    #[test]
    fn a_session_write_is_sent_again_with_a_fresh_csrf_token() {
        let (root, served) = crate::web::serve::serve(vec![
            (403, "x-csrf-token: fresh-token\r\n", "{}"),
            (200, "", "{\"ok\":true}"),
        ]);
        let client = Client::with_session(SessionCookie::mock());
        let url = format!("{root}/w");
        let response = client
            .post_json_raw(&url, Auth::Session, &serde_json::json!({"a": 1}))
            .unwrap();
        assert_eq!(response.status, 200);
        let requests = served.join().unwrap();
        assert_eq!(requests.len(), 2);
        let second = requests[1].to_lowercase();
        assert!(second.contains("x-csrf-token: fresh-token"), "{second}");
        assert!(second.contains("cookie: .roblosecurity=rbx-native-mock-session"));
    }

    #[test]
    fn a_session_get_never_follows_a_redirect() {
        let (root, served) = crate::web::serve::serve(vec![(
            302,
            "location: http://127.0.0.1:9/elsewhere\r\n",
            "",
        )]);
        let client = Client::with_session(SessionCookie::mock());
        let response = client
            .get_raw(&format!("{root}/r"), Auth::Session, true)
            .unwrap();
        assert_eq!(response.status, 302);
        assert_eq!(served.join().unwrap().len(), 1);
    }

    #[test]
    fn a_session_is_never_sent_to_a_host_outside_the_allowlist() {
        let client = Client::with_session(SessionCookie::new("real"));
        let err = client
            .get_raw("https://example.com/x?secret=1", Auth::Session, true)
            .unwrap_err();
        assert!(matches!(err, CloudError::NotRoblox(ref host) if host == "example.com"));
    }

    #[test]
    fn a_json_write_names_bare_application_json() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let root = format!("http://{}", listener.local_addr().unwrap());
        let seen = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            // Read the whole request (head and body) before replying: closing a
            // socket with unread bytes makes Windows reset the connection.
            let mut request = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                let n = stream.read(&mut buf).unwrap();
                request.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&request).to_lowercase();
                if let Some(end) = text.find("\r\n\r\n") {
                    let length = text[..end]
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length:"))
                        .and_then(|value| value.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    if request.len() >= end + 4 + length {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            let _ = stream
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}");
            String::from_utf8_lossy(&request).to_lowercase()
        });
        let client = Client::anonymous()
            .with_api_key(ApiKey::new("k"))
            .with_apis_root(root.clone());
        let body = serde_json::json!({"data": 1});
        let response = client
            .send_json(Method::Post, &format!("{root}/q"), Some(&body))
            .unwrap();
        assert_eq!(response.status, 200);
        let head = seen.join().unwrap();
        assert!(
            head.contains("content-type: application/json\r\n"),
            "{head}"
        );
    }
}
