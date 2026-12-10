//! `watch <place or universe id> <hours> [universe]`: stays in a Team Create
//! session for hours, rejoining when it drops, and logs what other people do
//! (everything after the initial data except per-frame noise), with a
//! timestamp per line, to learn what the protocol carries. Reads nothing but
//! the keyring sign-in, prints no tokens, sends nothing but the keepalive.
//! Set `RBX_TC_DEBUG=1` to log every message on the other lanes as well.

use rbx_tc::{
    items::Item,
    session::{Event, Session},
};
use std::time::{Duration, Instant};

fn stamp(start: Instant) -> String {
    let s = start.elapsed().as_secs();
    format!("[{:02}:{:02}:{:02}]", s / 3600, s / 60 % 60, s % 60)
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let id: u64 = a.get(1).and_then(|p| p.parse().ok()).expect("id");
    let hours: f64 = a.get(2).and_then(|p| p.parse().ok()).unwrap_or(4.0);
    let cookie = rbx_cloud::keyring::stored_session().expect("no web sign-in in the keyring");
    let place = if a.get(3).map(String::as_str) == Some("universe") {
        rbx_cloud::universe_root_place(&cookie, id).expect("universe")
    } else {
        id
    };
    let start = Instant::now();
    let end = start + Duration::from_secs_f64(hours * 3600.0);
    let mut noisy = 0u64;
    while Instant::now() < end {
        let mut s = match Session::join(
            cookie.expose_secret(),
            place,
            rbx_tc::builds::Builds::compiled().newest(),
        )
        .await
        {
            Ok(s) => s,
            Err(e) => {
                println!("{} join failed: {e}", stamp(start));
                tokio::time::sleep(Duration::from_secs(60)).await;
                continue;
            }
        };
        println!("{} joined", stamp(start));
        let mut loaded = false;
        loop {
            tokio::select! {
                _ = tokio::time::sleep_until(tokio::time::Instant::from_std(end)) => return,
                ev = s.events.recv() => match ev {
                    Some(Event::Items(v)) => for i in &v {
                        if matches!(i, Item::Tag(13)) { loaded = true; println!("{} loaded", stamp(start)); continue }
                        if !loaded { continue }
                        let t = format!("{i:?}");
                        let quiet = matches!(i, Item::Other(5 | 35 | 13))
                            || t.contains("prop: \"CFrame\"") && t.contains("Collaborator")
                            || t.contains("CloudEditCameraCoordinateFrame");
                        if quiet { noisy += 1; continue }
                        if t.starts_with("Shared") { println!("{} Shared {} bytes", stamp(start), t.len()); continue }
                        println!("{} {}", stamp(start), &t[..t.len().min(400)]);
                    },
                    Some(Event::Schema(_)) => {}
                    Some(Event::Undecoded(e)) => println!("{} undecoded: {e}", stamp(start)),
                    Some(Event::Closed(r)) => {
                        println!("{} closed: {r} (quiet items so far: {noisy})", stamp(start));
                        break
                    }
                    None => break,
                }
            }
        }
        tokio::time::sleep(Duration::from_secs(90)).await;
    }
}
