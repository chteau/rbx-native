//! RUPP: the header UDMUX expects in front of every QUIC datagram.
//!
//! ```text
//! [u8 version=1][u8 flags=0][u16 BE header length] TLV*
//! TLV = [u8 type][u8 len][value]
//!   1: token, len 17: [u8 token kind][16-byte token]
//!   2: IPv4,  len 6:  [4-byte address][u16 BE port]   (client to relay only)
//! ```
//!
//! The first datagrams carry kind 1 (the join token) and the RCC address.
//! Relay datagrams carry kind 2 with a token the relay rotates about once a
//! second; we echo the newest one. [`RuppSocket`] adds the header on send and
//! strips it on receive so quinn speaks plain QUIC.

use quinn::udp::{RecvMeta, Transmit};
use quinn::{AsyncUdpSocket, UdpPoller};
use std::io::{self, IoSliceMut};
use std::net::{Ipv4Addr, SocketAddr};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

const TLV_TOKEN: u8 = 1;
const TLV_IPV4: u8 = 2;
const KIND_JOIN: u8 = 1;

pub fn client_header(kind: u8, token: &[u8; 16], rcc: (Ipv4Addr, u16)) -> Vec<u8> {
    let mut h = vec![1, 0, 0, 0, TLV_TOKEN, 17, kind];
    h.extend_from_slice(token);
    h.extend_from_slice(&[TLV_IPV4, 6]);
    h.extend_from_slice(&rcc.0.octets());
    h.extend_from_slice(&rcc.1.to_be_bytes());
    let n = h.len() as u16;
    h[2..4].copy_from_slice(&n.to_be_bytes());
    h
}

/// Header length and the token TLV (kind, token), if any.
/// A RUPP token: its kind and 16 bytes.
pub type Token = (u8, [u8; 16]);

pub fn parse_header(d: &[u8]) -> Option<(usize, Option<Token>)> {
    if d.len() < 4 || d[0] != 1 {
        return None;
    }
    let hl = u16::from_be_bytes([d[2], d[3]]) as usize;
    if hl < 4 || hl > d.len() {
        return None;
    }
    let (mut tok, mut o) = (None, 4);
    while o + 2 <= hl {
        let (t, l) = (d[o], d[o + 1] as usize);
        let v = d.get(o + 2..o + 2 + l)?;
        if t == TLV_TOKEN && l == 17 {
            tok = Some((v[0], <[u8; 16]>::try_from(&v[1..]).ok()?));
        }
        o += 2 + l;
    }
    Some((hl, tok))
}

pub struct RuppSocket {
    io: tokio::net::UdpSocket,
    relay: SocketAddr,
    rcc: (Ipv4Addr, u16),
    token: Mutex<(u8, [u8; 16])>,
}

impl std::fmt::Debug for RuppSocket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RuppSocket")
            .field("relay", &self.relay)
            .finish_non_exhaustive()
    }
}

impl RuppSocket {
    /// Must run inside a tokio runtime.
    pub fn bind(
        relay: SocketAddr,
        rcc: (Ipv4Addr, u16),
        join_token: [u8; 16],
    ) -> io::Result<Arc<Self>> {
        let std = std::net::UdpSocket::bind("0.0.0.0:0")?;
        std.set_nonblocking(true)?;
        Ok(Arc::new(Self {
            io: tokio::net::UdpSocket::from_std(std)?,
            relay,
            rcc,
            token: Mutex::new((KIND_JOIN, join_token)),
        }))
    }
}

#[derive(Debug)]
struct Poller(Arc<RuppSocket>);

impl UdpPoller for Poller {
    fn poll_writable(self: Pin<&mut Self>, cx: &mut Context) -> Poll<io::Result<()>> {
        self.0.io.poll_send_ready(cx)
    }
}

impl AsyncUdpSocket for RuppSocket {
    fn create_io_poller(self: Arc<Self>) -> Pin<Box<dyn UdpPoller>> {
        Box::pin(Poller(self))
    }

    fn try_send(&self, t: &Transmit) -> io::Result<()> {
        let (kind, token) = *self.token.lock().unwrap();
        let hdr = client_header(kind, &token, self.rcc);
        for chunk in t
            .contents
            .chunks(t.segment_size.unwrap_or(t.contents.len()).max(1))
        {
            self.io.try_send_to(&[&hdr, chunk].concat(), self.relay)?;
        }
        Ok(())
    }

    fn poll_recv(
        &self,
        cx: &mut Context,
        bufs: &mut [IoSliceMut<'_>],
        meta: &mut [RecvMeta],
    ) -> Poll<io::Result<usize>> {
        let mut raw = [0u8; 2048];
        loop {
            let mut rb = tokio::io::ReadBuf::new(&mut raw);
            let from = match self.io.poll_recv_from(cx, &mut rb) {
                Poll::Ready(r) => r?,
                Poll::Pending => return Poll::Pending,
            };
            let d = rb.filled();
            if from != self.relay {
                continue;
            }
            let Some((hl, tok)) = parse_header(d) else {
                continue;
            };
            if let Some(t) = tok {
                *self.token.lock().unwrap() = t;
            }
            let q = &d[hl..];
            if q.is_empty() || q.len() > bufs[0].len() {
                continue;
            }
            bufs[0][..q.len()].copy_from_slice(q);
            meta[0] = RecvMeta {
                addr: self.relay,
                len: q.len(),
                stride: q.len(),
                ecn: None,
                dst_ip: None,
            };
            return Poll::Ready(Ok(1));
        }
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.io.local_addr()
    }

    fn may_fragment(&self) -> bool {
        false
    }
}

/// The relay side of [`RuppSocket`], for tests and for capturing what a real
/// client sends: strips the client's header on receive, adds a relay header
/// (token kind 2) on send.
pub struct ServerSocket {
    io: tokio::net::UdpSocket,
    token: [u8; 16],
}

impl std::fmt::Debug for ServerSocket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ServerSocket")
    }
}

impl ServerSocket {
    pub fn bind(addr: SocketAddr) -> io::Result<Arc<Self>> {
        let std = std::net::UdpSocket::bind(addr)?;
        std.set_nonblocking(true)?;
        Ok(Arc::new(Self {
            io: tokio::net::UdpSocket::from_std(std)?,
            token: [0x5a; 16],
        }))
    }
}

#[derive(Debug)]
struct ServerPoller(Arc<ServerSocket>);

impl UdpPoller for ServerPoller {
    fn poll_writable(self: Pin<&mut Self>, cx: &mut Context) -> Poll<io::Result<()>> {
        self.0.io.poll_send_ready(cx)
    }
}

impl AsyncUdpSocket for ServerSocket {
    fn create_io_poller(self: Arc<Self>) -> Pin<Box<dyn UdpPoller>> {
        Box::pin(ServerPoller(self))
    }

    fn try_send(&self, t: &Transmit) -> io::Result<()> {
        let mut hdr = vec![1, 0, 0, 23, TLV_TOKEN, 17, 2];
        hdr.extend_from_slice(&self.token);
        for chunk in t
            .contents
            .chunks(t.segment_size.unwrap_or(t.contents.len()).max(1))
        {
            self.io
                .try_send_to(&[&hdr[..], chunk].concat(), t.destination)?;
        }
        Ok(())
    }

    fn poll_recv(
        &self,
        cx: &mut Context,
        bufs: &mut [IoSliceMut<'_>],
        meta: &mut [RecvMeta],
    ) -> Poll<io::Result<usize>> {
        let mut raw = [0u8; 2048];
        loop {
            let mut rb = tokio::io::ReadBuf::new(&mut raw);
            let from = match self.io.poll_recv_from(cx, &mut rb) {
                Poll::Ready(r) => r?,
                Poll::Pending => return Poll::Pending,
            };
            let d = rb.filled();
            let Some((hl, _)) = parse_header(d) else {
                continue;
            };
            let q = &d[hl..];
            if let Ok(path) = std::env::var("RBX_TC_TAP") {
                if q.first().is_some_and(|b| b & 0x80 != 0) {
                    use std::io::Write;
                    let hex: String = q.iter().map(|x| format!("{x:02x}")).collect();
                    std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(path)
                        .and_then(|mut f| writeln!(f, "{hex}"))
                        .ok();
                }
            }
            if q.is_empty() || q.len() > bufs[0].len() {
                continue;
            }
            bufs[0][..q.len()].copy_from_slice(q);
            meta[0] = RecvMeta {
                addr: from,
                len: q.len(),
                stride: q.len(),
                ecn: None,
                dst_ip: None,
            };
            return Poll::Ready(Ok(1));
        }
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.io.local_addr()
    }

    fn may_fragment(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_round_trips() {
        let h = client_header(1, &[7; 16], (Ipv4Addr::new(10, 26, 5, 150), 54991));
        assert_eq!(h.len(), 31);
        assert_eq!(&h[..7], &[1, 0, 0, 31, 1, 17, 1]);
        let mut d = h;
        d.extend_from_slice(b"quic");
        assert_eq!(parse_header(&d), Some((31, Some((1, [7; 16])))));
        let mut relay = vec![1, 0, 0, 23, 1, 17, 2];
        relay.extend_from_slice(&[9; 16]);
        assert_eq!(parse_header(&relay), Some((23, Some((2, [9; 16])))));
    }
}
