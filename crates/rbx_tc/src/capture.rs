//! Reads a real Studio join recorded by `tools/tc-capture`: `relay.txt` (the
//! relay's plaintext log) and `tap.hex` (the raw QUIC Initial packets Studio
//! sent, from `RBX_TC_TAP`). Turns it into a [`Build`] for `builds.json`.

use crate::{builds::Build, Result};
use ring::{aead, hkdf};
use std::path::Path;

/// Studio's first opening message with id `id` on the replication lane.
pub fn client_message(log: &str, id: u8) -> Option<Vec<u8>> {
    log.lines()
        .filter(|l| l.contains("C>S MSG 4 [0, 0, 0, 1]"))
        .filter_map(|l| {
            let h = l.rsplit(' ').next()?;
            let b: Vec<u8> = (0..h.len() / 2)
                .map(|i| u8::from_str_radix(h.get(2 * i..2 * i + 2)?, 16).ok())
                .collect::<Option<_>>()?;
            (b.first() == Some(&id)).then_some(b)
        })
        .next()
}

/// The build in a capture directory, as Studio release `version`.
pub fn build(dir: &Path, version: &str) -> Result<Build> {
    let read = |f: &str| {
        std::fs::read_to_string(dir.join(f)).map_err(|e| format!("{}: {e}", dir.join(f).display()))
    };
    let log = read("relay.txt")?;
    let msg = |id: u8| client_message(&log, id).ok_or(format!("no {id:#04x} in relay.txt"));
    Build::from_messages(
        version,
        &msg(0x90)?,
        &msg(0x8a)?,
        &msg(0x92)?,
        hello_block(&read("tap.hex")?)?,
    )
}

/// The `0xff02` block of the ClientHello in `tap.hex`, checked against the
/// `0xff00` caps it repeats.
pub fn hello_block(tap: &str) -> Result<[u8; 58]> {
    let hello = client_hello(tap)?;
    let ext = |id: u16| extension(&hello, id).ok_or(format!("ClientHello has no {id:#06x}"));
    let block: [u8; 58] = ext(0xff02)?
        .try_into()
        .map_err(|_| "0xff02 is not 58 bytes")?;
    if ext(0xff00)? != &block[..8] {
        return Err("0xff00 doesn't match the start of 0xff02".into());
    }
    Ok(block)
}

/// The TLS ClientHello carried in the capture's QUIC Initial packets.
fn client_hello(tap: &str) -> Result<Vec<u8>> {
    let packets: Vec<Vec<u8>> = tap
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| crate::builds::unhex(l.trim()))
        .collect::<Result<_>>()?;
    // Initial keys come from the destination id of the client's first packet.
    let first = packets.first().ok_or("tap.hex is empty")?;
    let dcid = first
        .get(6..6 + *first.get(5).ok_or("short packet")? as usize)
        .ok_or("short packet")?;
    let keys = InitialKeys::new(dcid);
    let mut crypto: Vec<(u64, Vec<u8>)> = vec![];
    for p in &packets {
        if let Some(payload) = keys.open(p) {
            crypto_frames(&payload, &mut crypto);
        }
    }
    crypto.sort_by_key(|(o, _)| *o);
    let mut stream = vec![];
    for (o, d) in crypto {
        let o = o as usize;
        if o <= stream.len() && o + d.len() > stream.len() {
            stream.extend_from_slice(&d[stream.len() - o..]);
        }
    }
    match stream.first() {
        Some(1) if stream.len() >= 4 => {
            let n = u32::from_be_bytes([0, stream[1], stream[2], stream[3]]) as usize;
            stream
                .get(4..4 + n)
                .map(<[u8]>::to_vec)
                .ok_or("ClientHello cut off".into())
        }
        _ => Err("no ClientHello in tap.hex".into()),
    }
}

fn qvarint(b: &[u8], o: &mut usize) -> Option<u64> {
    let first = *b.get(*o)?;
    let len = 1usize << (first >> 6);
    let mut v = (first & 0x3f) as u64;
    for i in 1..len {
        v = (v << 8) | *b.get(*o + i)? as u64;
    }
    *o += len;
    Some(v)
}

fn crypto_frames(p: &[u8], out: &mut Vec<(u64, Vec<u8>)>) {
    let mut o = 0;
    while o < p.len() {
        match p[o] {
            0x00 | 0x01 => o += 1,
            0x06 => {
                o += 1;
                let (Some(off), Some(n)) = (qvarint(p, &mut o), qvarint(p, &mut o)) else {
                    return;
                };
                let Some(d) = p.get(o..o + n as usize) else {
                    return;
                };
                out.push((off, d.to_vec()));
                o += n as usize;
            }
            // Nothing else belongs in a client's first Initial packets.
            _ => return,
        }
    }
}

fn extension(hello: &[u8], id: u16) -> Option<&[u8]> {
    let mut o = 2 + 32;
    o += 1 + *hello.get(o)? as usize;
    o += 2 + u16::from_be_bytes([*hello.get(o)?, *hello.get(o + 1)?]) as usize;
    o += 1 + *hello.get(o)? as usize;
    let end = o + 2 + u16::from_be_bytes([*hello.get(o)?, *hello.get(o + 1)?]) as usize;
    o += 2;
    while o + 4 <= end.min(hello.len()) {
        let t = u16::from_be_bytes([hello[o], hello[o + 1]]);
        let n = u16::from_be_bytes([hello[o + 2], hello[o + 3]]) as usize;
        let data = hello.get(o + 4..o + 4 + n)?;
        if t == id {
            return Some(data);
        }
        o += 4 + n;
    }
    None
}

/// QUIC v1 client Initial protection (RFC 9001 section 5.2).
struct InitialKeys {
    key: aead::LessSafeKey,
    iv: [u8; 12],
    hp: aead::quic::HeaderProtectionKey,
}

struct Len(usize);
impl hkdf::KeyType for Len {
    fn len(&self) -> usize {
        self.0
    }
}

fn expand_label(prk: &hkdf::Prk, label: &str, len: usize) -> Vec<u8> {
    let full = format!("tls13 {label}");
    let info = [
        &(len as u16).to_be_bytes()[..],
        &[full.len() as u8],
        full.as_bytes(),
        &[0],
    ];
    let mut out = vec![0; len];
    prk.expand(&info, Len(len))
        .and_then(|okm| okm.fill(&mut out))
        .expect("hkdf lengths are fixed");
    out
}

impl InitialKeys {
    fn new(dcid: &[u8]) -> InitialKeys {
        const SALT: [u8; 20] = [
            0x38, 0x76, 0x2c, 0xf7, 0xf5, 0x59, 0x34, 0xb3, 0x4d, 0x17, 0x9a, 0xe6, 0xa4, 0xc8,
            0x0c, 0xad, 0xcc, 0xbb, 0x7f, 0x0a,
        ];
        let initial = hkdf::Salt::new(hkdf::HKDF_SHA256, &SALT).extract(dcid);
        let client = expand_label(&initial, "client in", 32);
        let prk = hkdf::Prk::new_less_safe(hkdf::HKDF_SHA256, &client);
        let key = expand_label(&prk, "quic key", 16);
        let iv = expand_label(&prk, "quic iv", 12);
        let hp = expand_label(&prk, "quic hp", 16);
        InitialKeys {
            key: aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_128_GCM, &key).unwrap()),
            iv: iv.try_into().unwrap(),
            hp: aead::quic::HeaderProtectionKey::new(&aead::quic::AES_128, &hp).unwrap(),
        }
    }

    /// The decrypted payload of a long-header Initial packet.
    fn open(&self, p: &[u8]) -> Option<Vec<u8>> {
        if p.first()? & 0xf0 != 0xc0 {
            return None;
        }
        let mut o = 5;
        o += 1 + *p.get(o)? as usize;
        o += 1 + *p.get(o)? as usize;
        let token = qvarint(p, &mut o)? as usize;
        o += token;
        let len = qvarint(p, &mut o)? as usize;
        let pn_at = o;
        let mask = self.hp.new_mask(p.get(pn_at + 4..pn_at + 20)?).ok()?;
        let mut h = p.get(..pn_at + 4)?.to_vec();
        h[0] ^= mask[0] & 0x0f;
        let pn_len = (h[0] & 3) as usize + 1;
        let mut nonce = self.iv;
        for i in 0..pn_len {
            h[pn_at + i] ^= mask[1 + i];
            nonce[12 - pn_len + i] ^= h[pn_at + i];
        }
        h.truncate(pn_at + pn_len);
        let mut body = p.get(pn_at + pn_len..pn_at + len)?.to_vec();
        let plain = self
            .key
            .open_in_place(
                aead::Nonce::assume_unique_for_key(nonce),
                aead::Aad::from(&h),
                &mut body,
            )
            .ok()?;
        Some(plain.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 9001 appendix A: the client Initial keys for its example id.
    #[test]
    fn initial_keys_match_rfc_9001() {
        let k = InitialKeys::new(&[0x83, 0x94, 0xc8, 0xf0, 0x3e, 0x51, 0x57, 0x08]);
        assert_eq!(
            k.iv,
            [0xfa, 0x04, 0x4b, 0x2f, 0x42, 0xa3, 0xfd, 0x3b, 0x46, 0xfb, 0x25, 0x5c]
        );
        // The header protection mask for the RFC's sample.
        let sample = [
            0xd1, 0xb1, 0xc9, 0x8d, 0xd7, 0x68, 0x9f, 0xb8, 0xec, 0x11, 0xd2, 0x42, 0xb1, 0x23,
            0xdc, 0x9b,
        ];
        assert_eq!(
            k.hp.new_mask(&sample).unwrap(),
            [0x43, 0x7b, 0x9a, 0xec, 0x36]
        );
    }

    #[test]
    fn messages_come_from_the_replication_lane_only() {
        let log = "  1ms C>S MSG 4 [0, 0, 0, 0] 90aa\n  2ms C>S MSG 4 [0, 0, 0, 1] 9001\n  3ms S>C MSG 4 [0, 0, 0, 1] 9002\n";
        assert_eq!(client_message(log, 0x90), Some(vec![0x90, 0x01]));
        assert_eq!(client_message(log, 0x8a), None);
    }

    /// Needs the private captures (`RBX_TC_CAPTURE_DIR`); a capture with a
    /// `tap.hex` must give a build `builds.json` already has.
    #[test]
    fn a_real_capture_gives_a_known_build() {
        let Ok(dir) = std::env::var("RBX_TC_CAPTURE_DIR") else {
            return;
        };
        let dir = Path::new(&dir);
        if !dir.join("tap.hex").exists() {
            return;
        }
        let known = crate::builds::Builds::compiled();
        let b = build(dir, "0.0").unwrap();
        // Bytes 26..29 of the block change between connections.
        let same = known.all().iter().any(|k| {
            let mut hello = b.hello;
            hello[26..29].copy_from_slice(&k.hello[26..29]);
            Build {
                version: k.version.clone(),
                hello,
                ..b.clone()
            } == *k
        });
        assert!(same, "no build matches this capture");
    }
}
