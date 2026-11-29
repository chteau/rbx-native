use super::*;
use serde_json::json;

fn temp_dir() -> PathBuf {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("rbx-legacy-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn details(creator: u64, description: &str) -> Value {
    json!({ "Description": description, "Creator": { "Id": creator, "CreatorType": "User" } })
}

/// Answers the first search with `hits` and later ones with nothing,
/// economy details from `details`, and logs every URL.
fn server<'a>(
    hits: Value,
    details: &'a HashMap<u64, Value>,
    log: &'a mut Vec<String>,
) -> impl FnMut(&str) -> Result<Option<Value>, Unreachable> + 'a {
    let mut first = Some(hits);
    move |url: &str| {
        log.push(url.to_string());
        if url.starts_with(SEARCH) {
            return Ok(Some(first.take().unwrap_or(json!({ "data": [] }))));
        }
        let id = url
            .trim_start_matches(&format!("{DETAILS}/"))
            .trim_end_matches("/details");
        Ok(details.get(&id.parse().unwrap()).cloned())
    }
}

#[test]
fn only_a_roblox_upload_described_as_the_path_counts() {
    let details = HashMap::from([
        (5, details(77, "\\sounds\\swordlunge.wav")),
        (6, details(1, "\\sounds\\swordslash.wav")),
        (7, details(1, "\\sounds\\swordlunge.wav")),
    ]);
    let mut log = Vec::new();
    let hits = json!({ "data": [{ "id": 5 }, { "id": 6 }, { "id": 404 }, { "id": 7 }] });

    let found = search_with(
        "Sounds/SwordLunge.wav",
        &mut server(hits, &details, &mut log),
    );

    assert_eq!(found.unwrap(), Some(7));
    assert!(log[0].starts_with(&format!(
        "{SEARCH}/3?keyword=swordlunge.wav&creatorTargetId=1"
    )));
}

#[test]
fn a_miss_tries_the_path_in_both_slash_styles() {
    let mut log = Vec::new();
    let found = search_with(
        "fonts/sword.mesh",
        &mut server(json!({ "data": [] }), &HashMap::new(), &mut log),
    );

    assert_eq!(found.unwrap(), None);
    let keywords: Vec<&str> = log
        .iter()
        .map(|url| {
            url.split("keyword=")
                .nth(1)
                .unwrap()
                .split('&')
                .next()
                .unwrap()
        })
        .collect();
    assert_eq!(
        keywords,
        ["sword.mesh", "%5Cfonts%5Csword.mesh", "fonts%2Fsword.mesh"]
    );
    assert!(log[0].starts_with(&format!("{SEARCH}/40?")));
}

#[test]
fn a_found_id_is_kept_on_disk_for_later_runs() {
    let dir = temp_dir();
    let ids = LegacyIds::new(dir.clone());
    assert_eq!(
        ids.id_for("Fonts\\Unlisted.mesh", |_| Ok(Some(99))),
        Some(99)
    );

    let next_run = LegacyIds::new(dir.clone());
    let id = next_run.id_for("fonts/unlisted.mesh", |_| panic!("searched again"));

    assert_eq!(id, Some(99));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_miss_is_searched_once_per_run_and_an_unreachable_search_every_time() {
    let dir = temp_dir();
    let ids = LegacyIds::new(dir.clone());
    let mut searches = 0;

    for _ in 0..3 {
        ids.id_for("fonts/gone.mesh", |_| {
            searches += 1;
            Ok(None)
        });
        ids.id_for("fonts/offline.mesh", |_| {
            searches += 10;
            Err(Unreachable)
        });
    }

    assert_eq!(searches, 31);
    assert!(!dir.join(FILE).exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_shipped_list_answers_before_any_search_in_either_slash_style() {
    let ids = LegacyIds::new(temp_dir());
    for path in [
        "fonts/sword.mesh",
        "\\Fonts\\Sword.mesh",
        "FONTS/SWORD.MESH",
    ] {
        assert_eq!(ids.id_for(path, |_| panic!("searched")), Some(12221720));
    }
    assert_eq!(shipped_id("textures/swordtexture.png"), Some(12224218));
    assert_eq!(shipped_id("sounds/swordlunge.wav"), Some(12222208));
    assert_eq!(shipped_id("fonts/notathing.mesh"), None);
}

#[test]
fn every_shipped_line_parses_to_a_unique_path() {
    let lines: Vec<&str> = SHIPPED
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    let list = parse(SHIPPED);
    assert!(!lines.is_empty());
    assert_eq!(list.len(), lines.len());
    let keys: HashSet<String> = list.keys().map(|path| normalize(path)).collect();
    assert_eq!(keys.len(), lines.len());
}

// Hits the real Creator Store and economy API.
#[test]
#[ignore]
fn the_live_search_finds_roblox_s_classic_sounds() {
    assert_eq!(
        search_catalog("sounds/swordlunge.wav").unwrap(),
        Some(12222208)
    );
}
