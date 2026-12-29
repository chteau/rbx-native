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
