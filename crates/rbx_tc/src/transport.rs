//! QUIC to the RCC through the UDMUX relay, shaped like Studio's ClientHello:
//! TLS 1.3, ALPN `rbx-rtcio`, the server's raw public key pinned to the join
//! script's `pubKey`, and Roblox's private capability extensions.

use crate::{joinscript::QuicTarget, rupp::RuppSocket, Result};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{crypto::WebPkiSupportedAlgorithms, DigitallySignedStruct, SignatureScheme};
use std::sync::Arc;
use std::time::Duration;

pub const ALPN: &[u8] = b"rbx-rtcio";

/// Accepts exactly the server's raw public key from the join script
/// (RFC 7250, as Studio negotiates) and checks the handshake signature with it.
#[derive(Debug)]
struct Pinned {
    spki: Vec<u8>,
    algs: WebPkiSupportedAlgorithms,
}

/// DER SubjectPublicKeyInfo of an ed25519 key.
fn ed25519_spki(key: &[u8; 32]) -> Vec<u8> {
    [
        &[
            0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
        ][..],
        key,
    ]
    .concat()
}

impl ServerCertVerifier for Pinned {
    fn requires_raw_public_keys(&self) -> bool {
        true
    }

    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> std::result::Result<ServerCertVerified, rustls::Error> {
        if end_entity.as_ref() == self.spki {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General(
                "server key is not the one in the join script".into(),
            ))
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
        rustls::crypto::verify_tls13_signature_with_raw_key(
            m,
            &rustls::pki_types::SubjectPublicKeyInfoDer::from(c.as_ref()),
            d,
            &self.algs,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algs.supported_schemes()
    }
}

/// What this client says it supports in the two private ClientHello
/// extensions. These change with the Roblox client build; see [`BUILD_0_750`].
#[derive(Clone, Debug)]
pub struct Profile {
    pub caps: [u8; 8],
    /// The 0xff02 block: the capabilities again, then 50 bytes. Bytes 26..29
    /// change from one connection to the next, even on one build.
    pub block: [u8; 58],
}

/// Values Studio 0.749 sends (read from its ClientHello).
pub const BUILD_0_749: Profile = Profile {
    caps: [0x9e, 0x08, 0xf3, 0x50, 0xc7, 0xdb, 0x4d, 0x10],
    block: [
        0x9e, 0x08, 0xf3, 0x50, 0xc7, 0xdb, 0x4d, 0x10, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0,
        0, 0, 0, 0, 0x1f, 0x73, 0x58, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
};

/// Values Studio 0.750 sends.
pub const BUILD_0_750: Profile = Profile {
    caps: [0x8c, 0x08, 0xf0, 0x50, 0xc7, 0xd9, 0x6d, 0x10],
    block: [
        0x8c, 0x08, 0xf0, 0x50, 0xc7, 0xd9, 0x6d, 0x10, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0,
        0, 0, 0, 0, 0x66, 0x28, 0x57, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
};

/// Dial the first relay that answers. Keep the endpoint alive as long as the
/// connection. Must run inside a tokio runtime.
pub async fn connect(
    t: &QuicTarget,
    profile: &Profile,
) -> Result<(quinn::Endpoint, quinn::Connection)> {
    let mut provider = rustls::crypto::ring::default_provider();
    let algs = provider.signature_verification_algorithms;
    provider.cipher_suites = vec![
        rustls::crypto::ring::cipher_suite::TLS13_AES_256_GCM_SHA384,
        rustls::crypto::ring::cipher_suite::TLS13_CHACHA20_POLY1305_SHA256,
    ];
    let mut tls = rustls::ClientConfig::builder_with_provider(Arc::new(provider))
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| format!("tls: {e}"))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Pinned {
            spki: ed25519_spki(&t.server_key),
            algs,
        }))
        .with_no_client_auth();
    tls.alpn_protocols = vec![ALPN.to_vec()];
    tls.rbx_hello_extensions = Some((profile.caps.to_vec(), profile.block.to_vec()));
    // Studio offers only the two TLS 1.3 suites 0x1302/0x1303, but QUIC Initial
    // packets are always AES-128-GCM protected.
    let initial = rustls::crypto::ring::cipher_suite::TLS13_AES_128_GCM_SHA256
        .tls13()
        .and_then(|s| s.quic_suite())
        .ok_or("no initial suite")?;
    let qc = quinn::crypto::rustls::QuicClientConfig::with_initial(Arc::new(tls), initial)
        .map_err(|e| format!("quic tls: {e}"))?;
    let mut cfg = quinn::ClientConfig::new(Arc::new(qc));
    let mut tc = quinn::TransportConfig::default();
    // The 31-byte RUPP header rides inside the path MTU: stay at the QUIC minimum.
    tc.initial_mtu(1200)
        .min_mtu(1200)
        .mtu_discovery_config(None);
    tc.keep_alive_interval(Some(Duration::from_secs(1)));
    tc.max_idle_timeout(Some(Duration::from_secs(30).try_into().unwrap()));
    tc.max_concurrent_uni_streams(256u32.into());
    tc.datagram_receive_buffer_size(Some(1 << 20));
    cfg.transport_config(Arc::new(tc));

    let mut last = String::from("no relays");
    for relay in &t.relays {
        let sock =
            RuppSocket::bind(*relay, t.rcc, t.token).map_err(|e| format!("udp bind: {e}"))?;
        let mut ep = quinn::Endpoint::new_with_abstract_socket(
            quinn::EndpointConfig::default(),
            None,
            sock,
            Arc::new(quinn::TokioRuntime),
        )
        .map_err(|e| format!("endpoint: {e}"))?;
        ep.set_default_client_config(cfg.clone());
        let connecting = ep
            .connect(*relay, &t.rcc.0.to_string())
            .map_err(|e| format!("connect: {e}"))?;
        match tokio::time::timeout(Duration::from_secs(5), connecting).await {
            Ok(Ok(conn)) => return Ok((ep, conn)),
            Ok(Err(e)) => last = format!("{relay}: {e}"),
            Err(_) => last = format!("{relay}: timed out"),
        }
    }
    Err(format!("QUIC handshake failed ({last})"))
}
