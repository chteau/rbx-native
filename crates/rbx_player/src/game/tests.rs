use rbx_dom::Variant;
use rbx_multiplayer::Reason;

use super::*;

/// Frames until `done` says so, or a minute passed.
fn wait(game: &Game, mut done: impl FnMut(Frame) -> bool) -> bool {
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(60) {
        while let Some(frame) = game.frame() {
            if done(frame) {
                return true;
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

#[test]
fn a_place_starts_and_its_player_joins() {
    let mut dom = rbx_sim::conformance::bare_place();
    let mut services = dom.root_refs().iter().copied();
    let scripts = services
        .find(|&s| dom.get(s).unwrap().class() == "ServerScriptService")
        .unwrap();
    let script = dom.new_instance("Script", "Hello", Some(scripts));
    let source = "game.Players.PlayerAdded:Connect(function(p) print('hello', p.Name) end)";
    dom.set_property(script, "Source", Variant::String(source.into()))
        .unwrap();
    let place = rbx_binary::serialize(&dom).unwrap();

    let game = Game::start(place, Start::default()).unwrap();
    let (mut joined, mut greeted) = (false, false);
    assert!(wait(&game, |frame| {
        assert_eq!(frame.ended, None);
        joined |= frame.world.is_some();
        greeted |= frame.output.iter().any(|l| l.contains("hello Player"));
        joined && greeted
    }));
}

// A window that is slow, or hidden, takes nothing for a while. The game
// waits for it, and closing it then doesn't leave both waiting.
#[test]
fn a_game_nobody_shows_waits_and_still_stops() {
    let place = rbx_binary::serialize(&rbx_sim::conformance::bare_place()).unwrap();
    let game = Game::start(place, Start::default()).unwrap();
    assert!(wait(&game, |frame| frame.world.is_some()));
    std::thread::sleep(Duration::from_secs(1));
    let mut ahead = 0;
    while game.frame().is_some() {
        ahead += 1;
    }
    // More come in while these are taken, on a busy machine a few of them. Had
    // the game gone on by itself, a whole second of steps would be here.
    assert!(ahead < MOST_AHEAD * 4, "{ahead} steps ahead");
    assert!(wait(&game, |_| true), "nothing comes any more");

    std::thread::sleep(Duration::from_millis(500));
    let (done, stopped) = mpsc::channel();
    std::thread::spawn(move || {
        drop(game);
        let _ = done.send(());
    });
    assert!(stopped.recv_timeout(Duration::from_secs(20)).is_ok());
}

#[test]
fn a_place_that_cant_be_read_ends_with_the_reason() {
    let game = Game::start(b"<roblox!nonsense".to_vec(), Start::default()).unwrap();
    assert!(wait(&game, |frame| frame
        .ended
        .is_some_and(|why| why.contains("can't be read"))));
}

/// A place whose server says who is there, and tells what it has.
fn greeting() -> Vec<u8> {
    let mut dom = rbx_sim::conformance::bare_place();
    let service = |dom: &rbx_dom::WeakDom, class: &str| {
        let mut roots = dom.root_refs().iter().copied();
        roots.find(|&s| dom.get(s).unwrap().class() == class)
    };
    let scripts = service(&dom, "ServerScriptService");
    let script = dom.new_instance("Script", "Greet", scripts);
    let source = "game.Players.PlayerAdded:Connect(function(p)
        workspace:SetAttribute('Last', p.Name)
        print('here:', p.Name, #game.Players:GetPlayers())
    end)";
    dom.set_property(script, "Source", Variant::String(source.into()))
        .unwrap();
    let player = service(&dom, "StarterPlayer").unwrap();
    let folder = dom.get(player).unwrap().children()[0];
    let local = dom.new_instance("LocalScript", "Look", Some(folder));
    let source = "while not workspace:GetAttribute('Last') do task.wait() end
        print('I see', workspace:GetAttribute('Last'))";
    dom.set_property(local, "Source", Variant::String(source.into()))
        .unwrap();
    rbx_binary::serialize(&dom).unwrap()
}

fn friends(folder: &Path, first: Option<Ask>) -> Start {
    std::fs::create_dir_all(folder).unwrap();
    Start {
        saves: Some(folder.join("saves.json")),
        together: Together {
            mode: Mode::Friends,
            seats: 4,
            id: "com.example.friends".into(),
            build: [7; 32],
            ..Together::default()
        },
        first,
        ..Start::default()
    }
}

fn state(frame: &Frame) -> Option<&str> {
    frame.together.as_ref()?["state"].as_str()
}

/// Two copies of a game on this machine, the way two friends have them:
/// one opens theirs, the other comes with the invite and goes home again
/// when it closes.
#[test]
fn a_friend_comes_in_with_the_invite_and_is_home_again_after() {
    let dir = tempfile::tempdir().unwrap();
    let place = greeting();
    let host = Game::start(place.clone(), friends(&dir.path().join("a"), None)).unwrap();
    assert!(wait(&host, |frame| state(&frame) == Some("Alone")));
    host.together(Ask::Name("Ana".into()));
    host.together(Ask::Host);
    let mut invite = String::new();
    assert!(wait(&host, |frame| {
        let given = frame.together.as_ref().and_then(|t| t["invite"].as_str());
        invite = given.unwrap_or_default().to_owned();
        state(&frame) == Some("Hosting") && !invite.is_empty()
    }));

    let guest = Game::start(place, friends(&dir.path().join("b"), None)).unwrap();
    assert!(wait(&guest, |frame| frame.world.is_some()));
    guest.together(Ask::Join("play1nonsense".into()));
    assert!(wait(&guest, |frame| {
        let said = frame.together.as_ref().map(|t| t["notice"]["text"].clone());
        said.is_some_and(|text| text == Reason::BadInvite.to_string())
    }));
    guest.together(Ask::Join(invite));
    // The host goes on by itself meanwhile, as it does in its own program.
    let (mut came, mut saw, mut playing) = (false, false, false);
    assert!(wait(&guest, |frame| {
        assert_eq!(frame.ended, None);
        while let Some(theirs) = host.frame() {
            came |= theirs.output.iter().any(|line| line.ends_with(" 2"));
        }
        saw |= frame.output.iter().any(|line| line.starts_with("I see"));
        playing |= state(&frame) == Some("Playing");
        came && saw && playing
    }));

    drop(host);
    let mut told = false;
    assert!(wait(&guest, |frame| {
        assert_eq!(frame.ended, None);
        if let Some(together) = &frame.together {
            told |= together["notice"]["text"] == Reason::HostLeft.to_string();
        }
        told && state(&frame) == Some("Alone")
    }));
}

/// Nobody answers for the server: the player is told, and has the way back
/// in front of them rather than a game that can't run.
#[test]
fn without_its_server_a_game_is_a_lobby() {
    let dir = tempfile::tempdir().unwrap();
    let mut start = friends(dir.path(), None);
    start.together = crate::together::tests::sample();
    start.together.servers[0].ticket = format!(
        "{}@127.0.0.1:9",
        rbx_multiplayer::Identity::fleeting().key()
    )
    .parse()
    .unwrap();
    let game = Game::start(greeting(), start).unwrap();
    let mut joining = false;
    assert!(wait(&game, |frame| {
        assert!(!frame.output.iter().any(|line| line.contains("here:")));
        joining |= state(&frame) == Some("Joining");
        joining && state(&frame) == Some("Lobby")
    }));
}
