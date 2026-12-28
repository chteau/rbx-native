//! `ImageLabel.IsLoaded` on a client, as measured in a real one: an image
//! id turns true once it is fetched and decodes (a label from StarterGui
//! starts loading as it arrives, before anything reads it), and
//! `ContentProvider:PreloadAsync` leaves it loaded the moment it returns;
//! a decal id (a model wrapping the image), an empty image and a download
//! that isn't an image never do, the decal fails its preload, and the
//! download that isn't an image is not kept in the asset cache. The network
//! is a mocked fetcher.
//!
//! Its own test binary: it points `XDG_CACHE_HOME` at a scratch cache for
//! the whole process.

use std::sync::Arc;

use rbx_assets::{AssetCache, MemoryFetcher};
use rbx_dom::{Content, Ref, Variant};
use rbx_sim::{conformance, Peer, Session};

/// A 1x1 white RGBA PNG.
const PNG: [u8; 70] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xff, 0xff, 0xff,
    0x7f, 0x00, 0x09, 0xfb, 0x03, 0xfd, 0x2a, 0x86, 0xe3, 0x8a, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

/// What the catalogue hands back for a decal id: a one-`Decal` model
/// naming the image it was uploaded as.
const DECAL: &str = r#"<roblox version="4"><Item class="Decal" referent="RBX0"><Properties><string name="Name">Decal</string><Content name="Texture"><url>http://www.roblox.com/asset/?id=2</url></Content></Properties></Item></roblox>"#;

const CLIENT: &str = r#"
local starter = game.Players.LocalPlayer:WaitForChild("PlayerGui"):WaitForChild("Gui"):WaitForChild("Starter")
local joined = os.clock()
while not starter.IsLoaded and os.clock() - joined < 5 do
	task.wait()
end
print("starter", starter.IsLoaded)
local function label(class, image)
	local l = Instance.new(class)
	l.Image = image
	l.Parent = workspace
	return l
end
local direct = label("ImageLabel", "rbxassetid://2")
local button = label("ImageButton", "rbxassetid://4")
local decal = label("ImageLabel", "rbxassetid://1")
local junk = label("ImageLabel", "rbxassetid://3")
local empty = label("ImageLabel", "")
print("first", direct.IsLoaded, button.IsLoaded)
local started = os.clock()
while not (direct.IsLoaded and button.IsLoaded) and os.clock() - started < 5 do
	task.wait()
end
task.wait(0.2)
print("loaded", direct.IsLoaded, button.IsLoaded, decal.IsLoaded, junk.IsLoaded, empty.IsLoaded)
local preloaded = label("ImageLabel", "rbxassetid://6")
local wrapped = label("ImageLabel", "rbxassetid://5")
game:GetService("ContentProvider"):PreloadAsync({ preloaded, wrapped }, function(content, status)
	print("preload", content, status.Name)
end)
print("preloaded", preloaded.IsLoaded, wrapped.IsLoaded)
"#;

/// The network, as far as the asset cache goes: what it fetches is kept
/// (a bare `MemoryFetcher`'s made-up assets are not).
struct Network(MemoryFetcher);

impl rbx_assets::AssetFetcher for Network {
    fn fetch_id(&self, id: u64) -> Result<Vec<u8>, rbx_assets::FetchError> {
        self.0.fetch_id(id)
    }
}

#[test]
fn an_image_label_is_loaded_once_its_image_decodes() {
    let dir = std::env::temp_dir().join(format!("rbx_sim_images_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::env::set_var("XDG_CACHE_HOME", &dir);

    let fetcher = MemoryFetcher::new();
    fetcher.insert(1, DECAL.as_bytes().to_vec());
    fetcher.insert(2, PNG.to_vec());
    fetcher.insert(3, b"<html>Service Unavailable</html>".to_vec());
    fetcher.insert(4, PNG.to_vec());
    fetcher.insert(5, DECAL.replace("id=2", "id=6").into_bytes());
    fetcher.insert(6, PNG.to_vec());
    fetcher.insert(7, PNG.to_vec());

    let mut dom = conformance::bare_place();
    let starter_player = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "StarterPlayer"))
        .unwrap();
    let scripts: Ref = dom.get(starter_player).unwrap().children()[0];
    let local = dom.new_instance("LocalScript", "Images", Some(scripts));
    let starter_gui = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "StarterGui"))
        .unwrap();
    let gui = dom.new_instance("ScreenGui", "Gui", Some(starter_gui));
    let starter = dom.new_instance("ImageLabel", "Starter", Some(gui));
    let _ = dom.set_property(
        starter,
        "Image",
        Variant::Content(Content::Uri("rbxassetid://7".into())),
    );
    let _ = dom.set_property(local, "Source", Variant::String(CLIENT.into()));
    dom.take_changes();

    let mut session = Session::new(dom).unwrap();
    session.set_fetcher(Arc::new(Network(fetcher)));
    session.set_services(rbx_lua::server::Services::default());
    session.start();
    session.join("Player1", -1, None).expect("joins");
    let mut lines: Vec<String> = Vec::new();
    // Decoded on a thread of its own, which a busy machine may hold up past
    // the two seconds.
    let started = std::time::Instant::now();
    let last = |lines: &[String]| lines.iter().any(|l| l.starts_with("preloaded"));
    let mut steps = 0;
    while steps < 120 || (!last(&lines) && started.elapsed().as_secs() < 30) {
        steps += 1;
        session.step();
        for (peer, output) in session.take_output() {
            if peer == Peer::Client(0) {
                lines.extend(output.lines().iter().cloned());
            }
        }
    }
    let cache = AssetCache::new(None).unwrap();
    let cached = [1, 2, 3, 4].map(|id| cache.get_id(id).is_some());
    let _ = std::fs::remove_dir_all(&dir);

    for line in [
        "starter true",
        "first false false",
        "loaded true true false false false",
        "preload rbxassetid://6 Success",
        "preload rbxassetid://5 Failure",
        "preloaded true false",
    ] {
        assert!(lines.iter().any(|l| l == line), "{line}: {lines:#?}");
    }
    assert_eq!(cached, [false, true, false, true]);
}
