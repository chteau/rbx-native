//! Asset bytes. Signed in, straight from the route Studio uses
//! (`assetdelivery.roblox.com/v2/assetId`), naming the game they're for
//! (see [`crate::asset_place`]). The anonymous `v1` route is only for
//! nobody signed in: it answers 401 even for public assets now (measured
//! 2026-12-21 on an image from 2010), so asking it first cost every
//! signed-in download a request.

use serde::Deserialize;

use crate::asset_place;
use crate::client::{Auth, Client, GetBuilder, RawResponse};
use crate::error::{self, AssetRefusal, CloudError};

const ANONYMOUS_URL: &str = "https://assetdelivery.roblox.com/v1/asset";
const SIGNED_URL: &str = "https://assetdelivery.roblox.com/v2/assetId";

/// Enough of an unrecognised body to identify it, short enough to stay on a
/// warning line next to the asset id.
const EXCERPT_CHARS: usize = 200;

pub struct AssetContent {
    pub bytes: Vec<u8>,
    pub asset_type_id: Option<u32>,
    /// Served to the signed-in account rather than anonymously.
    pub signed: bool,
}

#[derive(Deserialize)]
struct DeliveryResponseRaw {
    #[serde(default)]
    locations: Vec<LocationRaw>,
    #[serde(rename = "assetTypeId")]
    asset_type_id: Option<u32>,
}

#[derive(Deserialize)]
struct LocationRaw {
    location: String,
}

impl Client {
    /// Signed in when someone is, otherwise anonymous.
    pub fn asset(&self, asset_id: u64) -> Result<AssetContent, CloudError> {
        self.asset_as(asset_id, None)
    }

    /// [`Client::asset`] in the representation `format` names (sent as
    /// `Roblox-AssetFormat`), or its source with `None`; see
    /// [`avatar_format`].
    pub fn asset_as(
        &self,
        asset_id: u64,
        format: Option<&str>,
    ) -> Result<AssetContent, CloudError> {
        signed_or_anonymous(
            self.is_signed_in(),
            || self.anonymous_as(asset_id, format),
            || self.signed_as(asset_id, format),
        )
    }

    fn anonymous_root(&self) -> &str {
        if let Some((anonymous, _)) = &self.asset_roots {
            return anonymous;
        }
        ANONYMOUS_URL
    }

    fn signed_root(&self) -> &str {
        if let Some((_, signed)) = &self.asset_roots {
            return signed;
        }
        SIGNED_URL
    }

    pub fn asset_anonymous(&self, asset_id: u64) -> Result<AssetContent, CloudError> {
        self.anonymous_as(asset_id, None)
    }

    fn anonymous_as(
        &self,
        asset_id: u64,
        format: Option<&str>,
    ) -> Result<AssetContent, CloudError> {
        let url = format!("{}?id={asset_id}", self.anonymous_root());
        // Follow the 302 ourselves (rather than let ureq auto-follow) so we
        // can read the `Roblox-AssetTypeId` header off the redirect, which is
        // not guaranteed to survive onto the final CDN response.
        let first = self.get_with(&url, Auth::Anonymous, false, in_format(format))?;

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
            let cdn = self.get_raw(&location, Auth::Anonymous, true)?;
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

    pub fn asset_signed(&self, asset_id: u64) -> Result<AssetContent, CloudError> {
        self.signed_as(asset_id, None)
    }

    fn signed_as(&self, asset_id: u64, format: Option<&str>) -> Result<AssetContent, CloudError> {
        let mut content = self.signed_delivery(
            &format!("{}/{asset_id}", self.signed_root()),
            Some(asset_id),
            format,
            self.asset_place(),
        )?;
        content.signed = true;
        Ok(content)
    }

    /// `asset_id` is `Some` for a plain asset, whose 401/403 is classified
    /// ([`CloudError::AssetRefused`]); a place version keeps the plain
    /// `Http` error its callers already describe. The CDN download that
    /// follows is anonymous: the session never leaves Roblox's API hosts.
    fn signed_delivery(
        &self,
        url: &str,
        asset_id: Option<u64>,
        format: Option<&str>,
        place: Option<u64>,
    ) -> Result<AssetContent, CloudError> {
        let response = self.get_with(url, Auth::Session, false, |request| {
            asset_place::tag(in_format(format)(request), place)
        })?;
        if let (Some(asset_id), 401 | 403) = (asset_id, response.status) {
            return Err(signed_refusal(asset_id, response.status, &response.body));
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
        let location = parsed
            .locations
            .first()
            .ok_or_else(|| CloudError::UnexpectedShape(delivery_failure(&response.body)))?;
        let cdn = self.get_raw(&location.location, Auth::Anonymous, true)?;
        finish(&location.location, cdn, parsed.asset_type_id)
    }

    pub fn download_place(&self, place_id: u64) -> Result<Vec<u8>, CloudError> {
        place_bytes(self.asset(place_id)?)
    }

    /// The place's saved file as the signed-in user: what a Team Create
    /// collaborator can read of a place that isn't public.
    pub fn download_place_signed(&self, place_id: u64) -> Result<Vec<u8>, CloudError> {
        place_bytes(self.asset_signed(place_id)?)
    }

    /// One saved version of a place (see `Client::place_versions`), always
    /// signed in: a place's older versions are never public.
    pub fn download_place_version(
        &self,
        place_id: u64,
        version: u64,
    ) -> Result<Vec<u8>, CloudError> {
        place_bytes(self.signed_delivery(&versioned_url(place_id, version), None, None, None)?)
    }
}

/// The representation Studio loads an avatar asset of `asset_type` in,
/// when it isn't the asset's source. A dynamic head (79) comes as a
/// `MeshPart` on its FACS mesh, with its `FaceControls` and cage; its
/// source is a `SpecialMesh` on a static mesh whose face never moves.
/// Studio 0.751: `CreateHumanoidModelFromDescription` with the Silly Fun
/// head builds the `MeshPart` form's mesh, and `JawDrop` opens its mouth
/// but not the `SpecialMesh` form's. A rigid accessory (8, 41 to 47) an R15
/// character wears has a `MeshPart` for its handle there too, where an R6 one
/// keeps the source's `Part` and `SpecialMesh`.
pub fn avatar_format(asset_type: u32, r15: bool) -> Option<&'static str> {
    match asset_type {
        79 => Some("avatar_meshpart_head"),
        8 | 41..=47 if r15 => Some("avatar_meshpart_accessory"),
        _ => None,
    }
}

/// Asks for `format` (see [`Client::asset_as`]) on a delivery request.
fn in_format(format: Option<&str>) -> impl Fn(GetBuilder) -> GetBuilder + '_ {
    move |request| match format {
        Some(format) => request.header("Roblox-AssetFormat", format),
        None => request,
    }
}

/// The route choice of [`Client::asset`], with both routes passed in so it can
/// be tried without a network: one request, on the signed route whenever
/// someone is signed in.
fn signed_or_anonymous(
    signed_in: bool,
    anonymous: impl FnOnce() -> Result<AssetContent, CloudError>,
    signed: impl FnOnce() -> Result<AssetContent, CloudError>,
) -> Result<AssetContent, CloudError> {
    if signed_in {
        signed()
    } else {
        anonymous()
    }
}

/// Reads a signed 401/403: a 401 is a sign-in Roblox no longer accepts, a
/// 403 whose message is about access is an asset this account may not
/// read (`User is not authorized to access Asset.`, seen live).
fn signed_refusal(asset_id: u64, status: u16, body: &[u8]) -> CloudError {
    let detail = serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|value| complaint(&value))
        .unwrap_or_else(|| excerpt(body));
    let lower = detail.to_lowercase();
    let why = if status == 401 {
        AssetRefusal::SignedOut
    } else if lower.contains("not authorized")
        || lower.contains("permission")
        || lower.contains("access")
    {
        AssetRefusal::NoAccess
    } else {
        AssetRefusal::Other
    };
    CloudError::AssetRefused {
        asset_id,
        status,
        why,
        detail,
    }
}

fn versioned_url(place_id: u64, version: u64) -> String {
    format!("{SIGNED_URL}/{place_id}/version/{version}")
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
        bytes: unwrapped(response.body)?,
        asset_type_id,
        signed: false,
    })
}

/// A place or model Studio saved as a Roblox Archive, as the plain file
/// inside it, so nothing that downloads has to know which one it got.
fn unwrapped(body: Vec<u8>) -> Result<Vec<u8>, CloudError> {
    match rbx_archive::unpack(&body) {
        Ok(std::borrow::Cow::Borrowed(_)) => Ok(body),
        Ok(std::borrow::Cow::Owned(file)) => Ok(file),
        Err(err) => Err(CloudError::UnexpectedShape(err.to_string())),
    }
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
        presence(self.get_raw(&url, Auth::Anonymous, false).ok()?.status)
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

    const SAMPLE_DELIVERY: &str = r#"{"locations":[{"assetFormat":"source","location":"https://example.rbxcdn.com/signed?sig=abc"}],"requestId":"req-1","isArchived":false,"assetTypeId":9,"assetMetadatas":[{"metadataType":1,"value":"282701"}],"isRecordable":true}"#;

    fn content(bytes: &[u8]) -> Result<AssetContent, CloudError> {
        Ok(AssetContent {
            bytes: bytes.to_vec(),
            asset_type_id: Some(11),
            signed: false,
        })
    }

    fn refused() -> Result<AssetContent, CloudError> {
        Err(CloudError::AuthRequired { asset_id: 7 })
    }

    #[test]
    fn signed_in_never_asks_anonymously_first() {
        let got = signed_or_anonymous(true, || panic!("a wasted 401"), || content(b"shirt"));
        assert_eq!(got.unwrap().bytes, b"shirt");
    }

    #[test]
    fn a_refused_asset_stays_refused_signed_out() {
        let got = signed_or_anonymous(false, refused, || panic!("no sign-in to try"));
        assert!(matches!(got, Err(CloudError::AuthRequired { asset_id: 7 })));
    }

    #[test]
    fn a_signed_refusal_is_the_final_answer() {
        let denied = || {
            Err(CloudError::Http {
                status: 403,
                url: "x".into(),
            })
        };
        let got = signed_or_anonymous(true, || panic!("not asked"), denied);
        assert!(matches!(got, Err(CloudError::Http { status: 403, .. })));
    }

    fn refusal(status: u16, body: &str) -> (AssetRefusal, String) {
        match signed_refusal(5, status, body.as_bytes()) {
            CloudError::AssetRefused { why, detail, .. } => (why, detail),
            other => panic!("expected KeyedAssetRefused, got {other:?}"),
        }
    }

    #[test]
    fn a_signed_401_is_a_dead_sign_in() {
        let body = r#"{"errors":[{"code":0,"message":"Authorization has been denied for this request."}]}"#;
        assert_eq!(refusal(401, body).0, AssetRefusal::SignedOut);
    }

    #[test]
    fn a_signed_refusal_about_the_asset_is_no_access() {
        let body = r#"{"errors":[{"code":0,"message":"User is not authorized to access Asset."}]}"#;
        assert_eq!(refusal(403, body).0, AssetRefusal::NoAccess);
    }

    #[test]
    fn an_unrecognised_signed_refusal_quotes_the_body() {
        let (why, detail) = refusal(403, "<html>teapot</html>");
        assert_eq!(why, AssetRefusal::Other);
        assert_eq!(detail, "<html>teapot</html>");
    }

    #[test]
    fn parses_the_real_signed_delivery_payload() {
        let raw: DeliveryResponseRaw = serde_json::from_str(SAMPLE_DELIVERY).unwrap();
        assert_eq!(
            raw.locations[0].location,
            "https://example.rbxcdn.com/signed?sig=abc"
        );
        assert_eq!(raw.asset_type_id, Some(9));
    }

    #[test]
    fn delivery_payload_without_asset_type_id_is_still_accepted() {
        let json = r#"{"locations":[{"location":"https://example.rbxcdn.com/x"}]}"#;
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
            "https://assetdelivery.roblox.com/v2/assetId/17675488706/version/409"
        );
    }

    #[test]
    fn only_place_bytes_pass_as_a_place() {
        let content = |bytes: &[u8]| AssetContent {
            bytes: bytes.to_vec(),
            asset_type_id: Some(9),
            signed: false,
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

    type Reply = (u16, Option<(&'static str, String)>, Vec<u8>);

    /// A loopback server answering each request with `route(path, has_key)`
    /// as (status, extra header, body).
    fn serve(route: impl Fn(&str, bool) -> Reply + Send + 'static) -> String {
        serve_heads(move |head| {
            let path = head.split_whitespace().nth(1).unwrap_or("");
            route(path, head.contains("cookie: .roblosecurity="))
        })
    }

    /// [`serve`], routing on the request's whole head, lowercased.
    fn serve_heads(route: impl Fn(&str) -> Reply + Send + 'static) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let root = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).to_lowercase();
                let (status, header, body) = route(&head);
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
        let mut client = if key {
            Client::with_session(crate::heartbeats::SessionCookie::mock())
        } else {
            Client::anonymous()
        };
        client.asset_roots = Some((format!("{root}/anon"), format!("{root}/keyed")));
        client
    }

    /// A dynamic head is asked for as the `MeshPart` Studio builds, on
    /// both routes; anything else as its source.
    #[test]
    fn a_dynamic_head_is_fetched_as_its_meshpart() {
        let root = serve_heads(|head| {
            let meshpart = head.contains("roblox-assetformat: avatar_meshpart_head");
            let body = if meshpart { "meshpart" } else { "source" };
            match head.split_whitespace().nth(1).unwrap_or("") {
                p if p.starts_with("/anon") => (200, None, body.as_bytes().to_vec()),
                p if p.starts_with("/keyed") => {
                    let json = format!(r#"{{"locations":[{{"location":"@/cdn/{body}"}}]}}"#);
                    (200, None, json.into_bytes())
                }
                p if p.starts_with("/cdn/") => (200, None, format!("signed {}", &p[5..]).into()),
                _ => (500, None, vec![]),
            }
        });
        let head = super::avatar_format(79, true);
        let signed_out = mock_client(&root, false);
        assert_eq!(signed_out.asset_as(1, head).unwrap().bytes, b"meshpart");
        assert_eq!(
            signed_out
                .asset_as(1, super::avatar_format(8, false))
                .unwrap()
                .bytes,
            b"source"
        );
        let signed_in = mock_client(&root, true);
        assert_eq!(
            signed_in.asset_as(2, head).unwrap().bytes,
            b"signed meshpart"
        );
    }

    #[test]
    fn a_signed_out_download_is_anonymous() {
        let root = serve(|path, key| match path {
            p if p.starts_with("/anon") && !key => (200, None, b"hat".to_vec()),
            _ => (500, None, vec![]),
        });
        let got = mock_client(&root, false).asset(1).unwrap();
        assert_eq!(got.bytes, b"hat");
        assert!(!got.signed);
    }

    /// Serves asset 1 on the signed route, recording each request's place
    /// id header (`-` when absent); anything else is a 500.
    fn serve_places(seen: std::sync::Arc<std::sync::Mutex<Vec<String>>>) -> String {
        serve_heads(move |head| {
            let header = |name: &str| {
                head.lines()
                    .find_map(|line| line.strip_prefix(name))
                    .map_or("-".to_string(), |v| v.trim().to_string())
            };
            match head.split_whitespace().nth(1).unwrap_or("") {
                "/keyed/1" if head.contains("cookie: .roblosecurity=") => {
                    seen.lock().unwrap().push(header("roblox-place-id:"));
                    let json = br#"{"locations":[{"location":"@/cdn/1"}],"assetTypeId":1}"#;
                    (200, None, json.to_vec())
                }
                p if p.starts_with("/cdn/1") => {
                    let named = head.contains("roblox-place-id");
                    (
                        200,
                        None,
                        if named {
                            b"leak".to_vec()
                        } else {
                            b"png".to_vec()
                        },
                    )
                }
                _ => (500, None, vec![]),
            }
        })
    }

    #[test]
    fn a_linked_place_is_named_on_the_signed_route_only() {
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let root = serve_places(seen.clone());
        let got = mock_client(&root, true)
            .with_place(Some(102))
            .asset(1)
            .unwrap();
        assert_eq!(got.bytes, b"png", "the CDN never hears the place");
        assert!(got.signed);
        mock_client(&root, true).asset(1).unwrap();
        assert_eq!(*seen.lock().unwrap(), ["102", "-"]);
    }

    #[test]
    fn a_client_following_sign_in_names_the_current_place() {
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let root = serve_places(seen.clone());
        let follower = |root: &str| {
            let mut client = Client::signed_in();
            client.asset_roots = Some((format!("{root}/anon"), format!("{root}/keyed")));
            client
        };
        asset_place::set_current(Some(55));
        assert_eq!(follower(&root).asset_place(), Some(55));
        // A fixed choice wins over the editor's, and only the signed-in
        // follower reads it.
        assert_eq!(follower(&root).with_place(None).asset_place(), None);
        assert_eq!(mock_client(&root, true).asset_place(), None);
        let got = mock_client(&root, true)
            .with_place(follower(&root).asset_place())
            .asset(1)
            .unwrap();
        asset_place::set_current(None);
        assert_eq!(got.bytes, b"png");
        assert_eq!(*seen.lock().unwrap(), ["55"]);
    }

    #[test]
    fn a_cdn_refusal_signed_out_stays_refused() {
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
