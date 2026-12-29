//! Record and replay: a smoke fixture run by the bot, recorded, replays
//! with no divergence; an input changed in the recording is caught on the
//! frame it lands; what scripts read from outside (clocks, randomness,
//! GUIDs) comes back the same.

#[allow(dead_code)]
#[path = "../examples/support/smoke.rs"]
mod smoke;

use rbx_dom::{Variant, WeakDom};
use rbx_sim::replay::{Action, Recording, Replay};
use rbx_sim::{conformance, Input, Peer, Session};

fn fixture(name: &str) -> rbx_dom::WeakDom {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/smoke")
        .join(name);
    rbx_sim::load::read_place(&path).unwrap()
}

fn replay_all(recording: Recording) -> Replay {
    let mut replay = Replay::new(recording).unwrap();
    if let Err(divergence) = replay.run_to(u64::MAX) {
        panic!("{divergence}");
    }
    replay
}

#[test]
fn recorded_smoke_runs_replay_without_divergence() {
    for name in [
        "combat.rbxlx",
        "obby.rbxlx",
        "shop.rbxlx",
        "streaming.rbxlx",
    ] {
        let (report, recording) = smoke::record(fixture(name), 8.0, 7).unwrap();
        assert!(
            report.errors().next().is_none(),
            "{name}: {}",
            report.transcript()
        );
        assert_eq!(recording.frame_count(), 480, "{name}");
        // Through the file format, as a saved recording would be.
        let recording = Recording::from_bytes(&recording.to_bytes()).unwrap();
        let replay = replay_all(recording);
        assert!(replay.errors().is_empty(), "{name}: {:?}", replay.errors());
    }
}

#[test]
fn a_changed_input_is_caught_on_the_frame_it_lands() {
    let (_, mut recording) = smoke::record(fixture("combat.rbxlx"), 8.0, 7).unwrap();
    let walk = recording
        .actions
        .iter_mut()
        .find(
            |l| matches!(&l.action, Action::Input(Input::Key { code, down: true }) if code == "W"),
        )
        .expect("the bot walks");
    let frame = walk.frame;
    walk.action = Action::Input(Input::Key {
        code: "S".into(),
        down: true,
    });
    let mut replay = Replay::new(recording).unwrap();
    let divergence = replay.run_to(u64::MAX).expect_err("walking back diverges");
    assert_eq!(divergence.frame, frame, "{divergence}");
    assert_eq!(divergence.peer, Peer::Client(0), "{divergence}");
}

#[test]
fn clocks_randomness_and_guids_replay_as_recorded() {
    let script = "local http = game:GetService('HttpService') \
        local r = Random.new() \
        task.wait(0.5) \
        print('drew', math.random(), math.random(1, 1000), r:NextNumber(), \
            http:GenerateGUID(false), os.time(), os.clock(), tick(), \
            DateTime.now().UnixTimestampMillis, workspace:GetServerTimeNow(), os.date('%H:%M:%S'))";
    let mut dom = conformance::bare_place();
    let sss = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.class() == "ServerScriptService")
        })
        .unwrap();
    let s = dom.new_instance("Script", "Draw", Some(sss));
    let _ = dom.set_property(s, "Source", Variant::String(script.into()));
    dom.take_changes();

    let mut session = Session::new(dom).unwrap();
    session.record(99);
    session.start();
    session.run_for(1.0);
    let printed = |output: Vec<(Peer, rbx_lua::Output)>| -> Vec<String> {
        output
            .into_iter()
            .flat_map(|(_, o)| o.lines().to_vec())
            .filter(|l| l.starts_with("drew"))
            .collect()
    };
    let recorded = printed(session.take_output());
    assert_eq!(recorded.len(), 1, "{recorded:?}");
    let recording = session.recording().unwrap();
    let mut replay = Replay::new(recording).unwrap();
    replay.run_to(u64::MAX).unwrap();
    let replayed: Vec<String> = replay
        .output
        .iter()
        .flat_map(|(_, _, o)| o.lines().to_vec())
        .filter(|l| l.starts_with("drew"))
        .collect();
    assert_eq!(recorded, replayed);
}

/// Play Here's spawn is part of the recording: the replay, read back from
/// the file format, puts the character at the same spot with no divergence.
#[test]
fn a_play_here_run_replays_from_its_file() {
    // As the editor starts Play Here.
    let mut session = Session::new(fixture("obby.rbxlx")).unwrap();
    session.record(5);
    session.set_join_after(rbx_sim::JOIN_AFTER);
    session.start();
    session.act(
        Peer::Server,
        Action::SpawnHere {
            position: [20.0, 8.0, -12.0],
            look: [0.0, 0.0, 1.0],
        },
    );
    session.join_later("Player1", -1, None);
    session.run_for(3.0);
    let recording = Recording::from_bytes(&session.recording().unwrap().to_bytes()).unwrap();
    assert!(recording.actions.iter().any(
        |l| matches!(l.action, Action::SpawnHere { position, .. } if position == [20.0, 8.0, -12.0])
    ));
    replay_all(recording);
}

/// The editor writes the place for the recording on another thread, from
/// the place it hands `Session::new` (which adds the services it lacks,
/// as the replay's own session does again): the run replays with no
/// divergence, as one `record` wrote does.
#[test]
fn a_place_written_ahead_replays() {
    let dom = fixture("combat.rbxlx");
    let mut session = Session::new(dom.clone()).unwrap();
    session.record_place(7, rbx_sim::replay::held(&dom));
    session.start();
    session.join("Player1", 1, None).unwrap();
    for _ in 0..120 {
        session.step();
    }
    let replay = replay_all(session.recording().unwrap());
    assert!(replay.errors().is_empty(), "{:?}", replay.errors());
}

/// A signed-in player's avatar: two parts of one class that don't store the
/// same properties, which a binary model can't keep apart (it writes the
/// missing one out at its default).
fn uneven_avatar() -> WeakDom {
    let mut dom = WeakDom::new();
    let model = dom.new_instance("Model", "Avatar", None);
    let root = dom.new_instance("Part", "HumanoidRootPart", Some(model));
    let head = dom.new_instance("Part", "Head", Some(model));
    let _ = dom.set_property(root, "Transparency", Variant::Float32(1.0));
    let _ = dom.set_property(head, "Reflectance", Variant::Float32(0.5));
    dom.new_instance("Humanoid", "Humanoid", Some(model));
    let _ = dom.set_property(model, "PrimaryPart", Variant::Ref(root));
    dom.take_changes();
    dom
}

#[test]
fn a_player_wearing_their_own_avatar_replays_exactly() {
    let mut session = Session::new(fixture("combat.rbxlx")).unwrap();
    session.record(7);
    session.start();
    session.join("Builder", 1, Some(uneven_avatar())).unwrap();
    for _ in 0..120 {
        session.step();
    }
    let recording = session.recording().expect("recorded");
    replay_all(recording);
}

/// Every place Studio saves now has this on its Terrain, and the place a
/// recording keeps can't hold it.
#[test]
fn a_place_with_a_terrain_content_map_replays() {
    let mut dom = fixture("combat.rbxlx");
    let workspace = *dom
        .root_refs()
        .iter()
        .find(|r| dom.get(**r).unwrap().class() == "Workspace")
        .unwrap();
    let terrain = dom
        .get(workspace)
        .unwrap()
        .children()
        .iter()
        .copied()
        .find(|r| dom.get(*r).unwrap().class() == "Terrain")
        .unwrap_or_else(|| dom.new_instance("Terrain", "Terrain", Some(workspace)));
    let map = Variant::Unknown {
        type_id: 0x23,
        raw: vec![2, 0, 0, 0, 0, 0, 0, 0, 0].into(),
    };
    dom.set_property(terrain, "VoxelGridAssetContentMap", map)
        .unwrap();
    dom.take_changes();
    let held = rbx_sim::replay::held(&dom);
    let mut session = Session::new(dom).unwrap();
    session.record_place(7, held);
    session.start();
    session.join("Player1", 1, None).unwrap();
    for _ in 0..120 {
        session.step();
    }
    replay_all(session.recording().unwrap());
}

/// In the editor a slow frame stretches the next one's step. The replay
/// takes the same steps however fast it runs, and a frame's state stays at
/// its number though some steps move the server several frames.
#[test]
fn a_run_with_slow_frames_replays() {
    let mut session = Session::new(fixture("combat.rbxlx")).unwrap();
    session.record(7);
    session.set_wall_clock(true);
    session.start();
    session.join("Player1", 1, None).unwrap();
    for peer in [Peer::Server, Peer::Client(0)] {
        session.act(
            peer,
            Action::Command(
                "for _ = 1, 3 do task.wait(0.2) local t = os.clock() \
                 while os.clock() - t < 0.06 do end end"
                    .into(),
            ),
        );
    }
    for _ in 0..120 {
        session.step();
    }
    let frames = session.server.frame();
    assert!(frames > 120, "no step was stretched");
    let recording = Recording::from_bytes(&session.recording().unwrap().to_bytes()).unwrap();
    assert_eq!(recording.frame_count(), frames);
    let replay = replay_all(recording);
    assert_eq!(replay.frame(), frames);
}

/// Stop takes the recording out of the session rather than copying it:
/// it replays like a copy would, and the session keeps no second one.
#[test]
fn a_taken_recording_replays_and_leaves_none_behind() {
    let mut session = Session::new(fixture("combat.rbxlx")).unwrap();
    session.record(7);
    session.start();
    session.join("Builder", 1, Some(uneven_avatar())).unwrap();
    for _ in 0..60 {
        session.step();
    }
    let copied = session.recording().expect("recorded");
    let taken = session.take_recording().expect("recorded");
    assert_eq!(taken.blobs, copied.blobs);
    assert_eq!(taken.frames.len(), copied.frames.len());
    assert!(session.recording().is_none());
    session.shutdown();
    replay_all(taken);
}
