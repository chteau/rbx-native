//! A stand-in Team Create server that records what a real Studio sends.
//! `capture_server <udp port> <ed25519 spki.der> <ed25519 key.pkcs8.der> <out file>`.
//! Studio asks for a raw public key (RFC 7250), so that is what we present.
//! Prints the raw public key (base64) for the join script rewrite. The
//! output holds session tickets: keep it private and delete it afterwards.

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use std::io::Write;
use std::sync::{Arc, Mutex};

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let port: u16 = a[1].parse().unwrap();
    let cert = std::fs::read(&a[2]).unwrap();
    let key = std::fs::read(&a[3]).unwrap();
    println!("pubkey {}", B64.encode(&cert[cert.len() - 32..]));
    let out = Arc::new(Mutex::new(std::fs::File::create(&a[4]).unwrap()));
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let signing = provider
        .key_provider
        .load_private_key(PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key)))
        .unwrap();
    let certified = rustls::sign::CertifiedKey::new(vec![CertificateDer::from(cert)], signing);
    let mut tls = rustls::ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_no_client_auth()
        .with_cert_resolver(Arc::new(
            rustls::server::AlwaysResolvesServerRawPublicKeys::new(Arc::new(certified)),
        ));
    tls.alpn_protocols = vec![rbx_tc::transport::ALPN.to_vec()];
    let qs = quinn::crypto::rustls::QuicServerConfig::try_from(tls).unwrap();
    let mut cfg = quinn::ServerConfig::with_crypto(Arc::new(qs));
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
    let t0 = std::time::Instant::now();
    while let Some(inc) = ep.accept().await {
        let out = out.clone();
        tokio::spawn(async move {
            let conn = match inc.await {
                Ok(c) => c,
                Err(e) => {
                    println!("handshake failed: {e}");
                    return;
                }
            };
            println!("connection from {}", conn.remote_address());
            let o2 = out.clone();
            let c2 = conn.clone();
            tokio::spawn(async move {
                while let Ok(d) = c2.read_datagram().await {
                    writeln!(
                        o2.lock().unwrap(),
                        "{:>8}ms DATAGRAM {} {}",
                        t0.elapsed().as_millis(),
                        d.len(),
                        hex(&d)
                    )
                    .ok();
                }
            });
            while let Ok(mut r) = conn.accept_uni().await {
                let out = out.clone();
                tokio::spawn(async move {
                    let h = rbx_tc::rtcio::read_header(&mut r).await;
                    writeln!(
                        out.lock().unwrap(),
                        "{:>8}ms LANE {:?}",
                        t0.elapsed().as_millis(),
                        h
                    )
                    .ok();
                    while let Ok(m) = rbx_tc::rtcio::read_msg(&mut r).await {
                        writeln!(
                            out.lock().unwrap(),
                            "{:>8}ms MSG {:?} {} {}",
                            t0.elapsed().as_millis(),
                            h,
                            m.len(),
                            hex(&m)
                        )
                        .ok();
                    }
                });
            }
        });
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
