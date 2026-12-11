//! Request building and answer parsing for the signed-in routes, in the
//! shapes Studio 0.750 was seen sending and getting. Each test uses its own
//! universe, since a universe's place is looked up once per process.

use serde_json::{json, Map, Value};

use super::entries::{parse_keys, parse_revisions, parse_stores};
use super::*;
use crate::heartbeats::SessionCookie;
use crate::web::serve::serve;
use crate::{Client, CloudError};

/// The develop answer naming universe `u`'s place, `u + 1`.
fn place_reply(u: u64) -> (u16, &'static str, &'static str) {
    let body = format!(r#"{{"rootPlaceId":{}}}"#, u + 1);
    (200, "", Box::leak(body.into_boxed_str()))
}

/// A client on a loopback server answering `replies` after the place
/// lookup, and the requests it got.
fn client(
    u: u64,
    replies: Vec<(u16, &'static str, &'static str)>,
) -> (Client, std::thread::JoinHandle<Vec<String>>) {
    let session = SessionCookie::mock();
    *session.csrf.lock().unwrap() = "t".into();
    let mut all = vec![place_reply(u)];
    all.extend(replies);
    let (root, served) = serve(all);
    let client = Client::with_session(session)
        .with_apis_root(root.clone())
        .with_web_root(root);
    (client, served)
}

fn at(u: u64) -> StoreRef {
    StoreRef {
        universe_id: u,
        store: "PlayerData".into(),
        scope: "global".into(),
    }
}

fn first_line(request: &str) -> &str {
    request.lines().next().unwrap()
}

/// The JSON body of a request, compared as a value so key order is free.
fn body(request: &str) -> Value {
    serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap()
}

#[test]
fn a_write_names_the_place_and_carries_the_md5_and_metadata() {
    let (c, served) = client(
        101,
        vec![(
            200,
            "",
            r#"{"version":"V2","deleted":false,"contentLength":7,"createdTime":"T2","objectCreatedTime":"T1"}"#,
        )],
    );
    let mut attributes = Map::new();
    attributes.insert("tag".into(), json!("x"));
    let write = EntryWrite {
        value: json!({"a": 1}),
        users: vec![925308243],
        attributes,
        etag: Some("V1".into()),
    };
    let entry = c.update_entry(&at(101), "k/1", &write).unwrap();
    assert_eq!(
        (entry.etag.as_str(), entry.create_time.as_deref()),
        ("V2", Some("T1"))
    );
    let requests = served.join().unwrap();
    assert_eq!(
        first_line(&requests[0]),
        "GET /develop/v1/universes/101 HTTP/1.1"
    );
    let write = &requests[1];
    assert_eq!(
        first_line(write),
        "POST /gamepersistence/v2/persistence/101/datastores/objects/object?datastore=PlayerData&objectKey=global%2Fk%2F1 HTTP/1.1"
    );
    for header in [
        "roblox-place-id: 102",
        "roblox-universe-id: 101",
        "roblox-object-userids: [925308243]",
        r#"roblox-object-attributes: {"tag":"x"}"#,
        r#"if-match: "V1""#,
        "content-md5: u2y1xo30ZSlByvZSo2by2A==",
        "content-type: application/octet-stream",
    ] {
        assert!(
            write.to_lowercase().contains(&header.to_lowercase()),
            "{header} in {write}"
        );
    }
    assert!(write.ends_with(r#"{"a":1}"#));
}

#[test]
fn a_create_only_writes_a_missing_key() {
    let (c, served) = client(111, vec![(412, "", r#"{"a":1}"#)]);
    assert!(matches!(
        c.create_entry(&at(111), "k", &EntryWrite::default()),
        Err(CloudError::Conflict { .. })
    ));
    assert!(served.join().unwrap()[1]
        .to_lowercase()
        .contains("if-none-match: *"));
}

#[test]
fn a_read_takes_the_value_from_the_body_and_the_rest_from_headers() {
    let (c, _) = client(
        121,
        vec![(
            200,
            "etag: \"V\"\r\nroblox-object-version-id: V\r\nroblox-object-created-time: T1\r\nroblox-object-version-created-time: T2\r\nroblox-object-userids: [5]\r\nroblox-object-attributes: {\"t\":1}\r\n",
            r#"{"coins":3}"#,
        )],
    );
    let entry = c.get_entry(&at(121), "k").unwrap();
    assert_eq!(entry.value, json!({"coins": 3}));
    assert_eq!(entry.revision_id, "V");
    assert_eq!(entry.users, vec![5]);
    assert_eq!(entry.attributes["t"], json!(1));
    assert_eq!(entry.revision_create_time.as_deref(), Some("T2"));
}

#[test]
fn listings_split_scopes_and_stop_on_an_empty_cursor() {
    let keys = parse_keys(
        &json!({"keys":["global/a","season2/b/c"],"lastReturnedKey":"X"}),
        ALL_SCOPES,
    );
    assert_eq!(keys.items[1].scope, "season2");
    assert_eq!(keys.items[1].key, "b/c");
    assert_eq!(keys.next_page_token.as_deref(), Some("X"));
    let last = parse_keys(&json!({"keys": [], "lastReturnedKey": ""}), "global");
    assert_eq!(last.next_page_token, None);

    let stores =
        parse_stores(&json!({"datastores":[{"name":"a","createdTime":"T"}],"lastReturnedKey":""}));
    assert_eq!(stores.items[0].id, "a");
    let revisions =
        parse_revisions(&json!({"versions":[{"version":"V","deleted":true,"createdTime":"T"}]}));
    assert!(revisions.items[0].deleted);
    assert_eq!(revisions.items[0].revision_id, "V");
}

#[test]
fn an_increment_and_a_version_read_go_where_studio_sends_them() {
    let (c, served) = client(
        131,
        vec![
            (200, "roblox-object-version-id: V\r\n", "8"),
            (200, "roblox-object-version-id: V0\r\n", "5"),
            (200, "", r#"{"versions":[],"lastReturnedKey":""}"#),
        ],
    );
    assert_eq!(
        c.increment_entry(&at(131), "k", 3, &[], &Map::new())
            .unwrap()
            .value,
        json!(8)
    );
    c.get_entry_revision(&at(131), "k", "V0").unwrap();
    c.list_revisions(&at(131), "k", None).unwrap();
    let requests = served.join().unwrap();
    assert!(first_line(&requests[1]).starts_with("POST /gamepersistence/v2/persistence/131/datastores/objects/object/increment?datastore=PlayerData&objectKey=global%2Fk&incrementBy=3 "));
    assert!(first_line(&requests[2]).contains("&version=V0 "));
    assert!(first_line(&requests[3]).contains("/objects/object/versions?datastore=PlayerData&objectKey=global%2Fk&sortOrder=Descending&maxItemsToReturn=100 "));
}

#[test]
fn ordered_entries_use_the_v1_sorted_routes() {
    let (c, served) = client(
        141,
        vec![
            (204, "", ""),
            (200, "", r#"{"usn":"7"}"#),
            (200, "", r#"{"value":"12","usn":"12"}"#),
            (
                200,
                "",
                r#"{"entries":[{"target":"b","value":21,"usn":"21"}],"lastEvaluatedKey":"AQ"}"#,
            ),
            (204, "", ""),
        ],
    );
    let store = StoreRef {
        store: "Wins_v2".into(),
        ..at(141)
    };
    c.create_ordered(&store, "n", 7).unwrap();
    assert_eq!(c.increment_ordered(&store, "n", 5).unwrap().value, 12);
    let query = OrderedQuery {
        descending: true,
        min: Some(0),
        max: Some(100),
    };
    let page = c.list_ordered(&store, query, None).unwrap();
    assert_eq!(
        (page.items[0].value, page.next_page_token.as_deref()),
        (21, Some("AQ"))
    );
    assert!(matches!(
        c.get_ordered(&store, "zz"),
        Err(CloudError::Refused { status: 404, .. })
    ));
    let requests = served.join().unwrap();
    assert!(first_line(&requests[1]).starts_with(
        "GET /gamepersistence/v1/persistence/sorted?key=Wins_v2&scope=global&target=n "
    ));
    assert!(first_line(&requests[2]).starts_with(
        "POST /gamepersistence/v1/persistence/sorted?key=Wins_v2&scope=global&target=n "
    ));
    assert!(requests[2].ends_with("\r\n\r\n7"));
    assert!(first_line(&requests[3])
        .contains("/sorted/increment?key=Wins_v2&scope=global&target=n&by=5 "));
    assert!(first_line(&requests[4]).contains(
        "/sorted/list?key=Wins_v2&scope=global&pageSize=100&direction=dsc&minValue=0&maxValue=100 "
    ));
}

#[test]
fn sorted_maps_and_queues_use_studios_memory_routes() {
    let (c, served) = client(
        151,
        vec![
            (
                200,
                "",
                r#"{"items":[{"key":"k","data":{"x":2},"usn":"3","sortKey":5}]}"#,
            ),
            (200, "", r#"{"usn":"4","data":null,"sortKey":null}"#),
            (204, "", ""),
            (200, "", r#"{"data":[{"y":2},"z"],"id":"r1"}"#),
            (204, "", ""),
        ],
    );
    let page = c.list_map_items(151, "M", true, None, None).unwrap();
    assert_eq!(page.items[0].sort_key, Some(SortKey::Number(5.0)));
    assert_eq!(page.items[0].etag, "3");
    let write = MapItemWrite {
        value: json!({"x": 3}),
        ttl_seconds: 120,
        sort_key: Some(SortKey::Text("s".into())),
        etag: Some("3".into()),
    };
    assert_eq!(c.update_map_item(151, "M", "k", &write).unwrap().etag, "4");
    assert!(c.read_queue(151, "Q", 2, 30).unwrap().items.is_empty());
    let read = c.read_queue(151, "Q", 2, 30).unwrap();
    assert_eq!((read.items.len(), read.read_id.as_deref()), (2, Some("r1")));
    c.discard_queue_items(151, "Q", "r1").unwrap();
    let requests = served.join().unwrap();
    assert!(first_line(&requests[1])
        .starts_with("POST /ums-service/studio/sorted-map/v1/item/range?universeId=151&name=M "));
    assert_eq!(
        body(&requests[1]),
        json!({"ascending": false, "count": 100})
    );
    assert!(first_line(&requests[2])
        .starts_with("POST /ums-service/studio/sorted-map/v1/item?universeId=151&name=M&key=k "));
    assert_eq!(
        body(&requests[2]),
        json!({"data": {"x": 3}, "expect": "3", "expires": 120000, "sortKey": "s"})
    );
    assert!(first_line(&requests[3]).contains("/queue/v1/read?universeId=151&name=Q&count=2&allOrNothing=false&waitTimeout=0&invisibilityTimeout=30000 "));
    assert!(first_line(&requests[5]).contains("/queue/v1/remove?universeId=151&name=Q&id=r1 "));
}

#[test]
fn a_full_map_page_continues_just_past_its_last_item() {
    let items: Vec<Value> = (0..100)
        .map(|i| json!({"key": format!("k{i}"), "data": i, "usn": "1", "sortKey": "s"}))
        .collect();
    let reply = json!({ "items": items }).to_string();
    let (c, served) = client(
        161,
        vec![
            (200, "", Box::leak(reply.into_boxed_str())),
            (200, "", r#"{"items":[]}"#),
        ],
    );
    let page = c.list_map_items(161, "M", false, None, None).unwrap();
    let token = page.next_page_token.expect("a full page has a next one");
    c.list_map_items(161, "M", false, None, Some(&token))
        .unwrap();
    let requests = served.join().unwrap();
    assert_eq!(
        body(&requests[2]),
        json!({"ascending": true, "count": 100, "lowerBound": {"key": "k99", "sortKey": "s"}})
    );
}

#[test]
fn refusals_say_what_to_do() {
    let (c, _) = client(
        171,
        vec![
            (
                403,
                "",
                r#"{"errors":[{"code":0,"message":"Not allowed"}]}"#,
            ),
            (
                404,
                "",
                r#"{"errors":[{"code":11,"message":"The requested key does not exist.","retryable":false}]}"#,
            ),
            (409, "", r#"{"usn":null,"data":null,"sortKey":null}"#),
        ],
    );
    assert!(matches!(
        c.get_entry(&at(171), "k"),
        Err(CloudError::ApiAccessOff)
    ));
    match c.delete_entry(&at(171), "k") {
        Err(CloudError::Refused {
            status: 404,
            message,
        }) => assert!(message.contains("does not exist")),
        other => panic!("{other:?}"),
    }
    let write = MapItemWrite {
        value: json!(1),
        ttl_seconds: 1,
        sort_key: None,
        etag: Some("9".into()),
    };
    assert!(matches!(
        c.update_map_item(171, "M", "k", &write),
        Err(CloudError::Conflict { .. })
    ));
}

#[test]
fn signed_out_sends_nothing() {
    assert!(matches!(
        Client::anonymous().get_entry(&at(181), "k"),
        Err(CloudError::NotSignedIn)
    ));
}

#[test]
fn validate_entry_accepts_reasonable_write() {
    let write = EntryWrite {
        value: json!({"a": 1}),
        ..EntryWrite::default()
    };
    assert!(validate_entry("key", &write).is_ok());
    assert!(validate_entry(&"k".repeat(MAX_NAME_CHARS), &write).is_ok());
}

#[test]
fn validate_entry_rejects_bad_keys() {
    let write = EntryWrite::default();
    assert!(validate_entry("", &write).is_err());
    assert!(validate_entry(&"k".repeat(MAX_NAME_CHARS + 1), &write).is_err());
}

#[test]
fn validate_entry_rejects_oversized_value_and_attributes() {
    let big = EntryWrite {
        value: Value::String("x".repeat(MAX_VALUE_BYTES)),
        ..EntryWrite::default()
    };
    assert!(validate_entry("k", &big).is_err());
    let mut attributes = Map::new();
    attributes.insert("a".into(), Value::String("y".repeat(MAX_ATTRIBUTES_CHARS)));
    let long = EntryWrite {
        value: json!(1),
        attributes,
        ..EntryWrite::default()
    };
    assert!(validate_entry("k", &long).is_err());
}

#[test]
fn value_bytes_is_serialized_length() {
    assert_eq!(value_bytes(&json!(null)), 4);
    assert_eq!(value_bytes(&json!({"a": [1, 2]})), 13);
    assert_eq!(value_bytes(&json!("é")), 4);
}

#[test]
fn segment_percent_encodes_all_but_unreserved() {
    assert_eq!(segment("AZaz09-._~"), "AZaz09-._~");
    assert_eq!(segment("a b@c/d"), "a%20b%40c%2Fd");
    assert_eq!(segment("é"), "%C3%A9");
    assert_eq!(segment(""), "");
}

#[test]
fn a_rollback_writes_the_old_version_back_over_the_current_one() {
    let (c, served) = client(
        191,
        vec![
            (
                200,
                "roblox-object-version-id: R0\r\nroblox-object-userids: [4]\r\nroblox-object-attributes: {\"z\":\"1\"}\r\n",
                r#"{"v":0}"#,
            ),
            (200, "", r#"{"version":"R2","createdTime":"T","objectCreatedTime":"T0"}"#),
        ],
    );
    let rolled = c.rollback_entry(&at(191), "k", "R0", "R1").unwrap();
    assert_eq!(
        (rolled.value, rolled.revision_id.as_str()),
        (json!({"v": 0}), "R2")
    );
    let requests = served.join().unwrap();
    assert!(first_line(&requests[1]).ends_with("&version=R0 HTTP/1.1"));
    let write = requests[2].to_lowercase();
    assert!(write.contains(r#"if-match: "r1""#), "{write}");
    assert!(write.contains("roblox-object-userids: [4]"));
    assert!(write.ends_with(r#"{"v":0}"#));
}
