//! `scripts_test <universe> [secs]`: joins and prints every Script and its parent as it arrives.
use rbx_tc::{
    items::Item,
    session::{Event, Session},
};
use std::{collections::HashMap, time::Duration};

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
    let end = tokio::time::Instant::now()
        + Duration::from_secs(a.get(2).and_then(|x| x.parse().ok()).unwrap_or(20));
    let mut names: HashMap<u64, String> = HashMap::new();
    loop {
        tokio::select! {
            _ = tokio::time::sleep_until(end) => break,
            ev = s.events.recv() => match ev {
                Some(Event::Items(v)) => for i in v {
                    if let Item::New { id, class, parent, props } = &i {
                        names.insert(*id, class.clone());
                        if class.contains("Script") {
                            println!("{class} {id} parent {parent:?} ({:?}) props {:?}", parent.and_then(|p| names.get(&p)), props.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>());
                        }
                    }
                }
                Some(Event::Undecoded(e)) => println!("undecoded {e}"),
                Some(Event::Closed(r)) => { println!("closed {r}"); break }
                _ => {}
            }
        }
    }
    s.close();
}
