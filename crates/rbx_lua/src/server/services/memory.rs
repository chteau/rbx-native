//! The memory stores the rooms of one server program share: sorted maps,
//! hash maps and queues, kept over a restart in a file beside the
//! DataStores. A Local Run keeps its own in `memorystore.luau`, which asks
//! here by the same calls as the experience's real ones (`LiveData`).
//!
//! Expiries are Unix milliseconds: they have to mean the same after a
//! restart.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Memory {
    #[serde(default)]
    maps: BTreeMap<String, BTreeMap<String, Item>>,
    #[serde(default)]
    queues: BTreeMap<String, Vec<Queued>>,
    /// The last number handed to a write, an entry or a read.
    #[serde(default)]
    serial: u64,
    #[serde(skip)]
    pub changed: bool,
}

#[derive(Serialize, Deserialize)]
struct Item {
    value: String,
    expires: i64,
    sort: Value,
    serial: u64,
}

#[derive(Serialize, Deserialize)]
struct Queued {
    value: String,
    expires: i64,
    priority: f64,
    serial: u64,
    /// Until when a read hides it, and which.
    hidden: i64,
    read: u64,
}

fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_millis() as i64)
}

fn text(args: &[Value], at: usize) -> Result<String, String> {
    let text = args.get(at).and_then(Value::as_str);
    Ok(text.ok_or("InvalidRequest: a text is missing.")?.to_owned())
}

fn number(args: &[Value], at: usize) -> f64 {
    args.get(at).and_then(Value::as_f64).unwrap_or(0.)
}

impl Memory {
    /// One call, by the names and arguments of `LiveData`'s; `map_swap` is
    /// `map_set` that only happens when the item is still the one read
    /// (its `serial`, 0 for none), and answers whether it did.
    pub fn call(&mut self, op: &str, args: &[Value]) -> Result<Value, String> {
        self.call_at(op, args, now())
    }

    fn call_at(&mut self, op: &str, args: &[Value], now: i64) -> Result<Value, String> {
        let name = text(args, 0)?;
        if let Some(map) = self.maps.get_mut(&name) {
            map.retain(|_, item| item.expires > now);
        }
        if let Some(queue) = self.queues.get_mut(&name) {
            queue.retain(|item| item.expires > now);
        }
        match op {
            "map_get" => {
                let key = text(args, 1)?;
                let item = self.maps.get(&name).and_then(|map| map.get(&key));
                Ok(item.map_or(Value::Null, |item| {
                    json!({ "value": item.value, "sortKey": item.sort, "serial": item.serial })
                }))
            }
            "map_list" => {
                let items = self.maps.get(&name).into_iter().flatten();
                let items = items.map(
                    |(key, item)| json!({ "key": key, "value": item.value, "sortKey": item.sort }),
                );
                Ok(items.collect())
            }
            "map_set" | "map_swap" => {
                let key = text(args, 1)?;
                let map = self.maps.entry(name).or_default();
                let was = map.get(&key).map_or(0, |item| item.serial);
                if op == "map_swap" && was != number(args, 5) as u64 {
                    return Ok(json!(false));
                }
                self.serial += 1;
                let item = Item {
                    value: text(args, 2)?,
                    expires: now + (number(args, 3) * 1000.) as i64,
                    sort: args.get(4).cloned().unwrap_or_default(),
                    serial: self.serial,
                };
                map.insert(key, item);
                self.changed = true;
                Ok(json!(op == "map_swap" || was != 0))
            }
            "map_remove" => {
                let key = text(args, 1)?;
                if let Some(map) = self.maps.get_mut(&name) {
                    self.changed |= map.remove(&key).is_some();
                }
                Ok(Value::Null)
            }
            "queue_add" => {
                self.serial += 1;
                self.queues.entry(name).or_default().push(Queued {
                    value: text(args, 1)?,
                    expires: now + (number(args, 2) * 1000.) as i64,
                    priority: number(args, 3),
                    serial: self.serial,
                    hidden: 0,
                    read: 0,
                });
                self.changed = true;
                Ok(Value::Null)
            }
            "queue_read" => {
                let count = number(args, 1) as usize;
                let all = args.get(3).and_then(Value::as_bool).unwrap_or(false);
                let queue = self.queues.entry(name).or_default();
                let mut seen: Vec<&mut Queued> =
                    queue.iter_mut().filter(|item| item.hidden <= now).collect();
                if seen.is_empty() || (all && seen.len() < count) {
                    return Ok(json!({ "values": [], "id": "" }));
                }
                seen.sort_by(|a, b| {
                    let first = b.priority.partial_cmp(&a.priority);
                    first
                        .unwrap_or(Ordering::Equal)
                        .then(a.serial.cmp(&b.serial))
                });
                self.serial += 1;
                let mut values = Vec::new();
                for item in seen.into_iter().take(count) {
                    item.hidden = now + (number(args, 2) * 1000.) as i64;
                    item.read = self.serial;
                    values.push(item.value.clone());
                }
                self.changed = true;
                Ok(json!({ "values": values, "id": self.serial.to_string() }))
            }
            "queue_remove" => {
                // 0 is an item nobody read.
                let read = text(args, 1)?.parse().unwrap_or(0);
                if let Some(queue) = self.queues.get_mut(&name).filter(|_| read != 0) {
                    queue.retain(|item| item.read != read);
                    self.changed = true;
                }
                Ok(Value::Null)
            }
            "queue_size" => {
                let shown = args.get(1).and_then(Value::as_bool).unwrap_or(false);
                let queue = self.queues.get(&name).into_iter().flatten();
                Ok(json!(queue
                    .filter(|item| !shown || item.hidden <= now)
                    .count()))
            }
            _ => Err(format!("InvalidRequest: no call is named {op}.")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swap_only_lands_on_what_was_read() {
        let mut memory = Memory::default();
        let mut call = |op: &str, args: Value| {
            let args = args.as_array().unwrap().clone();
            memory.call_at(op, &args, 1000).unwrap()
        };
        assert_eq!(
            call("map_swap", json!(["m", "k", "1", 60, null, 0])),
            json!(true)
        );
        let serial = call("map_get", json!(["m", "k"]))["serial"].clone();
        assert_eq!(
            call("map_set", json!(["m", "k", "2", 60, 5])),
            json!(true),
            "it was there"
        );
        assert_eq!(
            call("map_swap", json!(["m", "k", "3", 60, null, serial])),
            json!(false)
        );
        let item = call("map_get", json!(["m", "k"]));
        assert_eq!((&item["value"], &item["sortKey"]), (&json!("2"), &json!(5)));
        assert_eq!(call("map_get", json!(["other", "k"])), Value::Null);
    }

    #[test]
    fn items_expire_and_reads_hide_for_a_while() {
        let mut memory = Memory::default();
        let mut call = |op: &str, args: Value, now: i64| {
            let args = args.as_array().unwrap().clone();
            memory.call_at(op, &args, now).unwrap()
        };
        call("map_set", json!(["m", "k", "1", 1, null]), 0);
        assert_ne!(call("map_get", json!(["m", "k"]), 999), Value::Null);
        assert_eq!(call("map_get", json!(["m", "k"]), 1000), Value::Null);

        for (value, priority) in [("low", 0), ("high", 9), ("later", 0)] {
            call("queue_add", json!(["q", value, 600, priority]), 0);
        }
        let none = call("queue_read", json!(["q", 4, 30, true]), 0);
        assert_eq!(none["values"], json!([]));
        let read = call("queue_read", json!(["q", 2, 30, false]), 0);
        assert_eq!(read["values"], json!(["high", "low"]));
        assert_eq!(call("queue_size", json!(["q", true]), 0), json!(1));
        // Nobody said they were done: they come back.
        assert_eq!(call("queue_size", json!(["q", true]), 30_000), json!(3));
        let read = call("queue_read", json!(["q", 1, 30, false]), 30_000);
        call("queue_remove", json!(["q", read["id"]]), 30_000);
        assert_eq!(call("queue_size", json!(["q", false]), 30_000), json!(2));
    }
}
