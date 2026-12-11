//! The routes Studio itself reads and writes data stores and memory stores
//! through, as the signed-in user (seen in Studio 0.750's own traffic):
//! `gamepersistence` for standard and ordered data stores, and
//! `apis.roblox.com/ums-service/studio` for memory stores. Every call names
//! the experience's place in `Roblox-Place-Id`, and Roblox answers
//! 403 "Not allowed" while the experience's Studio access to API services
//! is off, or to someone who can't edit it.

use std::collections::HashMap;
use std::sync::Mutex;

use base64::Engine as _;
use md5::{Digest as _, Md5};
use serde_json::Value;

use crate::client::{Auth, RawResponse};
use crate::error::{self, CloudError};
use crate::Client;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Verb {
    Get,
    Post,
    Delete,
}

/// A request body and its `Content-Type`.
pub(super) type Body<'a> = (&'a str, &'a [u8]);

/// Each universe's root place, asked once per process: every call names it.
static PLACES: Mutex<Option<HashMap<u64, u64>>> = Mutex::new(None);

/// `Content-MD5` for a standard data store write, which Roblox refuses
/// without one.
pub(crate) fn content_md5(body: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(Md5::digest(body))
}

/// `name=value` pairs joined into a query string, each value encoded the
/// way Studio sends them (`global/k` as `global%2Fk`).
pub(super) fn query(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(name, value)| format!("{name}={}", super::segment(value)))
        .collect::<Vec<_>>()
        .join("&")
}

impl RawResponse {
    pub(super) fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|v| v.to_str().ok())
    }

    /// The body as JSON, or as a string when it isn't JSON.
    pub(super) fn value(&self) -> Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&self.body).into_owned()))
    }
}

impl Client {
    pub(super) fn persistence_url(&self, path: &str, pairs: &[(&str, &str)]) -> String {
        format!("{}?{}", self.web_url("gamepersistence", path), query(pairs))
    }

    pub(super) fn memory_url(&self, path: &str, pairs: &[(&str, &str)]) -> String {
        format!(
            "{}?{}",
            self.apis_url(&format!("/ums-service/studio/{path}")),
            query(pairs)
        )
    }

    /// The universe's root place, which these routes want named.
    fn place_of(&self, universe_id: u64) -> Result<u64, CloudError> {
        let known =
            |places: &Option<HashMap<u64, u64>>| places.as_ref()?.get(&universe_id).copied();
        if let Some(place) = known(&PLACES.lock().unwrap_or_else(|e| e.into_inner())) {
            return Ok(place);
        }
        let url = self.web_url("develop", &format!("/v1/universes/{universe_id}"));
        let response = self.get_raw(&url, Auth::Session, false)?;
        let body: Value = match response.status {
            200..=299 => serde_json::from_slice(&response.body)?,
            status => return Err(error::error_for_status(&url, status, &response.headers)),
        };
        let place = body
            .get("rootPlaceId")
            .and_then(Value::as_u64)
            .ok_or_else(|| CloudError::UnexpectedShape("the universe has no rootPlaceId".into()))?;
        PLACES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(HashMap::new)
            .insert(universe_id, place);
        Ok(place)
    }

    /// `verb` on `url` as the signed-in user, naming `universe_id`'s place,
    /// with `extra` headers and `body`. A GET is retried on a rate limit or
    /// a dropped connection; a write only once more for a fresh CSRF token.
    /// Any 2xx comes back as is (a 204 is how a missing item answers).
    pub(super) fn game_call(
        &self,
        verb: Verb,
        url: &str,
        universe_id: u64,
        extra: &[(&str, String)],
        body: Option<Body>,
    ) -> Result<RawResponse, CloudError> {
        let place = self.place_of(universe_id)?.to_string();
        let universe = universe_id.to_string();
        let headers = || {
            [
                ("Roblox-Place-Id", place.as_str()),
                ("Roblox-Universe-Id", universe.as_str()),
            ]
            .into_iter()
            .chain(extra.iter().map(|(name, value)| (*name, value.as_str())))
        };
        let response = match verb {
            Verb::Get => self.get_with(url, Auth::Session, false, |mut req| {
                for (name, value) in headers() {
                    req = req.header(name, value);
                }
                req
            })?,
            Verb::Post | Verb::Delete => {
                let (content_type, bytes) = body.unwrap_or(("application/octet-stream", &[]));
                self.write(
                    Auth::Session,
                    url,
                    |agent| {
                        let mut req = match verb {
                            Verb::Delete => agent.delete(url).force_send_body(),
                            _ => agent.post(url),
                        }
                        .content_type(content_type);
                        for (name, value) in headers() {
                            req = req.header(name, value);
                        }
                        req
                    },
                    |req| req.send(bytes),
                )?
            }
        };
        checked(url, response)
    }
}

/// A 2xx as is; anything else as the error a caller can act on.
pub(super) fn checked(url: &str, response: RawResponse) -> Result<RawResponse, CloudError> {
    let said = || {
        serde_json::from_slice::<Value>(&response.body)
            .ok()
            .as_ref()
            .and_then(crate::assets::complaint)
    };
    match response.status {
        200..=299 => Ok(response),
        403 => Err(CloudError::ApiAccessOff),
        // A stale etag or usn: 412 from data stores, 409 from the others.
        409 | 412 => Err(CloudError::Conflict {
            message: said().unwrap_or_else(|| format!("HTTP {}", response.status)),
        }),
        429 => Err(error::error_for_status(
            url,
            response.status,
            &response.headers,
        )),
        status => match said() {
            Some(message) => Err(CloudError::Refused { status, message }),
            None => Err(error::error_for_status(url, status, &response.headers)),
        },
    }
}
