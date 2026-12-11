//! Experiment: join the real Team Create server and replay a Studio capture's
//! opening (lanes, control messages, 0xa8/0x90/0x92/0x8a rebuilt fresh).
//! `replay <place id> <capture dir>`; prints what the server sends back.
//! The capture holds a session: keep it private.

use rbx_tc::{handshake as h, rtcio};
use std::time::Duration;

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (place, dir): (u64, &str) = (a[1].parse().unwrap(), &a[2]);
    let cookie = rbx_cloud::keyring::stored_session().expect("no web sign-in");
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
    .unwrap();
    let s: serde_json::Value = serde_json::from_str(&settings).unwrap();
    let target = rbx_tc::joinscript::QuicTarget::parse(&settings).unwrap();
    let (_ep, conn) =
        rbx_tc::transport::connect(&target, &rbx_tc::builds::Builds::compiled().newest().hello)
            .await
            .unwrap();
    println!("QUIC up");

    // capture: constants of the build
    let log = std::fs::read_to_string(format!("{dir}/messages.txt")).unwrap();
    let mut lanes: std::collections::HashMap<(u8, [u8; 4]), quinn::SendStream> = Default::default();
    let (mut sync_head, mut sync_tail, mut tk_mid, mut tk_tail, mut mask) =
        (vec![], [0u8; 20], vec![], [0u8; 4], 0u32);
    let msgs: Vec<(u8, [u8; 4], Vec<u8>)> = log
        .lines()
        .filter_map(|l| {
            let i = l.find("MSG Some((")?;
            let r = &l[i + 10..];
            let ch: u8 = r[..r.find(',')?].parse().ok()?;
            let tag_s = &r[r.find('[')? + 1..r.find(']')?];
            let t: Vec<u8> = tag_s.split(", ").map(|x| x.parse().unwrap()).collect();
            Some((ch, [t[0], t[1], t[2], t[3]], unhex(l.rsplit(' ').next()?)))
        })
        .collect();
    for (_, tag, m) in &msgs {
        if *tag != [0, 0, 0, 1] {
            continue;
        }
        let find = |n: &[u8]| m.windows(n.len()).position(|w| w == n);
        match m[0] {
            0x90 => {
                let j = find(b"{\"AccountAge").unwrap();
                let k = (1..=3)
                    .find(|k| {
                        let mut p = j - k;
                        h::get_varint(m, &mut p).is_some() && p == j
                    })
                    .unwrap();
                sync_head = m[..j - k].to_vec();
                sync_tail.copy_from_slice(&m[m.len() - 20..]);
            }
            0x8a => {
                let mut p = 1;
                h::get_varint(m, &mut p);
                let n = h::get_varint(m, &mut p).unwrap() as usize;
                let j = find(b"{\"SessionId").unwrap();
                let k = (1..=3)
                    .find(|k| {
                        let mut p = j - k;
                        h::get_varint(m, &mut p).is_some() && p == j
                    })
                    .unwrap();
                tk_mid = m[p + n..j - k].to_vec();
                tk_tail.copy_from_slice(&m[m.len() - 4..]);
            }
            0x92 => {
                let mut p = 1;
                let z = h::get_varint(m, &mut p).unwrap();
                let c = (z >> 1) ^ (z & 1).wrapping_neg();
                mask = (c >> 32) as u32 ^ c as u32;
            }
            _ => {}
        }
    }
    // replay in capture order
    let events: Vec<&str> = log.lines().collect();
    for l in events {
        if let Some(i) = l.find("LANE Some((") {
            let r = &l[i + 11..];
            let ch: u8 = r[..r.find(',').unwrap()].parse().unwrap();
            let t: Vec<u8> = r[r.find('[').unwrap() + 1..r.find(']').unwrap()]
                .split(", ")
                .map(|x| x.parse().unwrap())
                .collect();
            let tag = [t[0], t[1], t[2], t[3]];
            lanes.insert((ch, tag), rtcio::open_lane(&conn, ch, tag).await.unwrap());
        } else if let Some(i) = l.find("MSG Some((") {
            let r = &l[i + 10..];
            let ch: u8 = r[..r.find(',').unwrap()].parse().unwrap();
            let t: Vec<u8> = r[r.find('[').unwrap() + 1..r.find(']').unwrap()]
                .split(", ")
                .map(|x| x.parse().unwrap())
                .collect();
            let tag = [t[0], t[1], t[2], t[3]];
            let mut m = unhex(l.rsplit(' ').next().unwrap());
            if tag == [0, 0, 0, 1] {
                m = match m[0] {
                    0xa8 => h::hello(s["ClientTicket"].as_str().unwrap()).unwrap(),
                    0x90 => h::protocol_sync(&sync_head, &s, &sync_tail),
                    0x92 => h::place_verification(0x1234_5678 ^ std::process::id(), mask),
                    0x8a => h::submit_ticket(&s, &tk_mid, &tk_tail).unwrap(),
                    _ => m,
                };
            }
            let st = lanes.get_mut(&(ch, tag)).unwrap();
            rtcio::send(st, &m).await.unwrap();
            println!("sent ch{ch} {tag:?} id {:#04x} {} bytes", m[0], m.len());
        }
    }
    let end = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        tokio::select! {
            _ = tokio::time::sleep_until(end) => break,
            st = conn.accept_uni() => {
                let Ok(mut r) = st else { break };
                tokio::spawn(async move {
                    let hd = rtcio::read_header(&mut r).await;
                    println!("server lane {hd:?}");
                    while let Ok(m) = rtcio::read_msg(&mut r).await {
                        println!("  {hd:?} id {:#04x} {} bytes", m.first().copied().unwrap_or(0), m.len());
                    }
                });
            }
            d = conn.read_datagram() => { if let Ok(d) = d { println!("datagram {} bytes", d.len()); } else { break } }
        }
    }
    println!("close: {:?}", conn.close_reason());
}
