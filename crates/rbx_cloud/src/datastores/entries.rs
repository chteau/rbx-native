//! Standard data store calls, through `gamepersistence` v2 the way Studio
//! makes them: the value travels as the raw body, its metadata in
//! `Roblox-Object-*` headers.

use serde_json::{Map, Value};

use super::wire::{content_md5, Verb};
use super::{DataStoreInfo, Entry, EntryRef, EntryWrite, Page, Revision, StoreRef, ALL_SCOPES};
use crate::client::RawResponse;
use crate::{Client, CloudError};

/// Keys listed per page; `gamepersistence` hands back a cursor even after
/// the last page, so a short page is the end.
const KEYS_PAGE: usize = 256;
pub(super) const STORES_PAGE: usize = 100;
pub(super) const REVISIONS_PAGE: usize = 100;

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}

fn list<'a>(body: &'a Value, field: &str) -> &'a [Value] {
    body.get(field)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// The cursor for the next page. Roblox's pages can come back short with
/// more after them (seen live: one key a page), so only an empty cursor
/// ends a listing, which costs one empty page at the end.
fn cursor(body: &Value) -> Option<String> {
    text(body, "lastReturnedKey").filter(|c| !c.is_empty())
}

fn object_key(at: &StoreRef, key: &str) -> String {
    format!("{}/{key}", at.scope)
}

/// What a read or an increment answers: the value as the body, the rest in
/// headers.
fn entry_from(at: &StoreRef, key: &str, response: &RawResponse) -> Entry {
    let header = |name| response.header(name).map(str::to_string);
    let version = header("roblox-object-version-id").unwrap_or_default();
    let users: Vec<u64> = header("roblox-object-userids")
        .and_then(|u| serde_json::from_str(&u).ok())
        .unwrap_or_default();
    let attributes: Map<String, Value> = header("roblox-object-attributes")
        .and_then(|a| serde_json::from_str(&a).ok())
        .unwrap_or_default();
    Entry {
        scope: at.scope.clone(),
        key: key.to_string(),
        value: response.value(),
        etag: version.clone(),
        revision_id: version,
        create_time: header("roblox-object-created-time"),
        revision_create_time: header("roblox-object-version-created-time"),
        deleted: false,
        users,
        attributes,
    }
}

/// What a write answers: the new version, with the value and metadata that
/// were sent.
fn written(at: &StoreRef, key: &str, write: &EntryWrite, body: &Value) -> Entry {
    let version = text(body, "version").unwrap_or_default();
    Entry {
        scope: at.scope.clone(),
        key: key.to_string(),
        value: write.value.clone(),
        etag: version.clone(),
        revision_id: version,
        create_time: text(body, "objectCreatedTime"),
        revision_create_time: text(body, "createdTime"),
        deleted: false,
        users: write.users.clone(),
        attributes: write.attributes.clone(),
    }
}

/// The `Roblox-Object-*` headers for users and attributes, when there are
/// any: a write without them clears them, as `SetAsync` does.
pub(super) fn metadata(
    users: &[u64],
    attributes: &Map<String, Value>,
) -> Vec<(&'static str, String)> {
    let mut headers = Vec::new();
    if !users.is_empty() {
        headers.push((
            "Roblox-Object-Userids",
            Value::from(users.to_vec()).to_string(),
        ));
    }
    if !attributes.is_empty() {
        headers.push((
            "Roblox-Object-Attributes",
            Value::Object(attributes.clone()).to_string(),
        ));
    }
    headers
}

pub(super) fn parse_stores(body: &Value) -> Page<DataStoreInfo> {
    let items: Vec<DataStoreInfo> = list(body, "datastores")
        .iter()
        .map(|store| DataStoreInfo {
            id: text(store, "name").unwrap_or_default(),
            create_time: text(store, "createdTime"),
        })
        .collect();
    let next_page_token = cursor(body);
    Page {
        items,
        next_page_token,
    }
}

/// Keys come back as `scope/key`.
pub(super) fn parse_keys(body: &Value, scope: &str) -> Page<EntryRef> {
    let items: Vec<EntryRef> = list(body, "keys")
        .iter()
        .filter_map(Value::as_str)
        .map(|id| match id.split_once('/') {
            Some((s, k)) if scope == ALL_SCOPES || s == scope => EntryRef {
                scope: s.to_string(),
                key: k.to_string(),
            },
            _ => EntryRef {
                scope: scope.to_string(),
                key: id.to_string(),
            },
        })
        .collect();
    let next_page_token = cursor(body);
    Page {
        items,
        next_page_token,
    }
}

pub(super) fn parse_revisions(body: &Value) -> Page<Revision> {
    let items: Vec<Revision> = list(body, "versions")
        .iter()
        .map(|v| {
            let version = text(v, "version").unwrap_or_default();
            Revision {
                etag: version.clone(),
                revision_id: version,
                revision_create_time: text(v, "createdTime"),
                deleted: v.get("deleted").and_then(Value::as_bool).unwrap_or(false),
            }
        })
        .collect();
    let next_page_token = cursor(body);
    Page {
        items,
        next_page_token,
    }
}

impl Client {
    fn stores_url(&self, universe_id: u64, path: &str, pairs: &[(&str, &str)]) -> String {
        self.persistence_url(
            &format!("/v2/persistence/{universe_id}/datastores{path}"),
            pairs,
        )
    }

    fn object_url(&self, at: &StoreRef, key: &str, path: &str, extra: &[(&str, &str)]) -> String {
        let object = object_key(at, key);
        let mut pairs = vec![
            ("datastore", at.store.as_str()),
            ("objectKey", object.as_str()),
        ];
        pairs.extend_from_slice(extra);
        self.stores_url(at.universe_id, &format!("/objects/object{path}"), &pairs)
    }

    fn read_json(&self, universe_id: u64, url: &str) -> Result<Value, CloudError> {
        let response = self.game_call(Verb::Get, url, universe_id, &[], None)?;
        Ok(serde_json::from_slice(&response.body)?)
    }

    pub fn list_data_stores(
        &self,
        universe_id: u64,
        prefix: &str,
        page_token: Option<&str>,
    ) -> Result<Page<DataStoreInfo>, CloudError> {
        let size = STORES_PAGE.to_string();
        let mut pairs = vec![("prefix", prefix), ("maxItemsToReturn", size.as_str())];
        if let Some(token) = page_token {
            pairs.push(("exclusiveStartKey", token));
        }
        let url = self.stores_url(universe_id, "", &pairs);
        Ok(parse_stores(&self.read_json(universe_id, &url)?))
    }

    /// One scope's keys starting with `prefix`; across every scope
    /// ([`ALL_SCOPES`]) the prefix matches `scope/key`.
    pub fn list_entries(
        &self,
        at: &StoreRef,
        prefix: &str,
        page_token: Option<&str>,
    ) -> Result<Page<EntryRef>, CloudError> {
        let size = KEYS_PAGE.to_string();
        let scoped = if at.scope == ALL_SCOPES {
            prefix.to_string()
        } else {
            object_key(at, prefix)
        };
        let mut pairs = vec![
            ("datastore", at.store.as_str()),
            ("prefix", scoped.as_str()),
            ("maxItemsToReturn", size.as_str()),
        ];
        if let Some(token) = page_token {
            pairs.push(("exclusiveStartKey", token));
        }
        let url = self.stores_url(at.universe_id, "/objects", &pairs);
        Ok(parse_keys(
            &self.read_json(at.universe_id, &url)?,
            &at.scope,
        ))
    }

    fn fetch_entry(&self, at: &StoreRef, key: &str, url: &str) -> Result<Entry, CloudError> {
        let response = self.game_call(Verb::Get, url, at.universe_id, &[], None)?;
        Ok(entry_from(at, key, &response))
    }

    pub fn get_entry(&self, at: &StoreRef, key: &str) -> Result<Entry, CloudError> {
        self.fetch_entry(at, key, &self.object_url(at, key, "", &[]))
    }

    pub fn get_entry_revision(
        &self,
        at: &StoreRef,
        key: &str,
        revision_id: &str,
    ) -> Result<Entry, CloudError> {
        let url = self.object_url(at, key, "", &[("version", revision_id)]);
        self.fetch_entry(at, key, &url)
    }

    /// Newest first.
    pub fn list_revisions(
        &self,
        at: &StoreRef,
        key: &str,
        page_token: Option<&str>,
    ) -> Result<Page<Revision>, CloudError> {
        let size = REVISIONS_PAGE.to_string();
        let mut extra = vec![
            ("sortOrder", "Descending"),
            ("maxItemsToReturn", size.as_str()),
        ];
        if let Some(token) = page_token {
            extra.push(("exclusiveStartKey", token));
        }
        let url = self.object_url(at, key, "/versions", &extra);
        Ok(parse_revisions(&self.read_json(at.universe_id, &url)?))
    }

    fn set_entry(
        &self,
        at: &StoreRef,
        key: &str,
        write: &EntryWrite,
        condition: Option<(&'static str, String)>,
    ) -> Result<Entry, CloudError> {
        let url = self.object_url(at, key, "", &[]);
        let bytes = serde_json::to_vec(&write.value)?;
        let mut headers = metadata(&write.users, &write.attributes);
        headers.push(("Content-MD5", content_md5(&bytes)));
        headers.extend(condition);
        let body = Some(("application/octet-stream", &bytes[..]));
        let response = self.game_call(Verb::Post, &url, at.universe_id, &headers, body)?;
        Ok(written(
            at,
            key,
            write,
            &serde_json::from_slice(&response.body)?,
        ))
    }

    /// Writes a key that doesn't exist yet; an existing one is a `Conflict`.
    pub fn create_entry(
        &self,
        at: &StoreRef,
        key: &str,
        write: &EntryWrite,
    ) -> Result<Entry, CloudError> {
        self.set_entry(at, key, write, Some(("If-None-Match", "*".to_string())))
    }

    /// Writes a new version; with an etag, only over that version.
    pub fn update_entry(
        &self,
        at: &StoreRef,
        key: &str,
        write: &EntryWrite,
    ) -> Result<Entry, CloudError> {
        let condition = write
            .etag
            .as_ref()
            .map(|etag| ("If-Match", format!("\"{etag}\"")));
        self.set_entry(at, key, write, condition)
    }

    pub fn increment_entry(
        &self,
        at: &StoreRef,
        key: &str,
        amount: i64,
        users: &[u64],
        attributes: &Map<String, Value>,
    ) -> Result<Entry, CloudError> {
        let by = amount.to_string();
        let url = self.object_url(at, key, "/increment", &[("incrementBy", &by)]);
        let headers = metadata(users, attributes);
        let response = self.game_call(Verb::Post, &url, at.universe_id, &headers, None)?;
        Ok(entry_from(at, key, &response))
    }

    pub fn delete_entry(&self, at: &StoreRef, key: &str) -> Result<(), CloudError> {
        let url = self.object_url(at, key, "", &[]);
        self.game_call(Verb::Delete, &url, at.universe_id, &[], None)
            .map(|_| ())
    }

    /// Writes revision `revision_id`'s value, users and attributes as a new
    /// revision, guarded by `current_etag`.
    pub fn rollback_entry(
        &self,
        at: &StoreRef,
        key: &str,
        revision_id: &str,
        current_etag: &str,
    ) -> Result<Entry, CloudError> {
        let old = self.get_entry_revision(at, key, revision_id)?;
        let write = EntryWrite {
            value: old.value,
            users: old.users,
            attributes: old.attributes,
            etag: Some(current_etag.to_string()),
        };
        self.update_entry(at, key, &write)
    }
}
