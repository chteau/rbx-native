//! Channel framing on top of QUIC.
//!
//! - A unidirectional stream starts `06 01 <channel> <4-byte tag>`: the tag is
//!   a big-endian lane number, or ASCII `ctrl` on a channel's control stream.
//! - Messages follow as `<u32 BE 0x80000000 | length> <bytes>`.
//! - Channel 4 lane 1 carries the replicator, channel 6 lane 1 the ping.
//! - Unreliable messages are QUIC datagrams: `<lane><varint seq><0><bytes>`.

use crate::Result;

pub const CH_REPLICATION: u8 = 4;
pub const CH_PING: u8 = 6;
pub const TAG_CTRL: [u8; 4] = *b"ctrl";

pub fn frame(msg: &[u8]) -> Vec<u8> {
    [&(0x8000_0000u32 | msg.len() as u32).to_be_bytes()[..], msg].concat()
}

pub async fn open_lane(
    conn: &quinn::Connection,
    channel: u8,
    tag: [u8; 4],
) -> Result<quinn::SendStream> {
    let mut s = conn
        .open_uni()
        .await
        .map_err(|e| format!("open stream: {e}"))?;
    s.write_all(&[6, 1, channel, tag[0], tag[1], tag[2], tag[3]])
        .await
        .map_err(|e| format!("write: {e}"))?;
    Ok(s)
}

pub async fn send(s: &mut quinn::SendStream, msg: &[u8]) -> Result<()> {
    s.write_all(&frame(msg))
        .await
        .map_err(|e| format!("write: {e}"))
}

/// A server lane's 7-byte header: (channel, tag).
pub async fn read_header(r: &mut quinn::RecvStream) -> Option<(u8, [u8; 4])> {
    let mut h = [0u8; 7];
    r.read_exact(&mut h).await.ok()?;
    (h[..2] == [6, 1]).then(|| (h[2], [h[3], h[4], h[5], h[6]]))
}

pub async fn read_msg(r: &mut quinn::RecvStream) -> Result<Vec<u8>> {
    let mut l = [0u8; 4];
    r.read_exact(&mut l)
        .await
        .map_err(|e| format!("read frame length: {e}"))?;
    let mut m = vec![0u8; (u32::from_be_bytes(l) & 0x7fff_ffff) as usize];
    r.read_exact(&mut m)
        .await
        .map_err(|e| format!("read frame: {e}"))?;
    Ok(m)
}

/// Split a datagram: (lane, sequence, message).
pub fn split_datagram(d: &[u8]) -> Option<(u8, u64, &[u8])> {
    let (seq, n) = varint(d.get(1..)?)?;
    Some((*d.first()?, seq, d.get(1 + n + 1..)?))
}

pub fn datagram(lane: u8, seq: u64, msg: &[u8]) -> Vec<u8> {
    let mut v = vec![lane];
    put_varint(&mut v, seq);
    v.push(0);
    v.extend_from_slice(msg);
    v
}

fn varint(b: &[u8]) -> Option<(u64, usize)> {
    let n = 1usize << (b.first()? >> 6);
    let s = b.get(..n)?;
    Some((
        s[1..]
            .iter()
            .fold((s[0] & 0x3f) as u64, |v, x| v << 8 | *x as u64),
        n,
    ))
}

fn put_varint(v: &mut Vec<u8>, x: u64) {
    match x {
        0..=63 => v.push(x as u8),
        64..=16383 => v.extend_from_slice(&((x as u16) | 0x4000).to_be_bytes()),
        16384..=0x3fff_ffff => v.extend_from_slice(&((x as u32) | 0x8000_0000).to_be_bytes()),
        _ => v.extend_from_slice(&(x | 0xc000_0000_0000_0000).to_be_bytes()),
    }
}

/// The once-a-second channel-6 ping the server echoes:
/// `<u64 LE microseconds><u32 LE 64><u8 1><64 x 0x50>`.
pub fn ping(timestamp_us: u64) -> Vec<u8> {
    let mut v = timestamp_us.to_le_bytes().to_vec();
    v.extend_from_slice(&64u32.to_le_bytes());
    v.push(1);
    v.extend_from_slice(&[0x50; 64]);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framing() {
        assert_eq!(frame(&[1, 2]), vec![0x80, 0, 0, 2, 1, 2]);
        assert_eq!(ping(0).len(), 77);
        let d = datagram(2, 0x41, &[0x83, 5]);
        assert_eq!(d, vec![2, 0x40, 0x41, 0, 0x83, 5]);
        assert_eq!(split_datagram(&d), Some((2, 0x41, &[0x83u8, 5][..])));
        assert_eq!(
            split_datagram(&[2, 1, 0, 0x83]),
            Some((2, 1, &[0x83u8][..]))
        );
    }
}
