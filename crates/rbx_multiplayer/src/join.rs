//! Going to a host: [`join`] to play, [`look`] to see who's there.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use iroh::endpoint::{Connection, RecvStream, SendStream};
use iroh::EndpointAddr;
use tokio::sync::oneshot;

use crate::hello::{self, Asked, GameId, ALPN};
use crate::host::Listing;
use crate::peer::{self, ended, Peer};
use crate::{endpoint, Identity, Pass, Reason, Relay, Ticket};

/// Finding the host, through a relay or not.
const CONNECT: Duration = Duration::from_secs(15);
/// From the pass to the first word back.
const ANSWER: Duration = Duration::from_secs(20);
/// The most one message from a host holds, packed: a whole big place.
const LONGEST: usize = 256 << 20;

/// In: the connection, and what the guest's session starts from.
pub struct Joined {
    pub peer: Peer,
    pub welcome: Vec<u8>,
}

/// On the way in. Dropping it turns back.
pub struct Joining {
    answer: mpsc::Receiver<Result<Joined, Reason>>,
    _cancel: oneshot::Sender<()>,
}

impl Joining {
    /// The answer, once there is one.
    pub fn poll(&mut self) -> Option<Result<Joined, Reason>> {
        match self.answer.try_recv() {
            Ok(answer) => Some(answer),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(Reason::Unreachable)),
        }
    }
}

/// Runs `work` on a network thread of its own.
fn off_thread<F: std::future::Future<Output = ()>>(work: impl FnOnce() -> F + Send + 'static) {
    let _ = std::thread::Builder::new()
        .name("multiplayer".into())
        .spawn(move || {
            if let Ok(runtime) = endpoint::runtime() {
                runtime.block_on(work());
                runtime.shutdown_timeout(Duration::from_millis(200));
            }
        });
}

/// Sets off for the host in `ticket`.
pub fn join(identity: Identity, relay: Relay, ticket: Ticket, pass: Pass) -> Joining {
    let (tell, answer) = mpsc::channel();
    let (cancel, cancelled) = oneshot::channel();
    off_thread(move || async move {
        let way = async {
            let endpoint = endpoint::open(&identity, &relay, None).await?;
            let connection = reach(&endpoint, &ticket).await?;
            let (send, recv, welcome) = ask(&connection, &Asked::Play(pass)).await?;
            Ok::<_, Reason>((endpoint, connection, send, recv, welcome))
        };
        let arrived = tokio::select! {
            arrived = way => arrived,
            _ = cancelled => return,
        };
        let (endpoint, connection, send, recv, welcome) = match arrived {
            Ok(arrived) => arrived,
            Err(reason) => return drop(tell.send(Err(reason))),
        };
        let (peer, pump) = peer::pair(connection.remote_id(), Reason::Left);
        // Nobody to take it: the pump sees that at once and says goodbye.
        let _ = tell.send(Ok(Joined { peer, welcome }));
        pump.run(connection, send, recv, LONGEST).await;
        let _ = tokio::time::timeout(Duration::from_secs(2), endpoint.close()).await;
    });
    Joining {
        answer,
        _cancel: cancel,
    }
}

/// Asking a server who's there.
pub struct Looking(mpsc::Receiver<Result<(Listing, Duration), Reason>>);

impl Looking {
    /// Who's there and how long the round trip took, once it's known.
    pub fn poll(&self) -> Option<Result<(Listing, Duration), Reason>> {
        match self.0.try_recv() {
            Ok(answer) => Some(answer),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(Reason::Unreachable)),
        }
    }
}

/// Asks the host in `ticket` for its [`Listing`], without joining.
pub fn look(relay: Relay, ticket: Ticket, game: GameId) -> Looking {
    let (tell, answer) = mpsc::channel();
    off_thread(move || async move {
        let look = async {
            // Whoever looks around doesn't say who they are.
            let endpoint = endpoint::open(&Identity::fleeting(), &relay, None).await?;
            let connection = reach(&endpoint, &ticket).await?;
            let asked = Instant::now();
            let (_, _, answer) = ask(&connection, &Asked::Look(game)).await?;
            let trip = asked.elapsed();
            let listing = Listing::read(&mut hello::Rest(&answer))?;
            peer::close(&connection, &Reason::Left);
            let _ = tokio::time::timeout(Duration::from_secs(1), endpoint.close()).await;
            Ok((listing, trip))
        };
        let _ = tell.send(look.await);
    });
    Looking(answer)
}

async fn reach(endpoint: &iroh::Endpoint, ticket: &Ticket) -> Result<Connection, Reason> {
    let mut address = EndpointAddr::new(ticket.host);
    for relay in &ticket.relays {
        address = address.with_relay_url(relay.clone());
    }
    for ip in &ticket.addresses {
        address = address.with_ip_addr(*ip);
    }
    for name in &ticket.names {
        let found = tokio::time::timeout(CONNECT / 3, tokio::net::lookup_host(name)).await;
        if let Ok(Ok(found)) = found {
            for ip in found.take(4) {
                address = address.with_ip_addr(ip);
            }
        }
    }
    if address.is_empty() {
        return Err(Reason::Unreachable);
    }
    match tokio::time::timeout(CONNECT, endpoint.connect(address, ALPN)).await {
        Ok(Ok(connection)) => Ok(connection),
        _ => Err(Reason::Unreachable),
    }
}

/// Says what we came for, and the host's first word back.
async fn ask(
    connection: &Connection,
    asked: &Asked,
) -> Result<(SendStream, RecvStream, Vec<u8>), Reason> {
    let over = |_| Reason::Unreachable;
    let (mut send, mut recv) = connection.open_bi().await.map_err(over)?;
    let talk = async {
        hello::write(&mut send, &asked.bytes()).await?;
        hello::read(&mut recv, LONGEST).await
    };
    let said = tokio::time::timeout(ANSWER, talk).await;
    match said {
        Ok(Ok(answer)) => Ok((send, recv, answer)),
        // A no is the connection closing: the reason is in there.
        Ok(Err(_)) => Err(ended(&connection.closed().await)),
        Err(_) => Err(Reason::Unreachable),
    }
}
