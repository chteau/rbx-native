use std::io::{Cursor, Write};

use rbx_dom::{Variant, WeakDom};

use super::{is_archive, unpack, ArchiveError};

const HEADER: &str = r#"{"kind":"header", "version":1, "digestAlgorithm":"sha-256"}"#;
const PLACE: &str = r#"{"kind":"package", "type":"place", "place":"Place.rbxl"}"#;
const PLACE_FILE: &str = r#"{"kind":"content", "path":"Place.rbxl", "objectDigest":"aaa"}"#;

fn archive(manifest: &[&str], objects: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("manifest.jsonl", stored).unwrap();
    zip.write_all(manifest.join("\n").as_bytes()).unwrap();
    for (digest, bytes) in objects {
        zip.start_file(format!("objects/{digest}"), stored).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// A place with one ModuleScript called Main.
fn place(source: &str) -> Vec<u8> {
    let mut dom = WeakDom::new();
    let storage = dom.new_instance("ReplicatedStorage", "ReplicatedStorage", None);
    let script = dom.new_instance("ModuleScript", "Main", Some(storage));
    dom.set_property(script, "Source", Variant::String(source.into()))
        .unwrap();
    rbx_binary::serialize(&dom).unwrap()
}

/// The example on Roblox's page, with the script's source in the place too.
#[test]
fn the_place_comes_out_of_the_documented_example() {
    let place = place("return 1");
    let bytes = archive(
        &[
            HEADER,
            PLACE,
            PLACE_FILE,
            r#"{"kind":"content","path":"Scripts/Main.luau","objectDigest":"bbb"}"#,
            r#"{"kind":"content","path":"Models/Tree","asset":{"id":1818,"version":3}}"#,
            r#"{"kind":"content","asset":{"id":2020,"version":1},"objectDigest":"ccc"}"#,
        ],
        &[
            ("aaa", &place),
            ("bbb", b"return 1"),
            ("ccc", b"<roblox!a dependency"),
        ],
    );
    assert!(is_archive(&bytes));
    assert_eq!(unpack(&bytes).unwrap(), place);
}

#[test]
fn a_model_without_a_name_is_found_and_a_dependency_is_not() {
    let bytes = archive(
        &[
            HEADER,
            r#"{"kind": "package", "type":"model"}"#,
            r#"{"kind":"content","asset":{"id":2020},"objectDigest":"dep"}"#,
            r#"{"kind":"content","path":"icon.png","objectDigest":"png"}"#,
            r#"{"kind":"content","objectDigest":"own"}"#,
        ],
        &[
            ("dep", b"<roblox!dependency"),
            ("png", b"\x89PNG"),
            ("own", b"<roblox!model"),
        ],
    );
    assert_eq!(unpack(&bytes).unwrap(), &b"<roblox!model"[..]);
}

#[test]
fn anything_else_is_left_alone() {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("a.txt", zip::write::SimpleFileOptions::default())
        .unwrap();
    let other_zip = zip.finish().unwrap().into_inner();
    for bytes in [
        &b"<roblox!place"[..],
        b"<roblox version=\"4\">",
        b"",
        &other_zip,
    ] {
        assert!(!is_archive(bytes));
        assert_eq!(unpack(bytes).unwrap(), bytes);
    }
}

#[test]
fn scripts_kept_outside_the_place_are_refused_not_lost() {
    let manifest = [
        HEADER,
        PLACE,
        PLACE_FILE,
        r#"{"kind":"content","path":"ReplicatedStorage/Main.server.luau","objectDigest":"bbb"}"#,
    ];
    let hollow = place("");
    let bytes = archive(&manifest, &[("aaa", &hollow), ("bbb", b"return 1")]);
    assert!(
        matches!(unpack(&bytes), Err(ArchiveError::ScriptsApart(path)) if path.contains("Main"))
    );
    // A script that is simply empty is fine.
    let bytes = archive(&manifest, &[("aaa", &hollow), ("bbb", b"\n")]);
    assert_eq!(unpack(&bytes).unwrap(), hollow);
}

#[test]
fn broken_archives_say_what_is_wrong() {
    let newer = archive(
        &[
            r#"{"kind":"header","version":2,"digestAlgorithm":"sha-256"}"#,
            PLACE,
        ],
        &[],
    );
    assert!(matches!(unpack(&newer), Err(ArchiveError::Version(2))));
    let headless = archive(&[PLACE, PLACE_FILE], &[("aaa", b"<roblox!")]);
    assert!(matches!(
        unpack(&headless),
        Err(ArchiveError::Manifest { line: 1, .. })
    ));
    let garbled = archive(&[HEADER, PLACE, "{nope"], &[]);
    assert!(matches!(
        unpack(&garbled),
        Err(ArchiveError::Manifest { line: 3, .. })
    ));
    let missing = archive(&[HEADER, PLACE, PLACE_FILE], &[]);
    assert!(matches!(unpack(&missing), Err(ArchiveError::Zip(_))));
    let nothing = archive(&[HEADER, PLACE], &[]);
    assert!(matches!(unpack(&nothing), Err(ArchiveError::Empty)));
    let place = place("return 1");
    let whole = archive(&[HEADER, PLACE, PLACE_FILE], &[("aaa", &place)]);
    assert!(unpack(&whole[..whole.len() / 2]).is_ok_and(|bytes| !bytes.starts_with(b"<roblox")));
}

/// `place("")` with the source column as Studio 0.751 writes it in an
/// archive: for the scripts in turn, a reference or what stays inline.
fn studio_place(sources: &[Option<(&str, u64)>]) -> Vec<u8> {
    let mut dom = WeakDom::new();
    let storage = dom.new_instance("ReplicatedStorage", "ReplicatedStorage", None);
    for at in 0..sources.len() {
        let script = dom.new_instance("ModuleScript", &format!("M{at}"), Some(storage));
        dom.set_property(script, "Source", Variant::String("".into()))
            .unwrap();
    }
    let plain = rbx_binary::serialize(&dom).unwrap();
    let mut out = plain[..32].to_vec();
    for chunk in rbx_binary::read_chunks(&plain[32..]) {
        let mut chunk = chunk.unwrap();
        let named = b"\x06\0\0\0Source\x01";
        if chunk.name == *b"PROP" && chunk.data[4..].starts_with(named) {
            let inline = chunk.data.split_off(4 + named.len() - 1);
            chunk.data.push(0x82);
            for source in sources {
                let Some((digest, len)) = source else {
                    chunk.data.extend([0xff; 4]);
                    continue;
                };
                chunk.data.extend([25, 0, 0, 0, 1]);
                let byte = |at| u8::from_str_radix(&digest[at..at + 2], 16).unwrap();
                chunk.data.extend((0..32).step_by(2).map(byte));
                chunk.data.extend(len.to_le_bytes());
            }
            chunk.data.extend(inline);
        }
        out.extend(chunk.name);
        for word in [0, chunk.data.len() as u32, 0] {
            out.extend(word.to_le_bytes());
        }
        out.extend(chunk.data);
    }
    out
}

const ONE: &str = "78160a44d709cac606d0bd1fc3ebd6cb";
const TWO: &str = "8cd6261d4bdfdbe0479a72996e7dd7d6";

#[test]
fn scripts_studio_keeps_apart_come_back() {
    let sources = [Some((ONE, 8)), None, Some((ONE, 8)), Some((TWO, 2))];
    let place = studio_place(&sources);
    let manifest = [HEADER, PLACE, PLACE_FILE];
    let objects: [(&str, &[u8]); 3] = [("aaa", &place), (ONE, b"return 1"), (TWO, b"  ")];
    let bytes = archive(&manifest, &objects);
    let dom = rbx_binary::deserialize(&unpack(&bytes).unwrap()).unwrap();
    let scripts = dom.get(dom.root_refs()[0]).unwrap().children();
    let read: Vec<_> = (scripts.iter())
        .map(|r| dom.get(*r).unwrap().properties().get("Source").cloned())
        .collect();
    let text = |s: &str| Some(Variant::String(s.into()));
    assert_eq!(
        read,
        [text("return 1"), text(""), text("return 1"), text("  ")]
    );
}

#[test]
fn a_script_that_is_not_there_is_an_error() {
    let manifest = [HEADER, PLACE, PLACE_FILE];
    let place = studio_place(&[Some((ONE, 8))]);
    let gone = archive(&manifest, &[("aaa", &place)]);
    assert!(matches!(unpack(&gone), Err(ArchiveError::Zip(_))));
    let other = archive(&manifest, &[("aaa", &place), (ONE, b"return")]);
    assert!(matches!(unpack(&other), Err(ArchiveError::Apart(what)) if what == "Source"));
}
