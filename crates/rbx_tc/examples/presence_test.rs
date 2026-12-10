//! `presence_test <place id>`: joins, prints this client's own Collaborator
//! instance, writes its CFrame and IsIdle, and watches whether the server
//! keeps the session.
use rbx_dom::{CFrameData, Variant, Vector3Data, WeakDom};
use rbx_tc::replica::Replica;
use std::time::{Duration, Instant};

fn pump(r: &mut Replica, dom: &mut WeakDom, secs: u64) {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        let p = r.poll(dom);
        for n in p.notes {
            println!("note: {n}")
        }
        if let Some(c) = p.closed {
            println!("closed: {c}");
            std::process::exit(1)
        }
        for n in r.push(dom) {
            println!("push note: {n}")
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn main() {
    let place: u64 = std::env::args()
        .nth(1)
        .and_then(|p| p.parse().ok())
        .expect("place id");
    let cookie = rbx_cloud::keyring::stored_session().expect("no sign-in");
    let mut r = Replica::connect(
        cookie.expose_secret().to_string(),
        place,
        rbx_tc::builds::Builds::compiled().attempts(None),
    );
    let mut dom = WeakDom::new();
    let t = Instant::now();
    while !r.is_ready() {
        pump(&mut r, &mut dom, 1);
        assert!(t.elapsed() < Duration::from_secs(60), "never got the place");
    }
    pump(&mut r, &mut dom, 3);
    let svc = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).unwrap().class() == "CollaboratorsService")
        .expect("service");
    for c in dom.get(svc).unwrap().children().to_vec() {
        let i = dom.get(c).unwrap();
        println!(
            "{} {:?}",
            i.name(),
            i.properties()
                .iter()
                .map(|(k, v)| format!("{k}={v:?}"))
                .collect::<Vec<_>>()
        );
    }
    let me = dom
        .get(svc)
        .unwrap()
        .children()
        .to_vec()
        .into_iter()
        .next()
        .expect("a collaborator");
    dom.set_property(
        me,
        "CFrame",
        Variant::CFrame(CFrameData {
            position: Vector3Data {
                x: 1.0,
                y: 50.0,
                z: 3.0,
            },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        }),
    )
    .unwrap();
    dom.set_property(me, "IsIdle", Variant::Bool(false))
        .unwrap();
    let uid = dom.get(me).unwrap().properties().get("UserId").cloned();
    let players = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).unwrap().class() == "Players")
        .expect("Players");
    let player = dom
        .get(players)
        .unwrap()
        .children()
        .to_vec()
        .into_iter()
        .find(|p| dom.get(*p).unwrap().properties().get("UserId") == uid.as_ref())
        .expect("own Player");
    let ws = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).unwrap().class() == "Workspace")
        .unwrap();
    let kids = dom.get(ws).unwrap().children().to_vec();
    dom.set_property(
        player,
        "CloudEditCameraCoordinateFrame",
        Variant::CFrame(CFrameData {
            position: Vector3Data {
                x: 1.0,
                y: 50.0,
                z: 3.0,
            },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        }),
    )
    .unwrap();
    pump(&mut r, &mut dom, 2);
    r.announce_selection(player, &kids[..kids.len().min(2)]);
    pump(&mut r, &mut dom, 3);
    r.announce_selection(player, &[]);
    pump(&mut r, &mut dom, 3);
    println!("still connected");
}
