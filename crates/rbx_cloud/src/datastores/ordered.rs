//! Ordered data store calls, through `gamepersistence`'s v1 `sorted` routes
//! the way Studio makes them. These name the universe only in
//! `Roblox-Universe-Id`.

use serde_json::Value;

use super::wire::Verb;
use super::{Page, StoreRef};
use crate::{Client, CloudError};

const PAGE: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderedEntry {
    pub key: String,
    pub value: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OrderedQuery {
    pub descending: bool,
    pub min: Option<i64>,
    pub max: Option<i64>,
}

/// A number Roblox sends either bare or as a string.
fn number(value: Option<&Value>) -> Option<i64> {
    let value = value?;
    value
        .as_i64()
        .or_else(|| value.as_str()?.trim().parse().ok())
}

pub(super) fn parse_list(body: &Value) -> Page<OrderedEntry> {
    let items = body
        .get("entries")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .map(|e| OrderedEntry {
            key: e
                .get("target")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            value: number(e.get("value")).unwrap_or(0),
        })
        .collect();
    let next_page_token = body
        .get("lastEvaluatedKey")
        .and_then(Value::as_str)
        .filter(|k| !k.is_empty())
        .map(str::to_string);
    Page {
        items,
        next_page_token,
    }
}

fn not_found(key: &str) -> CloudError {
    CloudError::Refused {
        status: 404,
        message: format!("\u{201c}{key}\u{201d} is not in this ordered data store."),
    }
}

impl Client {
    fn sorted_url(&self, path: &str, at: &StoreRef, extra: &[(&str, &str)]) -> String {
        let mut pairs = vec![("key", at.store.as_str()), ("scope", at.scope.as_str())];
        pairs.extend_from_slice(extra);
        self.persistence_url(&format!("/v1/persistence/sorted{path}"), &pairs)
    }

    pub fn list_ordered(
        &self,
        at: &StoreRef,
        query: OrderedQuery,
        page_token: Option<&str>,
    ) -> Result<Page<OrderedEntry>, CloudError> {
        let size = PAGE.to_string();
        let min = query.min.map(|n| n.to_string());
        let max = query.max.map(|n| n.to_string());
        let direction = if query.descending { "dsc" } else { "asc" };
        let mut extra = vec![("pageSize", size.as_str()), ("direction", direction)];
        extra.extend(min.as_deref().map(|n| ("minValue", n)));
        extra.extend(max.as_deref().map(|n| ("maxValue", n)));
        extra.extend(page_token.map(|t| ("exclusiveStartKey", t)));
        let url = self.sorted_url("/list", at, &extra);
        let response = self.game_call(Verb::Get, &url, at.universe_id, &[], None)?;
        Ok(parse_list(&serde_json::from_slice(&response.body)?))
    }

    /// The entry's value, or `None` where Roblox answers 204: no such key.
    fn find_ordered(&self, at: &StoreRef, key: &str) -> Result<Option<i64>, CloudError> {
        let url = self.sorted_url("", at, &[("target", key)]);
        let response = self.game_call(Verb::Get, &url, at.universe_id, &[], None)?;
        if response.status == 204 {
            return Ok(None);
        }
        number(Some(&response.value())).map(Some).ok_or_else(|| {
            CloudError::UnexpectedShape("an ordered entry that isn't a number".into())
        })
    }

    pub fn get_ordered(&self, at: &StoreRef, key: &str) -> Result<OrderedEntry, CloudError> {
        let value = self.find_ordered(at, key)?.ok_or_else(|| not_found(key))?;
        Ok(OrderedEntry {
            key: key.to_string(),
            value,
        })
    }

    /// Adds a key that isn't there yet. Roblox has no create-only write
    /// here, so the key is looked up first.
    pub fn create_ordered(
        &self,
        at: &StoreRef,
        key: &str,
        value: i64,
    ) -> Result<OrderedEntry, CloudError> {
        if self.find_ordered(at, key)?.is_some() {
            return Err(CloudError::Conflict {
                message: format!("\u{201c}{key}\u{201d} already exists."),
            });
        }
        self.update_ordered(at, key, value)
    }

    pub fn update_ordered(
        &self,
        at: &StoreRef,
        key: &str,
        value: i64,
    ) -> Result<OrderedEntry, CloudError> {
        let url = self.sorted_url("", at, &[("target", key)]);
        let text = value.to_string();
        let body = Some(("application/octet-stream", text.as_bytes()));
        self.game_call(Verb::Post, &url, at.universe_id, &[], body)?;
        Ok(OrderedEntry {
            key: key.to_string(),
            value,
        })
    }

    pub fn increment_ordered(
        &self,
        at: &StoreRef,
        key: &str,
        amount: i64,
    ) -> Result<OrderedEntry, CloudError> {
        let by = amount.to_string();
        let url = self.sorted_url("/increment", at, &[("target", key), ("by", &by)]);
        let response = self.game_call(Verb::Post, &url, at.universe_id, &[], None)?;
        let body: Value = serde_json::from_slice(&response.body)?;
        let value = number(body.get("value")).ok_or_else(|| {
            CloudError::UnexpectedShape("an increment that answered no value".into())
        })?;
        Ok(OrderedEntry {
            key: key.to_string(),
            value,
        })
    }

    pub fn delete_ordered(&self, at: &StoreRef, key: &str) -> Result<(), CloudError> {
        let url = self.sorted_url("/remove", at, &[("target", key)]);
        self.game_call(Verb::Post, &url, at.universe_id, &[], None)
            .map(|_| ())
    }
}
