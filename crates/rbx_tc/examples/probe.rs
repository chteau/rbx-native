//! Live check: `probe <place id>` joins the place's Team Create server,
//! dials QUIC and prints what the server sends on its lanes. Reads the web
//! sign-in from the keyring; prints no tokens.

use std::time::Duration;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let place: u64 = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .expect("usage: probe <place id>");
    let cookie = rbx_cloud::keyring::stored_session().expect("no web sign-in in the keyring");
    let attempt = format!(
        "{:032x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let attempt = format!(
        "{}-{}-{}-{}-{}",
        &attempt[..8],
        &attempt[8..12],
        &attempt[12..16],
        &attempt[16..20],
        &attempt[20..]
    );
    let settings = rbx_tc::matchmaker::join(
        cookie.expose_secret(),
        place,
        &attempt,
        Duration::from_secs(60),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let target = rbx_tc::joinscript::QuicTarget::parse(&settings).unwrap_or_else(|e| panic!("{e}"));
    println!(
        "joined: {} relay(s), rcc {}:{}",
        target.relays.len(),
        target.rcc.0,
        target.rcc.1
    );
    let (_ep, conn) =
        rbx_tc::transport::connect(&target, &rbx_tc::builds::Builds::compiled().newest().hello)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
    println!("QUIC up, rtt {:?}", conn.rtt());
    let end = tokio::time::Instant::now() + Duration::from_secs(8);
    loop {
        tokio::select! {
            _ = tokio::time::sleep_until(end) => break,
            s = conn.accept_uni() => {
                let Ok(mut r) = s else { break };
                let hdr = rbx_tc::rtcio::read_header(&mut r).await;
                let first = rbx_tc::rtcio::read_msg(&mut r).await.map(|m| (m.len(), m.iter().take(8).copied().collect::<Vec<_>>()));
                println!("lane {hdr:?} first message {first:?}");
            }
            d = conn.read_datagram() => {
                let Ok(d) = d else { break };
                println!("datagram {} bytes, lane {:?}", d.len(), rbx_tc::rtcio::split_datagram(&d).map(|(l, s, m)| (l, s, m.len())));
            }
        }
    }
    println!("close reason: {:?}", conn.close_reason());
}
