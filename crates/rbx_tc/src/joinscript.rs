//! The `settings` object of a `/v1/team-create` reply, reduced to what the
//! QUIC dial needs.

use crate::Result;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::Value;
use std::net::{Ipv4Addr, SocketAddr};

#[derive(Clone)]
pub struct QuicTarget {
    /// UDMUX relays to try in order (the RCC itself when none are listed).
    pub relays: Vec<SocketAddr>,
    pub rcc: (Ipv4Addr, u16),
    pub(crate) token: [u8; 16],
    /// The server's raw ed25519 public key (RFC 7250): the join script's
    /// `NetStackConfig.pubKey`, which the TLS handshake is pinned to.
    pub(crate) server_key: [u8; 32],
}

impl QuicTarget {
    pub fn parse(settings: &str) -> Result<QuicTarget> {
        let v: Value = serde_json::from_str(settings).map_err(|e| format!("join script: {e}"))?;
        let port = v["NetStackPort"].as_u64().ok_or("no NetStackPort")? as u16;
        let ip: Ipv4Addr = v["MachineAddress"]
            .as_str()
            .and_then(|s| s.parse().ok())
            .ok_or("MachineAddress is not IPv4")?;
        let token = B64
            .decode(
                v["NetStackTokenValue"]
                    .as_str()
                    .ok_or("no NetStackTokenValue")?,
            )
            .ok()
            .and_then(|t| <[u8; 16]>::try_from(t).ok())
            .ok_or("NetStackTokenValue is not 16 base64 bytes")?;
        // NetStackConfig is URL-encoded JSON in the reply, plain JSON once decoded.
        let cfg = v["NetStackConfig"]
            .as_str()
            .map(url_decode)
            .unwrap_or_default();
        let cfg: Value = serde_json::from_str(&cfg).unwrap_or(Value::Null);
        let server_key = cfg["pubKey"]
            .as_str()
            .and_then(|k| B64.decode(k).ok())
            .and_then(|k| <[u8; 32]>::try_from(k).ok())
            .ok_or("NetStackConfig has no 32-byte pubKey")?;
        let mut relays: Vec<SocketAddr> = Vec::new();
        for e in v["UdmuxEndpoints"].as_array().into_iter().flatten() {
            if let Some(ip) = e["Address"].as_str().and_then(|a| a.parse().ok()) {
                let a = SocketAddr::new(ip, port);
                if !relays.contains(&a) {
                    relays.push(a);
                }
            }
        }
        if relays.is_empty() {
            relays.push(SocketAddr::new(ip.into(), port));
        }
        Ok(QuicTarget {
            relays,
            rcc: (ip, port),
            token,
            server_key,
        })
    }
}

fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => match u8::from_str_radix(&s[i + 1..i + 3], 16) {
                Ok(x) => {
                    out.push(x);
                    i += 3;
                }
                Err(_) => {
                    out.push(b'%');
                    i += 1;
                }
            },
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_relays_token_and_pins() {
        let t = QuicTarget::parse(
            r#"{"MachineAddress":"10.1.2.3","NetStackPort":64852,
                "NetStackTokenValue":"YWFhYWFhYWFhYWFhYWFhYQ==",
                "UdmuxEndpoints":[{"Address":"128.116.63.33","Port":1},{"Address":"128.116.63.33","Port":2}],
                "NetStackConfig":"%7B%22pubKey%22%3A%22AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA%3D%22%7D"}"#,
        )
        .unwrap();
        assert_eq!(t.relays, vec!["128.116.63.33:64852".parse().unwrap()]);
        assert_eq!(t.rcc, (Ipv4Addr::new(10, 1, 2, 3), 64852));
        assert_eq!(&t.token, b"aaaaaaaaaaaaaaaa");
        assert_eq!(t.server_key, [0u8; 32]);
    }

    #[test]
    fn falls_back_to_the_rcc_without_udmux() {
        let t = QuicTarget::parse(
            r#"{"MachineAddress":"10.1.2.3","NetStackPort":9,"NetStackTokenValue":"YWFhYWFhYWFhYWFhYWFhYQ==",
                "NetStackConfig":"%7B%22pubKey%22%3A%22AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA%3D%22%7D"}"#,
        )
        .unwrap();
        assert_eq!(t.relays, vec!["10.1.2.3:9".parse().unwrap()]);
    }
}
