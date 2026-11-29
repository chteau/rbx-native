use super::*;

/// How the literals sit in the binary: NUL-terminated, padded to 16.
fn literals(strings: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    for s in strings {
        out.extend_from_slice(s.as_bytes());
        out.push(0);
        while out.len() % 16 != 0 {
            out.push(0);
        }
    }
    out
}

/// Hands out one byte per read, so every literal straddles a read.
struct Trickle(std::io::Cursor<Vec<u8>>);

impl Read for Trickle {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let len = buf.len().min(1);
        self.0.read(&mut buf[..len])
    }
}

#[test]
fn pairs_each_id_with_the_path_right_after_it() {
    let bytes = literals(&[
        "LegacyContentTableMx",
        "12221720",
        "rbxasset://fonts/sword.mesh",
        "12221733",
        "rbxasset://Textures/SwordTexture.png",
    ]);
    let table = scan(Trickle(std::io::Cursor::new(bytes)));
    assert_eq!(table.len(), 2);
    assert_eq!(table["fonts/sword.mesh"], 12221720);
    assert_eq!(table["textures/swordtexture.png"], 12221733);
}

#[test]
fn a_path_without_an_id_right_before_it_is_not_paired() {
    let mut bytes = literals(&["12221720", "not an id", "rbxasset://fonts/a.mesh"]);
    bytes.extend(literals(&["5"]));
    bytes.push(0xff);
    bytes.extend(literals(&[
        "rbxasset://fonts/b.mesh",
        "rbxthumb://type=Asset",
    ]));
    assert!(scan(bytes.as_slice()).is_empty());
}

#[test]
fn stops_reading_once_past_a_whole_table() {
    let mut strings = Vec::new();
    let ids: Vec<String> = (0..MIN_TABLE).map(|i| (1000 + i).to_string()).collect();
    let paths: Vec<String> = (0..MIN_TABLE)
        .map(|i| format!("rbxasset://fonts/{i}.mesh"))
        .collect();
    for (id, path) in ids.iter().zip(&paths) {
        strings.push(id.as_str());
        strings.push(path.as_str());
    }
    let mut bytes = literals(&strings);
    bytes.extend(vec![0u8; 2 * READ_PAST_TABLE as usize]);
    bytes.extend(literals(&["7", "rbxasset://fonts/late.mesh"]));
    let table = scan(bytes.as_slice());
    assert_eq!(table.len(), MIN_TABLE);
    assert!(!table.contains_key("fonts/late.mesh"));
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rbx_assets_legacy_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn full_table(extra: (&str, u64)) -> Table {
    let mut table: Table = (0..MIN_TABLE as u64)
        .map(|i| (format!("fonts/{i}.mesh"), i))
        .collect();
    table.insert(extra.0.to_string(), extra.1);
    table
}

#[test]
fn a_fresh_table_is_kept_on_disk_and_answers_the_next_run_without_a_refresh() {
    let dir = temp_dir("kept");
    let first = LegacyTable::new(dir.clone());
    let id = first.id_for("Fonts\\Sword.mesh", || {
        Some((
            "version-a".into(),
            full_table(("fonts/sword.mesh", 12221720)),
        ))
    });
    assert_eq!(id, Some(12221720));
    assert!(first.has("version-a"));

    let next = LegacyTable::new(dir.clone());
    assert_eq!(
        next.id_for("fonts/sword.mesh", || panic!("cached")),
        Some(12221720)
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_miss_refreshes_once_per_run() {
    let dir = temp_dir("once");
    let table = LegacyTable::new(dir.clone());
    let calls = std::cell::Cell::new(0);
    let refresh = || {
        calls.set(calls.get() + 1);
        None
    };
    assert_eq!(table.id_for("fonts/x.mesh", refresh), None);
    assert_eq!(table.id_for("fonts/x.mesh", refresh), None);
    assert_eq!(calls.get(), 1);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_short_scan_is_not_kept() {
    let dir = temp_dir("short");
    let table = LegacyTable::new(dir.clone());
    let short: Table = [("fonts/sword.mesh".to_string(), 1)].into();
    assert_eq!(
        table.id_for("fonts/sword.mesh", || Some(("version-a".into(), short))),
        None
    );
    assert!(!table.has("version-a"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_newest_cached_table_answers() {
    let dir = temp_dir("newest");
    let write = |version: &str, table: &Table, age: u64| {
        let path = dir.join(format!("{version}{SUFFIX}"));
        std::fs::write(&path, format(table)).unwrap();
        let when = std::time::SystemTime::now() - std::time::Duration::from_secs(age);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(when)
            .unwrap();
    };
    write("version-old", &full_table(("fonts/sword.mesh", 1)), 600);
    write("version-new", &full_table(("fonts/sword.mesh", 2)), 60);
    let table = LegacyTable::new(dir.clone());
    assert_eq!(table.id_for("fonts/sword.mesh", || None), Some(2));
    std::fs::remove_dir_all(dir).unwrap();
}

// Needs the network: the table read out of the live Studio build.
#[test]
#[ignore]
fn the_live_studio_build_names_the_classic_sword() {
    let body = rbx_net::agent()
        .get("https://clientsettings.roblox.com/v2/client-version/WindowsStudio64")
        .call()
        .unwrap()
        .body_mut()
        .read_to_string()
        .unwrap();
    let version = crate::native::client_version_upload(&body).unwrap();
    let table = scan_cdn("https://setup.rbxcdn.com", &version).unwrap();
    assert_eq!(table["fonts/sword.mesh"], 12221720);
    assert!(table.contains_key("textures/gunwaitcursor.png"));
}
