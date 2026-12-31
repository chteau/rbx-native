//! What a running game can reach. Closing off is for the whole process and
//! for good, so this is one test in a program of its own: everything is set
//! up to be found, the door is shut, and nothing is found.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rbx_assets::{
    AssetCache, AssetFetcher, AssetRef, AssetResolver, FetchError, NativeContent, Sober,
};
use rbx_dom::Variant;
use rbx_multiplayer::{lan, Host, HostSetup, Identity, Reason, Relay};
use rbx_player::bundle::{self, Bundle, Meta};
use rbx_player::game::{Game, Start};
use rbx_player::store::close_off;

const FILE: &str = "textures/ui/something.png";

/// Stands for Roblox's web API: a game must never ask it.
struct Web(Arc<AtomicBool>);

impl AssetFetcher for Web {
    fn fetch_id(&self, _: u64) -> Result<Vec<u8>, FetchError> {
        self.0.store(true, Ordering::SeqCst);
        Ok(b"from the web".to_vec())
    }
}

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// Every file under `dir`, to see that nothing was added.
fn files(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![dir.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            match entry.path().is_dir() {
                true => folders.push(entry.path()),
                false => found.push(entry.path()),
            }
        }
    }
    found.sort();
    found
}

/// A place whose server script asks the web, and says how that went.
fn place(port: u16) -> Vec<u8> {
    let mut dom = rbx_sim::conformance::bare_place();
    let mut services = dom.root_refs().iter().copied();
    let scripts = services
        .find(|&s| dom.get(s).unwrap().class() == "ServerScriptService")
        .unwrap();
    let http = dom.new_instance("HttpService", "HttpService", None);
    dom.set_property(http, "HttpEnabled", Variant::Bool(true))
        .unwrap();
    let script = dom.new_instance("Script", "Ask", Some(scripts));
    let source = format!(
        "local http = game:GetService('HttpService')\n\
         local ok = pcall(function() return http:GetAsync('http://127.0.0.1:{port}/') end)\n\
         print('asked', ok)"
    );
    dom.set_property(script, "Source", Variant::String(source))
        .unwrap();
    rbx_binary::serialize(&dom).unwrap()
}

#[test]
fn a_running_game_reaches_nothing_but_its_own_files() {
    // A home with everything a player could be tempted by. Set before any
    // thread starts, and this is the only test in the program.
    let home = tempfile::tempdir().unwrap();
    let cache = home.path().join("cache");
    let local = home.path().join("local");
    std::env::set_var("HOME", home.path());
    std::env::set_var("XDG_CACHE_HOME", &cache);
    std::env::set_var("XDG_CONFIG_HOME", home.path().join("config"));
    std::env::set_var("LOCALAPPDATA", &local);
    std::env::set_var("RBX_API_KEY", "not-a-key");
    let keyring = home.path().join("keyring.json");
    std::env::set_var("RBX_NATIVE_KEYRING", format!("file:{}", keyring.display()));
    rbx_cloud::keyring::file_write(
        &keyring,
        rbx_cloud::keyring::SESSION_URL,
        "someone",
        b"not-a-session",
    )
    .unwrap();
    let assets = cache.join("rbx-native/assets");
    put(&assets.join("ids/77"), b"a cached asset");
    put(&assets.join("native").join(FILE), b"a cached Studio file");
    put(
        &local.join("Roblox/Versions/version-1/content").join(FILE),
        b"an installed Studio file",
    );
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let visited = Arc::new(AtomicBool::new(false));
    let seen = visited.clone();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            seen.store(true, Ordering::SeqCst);
            let _ = stream.read(&mut [0; 1024]);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhi");
        }
    });

    // It is all there to be found while the door is open.
    let open = AssetCache::new(None).unwrap();
    assert_eq!(open.get_id(77).unwrap(), b"a cached asset");
    assert_eq!(open.get_native(FILE).unwrap(), b"a cached Studio file");
    assert!(rbx_cloud::keyring::stored_session().is_some());
    assert!(rbx_cloud::ApiKey::from_env_or_config().is_some());
    let before = files(home.path());

    let meta = Meta {
        title: "Test".into(),
        ..Meta::default()
    };
    let packed = [(AssetRef::Id(9001), b"mine".to_vec())];
    let path = home.path().join("game");
    std::fs::write(&path, bundle::write(&meta, &place(port), &packed).unwrap()).unwrap();
    let bundle = Bundle::open(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert!(close_off(&bundle));
    assert!(!close_off(&bundle), "it can't be done over");
    // A game for one player: not even the multiplayer's socket opens.
    let host = Host::open(HostSetup {
        identity: Identity::fleeting(),
        relay: Relay::None,
        port: 0,
        game: bundle.meta.together.game(),
        lan: true,
        per_address: 1,
        names: Vec::new(),
    });
    assert_eq!(host.err(), Some(Reason::NotAllowed));
    let search = lan::Search::start(&bundle.meta.together.game());
    assert_eq!(search.err(), Some(Reason::NotAllowed));

    // The cache, the installs and the packages: gone, old handles too.
    for cache in [open, AssetCache::new(None).unwrap()] {
        assert_eq!(cache.get_id(77), None);
        assert_eq!(cache.get_native(FILE), None);
        assert!(!cache.contains(&AssetRef::Id(77)));
        cache.put_id(78, b"new").unwrap();
    }
    assert!(rbx_assets::cache_root().is_none());
    assert!(Sober::new().is_none());
    assert!(!Sober::is_installed());

    // A resolver with a fetcher that would answer never asks it.
    let asked = Arc::new(AtomicBool::new(false));
    let cache = AssetCache::new(None).unwrap();
    let native = NativeContent::new(assets.join("native-packages"));
    let resolver = AssetResolver::new(cache, Box::new(Web(asked.clone())), native);
    let mine = resolver.resolve(&AssetRef::Id(9001)).unwrap();
    assert_eq!(mine.bytes, b"mine");
    for blocked in [
        AssetRef::Id(77),
        AssetRef::Id(79),
        AssetRef::Native(FILE.into()),
        AssetRef::Native("sounds/electronicpingshort.wav".into()),
        AssetRef::Thumb("type=Asset&id=1&w=150&h=150".into()),
    ] {
        assert!(resolver.resolve(&blocked).is_err(), "{blocked:?}");
    }
    let face = AssetRef::Native("textures/face.png".into());
    assert!(resolver.resolve(&face).is_ok(), "our own stand-in");
    let died = AssetRef::Native("sounds/uuhhh.mp3".into());
    let ours = AssetRef::Native("rbxnative/sounds/out.wav".into());
    assert_eq!(
        resolver.resolve(&died).unwrap().bytes,
        resolver.resolve(&ours).unwrap().bytes
    );
    assert!(!asked.load(Ordering::SeqCst));

    // No key, no sign-in, no network, and no way to turn it back on.
    assert!(rbx_cloud::keyring::stored_session().is_none());
    assert!(rbx_cloud::keyring::stored_api_key().is_none());
    assert!(rbx_cloud::ApiKey::from_env_or_config().is_none());
    assert!(rbx_cloud::session::current().is_none());
    rbx_net::set_forced(false);
    rbx_net::set_detected(false);
    assert!(rbx_net::is_offline());
    assert!(rbx_net::blocks("apis.roblox.com") && rbx_net::blocks("localhost"));
    let url = format!("http://127.0.0.1:{port}/");
    assert!(rbx_net::agent().get(&url).call().is_err());

    // And a game's own scripts are inside with everything else.
    let game = Game::start(bundle.place().to_vec(), Start::default()).unwrap();
    let mut printed = Vec::new();
    let mut joined = false;
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(60) {
        while let Some(frame) = game.frame() {
            assert_eq!(frame.ended, None);
            joined |= frame.world.is_some();
            printed.extend(frame.output);
        }
        if joined && printed.iter().any(|line| line.contains("asked")) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(game);
    assert!(joined, "the player never joined");
    assert!(
        printed.iter().any(|line| line.contains("asked false")),
        "{printed:?}"
    );
    assert!(!visited.load(Ordering::SeqCst), "something got out");
    assert_eq!(files(home.path()), before, "nothing was written");
}
