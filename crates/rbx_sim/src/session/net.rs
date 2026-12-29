//! Players on other machines, over any transport that carries bytes: the
//! server's end of each is in its session ([`super::Session::admit`]), the
//! player's own machine runs a [`Guest`]. Both speak [`message`]s, our own
//! format, in [`Parcel`]s the transport carries reliably in order or as
//! datagrams. Players in the same process ([`super::Client`]) never come
//! through here.
//!
//! What a guest sends is checked twice: as it is read (`wire`), and by what
//! that player may touch (`checks`). A guest that breaks the rules is
//! dropped; the server goes on.

mod checks;
mod guest;
mod host;
mod message;
mod pose_wire;
mod poses;
mod shelf;
mod smooth;
#[cfg(test)]
mod tests;
mod wire;

pub use guest::{Guest, GuestSetup};
pub(super) use host::{Guests, Sent};
pub use message::VERSION as WIRE_VERSION;
pub use shelf::{keep_for_clients, Shelf};

/// A player on another machine, for as long as they are in this session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GuestId(pub u64);

/// Bytes for the other end.
#[derive(Clone, Debug, PartialEq)]
pub struct Parcel {
    /// In order and for certain; otherwise a datagram, which may be lost,
    /// late or twice. One too big for a datagram can go reliably instead.
    pub reliable: bool,
    pub bytes: Vec<u8>,
}

/// Why the server let a guest go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuestDropped {
    /// A script's `Player:Kick`, with its message.
    Kicked(String),
    /// They sent something no copy of the game sends.
    BadMessage,
    /// They sent more than [`Limits`] lets one player.
    TooMuch,
}

/// What one guest may send. A player over it is dropped, so these sit well
/// above what a busy game does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    /// Bytes in one message, unpacked.
    pub message: usize,
    /// Bytes a second, unpacked, and messages a second. Four seconds' worth
    /// may come at once.
    pub bytes: f64,
    pub messages: f64,
    /// Remote calls a second; the ones over it are ignored, as Roblox does.
    pub calls: f64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            message: 1 << 20,
            bytes: 512.0 * 1024.0,
            messages: 1000.0,
            calls: 500.0,
        }
    }
}

/// The most a server's message unpacks to: a whole big place.
const MOST_NEWS: usize = 256 << 20;
