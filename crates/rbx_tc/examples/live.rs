//! Live check: `live <place id> [seconds]` joins, builds the model and prints
//! a summary of the tree. Reads the sign-in from the keyring; prints no tokens.

use rbx_tc::{
    items::Item,
    model::Model,
    session::{Event, Session},
};
use std::time::Duration;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let place: u64 = a
        .get(1)
        .and_then(|p| p.parse().ok())
        .expect("usage: live <place id> [seconds]");
    let secs: u64 = a.get(2).and_then(|p| p.parse().ok()).unwrap_or(15);
    let cookie = rbx_cloud::keyring::stored_session().expect("no web sign-in in the keyring");
    let place = if std::env::var("UNIVERSE").is_err() {
        place
    } else {
        rbx_cloud::universe_root_place(&cookie, place).expect("universe")
    };
    let mut s = Session::join(
        cookie.expose_secret(),
        place,
        rbx_tc::builds::Builds::compiled().newest(),
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));
    println!("joined");
    let mut m = Model::new();
    let mut dom = rbx_dom::WeakDom::new();
    let end = tokio::time::Instant::now() + Duration::from_secs(secs);
    let (mut n, mut other) = (0, 0);
    loop {
        tokio::select! {
            _ = tokio::time::sleep_until(end) => break,
            ev = s.events.recv() => match ev {
                Some(Event::Items(v)) => { for i in &v { if let Item::Event{name,args,..}=i { println!("EV {name} {args:?}"); }
                    if std::env::var("OBSERVE").is_ok() { let t = format!("{i:?}"); println!("ITEM {}", &t[..t.len().min(700)]); }
                    if !matches!(i, Item::Other(_)) { n += 1 } else { other += 1 } m.apply(&mut dom, i); } }
                Some(Event::Schema(_)) => {}
                Some(Event::Undecoded(e)) => println!("undecoded: {e}"),
                Some(Event::Closed(r)) => { println!("closed: {r}"); break }
                None => break,
            }
        }
    }
    if let Some(ws) = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).unwrap().class() == "Workspace")
    {
        for c in dom.get(ws).unwrap().children() {
            let i = dom.get(*c).unwrap();
            println!(
                "  Workspace/{} [{}] props {}",
                i.name(),
                i.class(),
                i.properties().len()
            );
            if i.name().starts_with("NativeTC") {
                println!(
                    "    {:?}",
                    i.properties()
                        .iter()
                        .filter(|(k, _)| matches!(
                            k.as_str(),
                            "Source" | "Transparency" | "Color3uint8" | "size" | "Anchored"
                        ))
                        .collect::<Vec<_>>()
                );
            }
        }
    }
    println!(
        "{n} items, {other} other, {} root instances",
        dom.root_refs().len()
    );
    s.close();
}
