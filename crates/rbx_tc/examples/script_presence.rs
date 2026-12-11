//! `script_presence <place id> <script name> [secs]`: joins and shows the named script as open
//! (Collaborator CurDocGUID + Status, plus the status signal) and holds the session.
use rbx_dom::{Variant, WeakDom};
use rbx_tc::replica::Replica;
use std::time::{Duration, Instant};

fn pump(r: &mut Replica, dom: &mut WeakDom, secs: u64) {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        let p = r.poll(dom);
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
    let a: Vec<String> = std::env::args().collect();
    let place: u64 = a[1].parse().unwrap();
    let cookie = rbx_cloud::keyring::stored_session().expect("no sign-in");
    let mut r = Replica::connect(
        cookie.expose_secret().to_string(),
        place,
        rbx_tc::builds::Builds::compiled().attempts(None),
    );
    let mut dom = WeakDom::new();
    while !r.is_ready() {
        pump(&mut r, &mut dom, 1);
    }
    pump(&mut r, &mut dom, 3);
    let class_of = |dom: &WeakDom, r| dom.get(r).unwrap().class().to_string();
    let svc = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| class_of(&dom, *r) == "CollaboratorsService")
        .unwrap();
    let me = dom
        .get(svc)
        .unwrap()
        .children()
        .to_vec()
        .into_iter()
        .find(|c| {
            matches!(
                dom.get(*c).unwrap().properties().get("UserId"),
                Some(Variant::Int32(925308243))
            )
        })
        .expect("own collaborator");
    let mut stack = dom.root_refs().to_vec();
    let mut guid = None;
    while let Some(x) = stack.pop() {
        let i = dom.get(x).unwrap();
        if i.name() == a[2] {
            if let Some(Variant::String(g)) = i.properties().get("ScriptGuid") {
                guid = Some(g.clone());
            }
        }
        stack.extend_from_slice(i.children());
    }
    let guid = guid.expect("script guid");
    println!("guid {guid}");
    let cam = Variant::CFrame(rbx_dom::CFrameData {
        position: rbx_dom::Vector3Data {
            x: 0.0,
            y: 40.0,
            z: 30.0,
        },
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    });
    dom.set_property(me, "CFrame", cam).unwrap();
    dom.set_property(me, "CurDocGUID", Variant::String(guid))
        .unwrap();
    dom.set_property(me, "Status", Variant::Enum(2)).unwrap();
    dom.set_property(me, "IsIdle", Variant::Bool(false))
        .unwrap();
    pump(&mut r, &mut dom, 1);
    r.announce_status(svc, 925308243, 2);
    pump(
        &mut r,
        &mut dom,
        a.get(3).and_then(|s| s.parse().ok()).unwrap_or(60),
    );
    println!("still connected");
}
