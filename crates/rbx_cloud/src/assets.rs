//! Asset bytes, anonymous first: `assetdelivery.roblox.com` works for public
//! assets and costs nothing, so it's tried before ever touching the Open
//! Cloud key-based route (`apis.roblox.com/asset-delivery-api`).

use serde::Deserialize;

use crate::client::{Client, RawResponse};
use crate::error::{self, CloudError, KeyedRefusal};

const ANONYMOUS_URL: &str = "https://assetdelivery.roblox.com/v1/asset";
const KEYED_URL: &str = "https://apis.roblox.com/asset-delivery-api/v1/assetId";

/// Enough of an unrecognised body to identify it, short enough to stay on a
/// warning line next to the asset id.
const EXCERPT_CHARS: usize = 200;

pub struct AssetContent {
    pub bytes: Vec<u8>,
    pub asset_type_id: Option<u32>,
    /// Served through the Open Cloud key rather than anonymously.
    pub keyed: bool,
}

#[derive(Deserialize)]
struct DeliveryResponseRaw {
    location: String,
    #[serde(rename = "assetTypeId")]
    asset_type_id: Option<u32>,
}

impl Client {
    /// Anonymous first (fact 5); on 401/403/409 with a key configured, falls
    /// back to the Open Cloud route (fact 4). Any other error surfaces
    /// immediately rather than wasting a key-authenticated request on e.g. a
    /// plain 404.
    pub fn asset(&self, asset_id: u64) -> Result<AssetContent, CloudError> {
        anonymous_then_keyed(
            self.has_api_key(),
            || self.asset_anonymous(asset_id),
            || self.asset_with_key(asset_id),
        )
    }

    fn anonymous_root(&self) -> &str {
        if let Some((anonymous, _)) = &self.asset_roots {
            return anonymous;
        }
        ANONYMOUS_URL
    }

    fn keyed_root(&self) -> &str {
        if let Some((_, keyed)) = &self.asset_roots {
            return keyed;
        }
        KEYED_URL
    }

    pub fn asset_anonymous(&self, asset_id: u64) -> Result<AssetContent, CloudError> {
        let url = format!("{}?id={asset_id}", self.anonymous_root());
        // Follow the 302 ourselves (rather than let ureq auto-follow) so we
        // can read the `Roblox-AssetTypeId` header off the redirect, which is
        // not guaranteed to survive onto the final CDN response.
        let first = self.get_raw(&url, false, false)?;

        if is_redirect(first.status) {
            let asset_type_id = header_u32(&first.headers, "roblox-assettypeid");
            let location = first
                .headers
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| {
                    CloudError::UnexpectedShape(
                        "redirect response had no Location header".to_string(),
                    )
                })?
                .to_string();
            let cdn = self.get_raw(&location, false, true)?;
            // A CDN that refuses the redirect target is the same "sign in"
            // answer as a 401 from the delivery service: let the key try.
            if is_auth_required(cdn.status) {
                return Err(CloudError::AuthRequired { asset_id });
            }
            return finish(&location, cdn, asset_type_id);
        }

        if is_auth_required(first.status) {
            return Err(CloudError::AuthRequired { asset_id });
        }

        let asset_type_id = header_u32(&first.headers, "roblox-assettypeid");
        finish(&url, first, asset_type_id)
    }

    pub fn asset_with_key(&self, asset_id: u64) -> Result<AssetContent, CloudError> {
        let mut content =
            self.keyed_delivery(&format!("{}/{asset_id}", self.keyed_root()), Some(asset_id))?;
        content.keyed = true;
        Ok(content)
    }

    /// `asset_id` is `Some` for a plain asset, whose 401/403 is classified
    /// ([`CloudError::KeyedAssetRefused`]); a place version keeps the plain
    /// `Http` error its callers already describe.
    fn keyed_delivery(&self, url: &str, asset_id: Option<u64>) -> Result<AssetContent, CloudError> {
        let response = self.get_raw(url, true, true)?;
        if let (Some(asset_id), 401 | 403) = (asset_id, response.status) {
            return Err(keyed_refusal(asset_id, response.status, &response.body));
        }
        if !(200..300).contains(&response.status) {
            return Err(error::error_for_status(
                url,
                response.status,
                &response.headers,
            ));
        }
        let parsed: DeliveryResponseRaw = serde_json::from_slice(&response.body)
            .map_err(|_| CloudError::UnexpectedShape(delivery_failure(&response.body)))?;
        let cdn = self.get_raw(&parsed.location, false, true)?;
        finish(&parsed.location, cdn, parsed.asset_type_id)
    }

    pub fn download_place(&self, place_id: u64) -> Result<Vec<u8>, CloudError> {
        place_bytes(self.asset(place_id)?)
    }

    /// The place's saved file as the signed-in user: what a Team Create
    /// collaborator can read of a place the API key doesn't cover.
    pub fn download_place_as(
        &self,
        cookie: &crate::heartbeats::SessionCookie,
        place_id: u64,
    ) -> Result<Vec<u8>, CloudError> {
        #[derive(Deserialize)]
        struct Delivery {
            locations: Vec<Location>,
        }
        #[derive(Deserialize)]
        struct Location {
            location: String,
        }
        let url = format!("https://assetdelivery.roblox.com/v2/assetId/{place_id}");
        let body = crate::web::send(cookie, crate::web::Method::Get, &url, &[])?;
        let delivery: Delivery = serde_json::from_slice(&body)
            .map_err(|_| CloudError::UnexpectedShape(delivery_failure(&body)))?;
        let location = delivery
            .locations
            .first()
            .ok_or_else(|| CloudError::UnexpectedShape(delivery_failure(&body)))?;
        let cdn = self.get_raw(&location.location, false, true)?;
        place_bytes(finish(&location.location, cdn, None)?)
    }

    /// One saved version of a place (see `Client::place_versions`), always
    /// through the key: a place's older versions are never public, and the
    /// anonymous route can't name a version for an Open Cloud key anyway.
    pub fn download_place_version(
        &self,
        place_id: u64,
        version: u64,
    ) -> Result<Vec<u8>, CloudError> {
        place_bytes(self.keyed_delivery(&versioned_url(place_id, version), None)?)
    }
}

/// The route choice of [`Client::asset`], with both routes passed in so it can
/// be tried without a network: the keyed one runs only when the anonymous
/// one answered 401/403/409 and a key is stored.
fn anonymous_then_keyed(
    has_key: bool,
    anonymous: impl FnOnce() -> Result<AssetContent, CloudError>,
    keyed: impl FnOnce() -> Result<AssetContent, CloudError>,
) -> Result<AssetContent, CloudError> {
    match anonymous() {
        Err(CloudError::AuthRequired { .. }) if has_key => keyed(),
        other => other,
    }
}

/// Reads a keyed 401/403 off its body. Wording seen live: an unknown key is
/// `401 {"errors":[{"message":"Invalid API Key"}]}`; the other cases follow
/// Open Cloud's usual phrasing (`Insufficient scope`, `not authorized`),
/// which no key was available to confirm.
fn keyed_refusal(asset_id: u64, status: u16, body: &[u8]) -> CloudError {
    let detail = serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|value| complaint(&value))
        .unwrap_or_else(|| excerpt(body));
    let lower = detail.to_lowercase();
    let why = if lower.contains("scope") {
        KeyedRefusal::Scope
    } else if lower.contains("invalid api key")
        || lower.contains("expired")
        || lower.contains("ip ")
    {
        KeyedRefusal::InvalidKey
    } else if lower.contains("not authorized")
        || lower.contains("permission")
        || lower.contains("access")
    {
        KeyedRefusal::NoAccess
    } else {
        KeyedRefusal::Other
    };
    CloudError::KeyedAssetRefused {
        asset_id,
        status,
        why,
        detail,
    }
}

fn versioned_url(place_id: u64, version: u64) -> String {
    format!("{KEYED_URL}/{place_id}/version/{version}")
}

fn place_bytes(content: AssetContent) -> Result<Vec<u8>, CloudError> {
    // Binary places start `<roblox!`; XML places start `<roblox `; both
    // share the `<roblox` prefix, so one check covers either format.
    if content.bytes.starts_with(b"<roblox") {
        Ok(content.bytes)
    } else {
        Err(CloudError::NotAPlace)
    }
}

fn finish(
    source_url: &str,
    response: RawResponse,
    asset_type_id: Option<u32>,
) -> Result<AssetContent, CloudError> {
    if !(200..300).contains(&response.status) {
        return Err(error::error_for_status(
            source_url,
            response.status,
            &response.headers,
        ));
    }
    Ok(AssetContent {
        bytes: response.body,
        asset_type_id,
        keyed: false,
    })
}

/// What to say when a keyed delivery response carries no usable `location`.
///
/// Open Cloud answers some assets (29242300, for one) with HTTP 200 and an error
/// document, and serde's "missing field `location`" tells nobody anything. Say
/// what the service actually said instead.
fn delivery_failure(body: &[u8]) -> String {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(body) else {
        return format!("asset delivery returned a non-JSON body: {}", excerpt(body));
    };

    // A payload that does have a `location` only got here because some other
    // field is the wrong type, and its body holds a signed CDN URL, so it is the
    // one case where the body must not be quoted.
    if value.get("location").is_some() {
        return "asset delivery returned a `location` that is not a string".to_string();
    }
    match complaint(&value) {
        Some(complaint) => format!("asset delivery refused it: {complaint}"),
        None => format!("asset delivery returned no `location`: {}", excerpt(body)),
    }
}

/// The service's own wording, from whichever of the two error shapes it used:
/// `{"errors":[{"message":...}]}` or a flat `{"code":..., "message":...}`.
pub(crate) fn complaint(value: &serde_json::Value) -> Option<String> {
    let flat = |value: &serde_json::Value| {
        let text = |key| value.get(key)?.as_str().map(str::to_string);
        match (text("code"), text("message")) {
            (Some(code), Some(message)) => Some(format!("{code}: {message}")),
            (code, message) => code.or(message),
        }
    };

    if let Some(errors) = value.get("errors").and_then(|e| e.as_array()) {
        let listed: Vec<String> = errors.iter().filter_map(flat).collect();
        if !listed.is_empty() {
            return Some(listed.join("; "));
        }
    }
    flat(value)
}

/// The head of a response body, on one line, for an error message.
fn excerpt(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let flattened: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(EXCERPT_CHARS)
        .collect();

    if flattened.len() < text.trim().len() {
        format!("{flattened}...")
    } else {
        flattened
    }
}

fn is_redirect(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

fn is_auth_required(status: u16) -> bool {
    matches!(status, 401 | 403 | 409)
}

fn header_u32(headers: &ureq::http::HeaderMap, name: &str) -> Option<u32> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse().ok())
}

/// What the asset service says about an id, read off one anonymous
/// delivery request that downloads nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssetPresence {
    /// Delivered, or "authentication required", which the service answers
    /// only for an asset that exists.
    Exists,
    /// "Request asset was not found".
    Missing,
    /// Refused outright.
    Restricted,
}

impl Client {
    /// `None` when there was no answer to read (offline, or a 5xx or 429
    /// that outlasted the retries).
    pub fn asset_presence(&self, asset_id: u64) -> Option<AssetPresence> {
        let url = format!("{}?id={asset_id}", self.anonymous_root());
        presence(self.get_raw(&url, false, false).ok()?.status)
    }

    /// [`Self::asset_presence`] of every id, a few at a time, in `ids`
    /// order. When the first gets no answer the rest aren't asked, so an
    /// offline check doesn't wait out every id's retries: all `None`.
    pub fn asset_presences(&self, ids: &[u64]) -> Vec<Option<AssetPresence>> {
        let Some((first, rest)) = ids.split_first() else {
            return Vec::new();
        };
        let Some(head) = self.asset_presence(*first) else {
            return vec![None; ids.len()];
        };
        std::iter::once(Some(head))
            .chain(crate::parallel::fan_out(rest, |&id| {
                self.asset_presence(id)
            }))
            .collect()
    }
}

fn presence(status: u16) -> Option<AssetPresence> {
    match status {
        200..=299 | 401 | 409 => Some(AssetPresence::Exists),
        status if is_redirect(status) => Some(AssetPresence::Exists),
        400 | 404 => Some(AssetPresence::Missing),
        403 => Some(AssetPresence::Restricted),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presence_reads_the_delivery_status() {
        // Measured 2026-11-23: a public asset answers 401 anonymously, an
        // unknown id 404, both with a JSON error naming why.
        assert_eq!(presence(302), Some(AssetPresence::Exists));
        assert_eq!(presence(401), Some(AssetPresence::Exists));
        assert_eq!(presence(404), Some(AssetPresence::Missing));
        assert_eq!(presence(403), Some(AssetPresence::Restricted));
        assert_eq!(presence(503), None);
    }

    const SAMPLE_DELIVERY: &str = r#"{"location":"https://example.rbxcdn.com/signed?sig=abc","requestId":"req-1","isArchived":false,"assetTypeId":9,"assetMetadatas":[{"metadataType":1,"value":"282701"}],"isRecordable":true}"#;

    fn content(bytes: &[u8]) -> Result<AssetContent, CloudError> {
        Ok(AssetContent {
            bytes: bytes.to_vec(),
            asset_type_id: Some(11),
            keyed: false,
        })
    }

    fn refused() -> Result<AssetContent, CloudError> {
        Err(CloudError::AuthRequired { asset_id: 7 })
    }

    #[test]
    fn a_refused_asset_is_fetched_through_the_key() {
        let got = anonymous_then_keyed(true, refused, || content(b"private shirt")).unwrap();
        assert_eq!(got.bytes, b"private shirt");
    }

    #[test]
    fn a_refused_asset_stays_refused_without_a_key() {
        let got = anonymous_then_keyed(false, refused, || panic!("no key to try"));
        assert!(matches!(got, Err(CloudError::AuthRequired { asset_id: 7 })));
    }

    #[test]
    fn a_public_asset_never_spends_the_key() {
        let got = anonymous_then_keyed(true, || content(b"public"), || panic!("not needed"));
        assert_eq!(got.unwrap().bytes, b"public");
    }

    #[test]
    fn only_a_refusal_falls_back_to_the_key() {
        let missing = || {
            Err(CloudError::Http {
                status: 404,
                url: "x".into(),
            })
        };
        let got = anonymous_then_keyed(true, missing, || panic!("a 404 will not change"));
        assert!(matches!(got, Err(CloudError::Http { status: 404, .. })));
    }

    #[test]
    fn a_keyed_refusal_is_the_final_answer() {
        let denied = || {
            Err(CloudError::Http {
                status: 403,
                url: "x".into(),
            })
        };
        let got = anonymous_then_keyed(true, refused, denied);
        assert!(matches!(got, Err(CloudError::Http { status: 403, .. })));
    }

    fn refusal(status: u16, body: &str) -> (KeyedRefusal, String) {
        match keyed_refusal(5, status, body.as_bytes()) {
            CloudError::KeyedAssetRefused { why, detail, .. } => (why, detail),
            other => panic!("expected KeyedAssetRefused, got {other:?}"),
        }
    }

    #[test]
    fn a_keyed_401_for_an_unknown_key_is_an_invalid_key() {
        let (why, detail) = refusal(
            401,
            r#"{"errors":[{"code":0,"message":"Invalid API Key"}]}"#,
        );
        assert_eq!(why, KeyedRefusal::InvalidKey);
        assert_eq!(detail, "Invalid API Key");
    }

    #[test]
    fn a_keyed_refusal_naming_a_scope_is_a_missing_scope() {
        let body =
            r#"{"code":"INSUFFICIENT_SCOPE","message":"Insufficient scope for this request."}"#;
        assert_eq!(refusal(403, body).0, KeyedRefusal::Scope);
    }

    #[test]
    fn a_keyed_refusal_about_the_asset_is_no_access() {
        let body = r#"{"errors":[{"code":0,"message":"User is not authorized to access Asset."}]}"#;
        assert_eq!(refusal(403, body).0, KeyedRefusal::NoAccess);
    }

    #[test]
    fn an_unrecognised_keyed_refusal_quotes_the_body() {
        let (why, detail) = refusal(403, "<html>teapot</html>");
        assert_eq!(why, KeyedRefusal::Other);
        assert_eq!(detail, "<html>teapot</html>");
    }

    #[test]
    fn parses_the_real_keyed_delivery_payload() {
        let raw: DeliveryResponseRaw = serde_json::from_str(SAMPLE_DELIVERY).unwrap();
        assert_eq!(raw.location, "https://example.rbxcdn.com/signed?sig=abc");
        assert_eq!(raw.asset_type_id, Some(9));
    }

    #[test]
    fn delivery_payload_without_asset_type_id_is_still_accepted() {
        let json = r#"{"location":"https://example.rbxcdn.com/x"}"#;
        let raw: DeliveryResponseRaw = serde_json::from_str(json).unwrap();
        assert_eq!(raw.asset_type_id, None);
    }

    #[test]
    fn an_error_document_is_reported_in_the_services_own_words() {
        let body = br#"{"errors":[{"code":"NOT_FOUND","message":"Asset is not approved"}]}"#;

        let message = delivery_failure(body);

        assert!(
            message.contains("NOT_FOUND: Asset is not approved"),
            "{message}"
        );
        assert!(!message.contains("location"), "{message}");
    }

    #[test]
    fn a_flat_error_document_is_reported_too() {
        let body = br#"{"code":"PERMISSION_DENIED","message":"no access"}"#;
        assert!(delivery_failure(body).contains("PERMISSION_DENIED: no access"));

        let bare = br#"{"message":"no access"}"#;
        assert!(delivery_failure(bare).ends_with("no access"));
    }

    #[test]
    fn an_unrecognised_body_is_quoted_back_but_only_its_head() {
        let body = format!(r#"{{"status":"{}"}}"#, "x".repeat(400));

        let message = delivery_failure(body.as_bytes());

        assert!(message.contains("no `location`"), "{message}");
        assert!(message.ends_with("..."), "{message}");
        assert!(message.len() < 300, "{} chars", message.len());
    }

    #[test]
    fn a_non_json_body_says_so() {
        assert!(delivery_failure(b"<html>gateway timeout</html>").contains("non-JSON"));
    }

    // The one body that must never be quoted: it carries a signed CDN URL.
    #[test]
    fn a_payload_whose_location_is_the_wrong_type_is_never_quoted() {
        let body = br#"{"location":{"url":"https://example.rbxcdn.com/x?sig=secret"}}"#;

        let message = delivery_failure(body);

        assert!(!message.contains("sig=secret"), "{message}");
        assert!(message.contains("not a string"), "{message}");
    }

    #[test]
    fn a_version_is_fetched_from_the_keyed_route_with_its_number() {
        assert_eq!(
            versioned_url(17675488706, 409),
            "https://apis.roblox.com/asset-delivery-api/v1/assetId/17675488706/version/409"
        );
    }

    #[test]
    fn only_place_bytes_pass_as_a_place() {
        let content = |bytes: &[u8]| AssetContent {
            bytes: bytes.to_vec(),
            asset_type_id: Some(9),
            keyed: false,
        };
        assert!(place_bytes(content(b"<roblox!rest")).is_ok());
        assert!(matches!(
            place_bytes(content(b"\x89PNG")),
            Err(CloudError::NotAPlace)
        ));
    }

    #[test]
    fn binary_place_prefix_is_a_valid_place() {
        assert!(b"<roblox!bunch-of-binary-data".starts_with(b"<roblox"));
    }

    #[test]
    fn xml_place_prefix_is_a_valid_place() {
        assert!(b"<roblox xmlns:...>".starts_with(b"<roblox"));
    }

    #[test]
    fn redirect_statuses_are_recognized() {
        for status in [301, 302, 303, 307, 308] {
            assert!(is_redirect(status), "expected {status} to be a redirect");
        }
        assert!(!is_redirect(200));
        assert!(!is_redirect(404));
    }

    #[test]
    fn auth_required_statuses_are_recognized() {
        for status in [401, 403, 409] {
            assert!(
                is_auth_required(status),
                "expected {status} to require auth"
            );
        }
        assert!(!is_auth_required(404));
        assert!(!is_auth_required(500));
    }

    #[test]
    fn header_u32_parses_present_header() {
        let mut headers = ureq::http::HeaderMap::new();
        headers.insert("roblox-assettypeid", "9".parse().unwrap());
        assert_eq!(header_u32(&headers, "roblox-assettypeid"), Some(9));
    }

    #[test]
    fn header_u32_is_none_when_missing() {
        let headers = ureq::http::HeaderMap::new();
        assert_eq!(header_u32(&headers, "roblox-assettypeid"), None);
    }

    /// A loopback server answering each request with `route(path, has_key)`
    /// as (status, extra header, body).
    fn serve(
        route: impl Fn(&str, bool) -> (u16, Option<(&'static str, String)>, Vec<u8>) + Send + 'static,
    ) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let root = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).to_lowercase();
                let path = head.split_whitespace().nth(1).unwrap_or("").to_string();
                let (status, header, body) = route(&path, head.contains("x-api-key"));
                // Redirect targets must be absolute: `@` stands for this server.
                let root = format!("http://{}", listener.local_addr().unwrap());
                let body: Vec<u8> = String::from_utf8_lossy(&body).replace('@', &root).into();
                let extra = header.map_or(String::new(), |(k, v)| {
                    format!("{k}: {}\r\n", v.replace('@', &root))
                });
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\n{extra}content-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&body);
            }
        });
        root
    }

    fn mock_client(root: &str, key: bool) -> Client {
        let mut client = Client::new(key.then(|| crate::ApiKey::new("k")));
        client.asset_roots = Some((format!("{root}/anon"), format!("{root}/keyed")));
        client
    }

    #[test]
    fn an_anonymous_download_is_not_marked_keyed() {
        let root = serve(|path, _| match path {
            p if p.starts_with("/anon") => (200, None, b"hat".to_vec()),
            _ => (500, None, vec![]),
        });
        let got = mock_client(&root, true).asset(1).unwrap();
        assert_eq!(got.bytes, b"hat");
        assert!(!got.keyed);
    }

    #[test]
    fn a_cdn_refusal_after_the_redirect_falls_back_to_the_key() {
        for refusal in [401, 403, 409] {
            let root = serve(move |path, key| {
                if path.starts_with("/anon") {
                    (302, Some(("location", "@/cdn/private".into())), vec![])
                } else if path.starts_with("/cdn/private") {
                    (refusal, None, vec![])
                } else if path.starts_with("/keyed") && key {
                    let json = br#"{"location":"@/cdn/signed","assetTypeId":11}"#;
                    (200, None, json.to_vec())
                } else if path.starts_with("/cdn/signed") {
                    (200, None, b"private shirt".to_vec())
                } else {
                    (500, None, vec![])
                }
            });
            let got = mock_client(&root, true).asset(1).unwrap();
            assert_eq!(got.bytes, b"private shirt", "after a CDN {refusal}");
            assert!(got.keyed);
            assert_eq!(got.asset_type_id, Some(11));
        }
    }

    #[test]
    fn a_cdn_refusal_without_a_key_stays_refused() {
        let root = serve(|path, _| {
            if path.starts_with("/anon") {
                (302, Some(("location", "@/cdn/private".into())), vec![])
            } else {
                (403, None, vec![])
            }
        });
        let got = mock_client(&root, false).asset(1);
        assert!(matches!(got, Err(CloudError::AuthRequired { asset_id: 1 })));
    }
}
