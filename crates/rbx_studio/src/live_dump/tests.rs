use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use super::{cached, refresh, studio_release, with_defaults, Endpoints};

const API_DUMP_JSON: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/API-Dump.json"
));

/// A stand-in for Roblox's two hosts on loopback: the version reply names
/// `version-test`, and the dump is `dump`. Returns the base URL and the
/// paths asked for so far.
fn serve(dump: &'static str) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = asked.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let path = line.split_whitespace().nth(1).unwrap_or("").to_owned();
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).unwrap() <= 2 {
                    break;
                }
            }
            let body = match path.as_str() {
                "/version" => r#"{"version":"0.0.1","clientVersionUpload":"version-test"}"#,
                "/version-test-API-Dump.json" => dump,
                _ => "",
            };
            log.lock().unwrap().push(path);
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (base, asked)
}

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("rbx-live-dump-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn a_new_release_is_downloaded_once_and_checked_once_a_day() {
    let (base, asked) = serve(API_DUMP_JSON);
    let version_url = format!("{base}/version");
    let endpoints = Endpoints {
        version: &version_url,
        dump_base: &base,
    };
    let dir = scratch("fresh");
    let now = SystemTime::now();

    let (json, version) = refresh(&endpoints, &dir, now).unwrap().unwrap();
    assert_eq!(version, "version-test");
    assert_eq!(json.len(), API_DUMP_JSON.len());
    assert_eq!(cached(&dir).unwrap().1, "version-test");

    // Within the day: nothing asked.
    assert_eq!(refresh(&endpoints, &dir, now).unwrap(), None);
    // A day on, the release is asked for again, but it is the cached one.
    let later = now + Duration::from_secs(25 * 60 * 60);
    assert_eq!(refresh(&endpoints, &dir, later).unwrap(), None);
    assert_eq!(
        *asked.lock().unwrap(),
        [
            "/version",
            "/version-test-API-Dump.json",
            "/version-test-Full-API-Dump.json",
            "/version"
        ]
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_dump_that_looks_wrong_is_not_cached() {
    let (base, _) = serve(r#"{"Classes": [], "Enums": []}"#);
    let version_url = format!("{base}/version");
    let endpoints = Endpoints {
        version: &version_url,
        dump_base: &base,
    };
    let dir = scratch("bad");
    let error = refresh(&endpoints, &dir, SystemTime::now()).unwrap_err();
    assert!(error.contains("looks wrong"), "{error}");
    assert!(cached(&dir).is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_release_number_comes_from_the_same_reply() {
    let (base, _) = serve("");
    assert_eq!(studio_release(&format!("{base}/version")).unwrap(), "0.0.1");
}

#[test]
fn only_the_full_dumps_defaults_are_taken() {
    let dump = r#"{"Classes": [{"Name": "Part", "Members": [
        {"MemberType": "Property", "Name": "Sheen"}]}], "Enums": []}"#;
    let full = r#"{"Classes": [
        {"Name": "Part", "Members": [
            {"MemberType": "Property", "Name": "Sheen", "Default": "0.5"},
            {"MemberType": "Property", "Name": "HiddenThing", "Default": "1"}]},
        {"Name": "InternalService", "Members": []}], "Enums": []}"#;
    let with: serde_json::Value =
        serde_json::from_str(&with_defaults(dump, full).unwrap()).unwrap();
    assert_eq!(
        with["Classes"],
        serde_json::json!([{"Name": "Part", "Members": [
            {"MemberType": "Property", "Name": "Sheen", "Default": "0.5"}]}])
    );
}
