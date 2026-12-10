//! Plaintext relay between a real Studio and the real Team Create server, to
//! read a whole session in both directions.
//! `relay <udp port> <ed25519 spki.der> <pkcs8.der> <join reply json> <out file>`.
//! Studio dials us (the gamejoin proxy points it here); we dial the real server
//! with the original join script and pump every lane and datagram across.
//! The output holds session tickets: keep it private and delete it afterwards.

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use std::io::Write;
use std::sync::{Arc, Mutex};

type Log = Arc<Mutex<std::fs::File>>;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn log(out: &Log, t0: std::time::Instant, dir: &str, what: String) {
    writeln!(
        out.lock().unwrap(),
        "{:>8}ms {dir} {what}",
        t0.elapsed().as_millis()
    )
    .ok();
}

/// Pumps one lane: `from` reads, `to` writes, every message logged.
async fn pump(
    mut r: quinn::RecvStream,
    to: quinn::Connection,
    ch: u8,
    tag: [u8; 4],
    dir: &'static str,
    out: Log,
    t0: std::time::Instant,
) {
    let Ok(mut w) = rbx_tc::rtcio::open_lane(&to, ch, tag).await else {
        return;
    };
    log(&out, t0, dir, format!("LANE {ch} {tag:?}"));
    while let Ok(m) = rbx_tc::rtcio::read_msg(&mut r).await {
        log(
            &out,
            t0,
            dir,
            format!("MSG {ch} {tag:?} {} {}", m.len(), hex(&m)),
        );
        if rbx_tc::rtcio::send(&mut w, &m).await.is_err() {
            break;
        }
    }
    w.finish().ok();
}

async fn lanes(
    from: quinn::Connection,
    to: quinn::Connection,
    dir: &'static str,
    out: Log,
    t0: std::time::Instant,
) {
    while let Ok(mut r) = from.accept_uni().await {
        let (to, out) = (to.clone(), out.clone());
        tokio::spawn(async move {
            if let Some((ch, tag)) = rbx_tc::rtcio::read_header(&mut r).await {
                pump(r, to, ch, tag, dir, out, t0).await;
            }
        });
    }
}

async fn datagrams(
    from: quinn::Connection,
    to: quinn::Connection,
    dir: &'static str,
    out: Log,
    t0: std::time::Instant,
) {
    while let Ok(d) = from.read_datagram().await {
        log(&out, t0, dir, format!("DGRAM {} {}", d.len(), hex(&d)));
        to.send_datagram(d).ok();
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let port: u16 = a[1].parse().unwrap();
    let (spki, key) = (std::fs::read(&a[2]).unwrap(), std::fs::read(&a[3]).unwrap());
    let out: Log = Arc::new(Mutex::new(std::fs::File::create(&a[5]).unwrap()));
    println!("pubkey {}", B64.encode(&spki[spki.len() - 32..]));
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let signing = provider
        .key_provider
        .load_private_key(PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key)))
        .unwrap();
    let certified = rustls::sign::CertifiedKey::new(vec![CertificateDer::from(spki)], signing);
    let mut tls = rustls::ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_no_client_auth()
        .with_cert_resolver(Arc::new(
            rustls::server::AlwaysResolvesServerRawPublicKeys::new(Arc::new(certified)),
        ));
    tls.alpn_protocols = vec![rbx_tc::transport::ALPN.to_vec()];
    let mut cfg = quinn::ServerConfig::with_crypto(Arc::new(
        quinn::crypto::rustls::QuicServerConfig::try_from(tls).unwrap(),
    ));
    let mut tc = quinn::TransportConfig::default();
    tc.max_concurrent_uni_streams(256u32.into())
        .datagram_receive_buffer_size(Some(1 << 20));
    cfg.transport_config(Arc::new(tc));
    let sock =
        rbx_tc::rupp::ServerSocket::bind(format!("0.0.0.0:{port}").parse().unwrap()).unwrap();
    let ep = quinn::Endpoint::new_with_abstract_socket(
        quinn::EndpointConfig::default(),
        Some(cfg),
        sock,
        Arc::new(quinn::TokioRuntime),
    )
    .unwrap();
    println!("listening on {port}");
    while let Some(inc) = ep.accept().await {
        let (joinpath, out) = (a[4].clone(), out.clone());
        tokio::spawn(async move {
            let studio = match inc.await {
                Ok(c) => c,
                Err(e) => {
                    println!("studio handshake failed: {e}");
                    return;
                }
            };
            let t0 = std::time::Instant::now();
            let reply: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(joinpath).unwrap()).unwrap();
            let s = match &reply["settings"] {
                serde_json::Value::String(x) => x.clone(),
                v => v.to_string(),
            };
            let target = rbx_tc::joinscript::QuicTarget::parse(&s).unwrap();
            let (_ep, real) = match rbx_tc::transport::connect(
                &target,
                &rbx_tc::builds::Builds::compiled().newest().hello,
            )
            .await
            {
                Ok(x) => x,
                Err(e) => {
                    println!("real server: {e}");
                    return;
                }
            };
            println!(
                "relaying studio {} <-> real server",
                studio.remote_address()
            );
            tokio::join!(
                lanes(studio.clone(), real.clone(), "C>S", out.clone(), t0),
                lanes(real.clone(), studio.clone(), "S>C", out.clone(), t0),
                datagrams(studio.clone(), real.clone(), "C>S", out.clone(), t0),
                datagrams(real.clone(), studio.clone(), "S>C", out.clone(), t0),
            );
        });
    }
}
