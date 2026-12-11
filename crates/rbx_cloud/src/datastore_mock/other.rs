//! Ordered data store routes (`gamepersistence` v1 `sorted`) and memory
//! store routes (`ums-service/studio`: sorted maps, queues), in the shapes
//! Studio 0.750 was seen getting.

use std::cmp::Ordering;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::fixture::{MapItem, QueueItem, Sort, State};
use super::{empty, fail, ok, raw, Reply, Request};

pub(super) fn ordered(st: &mut State, req: &Request, rest: &[&str]) -> Option<Reply> {
    let store = (
        req.q("key").unwrap_or_default().to_owned(),
        req.q("scope").unwrap_or_default().to_owned(),
    );
    let target = req.q("target").unwrap_or_default().to_owned();
    let rows = st.ordered.entry(store).or_default();
    Some(match (req.method.as_str(), rest) {
        ("GET", []) => match rows.get(&target) {
            Some(v) => raw(&json!(v)).with("roblox-usn", v.to_string()),
            None => empty(),
        },
        ("POST", []) => {
            let Some(value) = String::from_utf8_lossy(&req.body)
                .trim()
                .parse::<i64>()
                .ok()
            else {
                return Some(fail(400, 0, "The value must be an integer."));
            };
            if let Some(usn) = req.q("usn") {
                match rows.get(&target) {
                    None => {
                        return Some(fail(
                            500,
                            0,
                            "Something went wrong with the request, see response status code.",
                        ))
                    }
                    Some(current) if current.to_string() != usn => {
                        return Some(
                            raw(&json!(current))
                                .with("roblox-usn", current.to_string())
                                .with_status(409),
                        );
                    }
                    Some(_) => {}
                }
            }
            rows.insert(target, value);
            ok(json!({"usn": value.to_string()}))
        }
        ("POST", ["increment"]) => {
            let Some(by) = req.q("by").and_then(|n| n.parse::<i64>().ok()) else {
                return Some(fail(400, 0, "The increment must be an integer."));
            };
            let slot = rows.entry(target).or_insert(0);
            *slot = slot.saturating_add(by);
            ok(json!({"value": slot.to_string(), "usn": slot.to_string()}))
        }
        ("POST", ["remove"]) => match rows.remove(&target) {
            Some(v) => raw(&json!(v)).with("roblox-usn", v.to_string()),
            None => empty(),
        },
        ("GET", ["list"]) => {
            let bound = |name| req.q(name).and_then(|n| n.parse::<i64>().ok());
            let (min, max) = (bound("minValue"), bound("maxValue"));
            let mut all: Vec<(String, i64)> = rows
                .iter()
                .filter(|(_, v)| min.is_none_or(|m| **v >= m) && max.is_none_or(|m| **v <= m))
                .map(|(k, v)| (k.clone(), *v))
                .collect();
            all.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
            if req.q("direction") == Some("dsc") {
                all.reverse();
            }
            let size = req
                .q("pageSize")
                .and_then(|n| n.parse().ok())
                .unwrap_or(100);
            let start = req
                .q("exclusiveStartKey")
                .and_then(|n| n.parse().ok())
                .unwrap_or(0)
                .min(all.len());
            let end = (start + size).min(all.len());
            let entries: Vec<Value> = all[start..end]
                .iter()
                .map(|(k, v)| json!({"target": k, "value": v, "usn": v.to_string()}))
                .collect();
            let next = (end < all.len()).then(|| end.to_string());
            ok(json!({"entries": entries, "lastEvaluatedKey": next}))
        }
        _ => return None,
    })
}

pub(super) fn memory(st: &mut State, req: &Request, rest: &[&str]) -> Option<Reply> {
    let name = req.q("name").unwrap_or_default().to_owned();
    Some(match (req.method.as_str(), rest) {
        (method, ["sorted-map", "v1", "item"]) => {
            let key = req.q("key").unwrap_or_default().to_owned();
            let map = st.maps.entry(name).or_default();
            match method {
                "GET" => map
                    .get(&key)
                    .map_or_else(empty, |item| ok(item_json(&key, item))),
                "DELETE" => {
                    map.remove(&key);
                    empty()
                }
                "POST" => return Some(map_write(st, req, key)),
                _ => return None,
            }
        }
        ("POST", ["sorted-map", "v1", "item", "range"]) => map_range(st, req, &name),
        ("POST", ["queue", "v1", "add"]) => {
            let body = req.json();
            let item = QueueItem {
                data: body.get("data").cloned().unwrap_or(Value::Null),
                priority: body.get("priority").and_then(Value::as_f64).unwrap_or(0.0),
                hidden_until: None,
                read_id: None,
            };
            st.queues.entry(name).or_default().push(item);
            empty()
        }
        ("POST", ["queue", "v1", "read"]) => queue_read(st, req, &name),
        ("POST", ["queue", "v1", "remove"]) => {
            let id = req.q("id").unwrap_or_default();
            if let Some(queue) = st.queues.get_mut(&name) {
                queue.retain(|i| i.read_id.as_deref() != Some(id));
            }
            empty()
        }
        _ => return None,
    })
}

fn sort_json(sort: Option<&Sort>) -> Value {
    match sort {
        Some(Sort::Num(n)) => json!(n),
        Some(Sort::Text(s)) => json!(s),
        None => Value::Null,
    }
}

fn item_json(key: &str, item: &MapItem) -> Value {
    json!({"key": key, "data": item.value, "usn": item.etag, "sortKey": sort_json(item.sort.as_ref())})
}

/// Where an item sits: no sort key first, then numbers, then strings, each
/// then by key.
fn place(sort: Option<&Sort>, key: &str) -> (u8, f64, String, String) {
    match sort {
        None => (0, 0.0, String::new(), key.to_owned()),
        Some(Sort::Num(n)) => (1, *n, String::new(), key.to_owned()),
        Some(Sort::Text(s)) => (2, 0.0, s.clone(), key.to_owned()),
    }
}

fn compare(a: &(u8, f64, String, String), b: &(u8, f64, String, String)) -> Ordering {
    a.0.cmp(&b.0)
        .then(a.1.total_cmp(&b.1))
        .then_with(|| a.2.cmp(&b.2))
        .then_with(|| a.3.cmp(&b.3))
}

fn bound_place(bound: &Value) -> Option<(u8, f64, String, String)> {
    let key = bound.get("key")?.as_str()?;
    let sort = match bound.get("sortKey") {
        Some(Value::Number(n)) => Some(Sort::Num(n.as_f64()?)),
        Some(Value::String(s)) if !s.is_empty() => Some(Sort::Text(s.clone())),
        _ => None,
    };
    Some(place(sort.as_ref(), key))
}

fn map_range(st: &State, req: &Request, name: &str) -> Reply {
    let body = req.json();
    let ascending = body
        .get("ascending")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let count = body.get("count").and_then(Value::as_u64).unwrap_or(1) as usize;
    let lower = body.get("lowerBound").and_then(bound_place);
    let upper = body.get("upperBound").and_then(bound_place);
    let mut items: Vec<(&String, &MapItem)> = st
        .maps
        .get(name)
        .map(|m| m.iter().collect())
        .unwrap_or_default();
    items.sort_by(|a, b| {
        compare(
            &place(a.1.sort.as_ref(), a.0),
            &place(b.1.sort.as_ref(), b.0),
        )
    });
    if !ascending {
        items.reverse();
    }
    let picked: Vec<Value> = items
        .into_iter()
        .filter(|(key, item)| {
            let at = place(item.sort.as_ref(), key);
            lower
                .as_ref()
                .is_none_or(|l| compare(&at, l) == Ordering::Greater)
                && upper
                    .as_ref()
                    .is_none_or(|u| compare(&at, u) == Ordering::Less)
        })
        .take(count)
        .map(|(key, item)| item_json(key, item))
        .collect();
    ok(json!({ "items": picked }))
}

fn map_write(st: &mut State, req: &Request, key: String) -> Reply {
    let body = req.json();
    let current = st
        .maps
        .get(req.q("name").unwrap_or_default())
        .and_then(|m| m.get(&key));
    if let Some(expect) = body.get("expect").and_then(Value::as_str) {
        if current.is_none_or(|item| item.etag != expect) {
            return ok(json!({"usn": null, "data": null, "sortKey": null})).with_status(409);
        }
    }
    let status = if current.is_some() { 200 } else { 201 };
    let sort = match body.get("sortKey") {
        Some(Value::Number(n)) => n.as_f64().map(Sort::Num),
        Some(Value::String(s)) => Some(Sort::Text(s.clone())),
        _ => None,
    };
    let usn = st.new_id();
    let item = MapItem {
        value: body.get("data").cloned().unwrap_or(Value::Null),
        etag: usn.clone(),
        sort,
    };
    st.maps
        .entry(req.q("name").unwrap_or_default().to_owned())
        .or_default()
        .insert(key, item);
    ok(json!({"usn": usn, "data": null, "sortKey": null})).with_status(status)
}

/// Highest priority first, then oldest; read items stay hidden for the
/// invisibility timeout.
fn queue_read(st: &mut State, req: &Request, name: &str) -> Reply {
    let count = req
        .q("count")
        .and_then(|c| c.parse::<usize>().ok())
        .unwrap_or(1)
        .clamp(1, 100);
    let hidden_ms = req
        .q("invisibilityTimeout")
        .and_then(|t| t.parse::<u64>().ok())
        .unwrap_or(30_000);
    let now = Instant::now();
    let read_id = st.new_id();
    let Some(queue) = st.queues.get_mut(name) else {
        return empty();
    };
    let mut visible: Vec<usize> = (0..queue.len())
        .filter(|&i| queue[i].hidden_until.is_none_or(|t| t <= now))
        .collect();
    visible.sort_by(|&a, &b| {
        queue[b]
            .priority
            .total_cmp(&queue[a].priority)
            .then(a.cmp(&b))
    });
    visible.truncate(count);
    if visible.is_empty() {
        return empty();
    }
    let data: Vec<Value> = visible
        .iter()
        .map(|&i| {
            let item = &mut queue[i];
            item.hidden_until = Some(now + Duration::from_millis(hidden_ms));
            item.read_id = Some(read_id.clone());
            item.data.clone()
        })
        .collect();
    ok(json!({"data": data, "id": read_id}))
}
