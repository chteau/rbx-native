//! "Who's hosting this game?" on the local network. A question is a UDP
//! broadcast on one port; hosts of the same game answer whoever asked. An
//! answer only says where to look: the connection that follows proves who
//! the host is.

use std::collections::BTreeMap;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use iroh::PublicKey;

use crate::hello::{GameId, Rest};
use crate::{Listing, Reason, Ticket};

/// Where hosts listen for the question.
const PORT: u16 = 47_624;
/// Where the question goes besides the broadcast: networks that drop
/// broadcasts often pass this one.
const GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 76, 24);
const QUESTION: &[u8; 8] = b"rbxn?\0\0\x01";
const ANSWER: &[u8; 8] = b"rbxn!\0\0\x01";
/// A question is padded to at least the longest answer, so hosts can't be
/// used to flood somebody else.
const SIZE: usize = 400;
const EVERY: Duration = Duration::from_secs(2);
/// A host not heard for this long is gone from the list.
const GONE: Duration = Duration::from_secs(7);
/// Hosts kept, and answers a host gives in a second.
const MOST: usize = 64;

/// A game open on this network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub ticket: Ticket,
    pub listing: Listing,
}

fn digest(game: &GameId) -> [u8; 32] {
    let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
    hash.update(&game.checksum);
    hash.update(game.id.as_bytes());
    let mut out = [0; 32];
    out.copy_from_slice(hash.finish().as_ref());
    out
}

/// A home or office network's own addresses: nobody else is answered.
fn local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        IpAddr::V6(_) => false,
    }
}

fn listener(port: u16) -> io::Result<UdpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    // Two games hosted on one machine both hear the question.
    socket.set_reuse_address(true)?;
    #[cfg(all(unix, not(any(target_os = "solaris", target_os = "illumos"))))]
    socket.set_reuse_port(true)?;
    socket.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)).into())?;
    // Without it the broadcast still comes.
    let _ = socket.join_multicast_v4(&GROUP, &Ipv4Addr::UNSPECIFIED);
    socket.set_nonblocking(true)?;
    Ok(socket.into())
}

/// Answers for a host whose key is `key` and whose socket is on `port`,
/// until dropped. A machine where the port can't be had just isn't found.
pub(crate) async fn answer(
    game: &GameId,
    key: [u8; 32],
    port: u16,
    listing: impl Fn() -> Listing + Send + Sync,
) {
    let socket = listener(PORT).and_then(tokio::net::UdpSocket::from_std);
    let Ok(socket) = socket else { return };
    let game = digest(game);
    let mut buffer = [0; 1024];
    let (mut second, mut said) = (Instant::now(), 0);
    loop {
        let Ok((length, from)) = socket.recv_from(&mut buffer).await else {
            // An answer that couldn't be delivered comes back as an error
            // here on Windows.
            tokio::time::sleep(Duration::from_millis(50)).await;
            continue;
        };
        if !local(from.ip()) || !asks_for(&buffer[..length], &game) {
            continue;
        }
        if second.elapsed() > Duration::from_secs(1) {
            (second, said) = (Instant::now(), 0);
        }
        said += 1;
        if said <= MOST {
            let _ = socket.send_to(&reply(&key, port, &listing()), from).await;
        }
    }
}

fn question(game: &GameId) -> Vec<u8> {
    let mut out = QUESTION.to_vec();
    out.extend(digest(game));
    out.resize(SIZE, 0);
    out
}

fn asks_for(bytes: &[u8], game: &[u8; 32]) -> bool {
    let mut rest = Rest(bytes);
    let mut next = |wanted: &[u8]| rest.take(wanted.len()).is_ok_and(|bytes| bytes == wanted);
    bytes.len() >= SIZE && next(QUESTION) && next(game)
}

fn reply(key: &[u8; 32], port: u16, listing: &Listing) -> Vec<u8> {
    let mut out = ANSWER.to_vec();
    out.extend(key);
    out.extend(port.to_le_bytes());
    out.extend(listing.bytes());
    out
}

fn read(bytes: &[u8], from: IpAddr) -> Result<Found, Reason> {
    let mut rest = Rest(bytes);
    if rest.take(8)? != ANSWER {
        return Err(Reason::BadMessage);
    }
    let mut key = [0; 32];
    key.copy_from_slice(rest.take(32)?);
    let host = PublicKey::from_bytes(&key).map_err(|_| Reason::BadMessage)?;
    let port = rest.number()?;
    Ok(Found {
        ticket: Ticket {
            host,
            addresses: vec![SocketAddr::new(from, port)],
            names: Vec::new(),
            relays: Vec::new(),
        },
        listing: Listing::read(&mut rest)?,
    })
}

type Hosts = BTreeMap<String, (Found, Instant)>;

/// Asks over and over until dropped.
pub struct Search {
    hosts: Arc<Mutex<Hosts>>,
    stop: Arc<AtomicBool>,
}

impl Search {
    pub fn start(game: &GameId) -> Result<Search, Reason> {
        let everyone = [Ipv4Addr::BROADCAST, GROUP, Ipv4Addr::LOCALHOST];
        Search::among(
            game,
            everyone.map(|ip| SocketAddr::from((ip, PORT))).to_vec(),
        )
    }

    fn among(game: &GameId, asked: Vec<SocketAddr>) -> Result<Search, Reason> {
        if !rbx_net::multiplayer_allowed() {
            return Err(Reason::NotAllowed);
        }
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0));
        let socket = socket.map_err(|_| Reason::NoNetwork)?;
        let _ = socket.set_broadcast(true);
        let wait = Some(Duration::from_millis(100));
        socket
            .set_read_timeout(wait)
            .map_err(|_| Reason::NoNetwork)?;
        let question = question(game);
        let hosts = Arc::new(Mutex::new(Hosts::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (theirs, stopped) = (Arc::clone(&hosts), Arc::clone(&stop));
        let run = move || {
            let mut next = Instant::now();
            let mut buffer = [0; 1024];
            while !stopped.load(Ordering::Relaxed) {
                if Instant::now() >= next {
                    for place in &asked {
                        let _ = socket.send_to(&question, place);
                    }
                    next += EVERY;
                }
                match socket.recv_from(&mut buffer) {
                    Ok((length, from)) => {
                        if let Ok(found) = read(&buffer[..length], from.ip()) {
                            keep(&mut lock(&theirs), found);
                        }
                    }
                    Err(e)
                        if matches!(
                            e.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                        ) => {}
                    // See `answer`.
                    Err(_) => std::thread::sleep(Duration::from_millis(50)),
                }
            }
        };
        (std::thread::Builder::new()
            .name("lan search".into())
            .spawn(run))
        .map_err(|_| Reason::NoNetwork)?;
        Ok(Search { hosts, stop })
    }

    /// The hosts heard lately.
    pub fn found(&self) -> Vec<Found> {
        let mut hosts = lock(&self.hosts);
        hosts.retain(|_, (_, heard)| heard.elapsed() < GONE);
        hosts.values().map(|(found, _)| found.clone()).collect()
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn lock(hosts: &Mutex<Hosts>) -> std::sync::MutexGuard<'_, Hosts> {
    hosts.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One entry a host, with every address it answered from.
fn keep(hosts: &mut Hosts, mut found: Found) {
    let key = found.ticket.host();
    match hosts.get(&key) {
        Some((before, _)) => {
            for address in &before.ticket.addresses {
                if !found.ticket.addresses.contains(address) && found.ticket.addresses.len() < 4 {
                    found.ticket.addresses.push(*address);
                }
            }
        }
        None if hosts.len() >= MOST => return,
        None => {}
    }
    hosts.insert(key, (found, Instant::now()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Identity;

    fn game() -> GameId {
        GameId {
            id: "com.example.game".into(),
            checksum: [3; 32],
        }
    }

    #[test]
    fn an_answer_never_outweighs_its_question() {
        let listing = Listing {
            name: "\u{1F600}".repeat(100),
            players: 9,
            seats: 10,
        };
        assert!(reply(&[0; 32], 1, &listing).len() <= question(&game()).len());
    }

    #[test]
    fn only_the_same_game_on_the_same_network_is_answered() {
        let ours = digest(&game());
        assert!(asks_for(&question(&game()), &ours));
        let other = GameId {
            checksum: [4; 32],
            ..game()
        };
        assert!(!asks_for(&question(&other), &ours));
        assert!(!asks_for(&question(&game())[..SIZE - 1], &ours));
        assert!(local("192.168.1.4".parse().unwrap()));
        assert!(!local("8.8.8.8".parse().unwrap()));
    }

    #[test]
    fn hosts_are_read_and_kept_once() {
        let key = *Identity::fleeting().0.public().as_bytes();
        let listing = Listing {
            name: "Ana".into(),
            players: 2,
            seats: 8,
        };
        let bytes = reply(&key, 7000, &listing);
        let mut hosts = Hosts::new();
        for from in ["10.0.0.2", "192.168.0.2", "10.0.0.2"] {
            keep(&mut hosts, read(&bytes, from.parse().unwrap()).unwrap());
        }
        assert_eq!(hosts.len(), 1);
        let (found, _) = hosts.values().next().unwrap();
        assert_eq!(found.listing, listing);
        assert_eq!(found.ticket.addresses.len(), 2);
        for n in 0..bytes.len() {
            assert!(read(&bytes[..n], "10.0.0.2".parse().unwrap()).is_err());
        }
    }
}
