//! One connection, as the simulation's thread holds it: things to send go
//! in, things that came are picked up, nothing ever waits.

use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use iroh::endpoint::{Connection, ConnectionError, RecvStream, SendStream, VarInt};
use iroh::PublicKey;
use rbx_sim::Parcel;
use tokio::sync::{mpsc, Notify};

use crate::hello;
use crate::Reason;

/// Messages that came and nobody picked up yet. Past it the stream waits
/// (and so does its sender) and datagrams are dropped.
const INBOX: usize = 1024;
/// Bytes waiting for a connection too slow to take them: a big place fits
/// several times.
const BACKLOG: usize = 96 << 20;
/// Datagrams are worth nothing late: with this much waiting they're
/// skipped.
const LATE: usize = 256 * 1024;
const LOOK: Duration = Duration::from_millis(250);
/// For what was sent just before a goodbye to land.
const LAST_WORDS: Duration = Duration::from_millis(400);

/// Bytes on the wire, both ways, since the connection began.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Traffic {
    pub sent: u64,
    pub received: u64,
    pub lost_packets: u64,
}

#[derive(Default)]
pub(crate) struct Shared {
    waiting: AtomicUsize,
    /// Microseconds.
    ping: AtomicU32,
    sent: AtomicU64,
    received: AtomicU64,
    lost: AtomicU64,
    over: Mutex<Option<Reason>>,
    /// [`Peer::close`] was called.
    closing: Notify,
}

impl Shared {
    /// The first reason stands; it's what this gives back.
    fn end(&self, reason: Reason) -> Reason {
        let mut over = self.over.lock().unwrap_or_else(|e| e.into_inner());
        over.get_or_insert(reason).clone()
    }
}

pub(crate) enum Out {
    Parcel(Parcel),
    Close(Reason),
}

/// The other end of a connection.
pub struct Peer {
    out: mpsc::UnboundedSender<Out>,
    inbox: mpsc::Receiver<Vec<u8>>,
    shared: Arc<Shared>,
    key: PublicKey,
}

impl Peer {
    /// Sends `parcel` when the network gets to it.
    pub fn send(&self, parcel: Parcel) {
        let size = parcel.bytes.len();
        let waiting = self.shared.waiting.load(Ordering::Relaxed);
        if !parcel.reliable && waiting > LATE {
            return;
        }
        if waiting + size > BACKLOG {
            self.close(Reason::TooSlow);
            return;
        }
        self.shared.waiting.fetch_add(size, Ordering::Relaxed);
        let _ = self.out.send(Out::Parcel(parcel));
    }

    /// The next message that came.
    pub fn receive(&mut self) -> Option<Vec<u8>> {
        self.inbox.try_recv().ok()
    }

    /// Why the connection is over, once it is.
    pub fn over(&self) -> Option<Reason> {
        self.shared
            .over
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Ends it, telling the other end why; what was already sent goes
    /// first, if it goes quickly.
    pub fn close(&self, reason: Reason) {
        self.shared.end(reason.clone());
        let _ = self.out.send(Out::Close(reason));
        self.shared.closing.notify_one();
    }

    /// The round trip, in seconds.
    pub fn ping(&self) -> f64 {
        f64::from(self.shared.ping.load(Ordering::Relaxed)) / 1e6
    }

    pub fn traffic(&self) -> Traffic {
        Traffic {
            sent: self.shared.sent.load(Ordering::Relaxed),
            received: self.shared.received.load(Ordering::Relaxed),
            lost_packets: self.shared.lost.load(Ordering::Relaxed),
        }
    }

    /// All of the key the other end proved to have.
    pub(crate) fn key(&self) -> &PublicKey {
        &self.key
    }

    /// Who the other end proved to be.
    pub fn user_id(&self) -> i64 {
        crate::user_id(&self.key)
    }
}

/// A peer and the task's half of it.
pub(crate) struct Pump {
    out: mpsc::UnboundedReceiver<Out>,
    inbox: mpsc::Sender<Vec<u8>>,
    shared: Arc<Shared>,
    farewell: Reason,
}

/// `farewell`: what the other end hears when the [`Peer`] is just dropped.
pub(crate) fn pair(key: PublicKey, farewell: Reason) -> (Peer, Pump) {
    let (out, out_rx) = mpsc::unbounded_channel();
    let (inbox, inbox_rx) = mpsc::channel(INBOX);
    let shared = Arc::new(Shared::default());
    let peer = Peer {
        out,
        inbox: inbox_rx,
        shared: Arc::clone(&shared),
        key,
    };
    let pump = Pump {
        out: out_rx,
        inbox,
        shared,
        farewell,
    };
    (peer, pump)
}

/// How the connection ended, from this end.
pub(crate) fn ended(error: &ConnectionError) -> Reason {
    match error {
        ConnectionError::ApplicationClosed(close) => {
            Reason::from_wire(close.error_code.into_inner(), &close.reason)
        }
        ConnectionError::LocallyClosed => Reason::Left,
        _ => Reason::TimedOut,
    }
}

pub(crate) fn close(connection: &Connection, reason: &Reason) {
    connection.close(VarInt::from_u32(reason.code()), reason.message().as_bytes());
}

impl Pump {
    /// Carries messages until either end has had enough. `most`: the
    /// longest one taken from the other end.
    pub(crate) async fn run(
        self,
        connection: Connection,
        send: SendStream,
        mut recv: RecvStream,
        most: usize,
    ) {
        let Pump {
            out,
            inbox,
            shared,
            farewell,
        } = self;
        let reading = async {
            loop {
                match hello::read(&mut recv, most).await {
                    // Full: the stream waits, and QUIC tells the sender to.
                    Ok(message) => {
                        if inbox.send(message).await.is_err() {
                            return farewell.clone();
                        }
                    }
                    Err(Reason::BadMessage) => return Reason::BadMessage,
                    Err(_) => return ended(&connection.closed().await),
                }
            }
        };
        let datagrams = async {
            loop {
                match connection.read_datagram().await {
                    Ok(message) => {
                        let _ = inbox.try_send(message.to_vec());
                    }
                    Err(error) => return ended(&error),
                }
            }
        };
        // A slow connection doesn't hold up a goodbye.
        let closing = async {
            shared.closing.notified().await;
            tokio::time::sleep(LAST_WORDS).await;
            Reason::Left
        };
        let reason = tokio::select! {
            reason = reading => reason,
            reason = datagrams => reason,
            reason = writing(&connection, send, out, &shared) => reason.unwrap_or(farewell.clone()),
            reason = closing => reason,
            reason = measuring(&connection, &shared) => reason,
        };
        look(&connection, &shared);
        let reason = shared.end(reason);
        // Nothing when the other end closed it first.
        close(&connection, &reason);
    }
}

async fn measuring(connection: &Connection, shared: &Shared) -> Reason {
    loop {
        look(connection, shared);
        tokio::time::sleep(LOOK).await;
    }
}

/// `None` once the simulation dropped its end.
async fn writing(
    connection: &Connection,
    mut send: SendStream,
    mut out: mpsc::UnboundedReceiver<Out>,
    shared: &Shared,
) -> Option<Reason> {
    while let Some(next) = out.recv().await {
        let parcel = match next {
            Out::Parcel(parcel) => parcel,
            Out::Close(reason) => {
                // What was said last may be why: a moment for it to land.
                let _ = send.finish();
                let _ = tokio::time::timeout(LAST_WORDS, send.stopped()).await;
                return Some(reason);
            }
        };
        let size = parcel.bytes.len();
        let fits = connection
            .max_datagram_size()
            .is_some_and(|most| size <= most);
        if parcel.reliable || !fits {
            if hello::write(&mut send, &parcel.bytes).await.is_err() {
                return Some(ended(&connection.closed().await));
            }
        } else {
            let _ = connection.send_datagram(Bytes::from(parcel.bytes));
        }
        shared.waiting.fetch_sub(size, Ordering::Relaxed);
    }
    None
}

fn look(connection: &Connection, shared: &Shared) {
    let stats = connection.stats();
    shared.sent.store(stats.udp_tx.bytes, Ordering::Relaxed);
    shared.received.store(stats.udp_rx.bytes, Ordering::Relaxed);
    shared.lost.store(stats.lost_packets, Ordering::Relaxed);
    let paths = connection.paths();
    let used = paths.iter().find(|path| path.is_selected());
    if let Some(path) = used.or_else(|| paths.iter().next()) {
        let ping = path.stats().rtt.as_micros();
        shared
            .ping
            .store(ping.min(u32::MAX.into()) as u32, Ordering::Relaxed);
    }
}
