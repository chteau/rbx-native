//! Multiplayer for exported games, on our own engine and nobody's servers:
//! a [`Host`] takes players in, from inside one player's game or a server
//! program, and [`join`] goes to one. Connections are QUIC (iroh), direct
//! wherever the network allows it, through a relay the developer runs when
//! it doesn't.
//!
//! The network runs on a thread of its own. The simulation's thread holds a
//! [`Peer`] per connection and never waits on it. [`Room`] is the two put
//! together at the host's end, a session and its players; [`Seat`] at the
//! guest's.

mod endpoint;
mod hello;
mod host;
mod identity;
mod join;
pub mod lan;
mod peer;
mod reason;
mod room;
mod seat;
mod ticket;

pub use hello::{GameId, Pass};
pub use host::{Arrival, Host, HostSetup, Listing};
pub(crate) use identity::user_id;
pub use identity::{clean_name, Identity, FIRST_ID, NAME_LENGTH};
pub use join::{join, look, Joined, Joining, Looking};
pub use peer::{Peer, Traffic};
pub use reason::Reason;
pub use room::{Room, RoomPlayer};
pub use seat::Seat;
pub use ticket::Ticket;

/// Who helps two players find each other when neither can be reached
/// straight away.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Relay {
    /// Nobody: the same network, an open port, or a router that opens one
    /// when asked (UPnP).
    #[default]
    None,
    /// The developer's own relays (`https://...`), all running iroh's
    /// `iroh-relay`.
    Own(Vec<String>),
    /// The ones iroh's makers run for testing: slow, no promises, not for a
    /// game that's out.
    Testing,
}
