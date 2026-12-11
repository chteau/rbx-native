//! Error type for the whole crate. Never carries a session, an API key or a
//! full signed CDN URL (query strings are stripped before an error is built).

use thiserror::Error;

#[derive(Debug, Error)]
pub enum CloudError {
    #[error("not signed in to Roblox: sign in with Roblox from Settings › Account")]
    NotSignedIn,

    /// A key-only route (see `Client`) with no Open Cloud key around.
    #[error(
        "this still needs an Open Cloud API key in RBX_API_KEY: no signed-in route does it yet"
    )]
    NoApiKey,

    /// A signed request aimed outside `session::may_carry`'s allowlist,
    /// refused before anything was sent. Names only the host.
    #[error("refusing to send the Roblox sign-in to {0}")]
    NotRoblox(String),

    #[error("asset {asset_id} needs signing in with Roblox")]
    AuthRequired { asset_id: u64 },

    /// The signed-in asset-delivery route refused the account (HTTP 401 or
    /// 403). `why` is read off the status and body.
    #[error(
        "asset {asset_id}: Roblox refused the signed-in account (HTTP {status}, {why:?}): {detail}"
    )]
    AssetRefused {
        asset_id: u64,
        status: u16,
        why: AssetRefusal,
        detail: String,
    },

    #[error("rate limited (retry_after={retry_after:?}s)")]
    RateLimited { retry_after: Option<u64> },

    /// `url` has already had its query string stripped by [`error_for_status`].
    #[error("HTTP {status} from {url}")]
    Http { status: u16, url: String },

    /// A refusal that came with Roblox's own explanation, quoted as given.
    #[error("Roblox refused it ({status}): {message}")]
    Refused { status: u16, message: String },

    #[error("the API key lacks the {scope} permission ({message})")]
    MissingScope { scope: String, message: String },

    /// Roblox's 403 on the signed-in data store and memory store routes:
    /// the experience's Studio access to API services is off, or the
    /// signed-in user can't edit it.
    #[error("Roblox won't open this experience's data stores: Studio access to API services is off for it, or you can't edit it")]
    ApiAccessOff,

    #[error("changed since it was read: {message}")]
    Conflict { message: String },

    #[error("network error: {0}")]
    Transport(String),

    #[error("failed to parse JSON response: {0}")]
    Json(#[from] serde_json::Error),

    #[error("downloaded content is not a Roblox place file")]
    NotAPlace,

    #[error("unexpected API response shape: {0}")]
    UnexpectedShape(String),
}

/// Why the signed-in asset-delivery route said no.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetRefusal {
    /// Roblox no longer accepts the sign-in.
    SignedOut,
    /// The account may not read this asset.
    NoAccess,
    Other,
}

impl From<ureq::Error> for CloudError {
    fn from(err: ureq::Error) -> Self {
        // ureq's own error variants (io, timeout, protocol, tls, ...) never embed
        // the request URL, so `Display`-ing them can't leak a signed query string.
        CloudError::Transport(err.to_string())
    }
}

/// Builds a [`CloudError`] for a non-2xx response, redacting the query string
/// so a signed CDN URL never ends up in an error message or a log line.
pub(crate) fn error_for_status(
    url: &str,
    status: u16,
    headers: &ureq::http::HeaderMap,
) -> CloudError {
    if status == 429 {
        let retry_after = headers
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok());
        return CloudError::RateLimited { retry_after };
    }
    CloudError::Http {
        status,
        url: redact_url(url),
    }
}

fn redact_url(url: &str) -> String {
    match url.split_once('?') {
        Some((base, _)) => format!("{base}?<redacted>"),
        None => url.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_url_strips_query_string() {
        assert_eq!(
            redact_url("https://cdn.example.com/asset?sig=abc123&exp=999"),
            "https://cdn.example.com/asset?<redacted>"
        );
    }

    #[test]
    fn redact_url_leaves_query_less_urls_untouched() {
        assert_eq!(
            redact_url("https://apis.roblox.com/cloud/v2/universes/1"),
            "https://apis.roblox.com/cloud/v2/universes/1"
        );
    }

    #[test]
    fn error_for_status_maps_429_to_rate_limited_with_retry_after() {
        let mut headers = ureq::http::HeaderMap::new();
        headers.insert("retry-after", "30".parse().unwrap());
        let err = error_for_status("https://example.com/x", 429, &headers);
        assert!(matches!(
            err,
            CloudError::RateLimited {
                retry_after: Some(30)
            }
        ));
    }

    #[test]
    fn error_for_status_maps_429_without_retry_after_header() {
        let headers = ureq::http::HeaderMap::new();
        let err = error_for_status("https://example.com/x", 429, &headers);
        assert!(matches!(err, CloudError::RateLimited { retry_after: None }));
    }

    #[test]
    fn error_for_status_maps_other_codes_to_http_with_redacted_url() {
        let headers = ureq::http::HeaderMap::new();
        let err = error_for_status("https://example.com/x?token=secret", 404, &headers);
        match err {
            CloudError::Http { status, url } => {
                assert_eq!(status, 404);
                assert!(!url.contains("secret"));
            }
            other => panic!("expected Http, got {other:?}"),
        }
    }
}
