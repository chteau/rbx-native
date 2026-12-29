use rbx_dom::{Content, Variant, WeakDom};

use super::*;
use crate::bundle::Bundle;
use crate::policy::{Reason, Verdict};
use crate::together::Login;

/// A place whose one decal shows asset 9001.
fn place() -> Vec<u8> {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let part = dom.new_instance("Part", "Sign", Some(workspace));
    let decal = dom.new_instance("Decal", "Picture", Some(part));
    let texture = Variant::Content(Content::Uri("rbxassetid://9001".into()));
    dom.set_property(decal, "Texture", texture).unwrap();
    rbx_binary::serialize(&dom).unwrap()
}

/// Just enough of a Windows program to have a subsystem.
fn windows_program() -> Vec<u8> {
    let mut program = vec![0; 0x200];
    program[..2].copy_from_slice(b"MZ");
    program[0x3c] = 0x80;
    program[0x80..0x84].copy_from_slice(b"PE\0\0");
    program[0x80 + 92] = 3;
    program
}

struct Setup {
    dir: tempfile::TempDir,
    place: Vec<u8>,
    claims: Claims,
    replace: bool,
    not_keys: Vec<String>,
    stores: Stores,
    icon: Vec<u8>,
}

impl Setup {
    fn new() -> Setup {
        Setup {
            dir: tempfile::tempdir().unwrap(),
            place: place(),
            claims: Claims::default(),
            replace: false,
            not_keys: Vec::new(),
            stores: Stores::default(),
            icon: Vec::new(),
        }
    }

    fn export(&self, program: &[u8], target: Target) -> Result<(PathBuf, Report), ExportError> {
        self.export_for(program, target, None)
    }

    fn export_for(
        &self,
        program: &[u8],
        target: Target,
        play: Option<&Play>,
    ) -> Result<(PathBuf, Report), ExportError> {
        let player = self.dir.path().join("player");
        std::fs::write(&player, program).unwrap();
        export(&Request {
            style: Default::default(),
            body: None,
            replace: self.replace,
            place: &self.place,
            player: &player,
            target,
            out: &self.dir.path().join("out"),
            title: "My: Game",
            icon: &self.icon,
            id: None,
            key: &self.dir.path().join("key.pem"),
            claims: &self.claims,
            play,
            not_keys: &self.not_keys,
            stores: &self.stores,
        })
    }
}

#[test]
fn an_exported_player_carries_the_place_and_only_what_is_ours_or_yours() {
    let mut setup = Setup::new();
    let (app, report) = setup.export(b"\x7fELF program", Target::Linux).unwrap();
    assert_eq!(app.file_name().unwrap(), "My_ Game");
    let bundle = Bundle::open(&app).unwrap();
    assert_eq!(bundle.place(), setup.place);
    assert_eq!(bundle.meta.title, "My: Game");
    assert_eq!(bundle.assets().count(), 0);
    assert!(report.entries.iter().any(|e| {
        e.name == "rbxassetid://9001" && e.verdict == Verdict::Blocked(Reason::Unconfirmed)
    }));
    let licences = app.parent().unwrap().join("licenses");
    assert!(licences.join("OFL-Manrope.txt").is_file());

    setup.dir = tempfile::tempdir().unwrap();
    setup.claims.confirm(9001, b"picture".to_vec());
    let (app, _) = setup.export(b"\x7fELF program", Target::Linux).unwrap();
    let bundle = Bundle::open(&app).unwrap();
    assert_eq!(bundle.assets().count(), 1);
}

#[cfg(unix)]
#[test]
fn it_may_be_run() {
    use std::os::unix::fs::PermissionsExt;
    let setup = Setup::new();
    let (app, _) = setup.export(b"\x7fELF program", Target::Linux).unwrap();
    let mode = std::fs::metadata(app).unwrap().permissions().mode();
    assert_eq!(mode & 0o111, 0o111);
}

#[test]
fn a_windows_game_opens_no_console() {
    let setup = Setup::new();
    let (app, _) = setup.export(&windows_program(), Target::Windows).unwrap();
    assert_eq!(app.extension().unwrap(), "exe");
    assert_eq!(std::fs::read(&app).unwrap()[0x80 + 92], 2);
    assert!(Bundle::open(&app).is_ok());
}

#[test]
fn a_mac_player_stays_as_it_was_signed() {
    let setup = Setup::new();
    let program = [0xcf, 0xfa, 0xed, 0xfe, 1, 2, 3];
    let (app, _) = setup.export(&program, Target::MacOs).unwrap();
    let contents = app.join("Contents");
    let inside = std::fs::read(contents.join("MacOS/My_ Game")).unwrap();
    assert_eq!(inside, program);
    assert!(Bundle::open(&contents.join("Resources").join(SIDECAR)).is_ok());
    let plist = std::fs::read_to_string(contents.join("Info.plist")).unwrap();
    assert!(plist.contains("game.rbxnative.mygame"));
}

#[test]
fn a_wrong_or_used_player_is_refused() {
    let setup = Setup::new();
    let wrong = setup.export(b"MZ", Target::Linux);
    assert!(matches!(wrong, Err(ExportError::Player(..))));

    let (app, _) = setup.export(b"\x7fELF program", Target::Linux).unwrap();
    let used = std::fs::read(app).unwrap();
    let again = setup.export(&used, Target::Linux);
    assert!(matches!(again, Err(ExportError::Taken(_))));
    let twice = setup.export(b"\x7fELF program", Target::Linux);
    assert!(matches!(twice, Err(ExportError::Exists(_))));
}

#[test]
fn an_export_replaces_an_earlier_one_and_nothing_else() {
    let mut setup = Setup::new();
    let (app, _) = setup.export(b"\x7fELF one", Target::Linux).unwrap();
    let mine = app.with_file_name("notes.txt");
    std::fs::write(&mine, b"keep me").unwrap();
    setup.replace = true;
    let (again, _) = setup.export(b"\x7fELF two", Target::Linux).unwrap();
    assert_eq!(again, app);
    assert!(std::fs::read(&app).unwrap().starts_with(b"\x7fELF two"));
    assert_eq!(std::fs::read(&mine).unwrap(), b"keep me");

    // A folder of the same name that isn't an export is never touched.
    let folder = app.parent().unwrap();
    std::fs::remove_dir_all(folder.join("licenses")).unwrap();
    let refused = setup.export(b"\x7fELF three", Target::Linux);
    assert!(matches!(refused, Err(ExportError::Exists(_))));
    assert!(std::fs::read(&app).unwrap().starts_with(b"\x7fELF two"));
}

#[test]
fn a_title_never_leaves_its_folder() {
    assert_eq!(file_name("../../etc/passwd"), "______etc_passwd");
    assert_eq!(file_name("con"), "Game con");
    assert_eq!(file_name("com1"), "Game com1");
    assert_eq!(file_name(""), "Game");
}

#[test]
fn a_program_with_no_known_header_is_left_alone() {
    for mut program in [vec![], b"MZ".to_vec(), vec![0xff; 0x100]] {
        let before = program.clone();
        hide_console(&mut program);
        assert_eq!(program, before);
    }
}

#[test]
fn an_icon_reads_whatever_its_colours() {
    let face = rbx_assets::AssetRef::Native("textures/face.png".into());
    let png = replace::bytes(&face).unwrap();
    let (rgba, width, height) = read_icon(&png).unwrap();
    assert_eq!(rgba.len(), (width * height * 4) as usize);
    assert!(read_icon(b"not a picture").is_err());
}

#[test]
fn an_android_app_carries_the_same_bundle() {
    let setup = Setup::new();
    let mut library = b"\x7fELF\x02\x01\x01".to_vec();
    library.resize(16, 0);
    library.extend([3, 0, 0xb7, 0]);
    let (app, _) = setup.export(&library, Target::Android).unwrap();
    assert_eq!(app.file_name().unwrap(), "My_ Game.apk");
    let apk = std::fs::read(&app).unwrap();
    let at = |what: &[u8]| apk.windows(what.len()).position(|part| part == what);
    let name = at(b"assets/game.rbxgame").unwrap();
    let text = at(b"assets/licenses/").unwrap();
    assert!(name < text);
    assert!(setup.dir.path().join("key.pem").is_file());
    // A Linux program is not a library a phone can load.
    let setup = Setup::new();
    let program = b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0\x02\0\x3e\0";
    assert!(setup.export(program, Target::Android).is_err());
}

/// The start of an Apple program for `platform`.
fn apple_program(platform: u32) -> Vec<u8> {
    let mut program = vec![0xcf, 0xfa, 0xed, 0xfe];
    program.resize(32, 0);
    program[16] = 2;
    // Some other command first, then the one that says what it is for.
    for field in [0x19, 16, 0, 0, 0x32, 24, platform, 0, 0, 0] {
        program.extend(u32::to_le_bytes(field));
    }
    program
}

#[test]
fn an_ios_app_is_the_player_and_the_bundle_in_one_zip() {
    let setup = Setup::new();
    let (app, _) = setup.export(&apple_program(2), Target::Ios).unwrap();
    assert_eq!(app.file_name().unwrap(), "My_ Game.ipa");
    let ipa = std::fs::read(&app).unwrap();
    let has = |what: &str| ipa.windows(what.len()).any(|part| part == what.as_bytes());
    for file in [
        "Info.plist",
        "My_ Game",
        SIDECAR,
        "licenses/OFL-Manrope.txt",
    ] {
        assert!(has(&format!("Payload/My_ Game.app/{file}")), "{file}");
    }
    assert!(has("<string>game.rbxnative.mygame</string>"));
    assert!(has("<string>ExtendedGamepad</string>"));
}

#[test]
fn an_ios_app_has_its_icon_at_every_size_and_as_a_catalog() {
    let face = rbx_assets::AssetRef::Native("textures/face.png".into());
    let mut setup = Setup::new();
    let (app, _) = setup.export(&apple_program(2), Target::Ios).unwrap();
    let catalog = app.with_file_name(icons::CATALOG);
    assert!(!catalog.exists(), "nothing was picked");

    setup.icon = replace::bytes(&face).unwrap().to_vec();
    setup.replace = true;
    let (app, _) = setup.export(&apple_program(2), Target::Ios).unwrap();
    let ipa = std::fs::read(&app).unwrap();
    let has = |what: &str| ipa.windows(what.len()).any(|part| part == what.as_bytes());
    for file in [
        "AppIcon60x60@2x.png",
        "AppIcon60x60@3x.png",
        "AppIcon76x76@2x~ipad.png",
        "AppIcon83.5x83.5@2x~ipad.png",
    ] {
        assert!(has(&format!("Payload/My_ Game.app/{file}")), "{file}");
    }
    assert!(has("<key>CFBundleIcons~ipad</key>"));
    let picture = catalog.join(icons::ICON_SET).join("AppIcon.png");
    let (_, width, height) = read_icon(&std::fs::read(&picture).unwrap()).unwrap();
    assert_eq!((width, height), (1024, 1024));

    // Without one again, the old one doesn't stay behind.
    setup.icon.clear();
    setup.export(&apple_program(2), Target::Ios).unwrap();
    assert!(!picture.exists());
}

#[test]
fn a_phones_player_and_a_macs_are_told_apart() {
    let (phone, mac) = (apple_program(2), apple_program(1));
    assert!(Setup::new().export(&mac, Target::Ios).is_err());
    assert!(Setup::new().export(&phone, Target::MacOs).is_err());
    assert!(Setup::new().export(&mac, Target::MacOs).is_ok());
}

#[test]
fn the_libraries_notices_come_along() {
    let setup = Setup::new();
    std::fs::write(setup.dir.path().join(LIBRARIES), "their notices").unwrap();
    let (app, _) = setup.export(b"\x7fELF program", Target::Linux).unwrap();
    let copied = app.with_file_name("licenses").join(LIBRARIES);
    assert_eq!(std::fs::read_to_string(copied).unwrap(), "their notices");
}

#[test]
fn every_title_gets_an_id_the_systems_take() {
    assert_eq!(app_id("My: Game"), "game.rbxnative.mygame");
    assert_eq!(app_id("2 Fast"), "game.rbxnative.g2fast");
    assert_ne!(
        app_id("\u{30b2}\u{30fc}\u{30e0}"),
        app_id("\u{904a}\u{622f}")
    );
    for title in ["My: Game", "2 Fast", "\u{30b2}", "!!"] {
        assert!(is_app_id(&app_id(title)), "{title}");
    }
    assert!(is_app_id("com.you.game"));
    for id in [
        "game",
        "com..game",
        "com.2d.game",
        "com.a b",
        "com.you.game\"/>",
    ] {
        assert!(!is_app_id(id), "{id}");
    }
}

fn play<'a>(mode: Mode, servers: &'a [String], key: &'a Path) -> Play<'a> {
    Play {
        mode,
        seats: 12,
        servers,
        relays: &[],
        program: None,
        key,
        logins: &[],
    }
}

/// A place with something only a server may know in every spot it can be,
/// and a client script.
fn secretive() -> Vec<u8> {
    let mut dom = rbx_sim::conformance::bare_place();
    let find = |dom: &WeakDom, class: &str| {
        let is = |r: &rbx_dom::Ref| dom.get(*r).is_some_and(|i| i.class() == class);
        dom.root_refs().iter().copied().find(is).unwrap()
    };
    let workspace = find(&dom, "Workspace");
    let storage = find(&dom, "ServerStorage");
    let scripts = find(&dom, "ServerScriptService");
    let replicated = find(&dom, "ReplicatedStorage");
    let folder = dom.new_instance("Folder", "SecretFolder", Some(storage));
    for (class, parent, source) in [
        ("Script", workspace, "print('SECRET in the world')"),
        ("Script", scripts, "print('SECRET script')"),
        ("ModuleScript", folder, "return 'SECRET module'"),
        ("ModuleScript", replicated, "return 'shared by both'"),
    ] {
        let script = dom.new_instance(class, class, Some(parent));
        dom.set_property(script, "Source", Variant::String(source.into()))
            .unwrap();
    }
    rbx_binary::serialize(&dom).unwrap()
}

#[test]
fn players_never_get_what_only_the_server_has() {
    let mut setup = Setup::new();
    setup.place = secretive();
    let key = setup.dir.path().join("keys/server.key");
    let servers = ["Europe=play.example.com:7777".to_owned()];
    let play = play(Mode::Server, &servers, &key);
    let (app, _) = setup
        .export_for(b"\x7fELF player", Target::Linux, Some(&play))
        .unwrap();

    let players = Bundle::open(&app).unwrap();
    let mut dom = rbx_sim::load::parse_place(players.place()).unwrap();
    let mut left: Vec<_> = dom.root_refs().to_vec();
    let mut sources = Vec::new();
    while let Some(at) = left.pop() {
        let instance = dom.get(at).unwrap();
        assert_ne!(instance.name(), "SecretFolder");
        if let Some(Variant::String(source)) = instance.properties().get("Source") {
            sources.push(source.clone());
        }
        left.extend(instance.children());
    }
    sources.retain(|source| !source.is_empty());
    assert_eq!(sources, ["return 'shared by both'"]);
    // Written out again without compression to hide behind.
    let text = rbx_xml::serialize(&dom).unwrap();
    assert!(text.contains("shared by both"));
    assert!(!text.to_lowercase().contains("secret"), "{text}");
    dom.take_changes();

    let folder = app.parent().unwrap().with_file_name("My_ Game server");
    let server = server_bundle(&folder).unwrap();
    assert_eq!(server.place(), setup.place);
    assert_eq!(server.meta.together, players.meta.together);
    let together = &players.meta.together;
    assert_eq!((together.mode, together.seats), (Mode::Server, 12));
    let own = rbx_multiplayer::Identity::at(&folder.join(SERVER_KEY)).unwrap();
    assert_eq!(together.servers[0].name, "Europe");
    assert_eq!(together.servers[0].ticket.host(), own.key());
    // Both ends agree on the texts they share.
    let before = rbx_sim::load::parse_place(&setup.place).unwrap();
    assert!(rbx_sim::Shelf::of(&before).same(&rbx_sim::Shelf::of(&dom)));
}

#[test]
fn friends_and_solo_copies_keep_everything() {
    let mut setup = Setup::new();
    setup.place = secretive();
    let key = setup.dir.path().join("server.key");
    let friends = play(Mode::Friends, &[], &key);
    let (app, _) = setup
        .export_for(b"\x7fELF player", Target::Linux, Some(&friends))
        .unwrap();
    let bundle = Bundle::open(&app).unwrap();
    assert_eq!(bundle.place(), setup.place);
    assert_eq!(bundle.meta.together.mode, Mode::Friends);
    assert!(!key.exists(), "only a server has a key");
    let nonsense = ["play.example.com".to_owned()];
    let wrong = play(Mode::Server, &nonsense, &key);
    let again = setup.export_for(&windows_program(), Target::Windows, Some(&wrong));
    assert!(matches!(again, Err(ExportError::Play(_))));
}

mod selling;

#[test]
fn a_key_in_the_place_stops_the_export_until_it_is_gone_or_fine() {
    let mut setup = Setup::new();
    let mut dom = WeakDom::new();
    let service = dom.new_instance("ServerScriptService", "ServerScriptService", None);
    let script = dom.new_instance("Script", "Shop", Some(service));
    let key = format!("sk-ant-{}", "aB3dE6gH9jK2mN5pQ8sT1vW4yZ7");
    let source = Variant::String(format!("local key = '{key}'"));
    dom.set_property(script, "Source", source).unwrap();
    setup.place = rbx_binary::serialize(&dom).unwrap();
    let refused = setup.export(b"\x7fELF program", Target::Linux);
    let Err(ExportError::Keys(leaks)) = &refused else {
        panic!("it was exported");
    };
    let mark = leaks[0].mark.clone();
    let why = refused.err().unwrap().to_string();
    assert!(why.contains("ServerScriptService.Shop, line 1"), "{why}");
    assert!(why.contains(&mark) && !why.contains(&key), "{why}");
    assert!(
        !setup.dir.path().join("out").exists(),
        "nothing was written"
    );
    setup.not_keys = vec![mark];
    assert!(setup.export(b"\x7fELF program", Target::Linux).is_ok());
}

#[test]
fn an_iphone_that_offers_a_login_offers_apples() {
    let key = Path::new("server.key");
    let mut play = play(Mode::Server, &[], key);
    assert!(play.logins_on(Target::Ios).is_empty(), "guests need none");
    play.logins = &[Login::Discord];
    assert_eq!(play.logins_on(Target::Linux), [Login::Discord]);
    assert_eq!(play.logins_on(Target::Ios), [Login::Apple, Login::Discord]);
    play.mode = Mode::Friends;
    let friends = play.together("com.you.game", b"place", Target::Linux);
    assert!(matches!(friends, Err(ExportError::Play(_))));
}
