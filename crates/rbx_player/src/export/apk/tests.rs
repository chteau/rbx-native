use super::*;

fn library(machine: u8) -> Vec<u8> {
    let mut program = b"\x7fELF\x02\x01\x01".to_vec();
    program.resize(16, 0);
    program.extend([3, 0, machine, 0]);
    program.resize(3 << 20, machine);
    program
}

fn app(players: &[Vec<u8>]) -> App<'_> {
    App {
        id: "game.rbxnative.mygame",
        title: "My Game",
        icon: b"a picture",
        players,
        network: false,
        version: "1.2",
        code: 7,
        game: b"the game",
        licences: &[("OFL.txt", "free")],
    }
}

fn number(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
}

/// The files in the app: name, where the contents start, the contents.
fn files(apk: &[u8]) -> Vec<(String, usize, Vec<u8>)> {
    let end = apk.len() - 22;
    assert_eq!(&apk[end..end + 4], b"PK\x05\x06");
    let count = u16::from_le_bytes([apk[end + 10], apk[end + 11]]);
    let mut at = number(apk, end + crate::export::zip::DIRECTORY_AT);
    (0..count)
        .map(|_| {
            assert_eq!(&apk[at..at + 4], b"PK\x01\x02");
            let named = usize::from(apk[at + 28]);
            let (size, header) = (number(apk, at + 24), number(apk, at + 42));
            let name = String::from_utf8(apk[at + 46..at + 46 + named].to_vec()).unwrap();
            at += 46 + named;
            assert_eq!(&apk[header..header + 4], b"PK\x03\x04");
            let extra = usize::from(u16::from_le_bytes([apk[header + 28], apk[header + 29]]));
            let start = header + 30 + named + extra;
            (name, start, apk[start..start + size].to_vec())
        })
        .collect()
}

#[test]
fn the_app_holds_the_game_and_a_player_for_each_processor() {
    let players = [library(0xb7), library(0x3e)];
    let (key, _) = Key::new().unwrap();
    let apk = write(&app(&players), &key).unwrap();
    let files = files(&apk);
    let names: Vec<&str> = files.iter().map(|(name, ..)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "AndroidManifest.xml",
            "resources.arsc",
            "res/icon.png",
            "lib/arm64-v8a/librbx_player.so",
            "lib/x86_64/librbx_player.so",
            "assets/game.rbxgame",
            "assets/licenses/OFL.txt",
        ]
    );
    for (name, start, bytes) in &files {
        let align = if name.ends_with(".so") { PAGE } else { 4 };
        assert_eq!(start % align, 0, "{name}");
        if name.ends_with("arm64-v8a/librbx_player.so") {
            assert_eq!(*bytes, players[0]);
        }
    }
    assert!(write(&app(&[b"MZ".to_vec()]), &key).is_err());
}

/// What a phone does before it takes the app: work the digest out again
/// from the file and check it is what was signed.
#[test]
fn the_signature_covers_every_byte() {
    let (key, _) = Key::new().unwrap();
    let apk = write(&app(&[library(0xb7)]), &key).unwrap();
    let end = apk.len() - 22;
    let directory = number(&apk, end + crate::export::zip::DIRECTORY_AT);
    assert_eq!(&apk[directory - 16..directory], b"APK Sig Block 42");
    let size = number(&apk, directory - 24);
    let block = directory - size - 8;
    assert_eq!(number(&apk, block), size);
    let digest = |apk: &[u8]| {
        let mut last = apk[end..].to_vec();
        last[crate::export::zip::DIRECTORY_AT..crate::export::zip::DIRECTORY_AT + 4]
            .copy_from_slice(&(block as u32).to_le_bytes());
        signing::fingerprint(&[&apk[..block], &apk[directory..end], &last])
    };
    let signed = &apk[block..directory];
    let holds = |digest: &[u8]| signed.windows(digest.len()).any(|part| part == digest);
    assert!(holds(digest(&apk).as_ref()));
    let mut changed = apk.clone();
    changed[block - 1] ^= 1;
    assert!(!holds(digest(&changed).as_ref()));
}

#[test]
fn a_key_is_made_once_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("keys/key.pem");
    let first = Key::open(&file).map(|_| std::fs::read(&file).unwrap());
    let again = Key::open(&file).map(|_| std::fs::read(&file).unwrap());
    assert_eq!(first.unwrap(), again.unwrap());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    // Something else there is not written over.
    std::fs::write(&file, "mine").unwrap();
    assert!(Key::open(&file).is_err());
    assert_eq!(std::fs::read(&file).unwrap(), b"mine");
}

/// A text of the binary manifest, in either way they are written.
fn holds(file: &[u8], text: &str) -> bool {
    let wide: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let has = |part: &[u8]| file.windows(part.len()).any(|one| one == part);
    has(text.as_bytes()) || has(&wide)
}

/// What our own writer makes of the stand-ins is read back and becomes what
/// it makes of the game's own names.
#[test]
fn a_template_becomes_the_games_own() {
    let players = [library(0xb7)];
    let game = App {
        network: true,
        ..app(&players)
    };
    let stand_in = App {
        id: "rbxnative.placeholder.app",
        title: "RBXNATIVE_TITLE",
        version: "RBXNATIVE_VERSION",
        code: 1,
        ..app(&players)
    };
    let stand_in = App {
        network: true,
        ..stand_in
    };
    let made = manifest::manifest(&stand_in, LIBRARY);
    let names = game.names("ca-app-pub-1~2");
    let patched = patch::manifest(&made, &names).unwrap();
    for text in ["RBXNATIVE_TITLE", "RBXNATIVE_VERSION", "placeholder"] {
        assert!(!holds(&patched, text), "{text}");
    }
    assert_eq!(patched, manifest::manifest(&game, LIBRARY));

    let table = patch::resources(&manifest::resources(stand_in.id, ICON), &names);
    assert_eq!(table.unwrap(), manifest::resources(game.id, ICON));
}

/// Google's tools write some of them in UTF-8.
#[test]
fn texts_in_utf8_are_read_too() {
    let texts = ["RBXNATIVE_TITLE", "caf\u{e9}"];
    let file = manifest::chunk(0x0003, &[], &patch::pool_utf8(&texts));
    let players = [library(0xb7)];
    let game = app(&players);
    let patched = patch::manifest(&file, &game.names("")).unwrap();
    let own = [game.title.to_owned(), "caf\u{e9}".to_owned()];
    assert_eq!(
        patched,
        manifest::chunk(0x0003, &[], &manifest::strings(&own))
    );
    assert!(patch::manifest(&file[..file.len() - 4], &game.names("")).is_none());
    assert!(patch::manifest(b"no", &game.names("")).is_none());
}

#[test]
fn an_app_with_a_store_is_made_from_its_template() {
    let players = [library(0xb7)];
    let game = app(&players);
    let stand_in = App {
        id: "rbxnative.placeholder.app",
        title: "RBXNATIVE_TITLE",
        ..app(&players)
    };
    let template = Template::made_up(&[
        (MANIFEST, manifest::manifest(&stand_in, LIBRARY)),
        (TABLE, manifest::resources(stand_in.id, ICON)),
        ("classes.dex", b"code".to_vec()),
    ]);
    let (key, _) = Key::new().unwrap();
    let apk = write_from(template, &game, "", &key).unwrap();
    let files = files(&apk);
    let file = |name: &str| {
        let mut all = files.iter();
        &all.find(|(found, ..)| found == name).unwrap().2
    };
    assert_eq!(file("classes.dex"), b"code");
    assert_eq!(file("base/res/mipmap-xxxhdpi-v4/x.png"), game.icon);
    assert_eq!(file("assets/game.rbxgame"), game.game);
    assert!(holds(file(MANIFEST), game.title));
    assert!(!files.iter().any(|(name, ..)| name.starts_with("META-INF")));
}
