//! Live check of outgoing edits: `edit_test <place id>` joins, creates a
//! Part and a Script, changes and deletes them. Watch another client (or a
//! relay capture) to see them arrive. Reads the sign-in from the keyring.

use rbx_dom::{Variant, Vector3Data, WeakDom};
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
        .expect("usage: edit_test <place id>");
    let cookie = rbx_cloud::keyring::stored_session().expect("no web sign-in in the keyring");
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
    if std::env::args().nth(2).as_deref() == Some("clean") {
        let doomed: Vec<_> = dom
            .root_refs()
            .iter()
            .copied()
            .flat_map(|r| {
                dom.get(r)
                    .unwrap()
                    .children()
                    .to_vec()
                    .into_iter()
                    .chain(dom.get(dom.root_refs()[0]).map(|_| vec![]).unwrap())
            })
            .filter(|c| {
                let n = dom.get(*c).unwrap().name().to_string();
                n.starts_with("NativeTC") || n.starts_with("UiPart")
            })
            .collect();
        println!("removing {}", doomed.len());
        for d in doomed {
            dom.remove(d);
        }
        pump(&mut r, &mut dom, 4);
        return;
    }
    let ws = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).unwrap().class() == "Workspace")
        .expect("Workspace");
    println!("loaded: {} services", dom.root_refs().len());
    let part = dom.new_instance("Part", "NativeTCProbe", Some(ws));
    for (k, v) in [
        ("Anchored", Variant::Bool(true)),
        (
            "size",
            Variant::Vector3(Vector3Data {
                x: 3.0,
                y: 4.0,
                z: 5.0,
            }),
        ),
        (
            "Color3uint8",
            Variant::Color3uint8 {
                r: 10,
                g: 200,
                b: 30,
            },
        ),
    ] {
        dom.set_property(part, k, v).unwrap();
    }
    pump(&mut r, &mut dom, 4);
    println!("created");
    dom.set_property(
        part,
        "Color3uint8",
        Variant::Color3uint8 {
            r: 200,
            g: 10,
            b: 30,
        },
    )
    .unwrap();
    dom.set_property(part, "Transparency", Variant::Float32(0.5))
        .unwrap();
    dom.set_name(part, "NativeTCProbe2").unwrap();
    pump(&mut r, &mut dom, 4);
    println!("changed");
    let sc = dom.new_instance("Script", "NativeTCScript", Some(ws));
    dom.set_property(
        sc,
        "Source",
        Variant::String("print('hello from rbx-native')".into()),
    )
    .unwrap();
    pump(&mut r, &mut dom, 4);
    println!("script made");
    if std::env::args().nth(2).as_deref() != Some("keep") {
        dom.remove(part);
        pump(&mut r, &mut dom, 4);
        println!("deleted");
    }
}
