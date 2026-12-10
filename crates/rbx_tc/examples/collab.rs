//! `collab <place id>`: prints the Collaborator instances the server holds.
use rbx_tc::replica::Replica;
use std::time::{Duration, Instant};

fn main() {
    let place: u64 = std::env::args()
        .nth(1)
        .and_then(|p| p.parse().ok())
        .expect("usage: collab <place id>");
    let cookie = rbx_cloud::keyring::stored_session().expect("no web sign-in in the keyring");
    let mut r = Replica::connect(
        cookie.expose_secret().to_string(),
        place,
        rbx_tc::builds::Builds::compiled().attempts(None),
    );
    let mut dom = rbx_dom::WeakDom::new();
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(12) {
        r.poll(&mut dom);
        std::thread::sleep(Duration::from_millis(50));
    }
    println!("ready {} roots {}", r.is_ready(), dom.root_refs().len());
    for root in dom.root_refs() {
        let i = dom.get(*root).unwrap();
        if i.class() == "CollaboratorsService" || i.name() == "CollaboratorsService" {
            fn walk(dom: &rbx_dom::WeakDom, r: rbx_dom::Ref, d: usize) {
                let i = dom.get(r).unwrap();
                println!(
                    "{}{} [{}] {:?}",
                    "  ".repeat(d),
                    i.name(),
                    i.class(),
                    i.properties()
                        .iter()
                        .filter(|(k, _)| !k.starts_with("Attr"))
                        .map(|(k, v)| format!("{k}={v:?}"))
                        .collect::<Vec<_>>()
                );
                for c in i.children() {
                    walk(dom, *c, d + 1)
                }
            }
            walk(&dom, *root, 0);
        }
    }
}
