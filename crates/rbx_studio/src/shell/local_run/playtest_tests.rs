use rbx_sim::replay::Action;
use rbx_sim::{Peer, Session};

use super::{feed, output_logs, Sampler};
use crate::playtests::recorder::Recorder;
use crate::playtests::{EventKind, Recording};

/// Steps `frames` frames, feeding the recorder as the editor's tick does
/// (chat included).
fn run(session: &mut Session, sampler: &mut Sampler, recorder: &mut Option<Recorder>, frames: u32) {
    for _ in 0..frames {
        session.step();
        feed(recorder, sampler.take(session));
        for i in 0..session.clients.len() {
            let lines = session.clients[i].sim.take_chat();
            feed(recorder, sampler.chat(session, i, &lines));
        }
    }
}

fn kinds(recording: &Recording, user: i64) -> Vec<EventKind> {
    (recording.events.iter())
        .filter(|event| event.user == user as u64)
        .map(|event| event.kind)
        .collect()
}

/// Server & Clients' two test players: both tracked at the rate, and their
/// join, chat, death, respawn and leave on the timeline.
#[test]
fn a_local_run_records_every_player_and_what_happened_to_them() {
    let mut session = Session::new(rbx_sim::conformance::bare_place()).expect("the place runs");
    session.set_join_after(rbx_sim::JOIN_AFTER);
    session.start();
    session.join_later("Player1", -1, None);
    session.join_later("Player2", -2, None);
    let mut sampler = Sampler::new(10.0).expect("recording is on");
    let mut recorder = Some(Recorder::new("Run".into(), 0, 10.0));
    run(&mut session, &mut sampler, &mut recorder, 240);
    assert_eq!(session.clients.len(), 2);

    session.act(Peer::Client(0), Action::Chat("hello there".into()));
    run(&mut session, &mut sampler, &mut recorder, 60);
    session
        .server
        .run_command("game.Players.Player1.Character.Humanoid.Health = 0");
    // Roblox's RespawnTime is 5 s.
    run(&mut session, &mut sampler, &mut recorder, 60 * 7);
    session.leave(1);
    run(&mut session, &mut sampler, &mut recorder, 10);

    let recording = recorder
        .take()
        .and_then(Recorder::finish)
        .expect("samples came");
    let names: Vec<&str> = recording.players.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Player1", "Player2"]);
    assert_eq!(recording.tracks.len(), 2);
    let track = &recording.tracks[0];
    let span = track.samples.last().unwrap().t - track.samples[0].t;
    let rate = (track.samples.len() - 1) as f32 / span;
    assert!((rate - 10.0).abs() < 0.5, "{rate} Hz");
    assert!(track.samples.iter().all(|s| s.camera.is_some()));

    let first = kinds(&recording, -1);
    for kind in [
        EventKind::Join,
        EventKind::Chat,
        EventKind::Damage,
        EventKind::Death,
        EventKind::Respawn,
    ] {
        assert!(first.contains(&kind), "{kind:?} in {first:?}");
    }
    let chat = recording
        .events
        .iter()
        .find(|e| e.kind == EventKind::Chat)
        .unwrap();
    assert_eq!(chat.label, "hello there");
    assert_eq!(
        recording
            .events
            .iter()
            .filter(|e| e.kind == EventKind::Chat)
            .count(),
        1,
        "every client shows the message; it is recorded once"
    );
    let second = kinds(&recording, -2);
    assert_eq!(second, [EventKind::Join, EventKind::Leave]);
}

#[test]
fn recording_off_samples_nothing() {
    assert!(Sampler::new(0.0).is_none());
}

#[test]
fn script_warnings_and_errors_become_log_uplinks() {
    let mut session = Session::new(rbx_sim::conformance::bare_place()).expect("the place runs");
    session.start();
    session
        .server
        .run_command("print('fine') warn('careful') task.spawn(error, 'broke')");
    for _ in 0..3 {
        session.step();
    }
    let logs = output_logs(session.time(), &session.take_output());
    assert_eq!(logs.len(), 2, "{logs:?}");
}
