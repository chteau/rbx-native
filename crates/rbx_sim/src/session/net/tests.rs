//! The messages by themselves: what goes in comes out, and nothing a
//! stranger sends does more than fail.

use rbx_dom::{CFrameData, Properties, Ref, Variant, Vector3Data, WeakDom};
use rbx_lua::server::{Arg, Packet, Wire};

use super::message::*;
use super::shelf::Shelf;
use super::smooth::{Clock, Smooth};
use super::wire::Names;
use crate::animation::TrackOp;
use crate::humanoid::State;
use crate::session::Snap;
use crate::sim::Placed;
use crate::tools::ClientOp;

const MOST: usize = 1 << 20;

fn r(n: u32) -> Ref {
    Ref::new(n)
}

fn v3(x: f32, y: f32, z: f32) -> Vector3Data {
    Vector3Data { x, y, z }
}

fn placed(part: u32, position: Vector3Data, yaw: f32) -> Placed {
    let (sin, cos) = yaw.sin_cos();
    Placed {
        part: r(part),
        cframe: CFrameData {
            position,
            rotation: [cos, 0.0, sin, 0.0, 1.0, 0.0, -sin, 0.0, cos],
        },
        linear: v3(16.0, -3.5, 0.25),
        angular: v3(0.0, 2.0, 0.0),
    }
}

fn args() -> Vec<Wire> {
    vec![
        Wire::Nil,
        Wire::Bool(true),
        Wire::Number(-12.0),
        Wire::Number(0.1),
        Wire::Number(-9_223_372_036_854_775_808.0),
        Wire::String(vec![0, 255, 10]),
        Wire::Instance(r(7)),
        Wire::Enum {
            enum_name: "Material".into(),
            item: "Grass".into(),
            value: 1280,
        },
        Wire::Data(Variant::Vector3(v3(1.0, 2.0, 3.0)), "Vector3".into()),
        Wire::Table(vec![
            (Wire::Number(1.0), Wire::String(b"a".to_vec())),
            (Wire::Number(2.0), Wire::Table(vec![])),
        ]),
        Wire::Table(vec![(Wire::String(b"key".to_vec()), Wire::Bool(false))]),
    ]
}

fn event(args: Vec<Wire>) -> Packet {
    Packet::Event {
        remote: r(9),
        args,
        unreliable: false,
    }
}

fn said() -> Said {
    Said {
        frame: 70,
        seen: 61,
        packets: vec![
            event(args()),
            Packet::Invoke {
                remote: r(3),
                id: 4,
                args: args(),
            },
            Packet::Reply {
                id: 5,
                result: Err("no".into()),
            },
            Packet::Chat {
                channel: r(8),
                text: "hello".into(),
                id: "{1}".into(),
                source: None,
            },
            Packet::Drag {
                phase: "start".into(),
                detector: r(2),
                part: Some(r(1)),
                numbers: vec![1.0, 2.5],
            },
        ],
        states: vec![(r(4), State::Climbing)],
        tracks: vec![
            TrackOp::Load {
                track: r(1 << 30),
                animator: r(5),
                animation: r(6),
                id: "rbxassetid://1".into(),
            },
            TrackOp::Call {
                track: r(1 << 30),
                method: "Play".into(),
                args: vec![Arg::Number(0.1), Arg::Nil],
            },
        ],
        tools: vec![ClientOp::Move(r(3), Some(r(4))), ClientOp::Reset(r(5))],
        drive: Some((r(9), [1.0, -0.5])),
        settled: vec![placed(3, v3(1.0, 2.0, 3.0), 1.0)],
        overruled: vec![r(11)],
    }
}

/// What a word says, for the two ends to be compared by.
fn shown(word: &Word) -> String {
    match word {
        Word::Frame(s) => format!(
            "{} {} {:?} {:?} {:?} {:?} {:?} {} {:?}",
            s.frame,
            s.seen,
            s.packets,
            s.states,
            s.tracks,
            s.tools,
            s.drive,
            s.settled.len(),
            s.overruled
        ),
        Word::Poses { at, seen, poses } => format!("{at} {seen} {}", poses.len()),
        Word::Packet(packet) => format!("{packet:?}"),
        Word::Inputs(at, inputs, predicts) => format!("{at} {inputs:?} {predicts:?}"),
        Word::Shop(said) => said.clone(),
    }
}

#[test]
fn what_a_guest_says_arrives_as_it_was() {
    let word = Word::Frame(Box::new(said()));
    let read = read_word(&write_word(&word), MOST).unwrap();
    assert_eq!(shown(&read), shown(&word));
}

#[test]
fn a_pose_keeps_its_place_and_its_turn() {
    for yaw in [0.0, 0.3, 1.5, 3.1, -2.0] {
        let sent = placed(3, v3(1234.5, -7.25, 0.125), yaw);
        let word = Word::Poses {
            at: 1,
            seen: 0,
            poses: vec![sent],
        };
        let Word::Poses { poses, .. } = read_word(&write_word(&word), MOST).unwrap() else {
            panic!("another message");
        };
        let got = poses[0];
        assert_eq!(got.cframe.position, sent.cframe.position);
        for (a, b) in got.cframe.rotation.iter().zip(sent.cframe.rotation) {
            assert!((a - b).abs() < 1e-3, "{yaw}: {got:?}");
        }
        assert!((got.linear.x - 16.0).abs() < 0.05 && (got.angular.y - 2.0).abs() < 0.01);
    }
}

#[test]
fn a_pose_physics_blew_up_stays_home() {
    let mut broken = placed(3, v3(f32::NAN, 0.0, 0.0), 0.0);
    broken.linear.y = f32::INFINITY;
    let word = Word::Poses {
        at: 1,
        seen: 0,
        poses: vec![broken, placed(4, v3(0.0, 0.0, 0.0), 0.0)],
    };
    let Word::Poses { poses, .. } = read_word(&write_word(&word), MOST).unwrap() else {
        panic!("another message");
    };
    assert_eq!(poses.len(), 1);
    assert_eq!(poses[0].part, r(4));
}

fn news(shelf: &Shelf, source: &str) -> Vec<u8> {
    let mut properties = Properties::new();
    properties.set("Source", Variant::String(source.into()));
    properties.set("Attribute", Variant::Float32(2.0));
    let node = (
        r(20),
        "LocalScript".to_owned(),
        "Greeter".to_owned(),
        Some(r(1)),
        properties,
    );
    let frame = Frame {
        frame: 9,
        snaps: vec![
            Snap::Place {
                r: r(20),
                parent: Some(r(1)),
                nodes: Some(vec![node]),
            },
            Snap::Property {
                r: r(20),
                name: "Name".into(),
                value: Some(Variant::String("Other".into())),
                character: Some(None),
            },
            Snap::Packet(event(args())),
            Snap::Removed(r(2)),
        ],
        owns: vec![r(5)],
        ..Frame::default()
    };
    write_news(&News::Frame(Box::new(frame)), shelf)
}

fn place_with(source: &str) -> WeakDom {
    let mut dom = WeakDom::new();
    let holder = dom.new_instance("ReplicatedStorage", "ReplicatedStorage", None);
    let script = dom.new_instance("LocalScript", "Greeter", Some(holder));
    let _ = dom.set_property(script, "Source", Variant::String(source.into()));
    let secret = dom.new_instance("ServerScriptService", "ServerScriptService", None);
    let script = dom.new_instance("Script", "Server", Some(secret));
    let _ = dom.set_property(script, "Source", Variant::String("the server's".into()));
    dom
}

fn source_in(bytes: &[u8], shelf: &Shelf) -> String {
    let News::Frame(frame) = read_news(bytes, shelf, &mut Names::default(), MOST).unwrap() else {
        panic!("another message");
    };
    let Some(Snap::Place {
        nodes: Some(nodes), ..
    }) = frame.snaps.first()
    else {
        panic!("another change");
    };
    match nodes[0].4.get("Source") {
        Some(Variant::String(source)) => source.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_guest_runs_the_scripts_of_its_own_copy_and_no_others() {
    let shelf = Shelf::of(&place_with("print('hi')"));
    let bytes = news(&shelf, "print('hi')");
    assert_eq!(source_in(&bytes, &shelf), "print('hi')");
    // A host with a script of its own making sends it in full: it's blank.
    let made = news(&Shelf::default(), "while true do end");
    assert_eq!(source_in(&made, &shelf), "");
}

#[test]
fn the_shelf_never_holds_the_servers_scripts() {
    let shelf = Shelf::of(&place_with("print('hi')"));
    assert!(shelf.find("print('hi')").is_some());
    assert!(shelf.find("the server's").is_none());
}

/// Every message cut short, with a byte changed, and pure noise: an error
/// or a harmless message, never a panic, and quickly.
#[test]
fn no_bytes_do_more_than_fail() {
    let shelf = Shelf::of(&place_with("print('hi')"));
    let word = write_word(&Word::Frame(Box::new(said())));
    let news = news(&shelf, "print('hi')");
    let mut seed = 0x1234_5678u32;
    let mut roll = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    let try_all = |bytes: &[u8]| {
        let _ = read_word(bytes, MOST);
        let _ = read_news(bytes, &shelf, &mut Names::default(), MOST);
        let _ = read_welcome(bytes, &shelf, &mut Names::default(), MOST);
    };
    assert!(read_word(&word[..word.len() - 1], MOST).is_err());
    for message in [&word, &news] {
        for n in 0..message.len() {
            try_all(&message[..n]);
        }
        for _ in 0..4000 {
            let mut bent = message.clone();
            let at = roll() as usize % bent.len();
            bent[at] = roll() as u8;
            try_all(&bent);
        }
    }
    for _ in 0..4000 {
        let noise: Vec<u8> = (0..roll() % 200).map(|_| roll() as u8).collect();
        try_all(&noise);
    }
}

#[test]
fn a_message_that_claims_too_much_is_refused_before_it_is_unpacked() {
    let mut bomb = vec![1];
    bomb.extend(u32::MAX.to_le_bytes());
    bomb.extend([0; 32]);
    assert!(read_word(&bomb, MOST).is_err());
    // Within the limit, but more than its bytes could ever hold.
    let mut bomb = vec![1];
    bomb.extend((MOST as u32).to_le_bytes());
    bomb.extend([0; 32]);
    assert!(read_word(&bomb, MOST).is_err());
}

#[test]
fn tables_nested_past_the_limit_arrive_cut_off() {
    let mut value = Wire::Bool(true);
    for _ in 0..200 {
        value = Wire::Table(vec![(Wire::Number(1.0), value)]);
    }
    let bytes = write_word(&Word::Packet(event(vec![value])));
    assert!(read_word(&bytes, MOST).is_ok());
}

#[test]
fn a_part_glides_between_poses_and_ends_where_it_stopped() {
    let mut smooth = Smooth::default();
    let mut clock = Clock::default();
    clock.heard(100);
    clock.tick();
    let mut at = 0.0;
    let mut seen = Vec::new();
    for frame in 100u64..160 {
        clock.heard(frame);
        clock.tick();
        if frame % 3 == 0 && frame < 130 {
            at += 0.8;
            let mut pose = placed(1, v3(at, 0.0, 0.0), 0.0);
            pose.linear = v3(16.0, 0.0, 0.0);
            smooth.add(frame, pose);
        }
        seen.extend(smooth.play(&clock).iter().map(|p| p.cframe.position.x));
    }
    assert!(
        seen.windows(2).all(|w| w[1] - w[0] < 0.5 && w[1] >= w[0]),
        "{seen:?}"
    );
    assert_eq!(seen.last(), Some(&at));
}
