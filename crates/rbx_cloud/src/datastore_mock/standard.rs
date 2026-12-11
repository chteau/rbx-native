//! Standard data store routes (`gamepersistence` v2), in the shapes Studio
//! 0.750 was seen getting: the value as the body, its metadata in headers,
//! and a cursor even after the last page.

use serde_json::{json, Map, Value};

use super::fixture::{EntryId, Record, Rev, State};
use super::{fail, ok, raw, Reply, Request};
use crate::datastores::content_md5;

const MISSING_KEY: &str = "The requested key does not exist.";

pub(super) fn handle(st: &mut State, req: &Request, rest: &[&str]) -> Option<Reply> {
    Some(match (req.method.as_str(), rest) {
        ("GET", []) => list_stores(st, req),
        ("GET", ["objects"]) => list_keys(st, req),
        ("GET", ["objects", "object"]) => get(st, req),
        ("POST", ["objects", "object"]) => set(st, req),
        ("DELETE", ["objects", "object"]) => delete(st, req),
        ("POST", ["objects", "object", "increment"]) => increment(st, req),
        ("GET", ["objects", "object", "versions"]) => versions(st, req),
        _ => return None,
    })
}

/// `size` items from the `exclusiveStartKey` offset, and the cursor Roblox
/// sends with them: there is one after the last page too.
fn page<T: Clone>(items: &[T], req: &Request) -> (Vec<T>, String) {
    let size = req
        .q("maxItemsToReturn")
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(32);
    let start = req
        .q("exclusiveStartKey")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0)
        .min(items.len());
    let end = (start + size).min(items.len());
    let cursor = if end > start {
        end.to_string()
    } else {
        String::new()
    };
    (items[start..end].to_vec(), cursor)
}

/// `(store, scope, key)` from `datastore` and `objectKey` (`scope/key`).
fn entry_id(req: &Request) -> Option<EntryId> {
    let (scope, key) = req.q("objectKey")?.split_once('/')?;
    Some((
        req.q("datastore")?.to_owned(),
        scope.to_owned(),
        key.to_owned(),
    ))
}

fn version_json(rec: &Record, rev: &Rev) -> Value {
    json!({
        "version": rev.id,
        "deleted": false,
        "contentLength": rev.value.to_string().len(),
        "createdTime": rev.time,
        "objectCreatedTime": rec.created,
    })
}

fn entry_reply(rec: &Record, rev: &Rev) -> Reply {
    let mut reply = raw(&rev.value)
        .with("etag", format!("\"{}\"", rev.id))
        .with("roblox-object-version-id", rev.id.clone())
        .with("roblox-object-created-time", rec.created.clone())
        .with("roblox-object-version-created-time", rev.time.clone());
    if !rev.users.is_empty() {
        reply = reply.with("roblox-object-userids", json!(rev.users).to_string());
    }
    if !rev.attributes.is_empty() {
        reply = reply.with(
            "roblox-object-attributes",
            Value::Object(rev.attributes.clone()).to_string(),
        );
    }
    reply
}

fn metadata(req: &Request) -> (Vec<u64>, Map<String, Value>) {
    let header = |name| req.header(name).unwrap_or("null");
    (
        serde_json::from_str(header("roblox-object-userids")).unwrap_or_default(),
        serde_json::from_str(header("roblox-object-attributes")).unwrap_or_default(),
    )
}

fn list_stores(st: &State, req: &Request) -> Reply {
    let prefix = req.q("prefix").unwrap_or_default();
    let all: Vec<Value> = st
        .stores
        .iter()
        .filter(|s| !s.deleted && s.name.starts_with(prefix))
        .map(|s| json!({"name": s.name, "createdTime": s.created, "updatedTime": s.created}))
        .collect();
    let (items, cursor) = page(&all, req);
    ok(json!({"datastores": items, "lastReturnedKey": cursor}))
}

fn list_keys(st: &State, req: &Request) -> Reply {
    let store = req.q("datastore").unwrap_or_default();
    let prefix = req.q("prefix").unwrap_or_default();
    let all: Vec<String> = st
        .entries
        .keys()
        .filter(|(ds, _, _)| ds == store)
        .map(|(_, sc, key)| format!("{sc}/{key}"))
        .filter(|id| id.starts_with(prefix))
        .collect();
    let (items, cursor) = page(&all, req);
    ok(json!({"keys": items, "lastReturnedKey": cursor}))
}

fn get(st: &State, req: &Request) -> Reply {
    let Some(rec) = entry_id(req).and_then(|id| st.entries.get(&id)) else {
        return fail(404, 11, MISSING_KEY);
    };
    let rev = match req.q("version") {
        None => rec.revs.last(),
        Some(wanted) => rec.revs.iter().find(|v| v.id == wanted),
    };
    match rev {
        Some(rev) => entry_reply(rec, rev),
        None => fail(404, 12, "The requested version does not exist."),
    }
}

fn store_rev(st: &mut State, id: EntryId, rev: Rev) -> Value {
    let rec = st.entries.entry(id).or_insert_with(|| Record {
        created: rev.time.clone(),
        revs: Vec::new(),
    });
    let json = version_json(rec, &rev);
    rec.revs.push(rev);
    json
}

fn set(st: &mut State, req: &Request) -> Reply {
    let Some(id) = entry_id(req) else {
        return fail(400, 1, "The objectKey is missing its scope.");
    };
    if req.header("content-md5") != Some(content_md5(&req.body).as_str()) {
        return fail(400, 16, "The request is missing Content-MD5 header.");
    }
    let Ok(value) = serde_json::from_slice::<Value>(&req.body) else {
        return fail(400, 1, "The value is not JSON.");
    };
    if let Some(current) = st.entries.get(&id).and_then(|rec| rec.revs.last()) {
        let stale = req
            .header("if-match")
            .is_some_and(|etag| etag.trim_matches('"') != current.id);
        if stale || req.header("if-none-match") == Some("*") {
            return entry_reply(&st.entries[&id], current).with_status(412);
        }
    } else if req.header("if-match").is_some() {
        return fail(404, 11, MISSING_KEY);
    }
    let (users, attributes) = metadata(req);
    let rev = st.new_rev(value, users, attributes);
    ok(store_rev(st, id, rev))
}

fn increment(st: &mut State, req: &Request) -> Reply {
    let (Some(id), Some(amount)) = (
        entry_id(req),
        req.q("incrementBy").and_then(|n| n.parse::<i64>().ok()),
    ) else {
        return fail(400, 1, "The increment must be an integer.");
    };
    let existing = st
        .entries
        .get(&id)
        .and_then(|rec| rec.revs.last())
        .map(|v| v.value.clone());
    let value = match existing.as_ref().map(Value::as_i64) {
        None => json!(amount),
        Some(Some(n)) => json!(n.saturating_add(amount)),
        Some(None) => return fail(400, 3, "The existing value is not an integer."),
    };
    let (users, attributes) = metadata(req);
    let rev = st.new_rev(value, users, attributes);
    store_rev(st, id.clone(), rev);
    let rec = &st.entries[&id];
    entry_reply(rec, rec.revs.last().expect("a revision was just stored"))
}

fn delete(st: &mut State, req: &Request) -> Reply {
    match entry_id(req).and_then(|id| st.entries.remove(&id)) {
        Some(rec) => raw(&rec.revs.last().map_or(Value::Null, |v| v.value.clone())),
        None => fail(404, 11, MISSING_KEY),
    }
}

fn versions(st: &State, req: &Request) -> Reply {
    let Some(rec) = entry_id(req).and_then(|id| st.entries.get(&id)) else {
        return ok(json!({"versions": [], "lastReturnedKey": ""}));
    };
    let mut all: Vec<Value> = rec.revs.iter().map(|v| version_json(rec, v)).collect();
    if req.q("sortOrder") == Some("Descending") {
        all.reverse();
    }
    let (items, cursor) = page(&all, req);
    ok(json!({"versions": items, "lastReturnedKey": cursor}))
}
