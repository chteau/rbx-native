use super::*;
use crate::export::proto::tests::{names, template};

fn library(machine: u8, page: u64) -> Vec<u8> {
    let mut program = b"\x7fELF\x02\x01\x01".to_vec();
    program.resize(16, 0);
    program.extend([3, 0, machine, 0]);
    program.resize(64 + 56, 0);
    // One piece that is loaded, described right after the header.
    program[32] = 64;
    program[54] = 56;
    program[56] = 1;
    program[64] = 1;
    program[64 + 48..64 + 56].copy_from_slice(&page.to_le_bytes());
    program
}

fn bundle(players: &[Vec<u8>]) -> Result<Vec<u8>, String> {
    let names = names(true);
    let app = App {
        id: names.id,
        title: names.title,
        icon: b"a picture",
        players,
        game: b"the game",
        network: true,
        version: names.version,
        code: names.code,
        licences: &[("OFL.txt", "free")],
    };
    let made = Template::made_up(&[
        ("BundleConfig.pb", b"config".to_vec()),
        ("base/manifest/AndroidManifest.xml", template()),
        ("base/resources.pb", Vec::new()),
        ("base/dex/classes.dex", b"code".to_vec()),
    ]);
    write(made, &app, names.admob, &UploadKey::made_up())
}

#[test]
fn a_bundle_holds_the_template_the_game_and_its_signature() {
    let players = [library(0xb7, 0x4000), library(0x3e, 0x4000)];
    let bundle = bundle(&players).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bundle)).unwrap();
    let names: Vec<String> = zip.file_names().map(str::to_owned).collect();
    for name in [
        "META-INF/MANIFEST.MF",
        "META-INF/UPLOAD.SF",
        "META-INF/UPLOAD.RSA",
        "BundleConfig.pb",
        "base/native.pb",
        "base/dex/classes.dex",
        "base/lib/arm64-v8a/librbx_player.so",
        "base/lib/x86_64/librbx_player.so",
        "base/assets/game.rbxgame",
        "base/assets/licenses/OFL.txt",
    ] {
        assert!(names.iter().any(|one| one == name), "{name}: {names:?}");
    }
    // Whoever signed the template didn't sign this.
    assert!(!names.iter().any(|name| name.contains("OLD")));
    let mut read = |name: &str| {
        let mut bytes = Vec::new();
        let mut file = zip.by_name(name).unwrap();
        std::io::Read::read_to_end(&mut file, &mut bytes).unwrap();
        bytes
    };
    assert_eq!(read("base/res/mipmap-xxxhdpi-v4/x.png"), b"a picture");
    let manifest = read("base/manifest/AndroidManifest.xml");
    let has = |text: &[u8]| manifest.windows(text.len()).any(|part| part == text);
    assert!(has(b"com.example.game") && !has(b"placeholder"));
}

#[test]
fn a_player_for_small_pages_only_is_refused() {
    let why = bundle(&[library(0xb7, 0x1000)]).unwrap_err();
    assert!(why.contains("16 KB"), "{why}");
}
