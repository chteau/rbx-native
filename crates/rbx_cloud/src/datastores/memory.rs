//! Memory store calls, sorted maps and queues, through the signed-in routes
//! Studio uses (`ums-service/studio`). Those reach the experience's Studio
//! memory store, which Roblox keeps apart from the one live servers use
//! (creator-docs `cloud-services/memory-stores`, "Test and debug in
//! Studio"): live servers' memory stores have no signed-in route.
//!
//! MessagingService's publish stays on Open Cloud with a key: Studio only
//! sends messages from a running game server, over a game server's own
//! credentials.

use serde_json::{json, Value};

use super::wire::Verb;
use super::{answer, segment, Page};
use crate::client::Method;
use crate::{Client, CloudError};

const PAGE: usize = 100;
const MESSAGING_PUBLISH: &str = "universe-messaging-service:publish";

#[derive(Debug, Clone, PartialEq)]
pub enum SortKey {
    Text(String),
    Number(f64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct MapItem {
    pub key: String,
    pub value: Value,
    /// The item's update number, which a guarded write expects.
    pub etag: String,
    pub sort_key: Option<SortKey>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MapItemWrite {
    pub value: Value,
    pub ttl_seconds: u64,
    pub sort_key: Option<SortKey>,
    pub etag: Option<String>,
}

/// What one queue read handed out: the values, and the id that removes
/// them for good.
#[derive(Debug, Clone, PartialEq)]
pub struct QueueRead {
    pub read_id: Option<String>,
    pub items: Vec<Value>,
}

fn sort_key_json(sort_key: &SortKey) -> Value {
    match sort_key {
        SortKey::Text(s) => Value::String(s.clone()),
        SortKey::Number(n) => json!(n),
    }
}

fn parse_sort_key(value: Option<&Value>) -> Option<SortKey> {
    match value? {
        Value::Number(n) => n.as_f64().map(SortKey::Number),
        Value::String(s) => Some(SortKey::Text(s.clone())),
        _ => None,
    }
}

pub(super) fn parse_map_item(value: &Value, key: &str) -> MapItem {
    MapItem {
        key: value
            .get("key")
            .and_then(Value::as_str)
            .unwrap_or(key)
            .to_string(),
        value: value.get("data").cloned().unwrap_or(Value::Null),
        etag: value
            .get("usn")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        sort_key: parse_sort_key(value.get("sortKey")),
    }
}

/// A range bound: just past `item`, in the map's order.
fn bound_after(item: &MapItem) -> Value {
    let mut bound = json!({ "key": item.key });
    if let Some(sort_key) = &item.sort_key {
        bound["sortKey"] = sort_key_json(sort_key);
    }
    bound
}

pub(super) fn range_body(descending: bool, bound: Option<Value>) -> Value {
    let mut body = json!({ "ascending": !descending, "count": PAGE });
    if let Some(bound) = bound {
        body[if descending {
            "upperBound"
        } else {
            "lowerBound"
        }] = bound;
    }
    body
}

pub(super) fn map_body(write: &MapItemWrite) -> Value {
    let mut body = json!({
        "data": write.value,
        "expires": write.ttl_seconds.saturating_mul(1000),
    });
    if let Some(sort_key) = &write.sort_key {
        body["sortKey"] = sort_key_json(sort_key);
    }
    if let Some(usn) = &write.etag {
        body["expect"] = Value::String(usn.clone());
    }
    body
}

fn missing(key: &str) -> CloudError {
    CloudError::Refused {
        status: 404,
        message: format!("\u{201c}{key}\u{201d} is not in this sorted map."),
    }
}

impl Client {
    fn map_url(&self, path: &str, universe_id: u64, map: &str, extra: &[(&str, &str)]) -> String {
        let universe = universe_id.to_string();
        let mut pairs = vec![("universeId", universe.as_str()), ("name", map)];
        pairs.extend_from_slice(extra);
        self.memory_url(path, &pairs)
    }

    fn memory_json(
        &self,
        verb: Verb,
        url: &str,
        universe_id: u64,
        body: &Value,
    ) -> Result<crate::client::RawResponse, CloudError> {
        let bytes = serde_json::to_vec(body)?;
        self.game_call(
            verb,
            url,
            universe_id,
            &[],
            Some(("application/json", &bytes[..])),
        )
    }

    /// One page of the map in its order (sort key, then key), starting just
    /// past the page token's item, or past the item `after` names.
    pub fn list_map_items(
        &self,
        universe_id: u64,
        map: &str,
        descending: bool,
        after: Option<&str>,
        page_token: Option<&str>,
    ) -> Result<Page<MapItem>, CloudError> {
        let bound = match (page_token, after) {
            (Some(token), _) => Some(serde_json::from_str(token)?),
            (None, Some(key)) => Some(
                self.find_map_item(universe_id, map, key)?
                    .map_or_else(|| json!({ "key": key }), |item| bound_after(&item)),
            ),
            (None, None) => None,
        };
        let url = self.map_url("sorted-map/v1/item/range", universe_id, map, &[]);
        let response = self.memory_json(
            Verb::Post,
            &url,
            universe_id,
            &range_body(descending, bound),
        )?;
        let body: Value = serde_json::from_slice(&response.body)?;
        let items: Vec<MapItem> = body
            .get("items")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .map(|item| parse_map_item(item, ""))
            .collect();
        let next_page_token = (items.len() >= PAGE)
            .then(|| items.last().map(|last| bound_after(last).to_string()))
            .flatten();
        Ok(Page {
            items,
            next_page_token,
        })
    }

    /// The item, or `None` where Roblox answers 204: no such key.
    fn find_map_item(
        &self,
        universe_id: u64,
        map: &str,
        key: &str,
    ) -> Result<Option<MapItem>, CloudError> {
        let url = self.map_url("sorted-map/v1/item", universe_id, map, &[("key", key)]);
        let response = self.game_call(Verb::Get, &url, universe_id, &[], None)?;
        if response.status == 204 {
            return Ok(None);
        }
        Ok(Some(parse_map_item(
            &serde_json::from_slice(&response.body)?,
            key,
        )))
    }

    pub fn get_map_item(
        &self,
        universe_id: u64,
        map: &str,
        key: &str,
    ) -> Result<MapItem, CloudError> {
        self.find_map_item(universe_id, map, key)?
            .ok_or_else(|| missing(key))
    }

    /// Adds a key that isn't there yet. The memory store has no
    /// create-only write, so the key is looked up first.
    pub fn create_map_item(
        &self,
        universe_id: u64,
        map: &str,
        key: &str,
        write: &MapItemWrite,
    ) -> Result<MapItem, CloudError> {
        if self.find_map_item(universe_id, map, key)?.is_some() {
            return Err(CloudError::Conflict {
                message: format!("\u{201c}{key}\u{201d} already exists."),
            });
        }
        self.update_map_item(universe_id, map, key, write)
    }

    /// Writes the item; with an etag, only over that update.
    pub fn update_map_item(
        &self,
        universe_id: u64,
        map: &str,
        key: &str,
        write: &MapItemWrite,
    ) -> Result<MapItem, CloudError> {
        let url = self.map_url("sorted-map/v1/item", universe_id, map, &[("key", key)]);
        let response = self.memory_json(Verb::Post, &url, universe_id, &map_body(write))?;
        let body: Value = serde_json::from_slice(&response.body)?;
        Ok(MapItem {
            key: key.to_string(),
            value: write.value.clone(),
            etag: body
                .get("usn")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            sort_key: write.sort_key.clone(),
        })
    }

    pub fn delete_map_item(
        &self,
        universe_id: u64,
        map: &str,
        key: &str,
    ) -> Result<(), CloudError> {
        let url = self.map_url("sorted-map/v1/item", universe_id, map, &[("key", key)]);
        self.game_call(Verb::Delete, &url, universe_id, &[], None)
            .map(|_| ())
    }

    /// Hands out up to `count` values for `invisibility_seconds`; an empty
    /// queue is an empty read.
    pub fn read_queue(
        &self,
        universe_id: u64,
        queue: &str,
        count: u32,
        invisibility_seconds: u32,
    ) -> Result<QueueRead, CloudError> {
        let count = count.to_string();
        let hidden = (u64::from(invisibility_seconds) * 1000).to_string();
        let url = self.map_url(
            "queue/v1/read",
            universe_id,
            queue,
            &[
                ("count", &count),
                ("allOrNothing", "false"),
                ("waitTimeout", "0"),
                ("invisibilityTimeout", &hidden),
            ],
        );
        let form = Some(("application/x-www-form-urlencoded", &[][..]));
        let response = self.game_call(Verb::Post, &url, universe_id, &[], form)?;
        if response.status == 204 {
            return Ok(QueueRead {
                read_id: None,
                items: Vec::new(),
            });
        }
        let body: Value = serde_json::from_slice(&response.body)?;
        Ok(QueueRead {
            read_id: body.get("id").and_then(Value::as_str).map(str::to_string),
            items: body
                .get("data")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
        })
    }

    /// Removes for good what read `read_id` handed out.
    pub fn discard_queue_items(
        &self,
        universe_id: u64,
        queue: &str,
        read_id: &str,
    ) -> Result<(), CloudError> {
        let url = self.map_url("queue/v1/remove", universe_id, queue, &[("id", read_id)]);
        let form = Some(("application/x-www-form-urlencoded", &[][..]));
        self.game_call(Verb::Post, &url, universe_id, &[], form)
            .map(|_| ())
    }

    pub fn add_queue_item(
        &self,
        universe_id: u64,
        queue: &str,
        data: &Value,
        priority: f64,
        ttl_seconds: u64,
    ) -> Result<(), CloudError> {
        let url = self.map_url("queue/v1/add", universe_id, queue, &[]);
        let body = json!({
            "data": data,
            "priority": priority,
            "expires": ttl_seconds.saturating_mul(1000),
        });
        self.memory_json(Verb::Post, &url, universe_id, &body)
            .map(|_| ())
    }

    /// MessagingService's `PublishAsync`, to every live server of the
    /// experience subscribed to `topic`. Open Cloud, with a key.
    pub fn publish_message(
        &self,
        universe_id: u64,
        topic: &str,
        message: &str,
    ) -> Result<(), CloudError> {
        let url = self.apis_url(&format!(
            "/messaging-service/v1/universes/{universe_id}/topics/{}",
            segment(topic)
        ));
        let body = json!({ "message": message });
        let response = self.send_json(Method::Post, &url, Some(&body))?;
        answer(&url, response, MESSAGING_PUBLISH).map(|_| ())
    }
}
