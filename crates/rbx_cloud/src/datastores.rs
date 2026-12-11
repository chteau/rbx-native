//! Data stores, ordered data stores and memory stores, read and written as
//! the signed-in user through the routes Studio uses (see `wire`).

use serde_json::{Map, Value};

use crate::client::RawResponse;
use crate::error::{self, CloudError};

mod entries;
mod memory;
mod ordered;
#[cfg(test)]
mod tests;
mod wire;

pub(crate) use wire::content_md5;

pub use memory::*;
pub use ordered::*;

pub const MAX_VALUE_BYTES: usize = 4_194_304;
pub const MAX_NAME_CHARS: usize = 50;
pub const MAX_ATTRIBUTES_CHARS: usize = 300;
pub const MAX_ORDERED_KEY_CHARS: usize = 63;
pub const MAX_MEMORY_KEY_CHARS: usize = 127;
pub const MAX_MEMORY_VALUE_BYTES: usize = 32 * 1024;
pub const MAX_MEMORY_TTL_SECONDS: u64 = 3_888_000;
/// Scope wildcard: list the entries of every scope at once.
pub const ALL_SCOPES: &str = "-";

#[derive(Debug, Clone, PartialEq)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next_page_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreRef {
    pub universe_id: u64,
    pub store: String,
    pub scope: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataStoreInfo {
    pub id: String,
    pub create_time: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryRef {
    pub scope: String,
    pub key: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub scope: String,
    pub key: String,
    pub value: Value,
    pub etag: String,
    pub revision_id: String,
    pub create_time: Option<String>,
    pub revision_create_time: Option<String>,
    pub deleted: bool,
    pub users: Vec<u64>,
    pub attributes: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revision {
    pub revision_id: String,
    pub revision_create_time: Option<String>,
    pub etag: String,
    pub deleted: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct EntryWrite {
    pub value: Value,
    pub users: Vec<u64>,
    pub attributes: Map<String, Value>,
    pub etag: Option<String>,
}

/// Serialized size of a JSON value, which is what Roblox's value limit counts.
pub fn value_bytes(value: &Value) -> usize {
    use serde::Serialize;
    let mut out = Vec::new();
    let mut serializer = serde_json::Serializer::with_formatter(&mut out, SpacedFormatter);
    if value.serialize(&mut serializer).is_err() {
        return 0;
    }
    out.len()
}

/// Compact JSON with a space after every `:` and `,`, the form Roblox
/// measures its value limit against.
struct SpacedFormatter;

impl serde_json::ser::Formatter for SpacedFormatter {
    fn begin_array_value<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> std::io::Result<()> {
        if first {
            Ok(())
        } else {
            writer.write_all(b", ")
        }
    }

    fn begin_object_key<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> std::io::Result<()> {
        if first {
            Ok(())
        } else {
            writer.write_all(b", ")
        }
    }

    fn begin_object_value<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
    ) -> std::io::Result<()> {
        writer.write_all(b": ")
    }
}

/// Checks a write against Roblox's documented limits before sending it.
pub fn validate_entry(key: &str, write: &EntryWrite) -> Result<(), String> {
    let chars = key.chars().count();
    if chars == 0 || chars > MAX_NAME_CHARS {
        return Err(format!("A key needs 1 to {MAX_NAME_CHARS} characters."));
    }
    let bytes = value_bytes(&write.value);
    if bytes > MAX_VALUE_BYTES {
        return Err(format!(
            "The value is {bytes} bytes; the limit is {MAX_VALUE_BYTES}."
        ));
    }
    let attribute_chars = serde_json::to_string(&write.attributes).map_or(0, |s| s.chars().count());
    if attribute_chars > MAX_ATTRIBUTES_CHARS {
        return Err(format!(
            "The attributes are {attribute_chars} characters; the limit is {MAX_ATTRIBUTES_CHARS}."
        ));
    }
    Ok(())
}

/// Percent-encodes one URL path segment, keeping only RFC 3986 unreserved bytes.
pub(crate) fn segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Turns a response into JSON, naming `scope` when the key lacks it.
pub(crate) fn answer(url: &str, response: RawResponse, scope: &str) -> Result<Value, CloudError> {
    let said = || {
        serde_json::from_slice::<Value>(&response.body)
            .ok()
            .as_ref()
            .and_then(crate::assets::complaint)
    };
    match response.status {
        200..=299 => {
            if response.body.iter().all(u8::is_ascii_whitespace) {
                Ok(Value::Null)
            } else {
                Ok(serde_json::from_slice(&response.body)?)
            }
        }
        403 => Err(CloudError::MissingScope {
            scope: scope.to_string(),
            message: said().unwrap_or_else(|| "HTTP 403".to_string()),
        }),
        409 => Err(CloudError::Conflict {
            message: said().unwrap_or_else(|| "HTTP 409".to_string()),
        }),
        status => match said() {
            Some(message) if status != 429 => Err(CloudError::Refused { status, message }),
            _ => Err(error::error_for_status(url, status, &response.headers)),
        },
    }
}
