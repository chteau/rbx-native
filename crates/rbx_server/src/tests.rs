use std::time::{Duration, Instant};

use rbx_dom::Variant;
use rbx_multiplayer::{Reason, Relay, Seat, Ticket};
use rbx_player::bundle::{write, Meta};
use rbx_player::together::Together;
use rbx_sim::{GuestSetup, Shelf};

use super::*;

/// Shows who is there, how often each came, and which room this is; and
/// teleports whoever says so.
const SCRIPT: &str = r#"
local store = game:GetService("DataStoreService"):GetDataStore("Visits")
local teleports = game:GetService("TeleportService")
local remote = Instance.new("RemoteEvent")
remote.Name = "Go"
remote.Parent = game.ReplicatedStorage
remote.OnServerEvent:Connect(function(player, code)
    local options = Instance.new("TeleportOptions")
    options:SetTeleportData({ word = "hello" })
    options.ShouldReserveServer = true
    teleports:TeleportAsync(game.PlaceId, { player }, options)
end)
game.Players.PlayerAdded:Connect(function(player)
    local visits = store:IncrementAsync(tostring(player.UserId))
    player:SetAttribute("Visits", visits)
    player:SetAttribute("Room", game.JobId)
    player:SetAttribute("Private", game.PrivateServerId ~= "")
    local data = player:GetJoinData().TeleportData
    player:SetAttribute("Word", data and data.word or "")
    player:SetAttribute("Secret", tostring(game:GetService("HttpService"):GetSecret("key")))
end)
"#;

const CLIENT: &str = r#"
local player = game.Players.LocalPlayer
while player:GetAttribute("Secret") == nil do
    task.wait()
end
if player:GetAttribute("Word") == "" then
    game.ReplicatedStorage:WaitForChild("Go"):FireServer()
end
"#;

fn game() -> Vec<u8> {
    let mut dom = rbx_sim::conformance::bare_place();
    let mut add = |service: &str, folder: Option<&str>, class: &str, source: &str| {
        let is = |r: &rbx_dom::Ref| dom.get(*r).unwrap().class() == service;
        let mut parent = dom.root_refs().iter().copied().find(is).unwrap();
        if let Some(folder) = folder {
            let mut children = dom.get(parent).unwrap().children().iter().copied();
            parent = children
                .find(|r| dom.get(*r).unwrap().class() == folder)
                .unwrap();
        }
        let script = dom.new_instance(class, class, Some(parent));
        dom.set_property(script, "Source", Variant::String(source.into()))
            .unwrap();
    };
    add("ServerScriptService", None, "Script", SCRIPT);
    let scripts = Some("StarterPlayerScripts");
    add("StarterPlayer", scripts, "LocalScript", CLIENT);
    rbx_binary::serialize(&dom).unwrap()
}

/// A player's seat, taken with `identity` through `ticket`.
fn sit(identity: &Identity, ticket: &Ticket, meta: &Meta, place: &[u8]) -> Result<Seat, Reason> {
    let pass = rbx_multiplayer::Pass {
        game: meta.together.game(),
        name: "Ann".to_owned(),
        room: String::new(),
    };
    let mut joining = rbx_multiplayer::join(identity.clone(), Relay::None, ticket.clone(), pass);
    let began = Instant::now();
    let joined = loop {
        match joining.poll() {
            Some(joined) => break joined?,
            None => assert!(began.elapsed() < Duration::from_secs(20), "no answer"),
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let dom = rbx_player::game::read_place(place).unwrap();
    let setup = GuestSetup {
        services: Some(Services::default()),
        ..GuestSetup::default()
    };
    Seat::enter(joined, Shelf::of(&dom), setup)
}

fn attribute(seat: &Seat, name: &str) -> Option<Variant> {
    let sim = seat.guest().sim();
    let (player, _) = sim.local_player()?;
    let dom = sim.dom();
    let attributes = dom.get(player)?.attributes();
    attributes.get(name).cloned()
}

/// Plays until `done`, or the server ends it.
fn play(seat: &mut Seat, mut done: impl FnMut(&Seat) -> bool) -> Result<(), Reason> {
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(60) {
        seat.step()?;
        if done(seat) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(12));
    }
    panic!("nothing came of it in a minute");
}

/// A whole server on this machine: a player comes in, is teleported to a
/// reserved room with their data, and what the scripts stored is there
/// after the server stopped.
#[test]
fn a_server_runs_teleports_and_saves() {
    let dir = tempfile::tempdir().unwrap();
    let place = game();
    let meta = Meta {
        title: "Game".to_owned(),
        icon: Vec::new(),
        style: Default::default(),
        together: Together {
            mode: Mode::Server,
            seats: 4,
            id: "com.example.game".to_owned(),
            build: [7; 32],
            servers: Vec::new(),
            relays: Vec::new(),
            logins: Vec::new(),
        },
    };
    let file = write(&meta, &place, &[]).unwrap();
    std::fs::write(dir.path().join(SIDECAR), file).unwrap();
    std::fs::write(
        dir.path().join(config::FILE),
        "port = 0\nlocal_network = false\n[secrets]\nkey = \"hunter2\"\n",
    )
    .unwrap();
    let ready = Ready::read(dir.path()).unwrap();
    let server = std::thread::spawn(move || serve(ready));

    let log = dir.path().join("logs/server.log");
    let began = Instant::now();
    let port = loop {
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        let port = text.split("open on port ").nth(1);
        if let Some(port) = port.and_then(|rest| rest.split(' ').next()?.parse::<u16>().ok()) {
            break port;
        }
        assert!(began.elapsed() < Duration::from_secs(30), "{text}");
        std::thread::sleep(Duration::from_millis(50));
    };
    let key = Identity::at(&dir.path().join(SERVER_KEY)).unwrap().key();
    let ticket: Ticket = format!("{key}@127.0.0.1:{port}").parse().unwrap();

    let ann = Identity::fleeting();
    let mut seat = sit(&ann, &ticket, &meta, &place).unwrap();
    let mut first = None;
    let moved = play(&mut seat, |seat| {
        first = first.take().or_else(|| attribute(seat, "Room"));
        false
    });
    assert_eq!(moved, Err(Reason::Moved(String::new())));
    drop(seat);

    let mut seat = sit(&ann, &ticket, &meta, &place).unwrap();
    play(&mut seat, |seat| attribute(seat, "Secret").is_some()).unwrap();
    let has = |name: &str| attribute(&seat, name);
    assert_eq!(has("Word"), Some(Variant::String("hello".into())));
    assert_eq!(has("Private"), Some(Variant::Bool(true)));
    assert_eq!(has("Visits"), Some(Variant::Float64(2.)));
    assert_eq!(has("Secret"), Some(Variant::String("Secret".into())));
    assert_ne!(has("Room"), first);

    STOP.store(true, Ordering::Relaxed);
    let ended = play(&mut seat, |_| false);
    assert_eq!(ended, Err(Reason::HostLeft));
    server.join().unwrap().unwrap();
    let kept = std::fs::read_to_string(dir.path().join("saves/datastores.json")).unwrap();
    assert!(kept.contains(&ann.user_id().to_string()), "{kept}");
}

#[test]
fn a_folder_that_isnt_ready_says_everything_thats_wrong() {
    let dir = tempfile::tempdir().unwrap();
    let why = |dir: &Path| Ready::read(dir).err().unwrap();
    assert!(why(dir.path()).contains("no game"));
    let mut meta = Meta {
        title: "Game".to_owned(),
        icon: Vec::new(),
        style: Default::default(),
        together: Together::default(),
    };
    let put = |meta: &Meta| {
        let file = write(meta, &game(), &[]).unwrap();
        std::fs::write(dir.path().join(SIDECAR), file).unwrap();
    };
    put(&meta);
    assert!(why(dir.path()).contains("one player"));
    meta.together.mode = Mode::Server;
    meta.together.id = "com.example.game".to_owned();
    meta.together.seats = 8;
    put(&meta);
    assert!(Ready::read(dir.path()).is_ok());
    assert!(dir.path().join(config::FILE).exists());

    std::fs::write(dir.path().join(config::FILE), "rooms = 0\n").unwrap();
    std::fs::create_dir_all(dir.path().join("saves")).unwrap();
    std::fs::write(dir.path().join("saves/datastores.json"), "{\"stor").unwrap();
    let both = why(dir.path());
    assert!(
        both.contains("rooms is 0") && both.contains("backup"),
        "{both}"
    );
}
