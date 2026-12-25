//! What scripts load by id comes in on the side: with a fetcher that never
//! answers, the simulation keeps stepping, and the script that asked goes on
//! once the answer is there.
//!
//! Its own binary: it points `XDG_CACHE_HOME` at an empty cache for the
//! whole process, so nothing is found on disk.

use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use rbx_assets::FetchError;
use rbx_dom::{Variant, WeakDom};
use rbx_sim::replay::Replay;
use rbx_sim::{conformance, Session};

const MESH: u64 = 11;
const IMAGE: u64 = 12;
const MODEL: u64 = 13;
const MODULE: u64 = 14;
const ANIMATION: u64 = 15;

/// Holds every download until the gate opens.
struct Gated {
    open: Mutex<bool>,
    opened: Condvar,
}

impl Gated {
    fn open(&self) {
        *self.open.lock().unwrap() = true;
        self.opened.notify_all();
    }
}

impl rbx_assets::AssetFetcher for Gated {
    fn fetch_id(&self, id: u64) -> Result<Vec<u8>, FetchError> {
        let open = self.open.lock().unwrap();
        // Were a step to wait on this, the test fails rather than hangs.
        let (open, _) = (self.opened)
            .wait_timeout_while(open, Duration::from_secs(30), |open| !*open)
            .unwrap();
        if !*open {
            return Err(FetchError::Other {
                id,
                message: "never let through".into(),
            });
        }
        Ok(match id {
            MESH => mesh(),
            IMAGE => image(),
            MODEL => model("Model", "Loaded", ""),
            MODULE => model("ModuleScript", "MainModule", "return 'required'"),
            ANIMATION => model("KeyframeSequence", "Walk", ""),
            // The video, 16.
            _ => return Err(FetchError::NotFound(id)),
        })
    }
}

fn model(class: &str, name: &str, source: &str) -> Vec<u8> {
    let mut dom = WeakDom::new();
    let root = dom.new_instance(class, name, None);
    if !source.is_empty() {
        let _ = dom.set_property(root, "Source", Variant::String(source.into()));
    }
    rbx_binary::serialize(&dom).unwrap()
}

fn mesh() -> Vec<u8> {
    let corner = |x: u8, y: u8, z: u8| format!("[{x},{y},{z}][0,1,0][0,0,0]");
    let points = [corner(0, 0, 0), corner(4, 0, 0), corner(0, 2, 2)];
    format!("version 1.00\n1\n{}", points.concat()).into_bytes()
}

fn image() -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut png = png::Encoder::new(&mut bytes, 8, 4);
    png.set_color(png::ColorType::Rgba);
    let mut writer = png.write_header().unwrap();
    writer.write_image_data(&[255; 8 * 4 * 4]).unwrap();
    writer.finish().unwrap();
    bytes
}

const SOURCE: &str = r#"
local assets = game:GetService("AssetService")
local function load(name, get)
    task.spawn(function()
        print(name, select(2, pcall(get)))
    end)
end
load("part", function()
    return assets:CreateMeshPartAsync(Content.fromUri("rbxassetid://11")).MeshSize.X
end)
load("mesh", function()
    return #assets:CreateEditableMeshAsync(Content.fromUri("rbxassetid://11")):GetFaces()
end)
load("image", function()
    return assets:CreateEditableImageAsync(Content.fromUri("rbxassetid://12")).Size.X
end)
load("model", function()
    return game:GetService("InsertService"):LoadAsset(13):GetChildren()[1].Name
end)
load("module", function()
    return require(14)
end)
load("clip", function()
    return game:GetService("AnimationClipProvider"):GetAnimationClipAsync("rbxassetid://15").Name
end)
load("video", function()
    local player = Instance.new("VideoPlayer")
    player.VideoContent = Content.fromUri("rbxassetid://16")
    return player:LoadAsync().Name
end)
print("asked")
"#;

fn step(session: &mut Session, lines: &mut Vec<String>) {
    session.step();
    for (_, output) in session.take_output() {
        lines.extend(output.lines().iter().cloned());
    }
}

#[test]
fn nothing_a_script_loads_holds_a_step_up() {
    let dir = std::env::temp_dir().join(format!("rbx_sim_async_loading_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::env::set_var("XDG_CACHE_HOME", &dir);
    let mut dom = conformance::bare_place();
    let sss = (dom.root_refs().iter().copied())
        .find(|r| dom.get(*r).unwrap().class() == "ServerScriptService")
        .unwrap();
    let script = dom.new_instance("Script", "Main", Some(sss));
    let _ = dom.set_property(script, "Source", Variant::String(SOURCE.into()));
    dom.take_changes();

    let gate = Arc::new(Gated {
        open: Mutex::new(false),
        opened: Condvar::new(),
    });
    let mut session = Session::new(dom).unwrap();
    session.record(1);
    session.set_fetcher(gate.clone());
    session.set_services(rbx_lua::server::Services::default());
    session.start();
    let mut lines = Vec::new();
    for _ in 0..30 {
        step(&mut session, &mut lines);
    }
    // Half a second in, every call is still waiting and the game went on.
    assert_eq!(lines, ["asked"]);
    gate.open();
    let until = std::time::Instant::now() + Duration::from_secs(30);
    while lines.len() < 8 && std::time::Instant::now() < until {
        step(&mut session, &mut lines);
        std::thread::sleep(Duration::from_millis(1));
    }
    let _ = std::fs::remove_dir_all(&dir);
    lines.sort();
    let expected = [
        "asked",
        "clip Walk",
        "image 8",
        "mesh 1",
        "model Loaded",
        "module required",
        "part 2",
        "video Failure",
    ];
    assert_eq!(lines, expected);

    // And a replay, which has no fetcher at all, does the same.
    let recording = session.recording().unwrap();
    let mut replay = Replay::new(recording).unwrap();
    replay.run_to(u64::MAX).unwrap();
}
