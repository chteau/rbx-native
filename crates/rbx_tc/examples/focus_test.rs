//! `focus_test <universe> <target id|terrain> [secs]`: sets our Player.ReplicationFocus
//! and prints every terrain/region item that arrives afterwards.
use rbx_tc::{
    encode,
    items::Item,
    session::{Event, Session},
    value::Value,
};
use std::time::Duration;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let cookie = rbx_cloud::keyring::stored_session().expect("sign-in");
    let place = rbx_cloud::universe_root_place(&cookie, a[1].parse().unwrap()).unwrap();
    let mut s = Session::join(
        cookie.expose_secret(),
        place,
        rbx_tc::builds::Builds::compiled().newest(),
    )
    .await
    .unwrap();
    let (mut schema, mut terrain, mut me, mut ready) = (None, None, None, false);
    let mut sent = encode::SharedSent::new();
    let end = tokio::time::Instant::now()
        + Duration::from_secs(a.get(3).and_then(|x| x.parse().ok()).unwrap_or(25));
    let mut fired = false;
    let (mut total, mut solid, mut lo, mut hi) = (
        0,
        std::collections::BTreeSet::new(),
        [i32::MAX; 3],
        [i32::MIN; 3],
    );
    loop {
        tokio::select! {
            _ = tokio::time::sleep_until(end) => break,
            ev = s.events.recv() => match ev {
                Some(Event::Schema(sc)) => schema = Some(sc),
                Some(Event::Items(v)) => for i in v {
                    match &i {
                        Item::New { id, class, props, .. } if class == "Terrain" => { let _ = props; terrain = Some(*id) }
                        Item::New { id, class, props, .. } if class == "Player" => {
                            if props.iter().any(|(k, v)| k == "UserId" && matches!(v, Value::Int(925308243))) { me = Some(*id) }
                        }
                        Item::Tag(13) => ready = true,
                        Item::Terrain(c) => for ch in c { total += 1; if ch.cells.iter().any(|x| *x != rbx_terrain::Cell::AIR) { solid.insert(ch.key); } lo = [lo[0].min(ch.key[0]), lo[1].min(ch.key[1]), lo[2].min(ch.key[2])]; hi = [hi[0].max(ch.key[0]), hi[1].max(ch.key[1]), hi[2].max(ch.key[2])]; },
                        Item::Other(k) if matches!(k, 0x14 | 0x18 | 0x0c) => println!("region item {k:#x}"),
                        _ => {}
                    }
                },
                Some(Event::Closed(r)) => { println!("closed {r}"); break }
                _ => {}
            }
        }
        if ready && !fired && a[2] == "none" {
            fired = true;
            println!("ready, no focus set");
        }
        if ready && !fired {
            fired = true;
            let target: u64 = if a[2] == "terrain" {
                terrain.unwrap()
            } else {
                a[2].parse().unwrap()
            };
            println!("me {me:?} terrain {terrain:?} -> focus {target}");
            let it = encode::change(
                schema.as_ref().unwrap(),
                me.unwrap(),
                "Player",
                "ReplicationFocus",
                &Value::Ref(Some(target)),
                &mut sent,
            )
            .unwrap();
            s.send(&encode::frame(&[it])).await.unwrap();
        }
    }
    println!(
        "chunks streamed {total}, distinct solid {}, key range {lo:?}..{hi:?}",
        solid.len()
    );
    s.close();
}
