//! QUIC to the RCC through the UDMUX relay. The RCC's certificate is
//! self-signed and pinned by the SHA-256 hashes in the join script.

use crate::{joinscript::QuicTarget, rupp::RuppSocket, Result};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{crypto::WebPkiSupportedAlgorithms, DigitallySignedStruct, SignatureScheme};
use std::sync::Arc;
use std::time::Duration;

pub const ALPN: &[u8] = b"rbx-rtcio";

#[derive(Debug)]
struct Pinned {
    hashes: Vec<[u8; 32]>,
    algs: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> std::result::Result<ServerCertVerified, rustls::Error> {
        let h = ring::digest::digest(&ring::digest::SHA256, end_entity.as_ref());
        if self.hashes.iter().any(|x| x.as_slice() == h.as_ref()) {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General("certificate not pinned by the join script".into()))
        }
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General("QUIC is TLS 1.3 only".into()))
    }

    fn verify_tls13_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(m, c, d, &self.algs)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algs.supported_schemes()
    }
}

/// Dial the first relay that answers. Keep the endpoint alive as long as the
/// connection. Must run inside a tokio runtime.
pub async fn connect(t: &QuicTarget) -> Result<(quinn::Endpoint, quinn::Connection)> {
    let mut provider = rustls::crypto::ring::default_provider();
    let algs = provider.signature_verification_algorithms;
    provider.cipher_suites = vec![
        rustls::crypto::ring::cipher_suite::TLS13_AES_256_GCM_SHA384,
        rustls::crypto::ring::cipher_suite::TLS13_CHACHA20_POLY1305_SHA256,
        rustls::crypto::ring::cipher_suite::TLS13_AES_128_GCM_SHA256,
    ];
    let mut tls = rustls::ClientConfig::builder_with_provider(Arc::new(provider))
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| format!("tls: {e}"))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Pinned { hashes: t.cert_hashes.clone(), algs }))
        .with_no_client_auth();
    tls.alpn_protocols = vec![ALPN.to_vec()];
    let qc = quinn::crypto::rustls::QuicClientConfig::try_from(tls).map_err(|e| format!("quic tls: {e}"))?;
    let mut cfg = quinn::ClientConfig::new(Arc::new(qc));
    let mut tc = quinn::TransportConfig::default();
    // The 31-byte RUPP header rides inside the path MTU: stay at the QUIC minimum.
    tc.initial_mtu(1200).min_mtu(1200).mtu_discovery_config(None);
    tc.keep_alive_interval(Some(Duration::from_secs(1)));
    tc.max_idle_timeout(Some(Duration::from_secs(30).try_into().unwrap()));
    tc.max_concurrent_uni_streams(256u32.into());
    tc.datagram_receive_buffer_size(Some(1 << 20));
    cfg.transport_config(Arc::new(tc));

    let mut last = String::from("no relays");
    for relay in &t.relays {
        let sock = RuppSocket::bind(*relay, t.rcc, t.token).map_err(|e| format!("udp bind: {e}"))?;
        let mut ep = quinn::Endpoint::new_with_abstract_socket(
            quinn::EndpointConfig::default(),
            None,
            sock,
            Arc::new(quinn::TokioRuntime),
        )
        .map_err(|e| format!("endpoint: {e}"))?;
        ep.set_default_client_config(cfg.clone());
        let connecting = ep.connect(*relay, &t.rcc.0.to_string()).map_err(|e| format!("connect: {e}"))?;
        match tokio::time::timeout(Duration::from_secs(5), connecting).await {
            Ok(Ok(conn)) => return Ok((ep, conn)),
            Ok(Err(e)) => last = format!("{relay}: {e}"),
            Err(_) => last = format!("{relay}: timed out"),
        }
    }
    Err(format!("QUIC handshake failed ({last})"))
}
