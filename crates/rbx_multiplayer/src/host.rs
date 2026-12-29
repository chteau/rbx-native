//! Taking players in. Everybody who gets as far as an [`Arrival`] has the
//! same game and the key they say they have; whether they're let in is the
//! caller's word.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use iroh::endpoint::{Connection, Incoming, IncomingAddr, RecvStream, SendStream};
use iroh::{Endpoint, PublicKey};
use tokio::sync::watch;

use crate::hello::{self, Asked, GameId};
use crate::peer::{self, Peer};
use crate::{clean_name, endpoint, lan, Identity, Reason, Relay, Ticket};

/// From the first packet to a pass that reads.
const HANDSHAKE: Duration = Duration::from_secs(8);
/// Handshakes at once; more wait outside, and past [`PROVE`] a stranger
/// has to show their address is really theirs first.
const MOST_HANDSHAKES: usize = 64;
const PROVE: usize = 8;
/// Tries from one address in a minute: a school behind one router still
/// gets in, a flood doesn't.
const TRIES: u32 = 60;
/// The longest message a guest may send, packed: over it they're cut off
/// before it's read. The session checks what it unpacks to.
const LONGEST: usize = 1 << 20;
/// Saying goodbye to everybody.
const GOODBYE: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub struct HostSetup {
    pub identity: Identity,
    pub relay: Relay,
    /// 0 for any free one.
    pub port: u16,
    pub game: GameId,
    /// Answers "who's hosting this game?" on the local network.
    pub lan: bool,
    /// Connections from one address at once.
    pub per_address: usize,
    /// `name:port` the server is known by, for its invites.
    pub names: Vec<String>,
}

/// What others see before they join.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub name: String,
    pub players: u16,
    pub seats: u16,
}

impl Listing {
    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        hello::text(&mut out, &clean_name(&self.name));
        out.extend(self.players.to_le_bytes());
        out.extend(self.seats.to_le_bytes());
        out
    }

    pub(crate) fn read(rest: &mut hello::Rest) -> Result<Listing, Reason> {
        Ok(Listing {
            name: clean_name(&rest.text()?),
            players: rest.number()?,
            seats: rest.number()?,
        })
    }
}

/// A player at the door: [`crate::Room::arrive`] lets them in,
/// [`Arrival::refuse`] doesn't, and dropping it says the host left.
pub struct Arrival {
    pub name: String,
    /// Their key's own, unless whoever takes them in knows better.
    pub user_id: i64,
    /// The room they ask for, empty for any.
    pub room: String,
    pub(crate) peer: Peer,
}

impl Arrival {
    /// The player's whole key, as text: who a login belongs to. The user id
    /// made from it is too short to be sure by.
    pub fn key(&self) -> String {
        crate::ticket::base32(self.peer.key().as_bytes())
    }

    /// The user id their key makes, whatever `user_id` was changed to.
    pub fn device(&self) -> i64 {
        self.peer.user_id()
    }

    pub fn refuse(self, reason: Reason) {
        self.peer.close(reason);
    }
}

#[derive(Default)]
struct Shown {
    listing: Listing,
    port: u16,
    ticket: Option<Ticket>,
}

/// An open door. Closing or dropping it ends every connection it took.
pub struct Host {
    arrivals: mpsc::Receiver<Arrival>,
    shown: Arc<Mutex<Shown>>,
    stop: Option<watch::Sender<bool>>,
    thread: Option<JoinHandle<()>>,
}

impl Host {
    /// Opens the door, once the socket is there: up to a few seconds when a
    /// relay is slow, so not on the interface's thread.
    pub fn open(setup: HostSetup) -> Result<Host, Reason> {
        let (arrive, arrivals) = mpsc::channel();
        let (opened, is_open) = mpsc::channel();
        let (stop, stopped) = watch::channel(false);
        let shown = Arc::new(Mutex::new(Shown::default()));
        let theirs = Arc::clone(&shown);
        let thread = std::thread::Builder::new()
            .name("multiplayer".into())
            .spawn(move || {
                let runtime = match endpoint::runtime() {
                    Ok(runtime) => runtime,
                    Err(reason) => return drop(opened.send(Err(reason))),
                };
                runtime.block_on(async {
                    let port = Some(setup.port);
                    match endpoint::open(&setup.identity, &setup.relay, port).await {
                        Err(reason) => drop(opened.send(Err(reason))),
                        Ok(endpoint) => {
                            show(&endpoint, &setup, &theirs);
                            let _ = opened.send(Ok(()));
                            serve(&endpoint, setup, arrive, theirs, stopped).await;
                        }
                    }
                });
                runtime.shutdown_timeout(Duration::from_millis(200));
            })
            .map_err(|_| Reason::NoNetwork)?;
        is_open.recv().unwrap_or(Err(Reason::NoNetwork))?;
        Ok(Host {
            arrivals,
            shown,
            stop: Some(stop),
            thread: Some(thread),
        })
    }

    /// The next player at the door.
    pub fn arrival(&self) -> Option<Arrival> {
        self.arrivals.try_recv().ok()
    }

    /// The invite as things stand: the addresses in it change as the router
    /// opens a port or the machine changes networks.
    pub fn ticket(&self) -> Option<Ticket> {
        lock(&self.shown).ticket.clone()
    }

    /// The port players come in by.
    pub fn port(&self) -> u16 {
        lock(&self.shown).port
    }

    pub fn list(&self, listing: Listing) {
        lock(&self.shown).listing = listing;
    }

    /// Tells everybody the host left and waits until they're told, a couple
    /// of seconds at most.
    pub fn close(self) {}
}

impl Drop for Host {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn lock(shown: &Mutex<Shown>) -> std::sync::MutexGuard<'_, Shown> {
    shown.lock().unwrap_or_else(PoisonError::into_inner)
}

fn show(endpoint: &Endpoint, setup: &HostSetup, shown: &Mutex<Shown>) {
    let mut ticket = Ticket::of(&endpoint.addr());
    ticket.names.clone_from(&setup.names);
    let mut shown = lock(shown);
    shown.port = port(endpoint);
    shown.ticket = Some(ticket);
}

/// The port this machine answers on.
fn port(endpoint: &Endpoint) -> u16 {
    let sockets = endpoint.bound_sockets();
    let v4 = sockets.iter().find(|address| address.is_ipv4());
    v4.or(sockets.first()).map_or(0, |address| address.port())
}

/// Who's connected, for the limits by address and one connection a player.
#[derive(Default)]
struct Door {
    next: u64,
    /// By key: the connection, and where it's from.
    here: HashMap<PublicKey, (u64, Connection)>,
    from: HashMap<IpAddr, usize>,
    /// Tries this minute.
    tries: HashMap<IpAddr, u32>,
    minute: Option<Instant>,
}

/// One household: an IPv6 one has a whole /64 to itself.
fn household(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(ip) => {
            let [a, b, c, d, ..] = ip.segments();
            Ipv6Addr::new(a, b, c, d, 0, 0, 0, 0).into()
        }
        ip => ip,
    }
}

impl Door {
    fn may_try(&mut self, ip: IpAddr) -> bool {
        let now = Instant::now();
        let over = |start: Instant| now - start > Duration::from_secs(60);
        if self.minute.is_none_or(over) || self.tries.len() > 100_000 {
            self.minute = Some(now);
            self.tries.clear();
        }
        let tries = self.tries.entry(ip).or_default();
        *tries += 1;
        *tries <= TRIES
    }
}

/// Counts a connection for as long as it lives.
struct Counted {
    door: Arc<Mutex<Door>>,
    ip: Option<IpAddr>,
    entry: Option<(PublicKey, u64)>,
}

impl Drop for Counted {
    fn drop(&mut self) {
        let mut door = self.door.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(ip) = self.ip {
            if let Some(count) = door.from.get_mut(&ip) {
                *count -= 1;
                if *count == 0 {
                    door.from.remove(&ip);
                }
            }
        }
        if let Some((key, number)) = self.entry {
            if door.here.get(&key).is_some_and(|here| here.0 == number) {
                door.here.remove(&key);
            }
        }
    }
}

async fn serve(
    endpoint: &Endpoint,
    setup: HostSetup,
    arrive: mpsc::Sender<Arrival>,
    shown: Arc<Mutex<Shown>>,
    mut stopped: watch::Receiver<bool>,
) {
    let door = Arc::new(Mutex::new(Door::default()));
    let turns = Arc::new(tokio::sync::Semaphore::new(MOST_HANDSHAKES));
    let setup = Arc::new(setup);
    let mut tasks = tokio::task::JoinSet::new();
    if setup.lan {
        let (game, port, shown) = (setup.game.clone(), port(endpoint), Arc::clone(&shown));
        let key = *setup.identity.0.public().as_bytes();
        tasks.spawn(async move {
            lan::answer(&game, key, port, || lock(&shown).listing.clone()).await;
        });
    }
    let mut look = tokio::time::interval(Duration::from_secs(2));
    loop {
        tokio::select! {
            // The other end was dropped: that's the word to stop.
            _ = stopped.changed() => break,
            _ = look.tick() => show(endpoint, &setup, &shown),
            Some(_) = tasks.join_next() => {}
            incoming = endpoint.accept() => {
                let Some(incoming) = incoming else { break };
                // Too many at once: silence, they'll try again by themselves.
                let Ok(turn) = Arc::clone(&turns).try_acquire_owned() else {
                    incoming.ignore();
                    continue;
                };
                let busy = MOST_HANDSHAKES - turns.available_permits() > PROVE;
                if busy && !incoming.remote_addr_validated() {
                    let _ = incoming.retry();
                    continue;
                }
                let Some(counted) = count(&door, &incoming, setup.per_address) else {
                    incoming.refuse();
                    continue;
                };
                let (setup, shown) = (Arc::clone(&setup), Arc::clone(&shown));
                let arrive = arrive.clone();
                tasks.spawn(async move {
                    welcome(incoming, turn, counted, &setup, &arrive, &shown).await;
                });
            }
        }
    }
    // Every connection task closes its own when it's told nothing more
    // comes; this is for the ones still knocking.
    let here: Vec<Connection> = {
        let mut door = door.lock().unwrap_or_else(PoisonError::into_inner);
        let here = std::mem::take(&mut door.here);
        here.into_values()
            .map(|(_, connection)| connection)
            .collect()
    };
    for connection in &here {
        peer::close(connection, &Reason::HostLeft);
    }
    let _ = tokio::time::timeout(GOODBYE, endpoint.close()).await;
    tasks.abort_all();
}

/// `None` for one address too many times. Through a relay there's no
/// address to go by: the key and the seats are the limit there.
fn count(door: &Arc<Mutex<Door>>, incoming: &Incoming, most: usize) -> Option<Counted> {
    let ip = match incoming.remote_addr() {
        IncomingAddr::Ip(address) => Some(household(address.ip())),
        _ => None,
    };
    if let Some(ip) = ip {
        let mut door = door.lock().unwrap_or_else(PoisonError::into_inner);
        if !door.may_try(ip) {
            return None;
        }
        let count = door.from.entry(ip).or_default();
        if *count >= most {
            return None;
        }
        *count += 1;
    }
    Some(Counted {
        door: Arc::clone(door),
        ip,
        entry: None,
    })
}

async fn welcome(
    incoming: Incoming,
    turn: tokio::sync::OwnedSemaphorePermit,
    mut counted: Counted,
    setup: &HostSetup,
    arrive: &mpsc::Sender<Arrival>,
    shown: &Mutex<Shown>,
) {
    let greeting = tokio::time::timeout(HANDSHAKE, greet(incoming, &setup.game));
    let Ok(Some((connection, mut send, recv, asked))) = greeting.await else {
        return;
    };
    drop(turn);
    let pass = match asked {
        Asked::Play(pass) => pass,
        Asked::Look(_) => {
            let listing = lock(shown).listing.bytes();
            if hello::write(&mut send, &listing).await.is_ok() {
                let _ = send.finish();
                let _ = tokio::time::timeout(HANDSHAKE, connection.closed()).await;
            }
            return;
        }
    };
    let key = connection.remote_id();
    {
        let mut door = counted.door.lock().unwrap_or_else(PoisonError::into_inner);
        let number = door.next;
        door.next += 1;
        let before = door.here.insert(key, (number, connection.clone()));
        if let Some((_, before)) = before {
            peer::close(&before, &Reason::Elsewhere);
        }
        drop(door);
        counted.entry = Some((key, number));
    }
    let (peer, pump) = peer::pair(key, Reason::HostLeft);
    let arrival = Arrival {
        name: clean_name(&pass.name),
        user_id: crate::user_id(&key),
        room: pass.room,
        peer,
    };
    if arrive.send(arrival).is_err() {
        peer::close(&connection, &Reason::HostLeft);
        return;
    }
    pump.run(connection, send, recv, LONGEST).await;
}

/// The connection and what its first message asks, for the right game.
async fn greet(
    incoming: Incoming,
    game: &GameId,
) -> Option<(Connection, SendStream, RecvStream, Asked)> {
    let connection = incoming.accept().ok()?.await.ok()?;
    let (send, mut recv) = connection.accept_bi().await.ok()?;
    let asked = hello::read_asked(&mut recv).await.and_then(|asked| {
        let theirs = match &asked {
            Asked::Play(pass) => &pass.game,
            Asked::Look(game) => game,
        };
        if theirs == game {
            Ok(asked)
        } else {
            Err(Reason::AnotherGame)
        }
    });
    match asked {
        Ok(asked) => Some((connection, send, recv, asked)),
        Err(reason) => {
            peer::close(&connection, &reason);
            None
        }
    }
}
